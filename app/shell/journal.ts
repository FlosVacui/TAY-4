import { appendFileSync, copyFileSync, mkdirSync, renameSync, statSync } from 'node:fs';
import { dirname } from 'node:path';
import type { MsgCode, ReasonCode, Study } from '../contract';

/**
 * Что можно записать в журнал (ADR-0005, раздел 7). Список закрыт, свободной
 * строки в нём нет: имена файлов, параметры и имя пользователя не попадут сюда
 * даже по ошибке.
 */
export type LogEvent =
  | { e: 'start'; version: string; os: string; electron: string }
  | { e: 'quit' }
  | { e: 'core'; state: 'ready' | 'lost' | 'off'; msg?: MsgCode; reason?: ReasonCode }
  /** Паника Rust: файл и строка исходника. */
  | { e: 'panic'; at: string }
  | { e: 'job'; kind: Study['kind']; ms: number }
  | { e: 'window'; state: 'open' | 'gone' | 'careful' | 'refused' }
  | { e: 'wasm'; traps: number }
  | { e: 'file'; action: 'read' | 'write' | 'draft'; code: string }
  | { e: 'fault'; where: 'main' | 'window'; name: string };

const LIMIT = 1_000_000;

/** Место паники, которому можно верить: `crate/src/file.rs:12`. */
const PLACE = /^[\w./-]{1,80}:\d{1,6}$/;
/** Код системной ошибки или имя класса исключения. */
const NAME = /^[A-Za-z][A-Za-z0-9_]{0,40}$/;

/** Привести событие к записи. Поле, похожее на свободный текст, вырезается. */
export function line(event: LogEvent, now: Date): string {
  const safe = { ...event };
  if (safe.e === 'panic' && !PLACE.test(safe.at)) safe.at = '?';
  if (safe.e === 'fault' && !NAME.test(safe.name)) safe.name = '?';
  if (safe.e === 'file' && !NAME.test(safe.code)) safe.code = '?';
  return `${JSON.stringify({ at: now.toISOString(), ...safe })}\n`;
}

/** Журнал: два файла по 1 МБ по кругу. Сбой записи работе не мешает. */
export class Journal {
  readonly #path: string;
  constructor(path: string) {
    this.#path = path;
  }

  write(event: LogEvent): void {
    try {
      mkdirSync(dirname(this.#path), { recursive: true });
      if ((statSync(this.#path, { throwIfNoEntry: false })?.size ?? 0) > LIMIT) {
        renameSync(this.#path, `${this.#path}.1`);
      }
      appendFileSync(this.#path, line(event, new Date()));
    } catch {
      // Папка только для чтения: журнала просто нет
    }
  }

  /** «Сохранить журнал…». */
  copyTo(path: string): void {
    copyFileSync(this.#path, path);
  }
}

/** Имя ошибки без текста: в тексте системных ошибок бывают пути. */
export const faultName = (error: unknown): string => {
  if (!(error instanceof Error)) return 'unknown';
  const { code } = error as NodeJS.ErrnoException;
  return typeof code === 'string' ? code : error.name;
};
