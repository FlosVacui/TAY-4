import { appendFile, copyFile, mkdir, rename, stat } from 'node:fs/promises';
import { dirname } from 'node:path';
import type { Clock, MsgCode, ReasonCode, Study } from '../contract';
import { ask } from './disk';
import { Pulse, patient } from './pulse';

/**
 * Что можно записать в журнал (ADR-0005, раздел 7). Список закрыт, свободной
 * строки в нём нет: имена файлов, параметры и имя пользователя не попадут сюда
 * даже по ошибке.
 */
export type LogEvent =
  | { e: 'start'; version: string; os: string; electron: string }
  | { e: 'quit' }
  /** Прошлый запуск кончился аварией; запуск без замка; компьютер выключают. */
  | { e: 'crashed' | 'alone' | 'shutdown' }
  | { e: 'core'; state: 'ready' | 'lost' | 'off'; msg?: MsgCode; reason?: ReasonCode }
  /** Паника Rust: файл и строка исходника. */
  | { e: 'panic'; at: string }
  | { e: 'job'; kind: Study['kind']; ms: number }
  | { e: 'window'; state: 'open' | 'gone' | 'careful' | 'refused' }
  | { e: 'wasm'; traps: number }
  | { e: 'file'; action: 'read' | 'write' | 'draft'; code: string }
  | { e: 'fault'; where: 'main' | 'window'; name: string };

const LIMIT = 1_000_000;
/** Столько записей ждут диска; дальше новые отбрасываются. */
const WAITING = 200;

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

/**
 * Журнал: два файла по 1 МБ по кругу. Сбой записи работе не мешает, и диск,
 * который замолчал, тоже: пишет очередь, а программа её не ждёт. В молчащий диск
 * уходит один вызов.
 */
export class Journal {
  readonly #path: string;
  readonly #clock: Clock;
  #lines: string[] = [];
  #writing: Promise<void> | null = null;

  constructor(path: string, clock: Clock) {
    this.#path = path;
    this.#clock = clock;
  }

  write(event: LogEvent): void {
    if (this.#lines.length >= WAITING) return;
    this.#lines.push(line(event, new Date()));
    this.#writing ??= this.#drain().finally(() => {
      this.#writing = null;
    });
  }

  /** Всё записано. Сколько ждать, решает тот, кто спрашивает. */
  async idle(): Promise<void> {
    while (this.#writing) await this.#writing;
  }

  /** «Сохранить журнал…». Молчит диск журнала или новой копии — отказ через обычный срок. */
  copyTo(path: string): Promise<void> {
    return patient(this.#clock, async (task) => {
      await this.idle();
      // Срок вышел, и об этом сказано: поздняя копия не нужна
      if (task.needed) await ask(task, path, () => copyFile(this.#path, path));
    });
  }

  async #drain(): Promise<void> {
    const [path, folder] = [this.#path, dirname(this.#path)];
    while (this.#lines.length > 0) {
      const pulse = new Pulse(this.#clock);
      const text = this.#lines.splice(0).join('');
      try {
        await pulse.run(async () => {
          await ask(pulse, folder, () => mkdir(folder, { recursive: true }));
          const size = await ask(pulse, path, () => stat(path)).then((found) => found.size, () => 0);
          if (size > LIMIT) await ask(pulse, path, () => rename(path, `${path}.1`));
          await ask(pulse, path, () => appendFile(path, text));
        });
      } catch {
        // Папка только для чтения: журнала просто нет
      }
    }
  }
}

/** Имя ошибки без текста: в тексте системных ошибок бывают пути. */
export const faultName = (error: unknown): string => {
  if (!(error instanceof Error)) return 'unknown';
  const { code } = error as NodeJS.ErrnoException;
  return typeof code === 'string' ? code : error.name;
};
