// Счёт снимков в одном исследовании: после текущей серии, понемногу, с памятью.
import type { CoreClient, Envelope, JobRequest, Lane, Priority, Problem, StudyResult, Ticket } from '../contract';
import type { Answer } from './runner';

/** Снимков считается сразу: из трёх быстрых мест одно остаётся текущей серии. */
export const PINS_AT_ONCE = 2;

/** Что нужно посчитать для снимка. */
export interface PinWish {
  id: string;
  key: string;
  request: Envelope<JobRequest>;
}

interface State {
  key: string;
  wish: PinWish;
  /** Последний ответ; его ключ бывает прежним, пока считается новый. */
  answer: Answer | null;
  failure: Problem | null;
  task: { key: string; ticket: Ticket; lane: Lane } | null;
  /** Прервано пользователем: сам не считается. */
  halted: boolean;
}

const bytesOf = ({ data }: Answer): number => data.columns.reduce((n, column) => n + column.byteLength, 0);

export interface PinHost {
  readonly client: CoreClient;
  lane(request: JobRequest): Lane;
  /** Снимок не посчитался. */
  failed(id: string, problem: Problem): void;
  changed(): void;
}

/**
 * Ответы снимков одного места. Текущая серия — впереди: пока она считается, новые
 * задачи не начинаются, а долгая уступает ей единственное долгое место.
 */
export class PinRunner {
  readonly #place: string;
  readonly #host: PinHost;
  readonly #states = new Map<string, State>();
  #priority: Priority | null = null;
  #wait = true;
  /** Когда вид был на экране: по нему забываются давние ответы. */
  seen = 0;

  constructor(place: string, host: PinHost) {
    this.#place = place;
    this.#host = host;
  }

