// Отметка запуска (ADR-0005, раздел 5, п. 6): есть, пока программа работает. Осталась от
// прошлого раза — тот запуск кончился аварией.
import { unlinkSync } from 'node:fs';
import { mkdir, unlink } from 'node:fs/promises';
import { dirname } from 'node:path';
import type { Clock } from '../contract';
import { ask, createNew } from './disk';
import { patient } from './pulse';

export class Mark {
  readonly #path: string;
  readonly #clock: Clock;
  #raised: Promise<boolean> = Promise.resolve(false);

  constructor(path: string, clock: Clock) {
    this.#path = path;
    this.#clock = clock;
  }

  /** Поставить. `true` — отметка уже была. Папка недоступна — отметки просто нет. */
  raise(): Promise<boolean> {
    this.#raised = patient(this.#clock, async (task) => {
      await ask(task, dirname(this.#path), () => mkdir(dirname(this.#path), { recursive: true }));
      return !(await createNew(this.#path, new Uint8Array(), undefined, task));
    }).catch(() => false);
    return this.#raised;
  }

  /** Обычный выход. */
  async lower(): Promise<void> {
    await this.#raised;
    await patient(this.#clock, (task) => ask(task, this.#path, () => unlink(this.#path))).catch(() => undefined);
  }

  /** Компьютер выключают: ждать некогда. */
  lowerNow(): void {
    try {
      unlinkSync(this.#path);
    } catch {
      // Отметки и не было
    }
  }
}
