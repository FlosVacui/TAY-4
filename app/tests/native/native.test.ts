// Контрактные тесты: N-API и WASM отвечают одинаково до бита; живучесть N-API.
// Нужен модуль с проверочными задачами: npm run core:probe.
import { spawnSync } from 'node:child_process';
import { existsSync, readFileSync } from 'node:fs';
import { createRequire } from 'node:module';
import { fileURLToPath } from 'node:url';
import { describe, expect, it } from 'vitest';
import type { Envelope, JobRequest, SyncReply, SyncRequest } from '../../contract';
import { CONTRACT_HASH, CoreClient, envelope } from '../../contract';
import type { EngineEvent, NativeModule } from '../../core-host';
import { Dispatcher, nativeEngine } from '../../core-host';
import { fromNative, toNative } from '../../core-host/native';
import { SCENARIOS } from '../../dev/samples';
import { BAD_FILES, EXAMPLES } from '../unit/schemas';
import { SYNC_CASES } from '../unit/sync-cases';
import { channel, job } from '../unit/tools';
import { loadWasm } from '../unit/wasm';

const file = fileURLToPath(new URL('../../native/tay4_node.node', import.meta.url));
const present = existsSync(file);
if (!present && process.env.CI) throw new Error('нет native/tay4_node.node: npm run core:probe');
/** На занятой машине CI сроки растягиваются: порядок событий тот же, запас — больше. */
const SLACK = process.env.CI ? 10 : 1;
const load = () => createRequire(import.meta.url)(file) as NativeModule;

/** Проверочная задача: события по порядку. `stopAfter` — отменить через столько мс. */
async function probe(kind: string, ms: number, stopAfter?: number) {
  const native = load();
  if (!native.startProbe) throw new Error('модуль собран без probe: npm run core:probe');
  const flag = new native.CancelFlag();
  const events: { event: EngineEvent; panicAt?: string; at: number }[] = [];
  const start = performance.now();
  let stopped = 0;
  if (stopAfter !== undefined) {
    setTimeout(() => {
      stopped = performance.now() - start;
      flag.cancel();
    }, stopAfter);
  }
  await new Promise<void>((done) => {
    void native.startProbe?.(kind, ms, flag, (raw) => {
      const got = fromNative(raw);
      events.push({ ...got, at: performance.now() - start });
      if (['done', 'cancelled', 'failed'].includes(got.event.t)) done();
    });
  });
  return { events, last: events.at(-1), stopped };
}

