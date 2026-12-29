import type { Clock, Problem } from '../contract';

/** Сроки FR-FIL-006, мс. */
export const AUTOSAVE = { edit: 1000, slider: 1500, retry: 30_000 } as const;

/**
 * Автозапись — чистый автомат: часы и запись передаются снаружи. Записи идут по
 * одной; изменения во время записи дают ещё одну.
 */
export class Autosave {
  readonly #clock: Clock;
  readonly #write: () => Promise<Problem | null>;
  readonly #report: (problem: Problem | null) => void;
  #timer: unknown = null;
  #due = 0;
  #writing: Promise<void> | null = null;
  #changed = false;
  #stopped = false;
  /** Последняя запись не удалась: повтор — не раньше срока. */
  #failed = false;

  /** `write` возвращает причину неудачи или `null`. */
  constructor(
    clock: Clock,
    write: () => Promise<Problem | null>,
    report: (problem: Problem | null) => void,
  ) {
    this.#clock = clock;
    this.#write = write;
    this.#report = report;
  }

  /** Вариант изменился. */
  touch(sliding = false): void {
    this.#changed = true;
    if (this.#stopped) return;
    // Срок считается от первой несохранённой правки: беглый ввод не откладывает
    // запись без конца. Ползунок пишется после остановки. После отказа повтор
    // уже назначен, и правки его не приближают и не отодвигают.
    if (this.#timer !== null && (!sliding || this.#failed)) return;
    this.#arm(sliding ? AUTOSAVE.slider : AUTOSAVE.edit);
  }

  /** Записать отложенное сейчас: закрытие варианта, «Сохранить». */
  async flush(): Promise<void> {
    this.#disarm();
    if (this.#writing) await this.#writing;
    if (this.#changed && !this.#stopped) await this.#run();
  }

  /** Файл изменён снаружи: запись стоит, пока пользователь не решит (MSG-068). */
  stop(): void {
    this.#stopped = true;
    this.#disarm();
  }

  resume(): void {
    this.#stopped = false;
    if (this.#changed) this.#arm(AUTOSAVE.edit);
  }

  /** Вариант записан явной командой или заменён другим: ждать больше нечего. */
  settled(): void {
    this.#changed = false;
    this.#failed = false;
    this.#disarm();
  }

  /** Дождаться идущей записи. */
  async idle(): Promise<void> {
    await this.#writing;
  }

  get stopped(): boolean {
    return this.#stopped;
  }

  /** Есть незаписанное. */
  get pending(): boolean {
    return this.#changed;
  }

  #arm(ms: number): void {
    this.#disarm();
    this.#due = this.#clock.now() + ms;
    this.#timer = this.#clock.setTimeout(() => {
      this.#timer = null;
      void this.#run();
    }, ms);
  }

  #disarm(): void {
    this.#clock.clearTimeout(this.#timer);
    this.#timer = null;
  }

  async #run(): Promise<void> {
    if (this.#writing) {
      // Предыдущая запись ещё идёт: повторить после неё.
      this.#arm(AUTOSAVE.edit);
      return;
    }
    this.#changed = false;
    const work = this.#write().then((problem) => {
      this.#writing = null;
      this.#failed = problem !== null;
      this.#report(problem);
      if (!problem) return;
      this.#changed = true;
      if (!this.#stopped && (this.#timer === null || this.#due < this.#clock.now() + AUTOSAVE.retry)) {
        this.#arm(AUTOSAVE.retry);
      }
    });
    this.#writing = work;
    await work;
  }
}
