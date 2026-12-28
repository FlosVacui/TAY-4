import type {
  Clock,
  Envelope,
  JobRequest,
  Lane,
  PortLike,
  Priority,
  Replace,
  ToCore,
  ToWindow,
} from '../contract';
import { problem } from '../contract';
import type { Engine, EngineEvent } from './engine';
import { parseToCore, refusedId } from './parse';

/** Задач сразу: быстрых три, долгая одна (ADR-0003, раздел 3, п. 8). */
const LIMITS: Record<Lane, number> = { fast: 3, long: 1 };
const RANK: Record<Priority, number> = { active: 0, visible: 1, held: 2, detached: 3 };
/** Ядро обязано ответить на отмену за это время, иначе процесс завершается. */
export const CANCEL_LIMIT_MS = 2000;

type Port = PortLike<ToWindow, ToCore>;

interface Task {
  port: Port;
  id: number;
  place: string;
  key: string;
  priority: Priority;
  replace: Replace;
  lane: Lane;
  /** Порядок прихода среди всех портов. */
  order: number;
  request: Envelope<JobRequest>;
  handle: { cancel(): void } | null;
  cancelled: boolean;
  timer: unknown;
  /** Кого, как сказано окну, ждёт эта задача; `null` — ничего не сказано. */
  waits: number | null;
}

/**
 * Диспетчер задач служебного процесса: ключи, замена, две очереди, отмена.
 * Ничего не знает ни об Electron, ни о Worker.
 */
export class Dispatcher {
  readonly #engine: Engine;
  readonly #clock: Clock;
  readonly #stuck: () => void;
  #waiting: Task[] = [];
  #running = new Set<Task>();
  #order = 0;

  /** `stuck` — отмена не сработала за срок: процесс должен завершить себя сам. */
  constructor(engine: Engine, clock: Clock, stuck: () => void) {
    this.#engine = engine;
    this.#clock = clock;
    this.#stuck = stuck;
  }

  /** Подключить окно. */
  connect(port: Port): void {
    port.listen((message) => this.#receive(port, message));
    port.onClose(() => this.#dropPort(port));
    port.post({ t: 'ready', version: this.#engine.version() });
  }

  /** Сколько задач ждёт и считается: для тестов и журнала. */
  get load(): { waiting: number; running: number } {
    return { waiting: this.#waiting.length, running: this.#running.size };
  }

  #all(): Task[] {
    return [...this.#waiting, ...this.#running];
  }

  #receive(port: Port, raw: unknown): void {
    const message = parseToCore(raw);
    if (!message) {
      const id = refusedId(raw);
      if (id !== null) port.post({ t: 'failed', id, problem: problem('MSG-067', 'badRequest') });
      return;
    }
    const mine = (task: Task) => task.port === port;
    switch (message.t) {
      case 'start':
        this.#start(port, message);
        break;
      case 'priority':
        for (const task of this.#all()) {
          if (mine(task) && task.id === message.id) task.priority = message.priority;
        }
        break;
      case 'cancel':
        for (const task of this.#all()) if (mine(task) && task.id === message.id) this.#cancel(task);
        break;
      case 'cancelPlace':
        for (const task of this.#all()) {
          if (mine(task) && task.place === message.place) this.#cancel(task);
        }
        break;
    }
    this.#pump();
  }

  #start(port: Port, message: Extract<ToCore, { t: 'start' }>): void {
    const { id, place, part = '', priority, replace, request } = message;
    const key = `${place}\n${part}`;
    const rivals = this.#all().filter((task) => task.port === port && task.key === key);
    if (replace === 'cancel') for (const task of rivals) this.#cancel(task);
    if (replace === 'latest') {
      // Текущая досчитывается, из ждущих остаётся последняя.
      for (const task of rivals) if (!task.handle) this.#cancel(task);
    }
    let lane: Lane = 'fast';
    try {
      lane = this.#engine.lane(request);
    } catch {
      // Негодный запрос отклонит сам расчёт.
    }
    this.#waiting.push({
      port,
      id,
      place,
      key,
      priority,
      replace,
      lane,
      order: this.#order++,
      request,
      handle: null,
      cancelled: false,
      timer: null,
      waits: null,
    });
  }

  #cancel(task: Task): void {
    if (task.cancelled) return;
    task.cancelled = true;
    if (!task.handle) {
      this.#waiting = this.#waiting.filter((other) => other !== task);
      task.port.post({ t: 'cancelled', id: task.id });
      return;
    }
    task.handle.cancel();
    if (this.#running.has(task)) task.timer = this.#clock.setTimeout(this.#stuck, CANCEL_LIMIT_MS);
  }

  /** Окно закрыто: его задачи снимаются, отвечать некому. */
  #dropPort(port: Port): void {
    for (const task of this.#all()) if (task.port === port) this.#cancel(task);
    this.#pump();
  }

  #pump(): void {
    for (const lane of ['fast', 'long'] as const) {
      for (;;) {
        const busy = [...this.#running].filter((task) => task.lane === lane);
        if (busy.length >= LIMITS[lane]) break;
        const next = this.#pick(lane);
        if (!next) break;
        this.#run(next);
      }
    }
    this.#tellWaiting();
  }

  /** Долгое место занято: ждущим сказано кем. Повторно — только когда держатель сменился. */
  #tellWaiting(): void {
    const holder = [...this.#running].find((task) => task.lane === 'long');
    if (!holder) return;
    for (const task of this.#waiting) {
      if (task.lane !== 'long') continue;
      const by = holder.port === task.port ? holder.id : 0;
      if (task.waits === by) continue;
      task.waits = by;
      task.port.post({ t: 'waits', id: task.id, by });
    }
  }

  #pick(lane: Lane): Task | undefined {
    // `latest` ждёт прежнюю задачу своего ключа, а не считается рядом с ней.
    const free = (task: Task) =>
      task.replace !== 'latest' ||
      ![...this.#running].some(
        (other) => other.port === task.port && other.key === task.key && !other.cancelled,
      );
    return this.#waiting
      .filter((task) => task.lane === lane && free(task))
      .sort((a, b) => RANK[a.priority] - RANK[b.priority] || a.order - b.order)[0];
  }

  #run(task: Task): void {
    this.#waiting = this.#waiting.filter((other) => other !== task);
    this.#running.add(task);
    if (task.waits !== null) task.port.post({ t: 'waits', id: task.id, by: null });
    // Признак «считается» — до запуска: ядро вправе ответить сразу.
    task.handle = { cancel: () => undefined };
    try {
      task.handle = this.#engine.start(task.request, (event) => this.#emit(task, event));
    } catch {
      this.#emit(task, { t: 'failed', problem: problem('MSG-067') });
    }
  }

  #emit(task: Task, event: EngineEvent): void {
    // После завершающего события других нет.
    if (!this.#running.has(task)) return;
    const last = event.t === 'done' || event.t === 'cancelled' || event.t === 'failed';
    if (!last) {
      // При движении ползунка кусков нет: на экране прежняя кривая.
      if (task.replace !== 'latest') task.port.post({ ...event, id: task.id });
      return;
    }
    this.#running.delete(task);
    this.#clock.clearTimeout(task.timer);
    task.port.post({ ...event, id: task.id });
    this.#pump();
  }
}