describe.skipIf(!present)('два транспорта, один контракт', () => {
  it('хеш контракта совпадает у файла типов, WASM и N-API', () => {
    expect(load().version()).toEqual(loadWasm().version());
    expect(load().version().hash).toBe(CONTRACT_HASH);
  });

  it('быстрые функции отвечают одинаково', () => {
    const [native, wasm] = [load(), loadWasm()];
    for (const { request, columns } of SYNC_CASES) {
      const mine = JSON.parse(native.sync(toNative(envelope<SyncRequest>(request, columns)))) as SyncReply;
      const theirs = wasm.ask(request, columns);
      const other = theirs.ok ? theirs.reply : { kind: 'refused', problem: theirs.problem };
      // JSON печатает f64 кратчайшей записью: равные строки — равные биты
      expect(JSON.stringify(mine), JSON.stringify(request)).toBe(JSON.stringify(other));
    }
  });

  it('расчёт отвечает одинаково до бита: каждый образец ядра', async () => {
    const [engine, wasm] = [nativeEngine(load(), () => undefined), loadWasm()];
    const run = (request: Envelope<JobRequest>) =>
      new Promise<EngineEvent>((done) => {
        engine.start(request, (event) => {
          if (event.t !== 'begin' && event.t !== 'chunk' && event.t !== 'progress') done(event);
        });
      });
    const print = (value: unknown) =>
      // В JSON нет NaN, а у пустых точек он и должен быть одинаков
      JSON.stringify(value, (_, v: unknown) => (typeof v === 'number' && !Number.isFinite(v) ? String(v) : v));
    let connected = 0;
    for (const { answers, system } of SCENARIOS.filter((s) => s.id !== 'special')) {
      for (const { study, letters, elements, source, problem } of answers) {
        const own = system.elements.map((e) => elements.find((o) => o.position === e.position) ?? e);
        const request = job(study);
        request.meta.system = { ...system, elements: own, letters };
        const mine = await run(request);
        const theirs = wasm.run(request);
        if (source.kind === 'staged') {
          expect(mine).toMatchObject({ t: 'failed', problem: { msg: 'MSG-034', reason: 'notReady' } });
          expect(theirs.meta).toMatchObject({ t: 'failed', problem: { msg: 'MSG-034', reason: 'notReady' } });
          continue;
        }
        connected += 1;
        if (problem) {
          expect(mine).toEqual({ t: 'failed', problem });
          expect(theirs.meta).toMatchObject({ t: 'failed', problem });
          continue;
        }
        if (mine.t !== 'done' || theirs.meta.t !== 'done') throw new Error(`${study.kind}: нет ответа`);
        expect(print(mine.result.meta)).toBe(print(theirs.meta.result));
        expect(print(mine.result.columns.map((c) => [...c]))).toBe(print(theirs.columns.map((c) => [...c])));
      }
    }
    expect(connected).toBeGreaterThan(100);
  }, 60_000);

  it('файлы читаются одинаково: примеры и порченые', () => {
    const [native, wasm] = [load(), loadWasm()];
    const ask = (request: SyncRequest, bytes: Uint8Array) => {
      const mine = JSON.parse(native.sync(toNative(envelope<SyncRequest>(request, [], [bytes])))) as SyncReply;
      const theirs = wasm.ask(request, [], [bytes]);
      const other = theirs.ok ? theirs.reply : { kind: 'refused', problem: theirs.problem };
      expect(JSON.stringify(mine)).toBe(JSON.stringify(other));
      return mine;
    };
    for (const { file: name, bytes } of BAD_FILES) {
      expect(ask({ kind: 'parseVariant', name }, bytes).kind, name).toBe('refused');
    }
    for (const bytes of EXAMPLES.values()) {
      const got = ask({ kind: 'parseVariant', name: 'x.json' }, bytes);
      if (got.kind !== 'parseVariant') throw new Error('пример не прочитан');
      ask({ kind: 'writeVariant', variant: got.variant, format: 'control2', name: 'x.json', rule: 'exact' }, bytes);
    }
  });

  it('негодный запрос — отказ, а не падение', async () => {
    const engine = nativeEngine(load(), () => undefined);
    const bad = envelope({ nonsense: true }) as unknown as Envelope<JobRequest>;
    const end = await new Promise<EngineEvent>((done) => void engine.start(bad, done));
    expect(end).toMatchObject({ t: 'failed', problem: { msg: 'MSG-067', reason: 'badRequest' } });
    expect(engine.lane(bad)).toBe('fast');
  });
});

