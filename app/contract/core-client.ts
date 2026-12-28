import { Acceptance } from './acceptance';
import type {
  Envelope,
  JobRequest,
  Priority,
  Problem,
  Replace,
  StudyResult,
  ToCore,
} from './generated';
import { CONTRACT_HASH } from './hash';
import { PartialResult } from './partial';
import type { PortLike, ToWindow } from './ports';
import { problem } from './problem';

/** Событие задачи, которое прошло правило приёма. */
export type TaskEvent =
  | { t: 'progress'; done: number; total: number }
  /** Место для долгих занято: см. `Waits`. */
  | { t: 'waits'; by: number | null }
  /** Кривая по ходу счёта: `begin` и куски, собранные вместе. */
  | { t: 'partial'; result: Envelope<StudyResult> }
  | { t: 'done'; coreMs: number; result: Envelope<StudyResult> }
  | { t: 'cancelled'; result?: Envelope<StudyResult> }
  | { t: 'failed'; problem: Problem; result?: Envelope<StudyResult> };

export interface StartOptions {
  /** Вид: `freq.nyquist`. */
  place: string;
  /** Кривая семейства. */
  part?: string;
  priority: Priority;
  replace: Replace;
  request: Envelope<JobRequest>;
  on(event: TaskEvent): void;
}

/** Запущенная задача. */
export interface Ticket {
  readonly id: number;
}

interface Live extends StartOptions {
  key: string;
  partial?: PartialResult;
}

const keyOf = (place: string, part = '') => `${place}\n${part}`;

/**
 * Сторона окна: номера задач, правило приёма, готовая часть после падения ядра.
 * Транспорт — любой `PortLike`: порт Electron, Worker или подставное ядро.
 */
export class CoreClient {
  #port: PortLike<ToCore, ToWindow> | null = null;
  #open = false;
  #refusal: Problem | null = null;
  #outbox: ToCore[] = [];
  #next = 1;
  #live = new Map<number, Live>();
  #rules = new Map<string, Acceptance>();