  /**
   * Нужны эти снимки. `wait` — начинать рано: считается текущая. `own` — её ответ: у
   * снимка, равного текущему варианту, он тот же. `priority: null` — вид не открыт.
   */
  want(wishes: readonly PinWish[], priority: Priority | null, wait: boolean, own: Answer | null): void {
    this.#wait = wait;
    this.#keep(new Set(wishes.map((wish) => wish.id)));
    this.#rank(priority);
    for (const wish of wishes) {
      const state = this.#states.get(wish.id);
      if (state?.key === wish.key) continue;
      if (state) {
        this.#drop(state);
        Object.assign(state, { key: wish.key, wish, failure: null, halted: false });
      } else {
        this.#states.set(wish.id, { key: wish.key, wish, answer: null, failure: null, task: null, halted: false });
      }
    }
    const ready = [own, ...[...this.#states.values()].map((s) => s.answer)].filter((a) => a?.data.meta.complete);
    for (const state of this.#states.values()) {
      if (state.answer?.key === state.key) continue;
      const same = ready.find((answer) => answer?.key === state.key);
      if (!same) continue;
      this.#drop(state);
      Object.assign(state, { answer: same, failure: null, halted: false });
    }
    this.#pump();
  }

  /** Вид закрыли: начатое досчитается, но место уступит открытым; новое не начинается, снятые снимки забыты. */
  idle(ids: ReadonlySet<string>): void {
    this.#keep(ids);
    this.#rank(null);
  }

  /** Вид открыли или закрыли: его задачи, которые ещё ждут, становятся важнее или уступают. */
  #rank(priority: Priority | null): void {
    if (priority === this.#priority) return;
    this.#priority = priority;
    for (const { task } of this.#states.values()) if (task) this.#host.client.setPriority(task.ticket, priority ?? 'held');
  }

  #keep(ids: ReadonlySet<string>): void {
    for (const [id, state] of this.#states) {
      if (ids.has(id)) continue;
      this.#states.delete(id);
      this.#drop(state);
    }
  }

  /** Вид открыт. */
  get active(): boolean {
    return this.#priority !== null;
  }

  /** Считается долгий снимок. */
  get long(): boolean {
    return [...this.#states.values()].some((state) => state.task?.lane === 'long');
  }

  /** Текущей серии нужна долгая очередь: место в ней одно. */
  yield(): void {
    for (const state of this.#states.values()) if (state.task?.lane === 'long') this.#drop(state);
  }

  answer(id: string): Answer | null {
    return this.#states.get(id)?.answer ?? null;
  }

  failure(id: string): Problem | null {
    return this.#states.get(id)?.failure ?? null;
  }

  halted(id: string): boolean {
    return this.#states.get(id)?.halted ?? false;
  }

  /** Ответ на нынешний вопрос ещё не пришёл: считается или ждёт очереди. */
  pending(id: string): boolean {
    const state = this.#states.get(id);
    return state !== undefined && this.#open(state);
  }

  get busy(): boolean {
    return [...this.#states.values()].some((state) => state.task !== null || (this.#priority !== null && this.#open(state)));
  }

  /** Хоть один снимок считается прямо сейчас. */
  get running(): boolean {
    return [...this.#states.values()].some((state) => state.task !== null);
  }

  get bytes(): number {
    return [...this.#states.values()].reduce((n, { answer }) => n + (answer ? bytesOf(answer) : 0), 0);
  }

  /** Прервать снимок с такой задачей; `null` — она не отсюда. */
  stopper(id: number): (() => void) | null {
    const state = [...this.#states.values()].find(({ task }) => task?.ticket.id === id);
    if (!state) return null;
    return () => {
      if (state.task?.ticket.id !== id) return;
      this.#drop(state);
      state.halted = true;
      this.#host.changed();
    };
  }

  /** Esc. Сами задачи места прерывает вкладка. */
  stop(): void {
    for (const state of this.#states.values()) {
      if (!this.#open(state)) continue;
      this.#drop(state);
      state.halted = true;
    }
  }

  /** F9: прерванные и неудавшиеся — ещё раз. Готовые от этого не изменились бы. */
  retry(): void {
    for (const state of this.#states.values()) Object.assign(state, { halted: false, failure: null });
  }

  /** Ответы больше не нужны: память или другой вариант. */
  forget(): void {
    for (const state of this.#states.values()) this.#drop(state);
    this.#states.clear();
  }

  /** Ядро снова работает: отказ «расчёты выключены» — не о снимке. */
  revive(off: (problem: Problem) => boolean): void {
    for (const state of this.#states.values()) if (state.failure && off(state.failure)) state.failure = null;
  }

  #open({ answer, failure, halted, key }: State): boolean {
    return answer?.key !== key && failure === null && !halted;
  }

  #drop(state: State): void {
    const { task } = state;
    state.task = null;
    if (task) this.#host.client.cancel(task.ticket);
  }

  #pump(): void {
    if (this.#priority === null || this.#wait) return;
    const all = [...this.#states.values()];
    let running = all.filter((state) => state.task).length;
    const asked = new Set(all.flatMap((state) => (state.task ? [state.task.key] : [])));
    for (const state of all) {
      if (running >= PINS_AT_ONCE) return;
      // Тот же вопрос уже задан другим снимком: его ответ подойдёт обоим
      if (state.task || !this.#open(state) || asked.has(state.key)) continue;
      asked.add(state.key);
      this.#start(state, this.#priority);
      running += 1;
    }
  }

  #start(state: State, priority: Priority): void {
    const { id, key, request } = state.wish;
    const task = { key, ticket: { id: -1 } as Ticket, lane: this.#host.lane(request.meta) };
    state.task = task;
    task.ticket = this.#host.client.start({
      place: this.#place,
      part: id,
      priority,
      replace: 'cancel',
      request,
      on: (event) => {
        // Снимок сняли или спросили о другом: этот ответ уже ничей
        if (state.task !== task || event.t === 'progress' || event.t === 'partial' || event.t === 'waits') return;
        state.task = null;
        if (event.t === 'done') state.answer = { key, data: event.result as Envelope<StudyResult> };
        else if (event.t === 'cancelled') state.halted = true;
        else {
          state.failure = event.problem;
          this.#host.failed(id, event.problem);
        }
        this.#host.changed();
      },
    });
  }
}
