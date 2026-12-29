// Второй запуск программы (ADR-0005, раздел 3). Замок папки настроек — у Electron, здесь —
// решение, что делать, когда он занят: попросить первую программу открыть окно и дождаться
// ответа. Отклик — пустой файл в её служебной папке. Electron здесь нет.
import { lstat, mkdir, unlink } from 'node:fs/promises';
import { extname, join, resolve } from 'node:path';
import { setTimeout as pause } from 'node:timers/promises';
import type { Clock } from '../contract';
import { ask, createNew } from './disk';
import { patient } from './pulse';

/** Сколько второй запуск ждёт отклика, мс. */
export const ANSWER_WAIT = 3000;
const POLL = 50;

/** О чём просит второй запуск. */
export interface Visit {
  readonly id: string;
  /** Файл из его аргументов; `null` — просто новое окно. */
  readonly file: string | null;
  /** До какого часа ждёт, мс с 1970 года. Позже он открылся уже сам. */
  readonly until: number;
}

/** Что решил запуск: `first` — замок наш, `handed` — окно открыла первая, `alone` — замка нет. */
export type Standing = 'first' | 'handed' | 'alone';

/** Просьба приходит от другого процесса: верить можно только проверенному. */
export function parseVisit(raw: unknown): Visit | null {
  const { id, file, until } = (raw ?? {}) as Partial<Record<keyof Visit, unknown>>;
  if (typeof id !== 'string' || !/^[0-9a-f]{16}$/.test(id) || typeof until !== 'number') return null;
  return file === null || typeof file === 'string' ? { id, file, until } : null;
}

/** Файл варианта из командной строки. Ключи и папка самой программы — не он. */
export function fileFrom(argv: readonly string[], folder: string): string | null {
  const own = argv.slice(1).filter((word) => !word.startsWith('-') && /^\.(json|vrt)$/i.test(extname(word)));
  const last = own.at(-1);
  return last === undefined ? null : resolve(folder, last);
}

/** Занять место: `lock` — попробовать замок, он же и передаёт просьбу; `answered` — ждать отклика. */
export async function settle(lock: () => boolean, answered: () => Promise<boolean>): Promise<Standing> {
  if (lock()) return 'first';
  if (await answered()) return 'handed';
  // Первая могла не ответить, потому что как раз закончилась
  return lock() ? 'first' : 'alone';
}

const answerIn = (folder: string, id: string): string => join(folder, `answer-${id}`);

/** Первая программа: окно открывается. */
export async function answer(folder: string, id: string, clock: Clock): Promise<void> {
  await patient(clock, (task) => createNew(answerIn(folder, id), new Uint8Array(), undefined, task)).catch(() => undefined);
}

/** Вторая: дождаться отклика и убрать его за собой. */
export async function answered(folder: string, { id, until }: Visit, now = Date.now): Promise<boolean> {
  const file = answerIn(folder, id);
  for (;;) {
    const found = await unlink(file).then(
      () => true,
      () => false,
    );
    if (found || now() >= until) return found;
    await pause(POLL);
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
