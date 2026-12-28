// Файл настроек (FR-UI-003; ADR-0005, раздел 4): читается при запуске, пишется после каждой
// смены. Ни его отсутствие, ни порча, ни папка «только для чтения» работе не мешают.
import { mkdirSync, readFileSync, renameSync } from 'node:fs';
import { dirname } from 'node:path';
import type { Problem } from '../contract';
import { problem } from '../contract';
import type { Settings } from '../session';
import { readSettings } from '../session';
import { diskProblem, writeAtomic } from './disk';

const VERSION = 1;

export class Preferences {
  readonly #path: string;
  readonly #failed: (reason: Problem) => void;
  /** Что было в файле: незнакомые поля возвращаются в него как есть. */
  #raw: Record<string, unknown> = {};
  #next: Settings | null = null;
  #writing: Promise<void> | null = null;
  #told = false;

  /** `failed` — записать не удалось: один раз за запуск. */
  constructor(path: string, failed: (reason: Problem) => void) {
    this.#path = path;
    this.#failed = failed;
  }

  read(defaults: Settings): Settings {
    let text: string;
    try {
      text = readFileSync(this.#path, 'utf8');
    } catch {
      return defaults;
    }
    try {
      const raw: unknown = JSON.parse(text);
      if (typeof raw !== 'object' || raw === null || Array.isArray(raw)) throw new Error('не настройки');
      this.#raw = raw as Record<string, unknown>;
    } catch {
      try {
        renameSync(this.#path, `${this.#path}.bad`);
      } catch {
        // Не переименовать: первая же запись заменит файл
      }
    }
    return readSettings(this.#raw, defaults);
  }

  /** Записать. Записи идут по одной, из ждущих остаётся последняя. */
  write(settings: Settings): void {
    this.#next = settings;
    this.#writing ??= this.#drain().finally(() => (this.#writing = null));
  }

  /** Идущая запись: перед выходом её дожидаются. */
  get writing(): Promise<void> | null {
    return this.#writing;
  }

  async #drain(): Promise<void> {
    while (this.#next) {
      const data = { ...this.#raw, version: this.#raw.version ?? VERSION, ...this.#next };
      this.#next = null;
      try {
        mkdirSync(dirname(this.#path), { recursive: true });
        await writeAtomic(this.#path, new TextEncoder().encode(`${JSON.stringify(data, null, 2)}\n`));
      } catch (error) {
        const { reason, args } = diskProblem(error);
        if (!this.#told) this.#failed(problem('MSG-066', reason, { args, severity: 'warning' }));
        this.#told = true;
      }
    }
  }
}
