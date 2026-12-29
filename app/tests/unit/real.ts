// Окно целиком на настоящем ядре: вид, сеанс, диспетчер и WASM. Подставного
// здесь нет ничего, кроме часов.
import { CoreClient, problem } from '../../contract';
import type { Envelope, JobRequest, SyncCore, SyncReply, WasmCore } from '../../contract';
import type { Engine, EngineEvent } from '../../core-host';
import { Dispatcher } from '../../core-host';
import type { Variant } from '../../session';
import { DEFAULT_VARIANT, DirectClient, Session } from '../../session';
import type { Readable, SliderModel, TabId, TabModel } from '../../view';
import { AppView } from '../../view';
import { EXAMPLES } from './schemas';
import { FakeClock, channel } from './tools';
import { loadWasm } from './wasm';

export const core = loadWasm();

export const engine = (wasm: WasmCore): Engine => ({
  version: () => wasm.version(),
  lane: () => 'fast',
  start(request, emit) {
    const { meta, columns, blobs } = wasm.run(request);
    const end = { ...meta, coreMs: 1, ...('result' in meta && meta.result && { result: { meta: meta.result, columns, blobs } }) };
    queueMicrotask(() => emit(end as unknown as EngineEvent));
    return { cancel: () => undefined };
  },
});

/** UC-03, схема А. */
export const UC03: Variant = {
  ...DEFAULT_VARIANT,
  letters: { A: '1' },
  elements: DEFAULT_VARIANT.elements.map((e) => {
    if (e.position === 'W') return { ...e, type: 5, params: ['A', '0', '0.73', '0.37'] };
    return e.position === 'R' ? { ...e, type: 10, params: ['1.17'] } : e;
  }),
};

export const read = <T>(store: Readable<T>): T => {
  let value: T | undefined;
  store.subscribe((v) => (value = v))();
  return value as T;
};

export function open(variant: Variant, tab: TabId) {
  const clock = new FakeClock();
  const session = new Session(1, core, { variant });
  const client = new CoreClient();
  const [near, far] = channel();
  new Dispatcher(engine(core), clock, () => undefined).connect(far);
  client.connect(near);
  const refuse = () => ({ ok: false as const, problem: problem('MSG-034', 'notReady') });
  const view = new AppView({ session: new DirectClient(session, refuse), core, client, clock, mac: false, version: '' });
  view.setCore({ t: 'ready' });
  view.selectTab(tab);
  const live = async (ms = 200) => {
    for (let left = ms; left > 0; left -= 20) {
      for (let i = 0; i < 10; i += 1) await Promise.resolve();
      clock.tick(20);
    }
    for (let i = 0; i < 10; i += 1) await Promise.resolve();
  };
  const model = (id = tab): TabModel => read(view.model(id));
  const slider = (at = 0) => read(view.values).letters[at]?.slider as SliderModel;
  return { session, view, live, model, slider };
}
export const cells = ({ table }: TabModel) => (table?.rows ?? []).map((r) => r.cells.map((c) => c.text));

/** Пример `fixtures` варианта. */
export function example(name: string): Variant {
  const answer = core.ask({ kind: 'parseVariant', name }, [], [EXAMPLES.get(name) ?? new Uint8Array()]);
  const reply = (answer.ok ? answer.reply : null) as SyncReply | null;
  if (reply?.kind !== 'parseVariant') throw new Error(`пример ${name} не прочитан`);
  return reply.variant as unknown as Variant;
}

type Kind = JobRequest['study']['kind'];

/** Окно на общем сеансе; `delay` — сколько «считает» каждая задача, `extra` — байт к ответу. */
export function windowOf(session: Session, delay = 0, extra = 0, long: boolean | Kind[] = false) {
  // `true` — всё, кроме сводки, долгое: так отвечает ядро о тяжёлом годографе
  const isLong = ({ study: { kind } }: JobRequest) => (typeof long === 'boolean' ? long && kind !== 'summary' : long.includes(kind));
  const slow: SyncCore = {
    ask: (request, ...rest) =>
      request.kind === 'lane' && isLong(request.request) ? ({ ok: true, reply: { kind: 'lane', lane: 'long' } } as never) : core.ask(request, ...rest),
  };
  const clock = new FakeClock();
  const seen: JobRequest[] = [];
  const real = engine(core);
  const [near, far] = channel();
  const dispatcher = new Dispatcher(
    {
      ...real,
      lane: ({ meta }) => (isLong(meta) ? 'long' : 'fast'),
      start(request: Envelope<JobRequest>, emit) {
        seen.push(request.meta);
        let timer: unknown = null;
        real.start(request, (event) => {
          if (extra > 0 && event.t === 'done') event.result.columns.push({ byteLength: extra } as Float64Array);
          // Сводка быстрая и в программе
          timer = clock.setTimeout(() => emit(event), request.meta.study.kind === 'summary' ? 0 : delay);
        });
        return {
          cancel: () => {
            clock.clearTimeout(timer);
            emit({ t: 'cancelled' });
          },
        };
      },
    },
    clock,
    () => undefined,
  );
  dispatcher.connect(far);
  const client = new CoreClient();
  client.connect(near);
  const refuse = () => ({ ok: true as const, version: 0 });
  const view = new AppView({ session: new DirectClient(session, refuse), core: slow, client, clock, mac: false, version: '' });
  view.setCore({ t: 'ready' });
  const live = async (ms: number) => {
    for (let left = ms; left > 0; left -= 10) {
      for (let i = 0; i < 10; i += 1) await Promise.resolve();
      clock.tick(10);
    }
    for (let i = 0; i < 10; i += 1) await Promise.resolve();
  };
  return {
    session,
    view,
    live,
    model: (id: TabId) => read(view.model(id)),
    /** При каких A спрашивали этот вид. */
    asked: (kind: JobRequest['study']['kind']) => seen.filter((r) => r.study.kind === kind).map((r) => r.system.letters.A ?? ''),
    seen,
    count: () => seen.length,
    load: () => dispatcher.load,
    /** Другое окно той же программы: ядро и очередь общие. */
    neighbour: () => {
      const other = new CoreClient();
      const [own, theirs] = channel();
      dispatcher.connect(theirs);
      other.connect(own);
      return other;
    },
  };
}

export function timed(variant: Variant = DEFAULT_VARIANT, delay = 0, extra = 0, long: boolean | Kind[] = false) {
  return windowOf(new Session(1, core, { variant }), delay, extra, long);
}
