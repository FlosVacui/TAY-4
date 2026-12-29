// Подставные часы и порты: сроки проверяются без ожидания.
import type { Clock, Envelope, FromCore, JobRequest, PortLike, StudyResult, ToCore } from '../../contract';
import { CONTRACT_HASH, envelope } from '../../contract';
import type { Engine, EngineEvent } from '../../core-host';
import type { Variant } from '../../session';
import { DEFAULT_VARIANT } from '../../session';

export class FakeClock implements Clock {
  #now = 0;
  #timers = new Map<number, { at: number; run: () => void }>();
  #next = 1;

  now(): number {
    return this.#now;
  }
  setTimeout(run: () => void, ms: number): unknown {
    const id = this.#next++;
    this.#timers.set(id, { at: this.#now + ms, run });
    return id;
  }
  clearTimeout(timer: unknown): void {
    this.#timers.delete(timer as number);
  }
  /** Прожить `ms`: таймеры срабатывают по порядку. */
  tick(ms: number): void {
    const end = this.#now + ms;
    for (;;) {
      const due = [...this.#timers].filter(([, t]) => t.at <= end).sort((a, b) => a[1].at - b[1].at)[0];
      if (!due) break;
      this.#timers.delete(due[0]);
      this.#now = Math.max(this.#now, due[1].at);
      due[1].run();
    }
    this.#now = end;
  }
  /** Процесс спал: время ушло, таймеры сработали поздно. */
  sleep(ms: number): void {
    this.#now += ms;
    this.tick(0);
  }
  get pending(): number {
    return this.#timers.size;
  }
}

/** Пара портов; доставка — сразу, как при пустой очереди событий. */
export function channel(): [PortLike<ToCore, FromCore>, PortLike<FromCore, ToCore>] {
  const make = <Out, In>() => {
    const state = {
      queue: [] as In[],
      receive: null as ((m: In) => void) | null,
      onClose: [] as (() => void)[],
      closed: false,
    };
    const deliver = (m: In) => {
      if (state.closed) return;
      if (state.receive) state.receive(m);
      else state.queue.push(m);
    };
    return { state, deliver, out: null as unknown as (m: Out) => void };
  };
  const a = make<ToCore, FromCore>();
  const b = make<FromCore, ToCore>();
  const port = <Out, In>(
    own: { state: { queue: In[]; receive: ((m: In) => void) | null; onClose: (() => void)[]; closed: boolean } },
    peer: { deliver(m: Out): void; state: { onClose: (() => void)[]; closed: boolean } },
  ): PortLike<Out, In> => ({
    post: (m) => peer.deliver(m),
    listen(receive) {
      own.state.receive = receive;
      for (const m of own.state.queue.splice(0)) receive(m);
    },
    onClose: (run) => void own.state.onClose.push(run),
    close() {
      if (own.state.closed) return;
      own.state.closed = true;
      peer.state.closed = true;
      for (const run of peer.state.onClose) run();
    },
  });
  return [port<ToCore, FromCore>(a, b), port<FromCore, ToCore>(b, a)];
}

/** Ядро, которым управляет тест. `cost` — сколько считается задача, мс. */
export class ManualEngine implements Engine {
  started: { request: Envelope<JobRequest>; emit: (e: EngineEvent) => void; cancelled: boolean }[] = [];
  /** `false` — ядро не слушает отмену. */
  obeys = true;
  readonly #clock: FakeClock | null;
  readonly #cost: number;

  constructor(clock: FakeClock | null = null, cost = 0) {
    this.#clock = clock;
    this.#cost = cost;
  }

  version() {
    return { hash: CONTRACT_HASH, core: 'test' };
  }
  lane(request: Envelope<JobRequest>) {
    return request.meta.study.kind === 'minimum' ? ('long' as const) : ('fast' as const);
  }
  start(request: Envelope<JobRequest>, emit: (e: EngineEvent) => void) {
    const job = { request, emit, cancelled: false };
    this.started.push(job);
    const timer = this.#clock?.setTimeout(
      () => emit({ t: 'done', coreMs: this.#cost, result: result() }),
      this.#cost,
    );
    return {
      cancel: () => {
        job.cancelled = true;
        if (!this.obeys) return;
        this.#clock?.clearTimeout(timer);
        emit({ t: 'cancelled' });
      },
    };
  }
}

export function result(complete = true, columns: Float64Array[] = []): Envelope<StudyResult> {
  return envelope(
    { diagrams: [], tables: [], indicators: [], notes: [], formulas: [], complete },
    columns,
  );
}

export function job(study: JobRequest['study'] = { kind: 'summary' }): Envelope<JobRequest> {
  return envelope({
    system: { order: 'R', elements: [], letters: {}, randomSeed: 0 },
    calc: { mode: 'main', pade: 4, step: '0.01', digits: 5, historyMb: 192 },
    study,
  });
}

/** Система, которая собирается: W = A/(p + 1), R = 1, G = B. При B = −1 — MSG-011. */
export const WORKING: Variant = {
  ...DEFAULT_VARIANT,
  letters: {},
  elements: DEFAULT_VARIANT.elements.map((e) => {
    const own = { W: { type: 3, params: ['A', '1'] }, R: { params: ['1'] }, G: { params: ['B'] } }[
      e.position as string
    ];
    return { ...e, ...own };
  }),
};

export const MINIMUM: JobRequest['study'] = {
  kind: 'minimum',
  a: { from: '0', to: '1', step: '1' },
  settling: '',
};
