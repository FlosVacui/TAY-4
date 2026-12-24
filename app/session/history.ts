import type { HistoryLabel, Variant } from './snapshot';

/** Запись отмены: вариант до и после (ADR-0005, раздел 2). */
interface Step {
  readonly before: Variant;
  readonly after: Variant;
  readonly label: HistoryLabel;
  /** Номер жеста: движения одного жеста — одна запись. */
  readonly gesture: number | null;
}

export const HISTORY_LIMIT = 500;

/** История отмен сеанса на неизменяемых снимках варианта. */
export class History {
  #done: Step[] = [];
  #undone: Step[] = [];

  push(before: Variant, after: Variant, label: HistoryLabel, gesture: number | null = null): void {
    const last = this.#done.at(-1);
    if (gesture !== null && last?.gesture === gesture) {
      this.#done[this.#done.length - 1] = { ...last, after };
    } else {
      this.#done.push({ before, after, label, gesture });
      if (this.#done.length > HISTORY_LIMIT) this.#done.shift();
    }
    this.#undone = [];
  }

  /** Жест отменён целиком: записи не было. */
  drop(gesture: number): Variant | null {
    const last = this.#done.at(-1);
    if (last?.gesture !== gesture) return null;
    this.#done.pop();
    return last.before;
  }

  undo(): Variant | null {
    const step = this.#done.pop();
    if (!step) return null;
    this.#undone.push(step);
    return step.before;
  }

  redo(): Variant | null {
    const step = this.#undone.pop();
    if (!step) return null;
    this.#done.push(step);
    return step.after;
  }

  clear(): void {
    this.#done = [];
    this.#undone = [];
  }

  get undoLabel(): HistoryLabel | null {
    return this.#done.at(-1)?.label ?? null;
  }
  get redoLabel(): HistoryLabel | null {
    return this.#undone.at(-1)?.label ?? null;
  }
}
