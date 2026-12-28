import type { HistoryLabel, Pin, PinParams, Variant } from './snapshot';

/** Что меняется вместе с вариантом: было и стало. */
interface Along {
  /** Параметры меняет только «Сделать текущим». */
  readonly params?: { readonly before: PinParams; readonly after: PinParams };
  /** Снимки: закрепить, снять, семейство. */
  readonly pins?: PinChange;
}

interface PinChange {
  readonly before: readonly Pin[];
  readonly after: readonly Pin[];
}

const without = (pins: readonly Pin[], gone: readonly Pin[]) => pins.filter((pin) => !gone.some((other) => other.id === pin.id));

/** То же изменение, но от нынешних снимков: пока его не было, могли закрепить и снять другие. */
const redone = ({ before, after }: PinChange, now: readonly Pin[]): PinChange => ({
  before: now,
  after: [...without(now, without(before, after)), ...without(after, before)],
});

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
      this.#add({ before, after, label, gesture, ...along });
    }
    this.#undone = [];
  }

  /**
   * Закрепить или снять. Схема та же, поэтому отменённые правки остаются. Кроме
   * закреплений: они не вошли бы в предел и спорили бы о стиле с новым снимком.
   */
  pushPins(variant: Variant, label: HistoryLabel, pins: PinChange): void {
    this.#add({ before: variant, after: variant, label, gesture: null, pins });
    const hold = label.t === 'hold';
    // Снимки, которых при повторе уже не будет: снятые сейчас и те, чьё закрепление забыто
    const lost = this.#undone.reduce(
      (all, step) => (hold && step.label.t === 'hold' && step.pins ? [...all, ...without(step.pins.after, step.pins.before)] : all),
      without(pins.before, pins.after),
    );
    this.#undone = this.#undone.filter(({ label: { t }, pins: own }) => {
      if (t === 'hold') return !hold;
      // Снять то, чего уже нет, — пустой шаг
      return t !== 'unhold' || !own || without(without(own.before, own.after), lost).length > 0;
    });
  }

  #add(step: Step): void {
    this.#done.push(step);
    if (this.#done.length > HISTORY_LIMIT) this.#done.shift();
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

  redo(now: readonly Pin[]): Kept | null {
    const undone = this.#undone.pop();
    if (!undone) return null;
    const step = { ...undone, ...(undone.pins && { pins: redone(undone.pins, now) }) };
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