describe.skipIf(!present)('живучесть N-API (ADR-0003, раздел 6)', { retry: process.env.CI ? 2 : 0 }, () => {
  it('паника — отказ задачи с местом, без текста паники; процесс жив', async () => {
    const { last } = await probe('panic', 0);
    expect(last?.event).toEqual({ t: 'failed', problem: { msg: 'MSG-067', args: {}, severity: 'error' } });
    expect(last?.panicAt).toMatch(/^node\/src\/probe\.rs:\d+$/);
    expect((await probe('columns', 10)).last?.event.t).toBe('done');
  });

  it('паника в потоке пула — отказ задачи, место тоже известно', async () => {
    const { last } = await probe('panicPool', 0);
    expect(last?.event).toMatchObject({ t: 'failed', problem: { msg: 'MSG-067' } });
    expect(last?.panicAt).toMatch(/^node\/src\/probe\.rs:\d+$/);
  });

  it('негодный кусок не уходит в окно, задача кончается отказом', async () => {
    const { events, last } = await probe('nanChunk', 0);
    expect(events.map((e) => e.event.t)).not.toContain('chunk');
    expect(last?.event).toMatchObject({ t: 'failed', problem: { msg: 'MSG-067' } });
  });

  it('NaN вне пустого участка наружу не выходит', async () => {
    expect((await probe('nan', 0)).last?.event).toMatchObject({ t: 'failed', problem: { msg: 'MSG-067' } });
  });

  it('куски — после 100 мс и не чаще раза в 50 мс, вместе с концом дают всю кривую', async () => {
    const { events } = await probe('chunks', 400);
    const chunks = events.filter((e) => e.event.t === 'chunk');
    expect(events[0]?.event.t).toBe('begin');
    expect(events[0]?.at).toBeGreaterThan(95);
    expect(chunks.length).toBeGreaterThan(process.env.CI ? 0 : 2);
    expect(chunks.length).toBeLessThanOrEqual(7);
    // Кусок начинается ровно там, где кончился прежний
    const from = chunks.flatMap((e) =>
      e.event.t === 'chunk' ? (e.event.part.meta.points ?? []).map((p) => p.from) : [],
    );
    expect(from).toEqual(from.map((_, i) => i));
    expect(events.at(-1)?.event.t).toBe('done');
  });

  it('короткая задача обходится без begin', async () => {
    expect((await probe('chunks', 40)).events.map((e) => e.event.t)).toEqual(['done']);
  });

  it('отмена — не дольше 100 мс, готовая часть цела', async () => {
    const { last, stopped } = await probe('chunks', 10_000, 200);
    expect(last?.event.t).toBe('cancelled');
    expect((last?.at ?? Infinity) - stopped).toBeLessThan(100 * SLACK);
    if (last?.event.t !== 'cancelled') throw new Error();
    expect(last.event.result?.meta.complete).toBe(false);
    expect(last.event.result?.columns[0]?.length).toBeGreaterThan(5);
  });

  it('ядро не слушает отмену: через 2 с диспетчер просит завершить процесс', async () => {
    const native = load();
    const engine = nativeEngine(native, () => undefined);
    let answered = false;
    // Настоящая задача заменена глухой: остальной путь — как в служебном процессе
    engine.start = (_, emit) => {
      const flag = new native.CancelFlag();
      void native.startProbe?.('deaf', 4000, flag, (raw) => {
        answered = true;
        emit(fromNative(raw).event);
      });
      return flag;
    };
    const clock = {
      now: () => performance.now(),
      setTimeout: (run: () => void, ms: number) => setTimeout(run, ms),
      clearTimeout: (timer: unknown) => clearTimeout(timer as NodeJS.Timeout),
    };
    const client = new CoreClient();
    const start = performance.now();
    const waited = await new Promise<number>((done) => {
      const dispatcher = new Dispatcher(engine, clock, () => done(performance.now() - start));
      const [near, far] = channel();
      client.connect(near);
      dispatcher.connect(far);
      client.start({ place: 'p', priority: 'active', replace: 'cancel', request: job(), on: () => undefined });
      client.stop('p');
    });
    expect(waited).toBeGreaterThan(1900);
    // Просьба пришла раньше, чем глухая задача досчитала сама
    expect(answered).toBe(false);
  }, 10_000);

  it('быстрый пул не ждёт долгого', async () => {
    const { last } = await probe('pools', 0);
    if (last?.event.t !== 'done') throw new Error();
    const [fast = 0, long = 0, first = 0] = last.event.result.columns[1] ?? [];
    expect(fast).toBeLessThanOrEqual(4);
    expect(long).toBeGreaterThanOrEqual(fast);
    // Долгий пул ждал ответа быстрого и дождался: порядок, а не миллисекунды
    expect(first).toBe(1);
  }, 15_000);

  it('abort роняет только свой процесс', () => {
    const code = `const n=require(${JSON.stringify(file)});n.startProbe('abort',0,new n.CancelFlag(),()=>{});setTimeout(()=>{},60000)`;
    const child = spawnSync(process.execPath, ['-e', code], { timeout: 50_000 });
    // Не срок: процесс умер сам
    expect(child.error).toBeUndefined();
    expect(child.status === 0).toBe(false);
  }, 60_000);
});

it('свежий WASM отвечает как тот, что лежит в репозитории', () => {
  const fresh = process.env.TAY4_WASM;
  if (!fresh) return;
  expect(readFileSync(fresh).length).toBeGreaterThan(0);
  const [stored, built] = [loadWasm(), loadWasm(fresh)];
  expect(built.version()).toEqual(stored.version());
  for (const { request, columns } of SYNC_CASES) {
    expect(built.ask(request, columns), JSON.stringify(request)).toEqual(stored.ask(request, columns));
  }
});
