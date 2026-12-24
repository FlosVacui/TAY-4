/** Падения окна (ADR-0003, раздел 7): решение без Electron, проверяется тестом. */
export type Reopen = 'normal' | 'careful' | 'refuse';

const WINDOW = 60_000;

/** Второе падение за минуту — без автопересчёта, третье — не открывать. */
export class CrashCount {
  #at: number[] = [];

  next(now: number): Reopen {
    this.#at = [...this.#at.filter((at) => now - at < WINDOW), now];
    return (['normal', 'careful', 'refuse'] as const)[Math.min(this.#at.length, 3) - 1] ?? 'refuse';
  }
}
