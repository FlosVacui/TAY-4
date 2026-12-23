import type { Replace } from './generated';

/**
 * Какой ответ показать (ADR-0003, раздел 3, п. 4). По одному экземпляру на ключ
 * «место + часть».
 *
 * Принимается ответ с номером не меньше порога и не меньше показанного. Порог
 * поднимают только задача `cancel` и отмена, поэтому при `latest` досчитанная
 * задача видна, хотя за ней уже ждёт следующая. При `queue` принимается всё.
 */
export class Acceptance {
  #threshold = 0;
  #shown = 0;

  /** Ответы старше `id` больше не нужны. */
  raise(id: number): void {
    this.#threshold = Math.max(this.#threshold, id);
  }

  accepts(id: number, replace: Replace): boolean {
    return replace === 'queue' || (id >= this.#threshold && id >= this.#shown);
  }

  /** Ответ `id` показан. */
  show(id: number, replace: Replace): void {
    if (replace !== 'queue') this.#shown = Math.max(this.#shown, id);
  }
}
