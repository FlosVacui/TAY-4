// Второй запуск программы (ADR-0005, раздел 3). Замок папки настроек — у Electron, здесь —
// решение, что делать, когда он занят: попросить первую программу открыть окно и дождаться
// ответа. Договариваются одним файлом в её служебной папке: кто создал его первым, тот и
// решил. Создала первая — просьба принята. Создала вторая — она ждать перестала, и первая
// файлов не открывает. Electron здесь нет.
import { lstat, mkdir, readdir, stat, unlink, writeFile } from 'node:fs/promises';
import { join, resolve } from 'node:path';
import { setTimeout as pause } from 'node:timers/promises';
import type { Clock } from '../contract';
import { ask, createNew } from './disk';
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

/** Занять место: `lock` — попробовать замок, он же и передаёт просьбу; `handed` — ждать отклика. */
export async function settle(lock: () => boolean, handed: () => Promise<boolean>): Promise<Standing> {
  if (lock()) return 'first';
  if (await handed()) return 'handed';
  // Первая могла не ответить, потому что как раз закончилась
  return lock() ? 'first' : 'alone';
}

const answerIn = (folder: string, id: string): string => join(folder, `answer-${id}`);
const startIn = (folder: string): string => join(folder, 'starting');
const gone = (path: string): Promise<boolean> => unlink(path).then(() => true, () => false);

/** Решить за себя. `true` — успели первыми. */
const decide = (folder: string, id: string, clock: Clock): Promise<boolean> =>
  patient(clock, (task) => createNew(answerIn(folder, id), new Uint8Array(), undefined, task)).catch(() => false);

/** Первая программа принимает просьбу. `false` — опоздала: просивший открылся сам. */
export async function accept(folder: string, id: string, clock: Clock): Promise<boolean> {
  if (await decide(folder, id, clock)) return true;
  await gone(answerIn(folder, id));
  return false;
}

/** Вторая ждёт. `true` — просьба принята. Срок вышел — она это записывает, и её уже не примут. */
export async function handed(folder: string, id: string, clock: Clock, now = Date.now): Promise<boolean> {
  const from = now();
  const answer = answerIn(folder, id);
  for (;;) {
    if (await gone(answer)) return true;
    if (now() - from >= ANSWER_WAIT && !(await starting(folder, now))) break;
    await pause(POLL);
  }
  if (await decide(folder, id, clock)) return false;
  // Приняли в последний миг
  return gone(answer);
}

/** Первая программа ещё запускается: просьбу она увидит, но позже. */
async function starting(folder: string, now: () => number): Promise<boolean> {
  return stat(startIn(folder)).then(({ mtimeMs }) => now() - mtimeMs < START_WAIT, () => false);
}

/** Сказать, что программа запускается, и убрать брошенные отклики. */
export async function begin(folder: string, now = Date.now): Promise<void> {
  await mkdir(folder, { recursive: true }).catch(() => undefined);
  await writeFile(startIn(folder), '').catch(() => undefined);
  void sweep(folder, now).catch(() => undefined);
}

/** Просьбы уже доходят: ждать дольше обычного незачем. */
export const begun = async (folder: string): Promise<void> => void (await gone(startIn(folder)));

async function sweep(folder: string, now: () => number): Promise<void> {
  for (const name of await readdir(folder)) {
    if (!/^answer-[0-9a-f]{16}$/.test(name)) continue;
    const path = join(folder, name);
    if (now() - (await stat(path)).mtimeMs > STALE) await gone(path);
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
