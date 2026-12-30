// Второй запуск программы (ADR-0005, раздел 3). Замок папки настроек — у Electron, здесь —
// решение, что делать, когда он занят: попросить первую программу открыть окно и дождаться
// ответа. Договариваются одним файлом в её служебной папке: кто создал его первым, тот и
// решил. Создала первая — просьба принята. Создала вторая — она ждать перестала, и первая
// файлов не открывает. Electron здесь нет.
import { lstat, mkdir, readdir, readlink, stat, unlink, writeFile } from 'node:fs/promises';
import { join, resolve } from 'node:path';
import { setTimeout as pause } from 'node:timers/promises';
import type { Clock } from '../contract';
import type { Task } from './disk';
import { ask, createNew, readBytes } from './disk';
import { patient } from './pulse';

/** Сколько второй запуск ждёт отклика, мс. */
export const ANSWER_WAIT = 3000;
/** Сколько ждать, если первая сама ещё запускается: Electron отдаст ей просьбу не раньше. */
export const START_WAIT = 30_000;
/** Файлов за один запуск открывается не больше: каждый — своё окно. */
export const FILES_LIMIT = 8;
const POLL = 50;
/** Брошенный отклик старше этого убирается, мс. */
const STALE = 3600 * 1000;
/** Часы диска и системы расходятся на доли миллисекунды, мс. */
const SKEW = 1000;

/** О чём просит второй запуск. */
export interface Visit {
  readonly id: string;
  /** Файлы из его аргументов; пусто — просто новое окно. */
  readonly files: readonly string[];
}

/** Что решил запуск: `first` — замок наш, `handed` — окно открыла первая, `alone` — замка нет. */
export type Standing = 'first' | 'handed' | 'alone';

/** Просьба приходит от другого процесса: верить можно только проверенному. */
export function parseVisit(raw: unknown): Visit | null {
  const { id, files } = (raw ?? {}) as Partial<Record<keyof Visit, unknown>>;
  if (typeof id !== 'string' || !/^[0-9a-f]{16}$/.test(id) || !Array.isArray(files) || files.length > 1000) return null;
  return files.every((file) => typeof file === 'string') ? { id, files } : null;
}

/**
 * Файлы из командной строки, с любым расширением: чего открыть нельзя, о том скажет само
 * открытие. `app` — папка программы, запущенной из исходников: всё до неё — не наше.
 */
export function filesFrom(argv: readonly string[], folder: string, app: string | null): string[] {
  const at = app === null ? 0 : argv.findIndex((word) => resolve(folder, word) === resolve(app));
  return argv.slice(at < 0 ? argv.length : at + 1).filter((word) => word !== '' && !word.startsWith('-')).map((word) => resolve(folder, word));
}

/**
 * Занять место: `lock` — попробовать замок, он же и передаёт просьбу; `handed` — ждать
 * отклика; `free` — стоит ли пробовать замок снова.
 */
export async function settle(
  lock: () => boolean,
  handed: () => Promise<boolean>,
  free: () => Promise<boolean> = () => Promise.resolve(true),
): Promise<Standing> {
  if (lock()) return 'first';
  if (await handed()) return 'handed';
  // Первая могла не ответить, потому что как раз закончилась
  return (await free()) && lock() ? 'first' : 'alone';
}

/**
 * macOS: свободен ли замок Chromium — ссылка `SingletonLock` на «имя ПК-номер процесса».
 * Спрашивать сам замок, пока первая жива, там нельзя: Chromium при этом вынимает из очереди
 * событие системы о запуске, и `ready` у нас не наступает никогда — программа остаётся без
 * окна (BUG-017). Номер занят или диск молчит — работаем без замка, об этом сказано в окне.
 */
export function lockFree(folder: string, clock: Clock, alive: (pid: number) => boolean = runs): Promise<boolean> {
  const path = join(folder, 'SingletonLock');
  return patient(clock, (task) => ask(task, path, () => readlink(path))).then(
    (target) => !alive(Number(/-(\d+)$/.exec(target)?.[1] ?? 0)),
    (error: unknown) => (error as NodeJS.ErrnoException).code === 'ENOENT',
  );
}

function runs(pid: number): boolean {
  try {
    process.kill(pid, 0);
    return true;
  } catch (error) {
    // Процесс есть, но чужой
    return (error as NodeJS.ErrnoException).code === 'EPERM';
  }
}

const answerIn = (folder: string, id: string): string => join(folder, `answer-${id}`);
const startIn = (folder: string): string => join(folder, 'starting');
const FIRST = 'first';
const SECOND = 'second';