  /**
   * Новый порт: при запуске и после перезапуска ядра. Прежний порт работал —
   * его задачи новое ядро не знает: они получают отказ, номера — заново. Ещё не
   * отправленные ждут нового порта.
   *
   * Пока расчёты выключены, порт не принимается: он от ядра, которого уже нет, — шёл
   * дольше новости о падении. Настоящему перезапуску предшествует `expect`. Чужая
   * версия — другое дело: ядро живо, и новый порт может быть своим.
   */
  connect(port: PortLike<ToCore, ToWindow>): void {
    if (this.#refusal && this.#refusal.reason !== 'contractMismatch') {
      port.close();
      return;
    }
    if (this.#open) this.lose(problem('MSG-063', 'coreStopped'));
    this.#port?.close();
    this.#port = port;
    this.#open = false;
    this.#refusal = null;
    port.listen((message) => {
      if (this.#port === port) this.#receive(message);
    });
  }

  /**
   * Ядро остановилось. Задачи, которые шли, получают отказ с готовой частью;
   * `final` — перезапуска не будет, новые задачи отклоняются сразу.
   */
  lose(reason: Problem, final = false): void {
    this.#port?.close();
    this.#port = null;
    this.#open = false;
    this.#refusal = final ? reason : null;
    const lost = [...this.#live];
    this.#live.clear();
    this.#outbox = [];
    this.#next = 1;
    const rules = this.#rules;
    this.#rules = new Map();
    for (const [id, task] of lost) {
      if (!rules.get(task.key)?.accepts(id, task.replace)) continue;
      const result = task.partial?.snapshot();
      task.on({ t: 'failed', problem: reason, ...(result && { result }) });
    }
  }

  /**
   * Ядро поднимают снова. Прежний отказ «расчёты выключены» больше не действует:
   * задачи ждут порта. Новость «ядро готово» и сам порт приходят разными путями, и
   * порт бывает вторым. Чужая версия ядра — отказ до нового порта: ждать нечего.
   */
  expect(): void {
    if (this.#refusal?.reason !== 'contractMismatch') this.#refusal = null;
  }

  start(options: StartOptions): Ticket {
    const id = this.#next++;
    const { place, part, priority, replace, request } = options;
    const key = keyOf(place, part);
    if (replace === 'cancel') this.#rule(key).raise(id);
    if (this.#refusal) {
      options.on({ t: 'failed', problem: this.#refusal });
      return { id };
    }
    this.#rule(key);
    this.#live.set(id, { ...options, key });
    this.#send({ t: 'start', id, place, ...(part !== undefined && { part }), priority, replace, request });
    return { id };
  }

  setPriority(ticket: Ticket, priority: Priority): void {
    if (this.#live.has(ticket.id)) this.#send({ t: 'priority', id: ticket.id, priority });
  }

  /** Прервать одну задачу: её ответа никто не ждёт. */
  cancel(ticket: Ticket): void {
    if (this.#live.has(ticket.id)) this.#send({ t: 'cancel', id: ticket.id });
  }

  /** Esc: прервать задачи вида. Их готовая часть ещё нужна. `parts: false` — кроме снимков. */
  stop(place: string, parts = true): void {
    const mine = (task: Live) => task.place === place && (parts || task.part === undefined);
    const ids = [...this.#live].filter(([, task]) => mine(task)).map(([id]) => id);
    for (const id of ids) this.#send({ t: 'cancel', id });
  }

  /** Другой вариант: всё, что было у места, больше не нужно. */
  cancelPlace(place: string): void {
    for (const [key, rule] of this.#rules) {
      if (key.startsWith(`${place}\n`)) rule.raise(this.#next);
    }
    this.#send({ t: 'cancelPlace', place });
  }

  /** Прервать всё: Shift+Esc, выход. */
  stopAll(): void {
    for (const place of new Set([...this.#live.values()].map((task) => task.place))) this.stop(place);
  }

  /** Идёт ли счёт вида. */
  busy(place: string): boolean {
    return [...this.#live.values()].some((task) => task.place === place);
  }

  #rule(key: string): Acceptance {
    let rule = this.#rules.get(key);
    if (!rule) {
      rule = new Acceptance();
      this.#rules.set(key, rule);
    }
    return rule;
  }

  #send(message: ToCore): void {
    if (this.#open) this.#port?.post(message);
    else this.#outbox.push(message);
  }

  #receive(message: ToWindow): void {
    if (message.t === 'ready') {
      if (message.version.hash !== CONTRACT_HASH) {
        this.lose(problem('MSG-064', 'contractMismatch'), true);
        return;
      }
      this.#open = true;
      const waiting = this.#outbox;
      this.#outbox = [];
      for (const item of waiting) this.#port?.post(item);
      return;
    }
    const task = this.#live.get(message.id);
    if (!task) return;
    if (message.t === 'waits') return task.on({ t: 'waits', by: message.by });
    const last = message.t === 'done' || message.t === 'cancelled' || message.t === 'failed';
    if (last) this.#live.delete(message.id);
    if (message.t === 'begin') task.partial = new PartialResult(message.frame);
    if (message.t === 'chunk') task.partial?.add(message.part);

    const rule = this.#rule(task.key);
    if (!rule.accepts(message.id, task.replace)) return;
    const event = toEvent(message, task.partial);
    // Отмена без готовой части ничего не показывает и показанное не меняет.
    if ('result' in event) rule.show(message.id, task.replace);
    task.on(event);
  }
}

function toEvent(
  message: Exclude<ToWindow, { t: 'ready' | 'waits' }>,
  partial: PartialResult | undefined,
): TaskEvent {
  switch (message.t) {
    case 'progress':
      return { t: 'progress', done: message.done, total: message.total };
    case 'begin':
    case 'chunk':
      return partial ? { t: 'partial', result: partial.snapshot() } : { t: 'progress', done: 0, total: 0 };
    case 'done':
      return { t: 'done', coreMs: message.coreMs, result: message.result };
    default: {
      // Паника посреди счёта части не присылает: её собирает окно.
      const result = message.result ?? partial?.snapshot();
      const rest = result ? { result } : {};
      return message.t === 'failed'
        ? { t: 'failed', problem: message.problem, ...rest }
        : { t: 'cancelled', ...rest };
    }
  }
}
