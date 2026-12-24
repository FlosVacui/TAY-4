// Отвечает ли диск. Сетевая папка или снятая флешка может не ответить никогда, и
// вызов к ней не отменить: он висит, пока не ответит система. Поэтому дела с
// диском ждут, пока диск отвечает хоть на что-то, а замолчал — перестают ждать.
import type { Clock } from '../contract';
import type { Task } from './disk';
import { DiskError } from './disk';

/**
 * Сколько диск может молчать на один вопрос, мс. Уснувший диск раскручивается до
 * десяти секунд, и это ещё не отказ. Долгое дело (большой файл, медленная сеть)
 * сроком не ограничено: каждый ответ отсчёт начинает снова.
 */
export const SILENCE = 10_000;
/** Опоздание таймера, после которого ясно: спал сам компьютер, а не диск, мс. */
const OVERSLEPT = 2000;

/** Одно дело с диском. */
export class Pulse implements Task {
  readonly #clock: Clock;
  /** Диск замолчал (`true`) или снова ответил. */
  readonly #tell: (silent: boolean) => void;
  readonly #waiting = new Set<() => void>();
  #needed = true;
  #silent = false;
  #silences = 0;
  #last = 0;
  #timer: unknown = null;
  #running = false;

  constructor(clock: Clock, tell: (silent: boolean) => void = () => undefined) {
    this.#clock = clock;
    this.#tell = tell;
  }

  get needed(): boolean {
    return this.#needed;
  }

  get silent(): boolean {
    return this.#silent;
  }

  get silences(): number {
    return this.#silences;
  }

  /** Результат больше не нужен: дело закончится на ближайшем безопасном шаге. */
  drop(): void {
    this.#needed = false;
  }

  beat(): void {
    if (!this.#running) return;
    this.#last = this.#clock.now();
    if (this.#silent) {
      this.#silent = false;
      this.#tell(false);
    }
    if (this.#timer === null) this.#arm(SILENCE);
  }

  /** Делать `work`; пока оно идёт, за диском следят. */
  async run<T>(work: () => Promise<T>): Promise<T> {
    this.#running = true;
    this.beat();
    try {
      return await work();
    } finally {
      this.#rest();
    }
  }

  /** Подождать пользователя: диск тут ни при чём. */
  async pause<T>(work: () => Promise<T>): Promise<T> {
    this.#rest();
    try {
      return await work();
    } finally {
      this.#running = true;
      this.beat();
    }
  }

  /** Сработает, когда диск замолчит; молчит уже — сразу. */
  silence(): Promise<void> {
    return this.#silent ? Promise.resolve() : new Promise((done) => this.#waiting.add(done));
  }

  #rest(): void {
    this.#running = false;
    this.#clock.clearTimeout(this.#timer);
    this.#timer = null;
    if (this.#silent) {
      this.#silent = false;
      this.#tell(false);
    }
  }

  #arm(ms: number): void {
    const due = this.#clock.now() + ms;
    this.#timer = this.#clock.setTimeout(() => {
      this.#timer = null;
      const now = this.#clock.now();
      // Компьютер спал: диск ответить не мог
      if (now - due > OVERSLEPT) this.#last = now;
      const rest = this.#last + SILENCE - now;
      if (rest > 0) return this.#arm(rest);
      this.#silent = true;
      this.#silences += 1;
      // Сначала сказать, потом отпустить тех, кто ждёт: они уже увидят причину
      this.#tell(true);
      for (const done of this.#waiting) done();
      this.#waiting.clear();
    }, ms);
  }
}

/** Сделать дело с диском; замолчал — отказ, а поздний ответ никому не нужен. */
export async function patient<T>(clock: Clock, work: (task: Task) => Promise<T>): Promise<T> {
  const pulse = new Pulse(clock);
  const result = pulse.run(() => work(pulse));
  const silent = pulse.silence().then(() => {
    pulse.drop();
    throw new DiskError('disk_silent');
  });
  return Promise.race([result, silent]);
}
