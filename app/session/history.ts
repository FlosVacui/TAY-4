import type { HistoryLabel, Pin, PinParams, Variant } from './snapshot';

/** Что меняется вместе с вариантом: было и стало. */
interface Along {
  /** Параметры меняет только «Сделать текущим». */
  readonly params?: { readonly before: PinParams; readonly after: PinParams };
  /** Снимки: закрепить, снять, семейство. */
  readonly pins?: { readonly before: readonly Pin[]; readonly after: readonly Pin[] };
}

/** Состояние, которое возвращает отмена. */
export interface Kept {
  readonly variant: Variant;
  readonly params?: { readonly from: PinParams; readonly to: PinParams };
  readonly pins?: readonly Pin[];
}

/** Запись отмены: вариант до и после (ADR-0005, раздел 2). */
interface Step extends Along {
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

  push(before: Variant, after: Variant, label: HistoryLabel, gesture: number | null = null, along: Along = {}): void {
    const last = this.#done.at(-1);
    if (gesture !== null && last?.gesture === gesture) {
      this.#done[this.#done.length - 1] = { ...last, after };
    } else {
      this.#done.push({ before, after, label, gesture, ...along });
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

  undo(): Kept | null {
    const step = this.#done.pop();
    if (!step) return null;
    this.#undone.push(step);
    const { params, pins } = step;
    return {
      variant: step.before,
      ...(params && { params: { from: params.after, to: params.before } }),
      ...(pins && { pins: pins.before }),
    };
  }

  redo(): Kept | null {
    const step = this.#undone.pop();
    if (!step) return null;
    this.#done.push(step);
    const { params, pins } = step;
    return {
      variant: step.after,
      ...(params && { params: { from: params.before, to: params.after } }),
      ...(pins && { pins: pins.after }),
    };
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