const remove = (task: Task, path: string): Promise<boolean> =>
  ask(task, path, () => unlink(path)).then(
    () => true,
    () => false,
  );
/** То же вне ожидания: не вышло или диск молчит — уберёт следующий запуск. */
const forget = (path: string, clock: Clock): Promise<boolean> => patient(clock, (task) => remove(task, path)).catch(() => false);

/** Решить за себя: `true` — успели первыми, `null` — диск не дал понять. */
function decide(folder: string, id: string, who: string, clock: Clock): Promise<boolean | null> {
  const data = new TextEncoder().encode(who);
  return patient(clock, (task) => createNew(answerIn(folder, id), data, undefined, task)).catch(() => null);
}

/** Первая программа принимает просьбу. `false` — опоздала: просивший открылся сам. */
export async function accept(folder: string, id: string, clock: Clock): Promise<boolean> {
  const answer = answerIn(folder, id);
  let mine = await decide(folder, id, FIRST, clock);
  if (mine === null) {
    // Файл мог появиться, а ответа диска нет: вторая уже закончилась и надеется на нас. Не
    // её отказ — открыть: лишнее окно лучше пропавшей просьбы (R-6.1-12)
    const found = await patient(clock, (task) => readBytes(answer, 100, task)).catch(() => null);
    mine = found === null || new TextDecoder().decode(found) !== SECOND;
  }
  if (!mine) await forget(answer, clock);
  return mine;
}

/**
 * Вторая ждёт. `true` — просьба принята. Срок вышел — она это записывает, и её уже не
 * примут. Дольше `START_WAIT` не ждёт ни при каких обстоятельствах, а папку, которая
 * молчит, — дольше обычного срока диска: дальше запуск без замка (R-6.1-11).
 */
export async function handed(
  folder: string,
  id: string,
  clock: Clock,
  now: () => number = () => performance.now(),
): Promise<boolean> {
  const from = now();
  const answer = answerIn(folder, id);
  try {
    const taken = await patient(clock, async (task) => {
      for (;;) {
        if (await remove(task, answer)) return true;
        const waited = now() - from;
        if (waited >= START_WAIT || (waited >= ANSWER_WAIT && !(await starting(folder, task)))) return false;
        await pause(POLL);
      }
    });
    if (taken) return true;
  } catch {
    return false;
  }
  if ((await decide(folder, id, SECOND, clock)) !== false) return false;
  // Приняли в последний миг
  return forget(answer, clock);
}

/** Первая программа ещё запускается: просьбу она увидит, но позже. Отметка из будущего — от переведённых часов. */
async function starting(folder: string, task: Task): Promise<boolean> {
  const path = startIn(folder);
  const at = await ask(task, path, () => stat(path)).then(({ mtimeMs }) => mtimeMs, () => -Infinity);
  const age = Date.now() - at;
  return age > -SKEW && age < START_WAIT;
}

/** Сказать, что программа запускается, и убрать брошенные отклики. Запуск этого не ждёт. */
export async function begin(folder: string, clock: Clock): Promise<void> {
  const path = startIn(folder);
  await patient(clock, async (task) => {
    await ask(task, folder, () => mkdir(folder, { recursive: true }));
    await ask(task, path, () => writeFile(path, ''));
  }).catch(() => undefined);
  void patient(clock, (task) => sweep(folder, task)).catch(() => undefined);
}

/** Просьбы уже доходят: ждать дольше обычного незачем. */
export const begun = async (folder: string, clock: Clock): Promise<void> => void (await forget(startIn(folder), clock));

async function sweep(folder: string, task: Task): Promise<void> {
  for (const name of await ask(task, folder, () => readdir(folder))) {
    if (!/^answer-[0-9a-f]{16}$/.test(name)) continue;
    const path = join(folder, name);
    if (Date.now() - (await ask(task, path, () => stat(path))).mtimeMs > STALE) await remove(task, path);
  }
}

/** Временная папка Linux — общая для всех: своя подпапка — наша и закрыта от других. */
export function isPrivate(found: { uid: number; mode: number; isDirectory(): boolean }, uid: number): boolean {
  return found.isDirectory() && found.uid === uid && (found.mode & 0o077) === 0;
}

export async function privateFolder(path: string, uid: number, clock: Clock): Promise<boolean> {
  return patient(clock, async (task) => {
    await ask(task, path, () => mkdir(path, { mode: 0o700 })).catch(() => undefined);
    return isPrivate(await ask(task, path, () => lstat(path)), uid);
  }).catch(() => false);
}
