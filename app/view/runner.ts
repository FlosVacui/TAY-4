import type {
  Clock,
  CoreClient,
  Envelope,
  JobRequest,
  Priority,
  Problem,
  ReasonCode,
  StudyResult,
  TaskEvent,
} from '../contract';

/** Не чаще раза в 100 мс при движении ползунка (М-K-135). */
export const PERIOD_MS = 100;
/** Счёт дольше этого — медленный (М-K-136). */
export const SLOW_MS = 150;
/**
 * О скорости вида судят по стольким последним счётам, по медиане: один выброс
 * вид не выключает. Недостающие считаются быстрыми.
 */
const SAMPLES = 3;
/** Показанный ответ отстал от ползунка на столько — он уже устарел. */
export const LAG_MS = 300;

/** Отказы выключенного ядра, а не самой задачи. */
const OFF: ReadonlySet<ReasonCode | undefined> = new Set<ReasonCode>(['coreDisabled', 'startTimeout']);

/** Ответ и запрос, по которому он посчитан. */
export interface Answer {
  key: string;
  data: Envelope<StudyResult>;
}

/** Почему сейчас считать или не считать. */
export interface Wish {
  key: string;
  request: Envelope<JobRequest>;
  priority: Priority;
  /** Ползунок движется. */
  sliding: boolean;
  /** F9: посчитать, даже если ответ свежий. */
  force?: boolean;
}

/**
 * Задачи одного места: что посчитано, что считается, что устарело. Свежесть
 * решает сам запрос: ключ — его содержимое.
 */
export class Runner {
  readonly place: string;
  readonly #client: CoreClient;
  readonly #clock: Clock;
  readonly #changed: () => void;
  answer: Answer | null = null;
  /** Последний отказ и запрос, на который он пришёл. */
  failure: { key: string; problem: Problem } | null = null;
  running: { key: string; id: number } | null = null;
  progress: { done: number; total: number } | null = null;
  /** Прервано пользователем: этот запрос сам снова не считается. */
  #halted: string | null = null;
  /** Последние времена счёта, мс. */
  #times: number[] = [];
  #started = -Infinity;
  #timer: unknown = null;
  #lag: unknown = null;
  /**
   * Ползунок движется, а ответ на экране — от давнего значения: вид ждёт
   * отпускания или считает дольше `LAG_MS`.
   */
  behind = false;

  constructor(place: string, client: CoreClient, clock: Clock, changed: () => void) {
    this.place = place;
    this.#client = client;
    this.#clock = clock;
    this.#changed = changed;
  }

  /** Ответ на этот запрос уже есть, идёт или отклонён. */
  settled(key: string): boolean {
    return [this.answer, this.failure, this.running].some((x) => x?.key === key) || this.#halted === key;
  }

  /** Ответ на другой запрос: на экране старые числа. */
  stale(key: string): boolean {
    return this.answer !== null && this.answer.key !== key;
  }

  want(wish: Wish): void {
    this.#clock.clearTimeout(this.#timer);
    this.#timer = null;
    if (!wish.sliding) this.#caughtUp();
    if (!wish.force && this.settled(wish.key)) return;
    if (wish.sliding) {
      // Медленный вид ждёт отпускания, и это видно сразу (М-K-136, п. 5)
      if (this.#slow) {
        this.#caughtUp();
        this.behind = true;
        return;
      }
      this.#watch();
      const wait = this.#started + PERIOD_MS - this.#clock.now();
      if (wait > 0) {
        this.#timer = this.#clock.setTimeout(() => this.#start(wish), wait);
        return;
      }
    }
    this.#start(wish);
  }

  get #slow(): boolean {
    return this.#times.filter((ms) => ms > SLOW_MS).length > SAMPLES / 2;
  }

  /** Ответа на нынешнее значение ещё нет: дать ему срок. */
  #watch(): void {
    if (this.#lag !== null || this.behind) return;
    this.#lag = this.#clock.setTimeout(() => {
      this.#lag = null;
      this.behind = true;
      this.#changed();
    }, LAG_MS);
  }

  #caughtUp(): void {
    this.#clock.clearTimeout(this.#lag);
    this.#lag = null;
    this.behind = false;
  }

  /**
   * Esc: готовая часть останется на экране. Окно отвечает сразу, а ядро
   * заканчивает узел, который считает, и присылает последнюю часть само.
   */
  stop(): void {
    this.#clock.clearTimeout(this.#timer);
    this.#client.stop(this.place);
    if (!this.running) return;
    this.#halted = this.running.key;
    this.running = null;
    this.progress = null;
    this.#changed();
  }

  /**
   * Ядро снова работает. Отказ «расчёты выключены» к нему не относится: до ядра
   * задача не дошла, и сделать с этим сообщением уже нечего.
   */
  revive(): void {
    if (this.failure && OFF.has(this.failure.problem.reason)) this.failure = null;
  }

  /** Другой вариант или режим стенда: прежние ответы больше не нужны. */
  forget(): void {
    this.#client.cancelPlace(this.place);
    this.answer = null;
    this.failure = null;
    this.running = null;
    this.progress = null;
    this.#halted = null;
    this.#times = [];
    this.#caughtUp();
  }

  #start({ key, request, priority, sliding }: Wish): void {
    this.#started = this.#clock.now();
    this.#halted = null;
    this.progress = null;
    // Отказ до отправки приходит внутри start: билета ещё нет
    let refused = false;
    const mine = { key, id: -1 };
    this.running = mine;
    const ticket = this.#client.start({
      place: this.place,
      priority,
      replace: sliding ? 'latest' : 'cancel',
      request,
      on: (event) => {
        refused ||= event.t === 'failed';
        this.#receive(key, mine, event, sliding);
      },
    });
    mine.id = ticket.id;
    if (!refused) this.#changed();
  }

  #receive(key: string, mine: { key: string; id: number }, event: TaskEvent, sliding: boolean): void {
    const last = event.t === 'done' || event.t === 'cancelled' || event.t === 'failed';
    if (last && this.running === mine) {
      if (event.t === 'cancelled') this.#halted = key;
      this.running = null;
      this.progress = null;
    }
    switch (event.t) {
      case 'progress':
        if (this.running === mine) this.progress = { done: event.done, total: event.total };
        break;
      case 'partial':
        this.answer = { key, data: event.result };
        break;
      case 'done':
        this.#times = [...this.#times, event.coreMs].slice(-SAMPLES);
        this.#caughtUp();
        // Этот ответ уже позади: следующий, по новому значению, ещё считается
        if (this.running && sliding) this.#watch();
        this.answer = { key, data: event.result };
        this.failure = null;
        break;
      case 'cancelled':
        if (event.result) this.answer = { key, data: event.result };
        break;
      case 'failed':
        this.failure = { key, problem: event.problem };
        if (event.result) this.answer = { key, data: event.result };
        break;
    }
    this.#changed();
  }
}
