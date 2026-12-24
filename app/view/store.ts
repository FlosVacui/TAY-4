/** Договор хранилищ Svelte: компонент подписывается знаком `$`. */
export interface Readable<T> {
  subscribe(run: (value: T) => void): () => void;
}

/** Хранилище со значением. Самого Svelte слой `view` не импортирует. */
export class Store<T> implements Readable<T> {
  #value: T;
  readonly #listeners = new Set<(value: T) => void>();

  constructor(value: T) {
    this.#value = value;
  }

  get value(): T {
    return this.#value;
  }

  set(value: T): void {
    if (Object.is(value, this.#value)) return;
    this.#value = value;
    for (const run of [...this.#listeners]) run(value);
  }

  update(change: (value: T) => T): void {
    this.set(change(this.#value));
  }

  subscribe = (run: (value: T) => void): (() => void) => {
    this.#listeners.add(run);
    run(this.#value);
    return () => void this.#listeners.delete(run);
  };
}
