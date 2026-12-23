/**
 * Последнее значение из двух источников: ответа `hello` и новостей. Новость
 * приходит и до того, как вид готов, поэтому подписка — раньше запроса, а
 * здесь хранится новейшее.
 */
export class Latest<T> {
  readonly #order: (value: T) => number;
  #value: T | null = null;
  #run: ((value: T) => void) | null = null;

  /** `order` растёт с каждым изменением: старое поверх нового не ложится. */
  constructor(order: (value: T) => number) {
    this.#order = order;
  }

  offer = (value: T): void => {
    if (this.#value !== null && this.#order(value) <= this.#order(this.#value)) return;
    this.#value = value;
    this.#run?.(value);
  };

  /** Получатель один: сразу получает то, что есть. */
  listen(run: (value: T) => void): void {
    this.#run = run;
    if (this.#value !== null) run(this.#value);
  }
}
