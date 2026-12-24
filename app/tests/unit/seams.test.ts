// Стыки слоёв: окно и сеанс, порт и диспетчер, надзор и ядро. Случаи — из
// ревью RV-4.3-1; каждый падал на коде первого круга.
import { describe, expect, it } from 'vitest';
import type { Diagram, FromCore, PortLike, Problem, ToCore } from '../../contract';
import { CoreClient, WasmCore, envelope, problem } from '../../contract';
import { PartialResult } from '../../contract/partial';
import type { CoreProcess } from '../../core-host';
import { Dispatcher, Supervisor } from '../../core-host';
import { NORMAL } from '../../dev/fake-core';
import type { StandOptions } from '../../dev/stand';
import { createStand } from '../../dev/stand';
import { Dictionary } from '../../i18n';
import type { SessionCommand } from '../../session';
import { DirectClient, Session, SessionHost, parseCommand } from '../../session';
import { follow } from '../../shell/renderer/core-news';
import { Latest } from '../../shell/renderer/latest';
import { AppView } from '../../view';
import type { Readable } from '../../view';
import { FakeClock, ManualEngine, channel, job, result, WORKING } from './tools';
import { loadWasm } from './wasm';

const core = loadWasm();
const settle = async () => {
  for (let i = 0; i < 20; i += 1) await Promise.resolve();
};
const read = <T>(store: Readable<T>): T => {
  let value: T | undefined;
  store.subscribe((v) => (value = v))();
  return value as T;
};

async function open(options: Partial<StandOptions> = {}) {
  const clock = new FakeClock();
  const stand = createStand(core, clock, { scenario: 'uc-05', tab: 'freq', ...options });
  const live = async (ms = 100) => {
    for (let left = ms; left > 0; left -= 10) {
      await settle();
      clock.tick(10);
    }
    await settle();
  };
  read(stand.view.model('freq')).input.resize(560, 440);
  await live();
  const letter = () => stand.session.snapshot.variant.letters.A;
  return { ...stand, clock, live, letter };
}

const A = { by: 'letter', letter: 'A' } as const;
const target = (letter: 'A' | 'B') => ({ by: 'letter', letter }) as const;

describe('надзор', () => {
  it('ответы с задержкой 600 мс — ядро живо, его не снимают', () => {
    const clock = new FakeClock();
    let kills = 0;
    let made = 0;
    const spawn = (): CoreProcess => {
      made += 1;
      let events: Parameters<CoreProcess['on']>[0] | null = null;
      return {
        ping: (n) => void clock.setTimeout(() => events?.pong(n), 600),
        kill: () => void (kills += 1),
        on: (e) => {
          events = e;
          clock.setTimeout(() => e.ready(), 1);
        },
      };
    };
    const supervisor = new Supervisor(spawn, { ready: () => undefined, lost: () => undefined }, clock);
    supervisor.start();
    clock.tick(12_000);
    expect({ kills, made }).toEqual({ kills: 0, made: 1 });
  });
});

describe('порт и задачи', () => {
  /** Клиент и диспетчер; `link` — новый порт, как после перезапуска. */
  function pair(engine = new ManualEngine()) {
    const client = new CoreClient();
    const dispatcher = new Dispatcher(engine, new FakeClock(), () => undefined);
    const link = () => {
      const [near, far] = channel();
      client.connect(near);
      dispatcher.connect(far);
      return { near, far };
    };
    return { client, dispatcher, engine, link };
  }
  const start = (client: CoreClient, seen: string[], place = 'p') =>
    client.start({
      place,
      priority: 'active',
      replace: 'cancel',
      request: job(),
      on: (e) => seen.push(e.t === 'failed' ? `failed:${e.problem.reason}` : e.t),
    });

  it('новый порт без lose: живая задача кончается отказом, а не ждёт вечно', () => {
    const { client, link } = pair();
    link();
    const seen: string[] = [];
    start(client, seen);
    link();
    expect(seen).toEqual(['failed:coreStopped']);
    expect(client.busy('p')).toBe(false);
  });

  it('порт заменили до ответа ready: задачи из очереди не потеряны', () => {
    const { client, engine, link } = pair();
    const seen: string[] = [];
    start(client, seen);
    client.connect(channel()[0]);
    link();
    expect(engine.started).toHaveLength(1);
    engine.started[0]?.emit({ t: 'done', coreMs: 1, result: result() });
    expect(seen).toEqual(['done']);
  });

  it('после lose старое сообщение ящика не уходит: номера не задваиваются', () => {
    const { client, engine, link } = pair();
    const seen: string[] = [];
    start(client, seen, 'old');
    client.lose(problem('MSG-063', 'coreStopped'));
    start(client, seen, 'new');
    link();
    expect(engine.started).toHaveLength(1);
    engine.started[0]?.emit({ t: 'done', coreMs: 1, result: result() });
    expect(seen).toEqual(['failed:coreStopped', 'done']);
  });

  it('сообщение прежнего порта не попадает к новой задаче с тем же номером', () => {
    const client = new CoreClient();
    const ports: ((m: FromCore) => void)[] = [];
    const fake = (): PortLike<ToCore, FromCore> => ({
      post: () => undefined,
      listen: (receive) => void ports.push(receive),
      onClose: () => undefined,
      close: () => undefined,
    });
    const ready: FromCore = { t: 'ready', version: new ManualEngine().version() };
    client.connect(fake());
    ports[0]?.(ready);
    client.lose(problem('MSG-063', 'coreStopped'));
    client.connect(fake());
    ports[1]?.(ready);
    const seen: string[] = [];
    const { id } = start(client, seen);
    ports[0]?.({ t: 'done', id, coreMs: 1, result: result() });
    expect(seen).toEqual([]);
    ports[1]?.({ t: 'done', id, coreMs: 1, result: result() });
    expect(seen).toEqual(['done']);
  });

  it('два окна: приоритет и отмена места не трогают чужие задачи', () => {
    const engine = new ManualEngine();
    const dispatcher = new Dispatcher(engine, new FakeClock(), () => undefined);
    const window = () => {
      const [near, far] = channel();
      dispatcher.connect(far);
      const got: FromCore[] = [];
      near.listen((m) => got.push(m));
      const send = (id: number, place: string, priority: 'active' | 'held' = 'active') =>
        near.post({ t: 'start', id, place, priority, replace: 'queue', request: job() });
      return { near, got, send };
    };
    const [one, two] = [window(), window()];
    // Три места заняты, остальные ждут: номера и места у окон совпадают
    for (const id of [1, 2, 3]) one.send(id, 'busy');
    one.send(4, 'freq', 'held');
    two.send(4, 'freq', 'held');
    two.near.post({ t: 'priority', id: 4, priority: 'active' });
    engine.started[0]?.emit({ t: 'done', coreMs: 1, result: result() });
    engine.started[3]?.emit({ t: 'done', coreMs: 1, result: result() });
    expect(two.got.map((m) => m.t)).toEqual(['ready', 'done']);
    one.send(5, 'freq');
    two.send(5, 'freq');
    two.near.post({ t: 'cancelPlace', place: 'freq' });
    const cancelled = (w: { got: FromCore[] }) => w.got.filter((m) => m.t === 'cancelled').length;
    expect([cancelled(one), cancelled(two)]).toEqual([0, 1]);
  });

  it('негодное сообщение окна — отказ, а не конец процесса', () => {
    const engine = new ManualEngine();
    const dispatcher = new Dispatcher(engine, new FakeClock(), () => undefined);
    const [near, far] = channel();
    const got: FromCore[] = [];
    dispatcher.connect(far);
    near.listen((m) => got.push(m));
    const good = { t: 'start', id: 1, place: 'p', priority: 'active', replace: 'cancel', request: job() };
    const bad: unknown[] = [
      null,
      undefined,
      7,
      'start',
      [],
      {},
      { t: 'nope' },
      { t: 'cancel' },
      { t: 'cancelPlace', place: {} },
      { t: 'priority', id: 1, priority: 'toString' },
      { ...good, id: -1 },
    ];
    for (const m of bad) expect(() => near.post(m as ToCore), JSON.stringify(m)).not.toThrow();
    expect(got.map((m) => m.t)).toEqual(['ready']);
    const answered = [
      { ...good, id: 2, request: null },
      { ...good, id: 3, request: { meta: {}, columns: [[1, 2]], blobs: [] } },
      { ...good, id: 4, replace: 'constructor' },
      { ...good, id: 5, place: 'x'.repeat(201) },
    ];
    for (const m of answered) near.post(m as unknown as ToCore);
    const refusal = { t: 'failed', problem: { msg: 'MSG-067', reason: 'badRequest' } };
    expect(got.slice(1)).toMatchObject([2, 3, 4, 5].map((id) => ({ ...refusal, id })));
    expect(engine.started).toEqual([]);
    near.post(good as ToCore);
    expect(engine.started).toHaveLength(1);
  });
});

describe('части долгого счёта', () => {
  const axis = { quantity: 'omega', unit: 'radPerS', scale: 'log10', ticks: 'decades' } as const;
  const curve = (id: string, y: number): Diagram['curves'][number] => ({
    id, role: 'main', axis: 0, x: 0, y, join: 'line', runs: [], jumps: [], subject: [],
  });
  /** ЛАЧХ и ЛФЧХ: столбец ω общий. */
  const frame = () => {
    const r = result(false, [new Float64Array(), new Float64Array(), new Float64Array()]);
    const one = { from: 0, to: 1 };
    r.meta.diagrams = [
      {
        kind: 'bode', frame: 'plain', x: axis, y: [axis], curves: [curve('L', 1), curve('phi', 2)],
        marks: [], guides: [], home: { x: one, y: [one] }, zoom: 'none',
      },
    ];
    return r;
  };

  it('общий столбец x растёт линейно, снимки не меняются', () => {
    const partial = new PartialResult(frame());
    const first: Float64Array[] = [];
    const buffers = new Set<ArrayBufferLike>();
    let n = 0;
    for (let k = 0; k < 20; k += 1) {
      const x = Float64Array.from({ length: 10 }, (_, i) => n + i);
      const points = (['L', 'phi'] as const).map((id, i) => ({ curve: id, from: n, x: 0, y: i + 1 }));
      partial.add(envelope({ points }, [x, x.map((v) => 2 * v), x.map((v) => 3 * v)]));
      n += 10;
      if (k === 0) first.push(...partial.snapshot().columns);
      buffers.add(partial.snapshot().columns[0]?.buffer as ArrayBufferLike);
    }
    const [x, l, phi] = partial.snapshot().columns;
    expect([x?.length, l?.at(-1), phi?.at(-1)]).toEqual([200, 398, 597]);
    // Запас не больше двух нужных длин и начальных 256 чисел
    expect(x?.buffer.byteLength).toBeLessThanOrEqual(8 * 512);
    // Повтор тех же точек со второй кривой не копирует столбец
    expect(buffers.size).toBe(1);
    expect(first.map((c) => c.length)).toEqual([10, 10, 10]);
    expect(first[0]?.at(-1)).toBe(9);
  });

  it('поправка уже показанных точек не раздувает запас', () => {
    const partial = new PartialResult(frame());
    for (let k = 0; k < 20; k += 1) {
      const y = Float64Array.of(k, k + 1);
      partial.add(envelope({ points: [{ curve: 'L', from: 0, x: 0, y: 1 }] }, [Float64Array.of(0, 1), y]));
    }
    const y = partial.snapshot().columns[1];
    expect([...(y ?? [])]).toEqual([19, 20]);
    expect(y?.buffer.byteLength).toBeLessThanOrEqual(8 * 256);
  });

  it('участки и скачки из всех кусков остаются в кривой', () => {
    const partial = new PartialResult(frame());
    for (const from of [0, 2]) {
      const x = Float64Array.of(from, from + 1);
      const runs = [{ from, to: from, code: 'pole' as const, empty: false }];
      const jumps = [{ at: from, node: 'left' as const }];
      partial.add(envelope({ points: [{ curve: 'L', from, x: 0, y: 1, runs, jumps }] }, [x, x]));
    }
    const got = partial.snapshot().meta.diagrams[0]?.curves[0];
    expect(got?.runs.map((r) => r.from)).toEqual([0, 2]);
    expect(got?.jumps.map((j) => j.at)).toEqual([0, 2]);
  });

  it('повтор строк таблицы заменяет их, а не дописывает', () => {
    const r = result(false);
    r.meta.tables = [{ kind: 'minimum', columns: [], rows: [], preamble: [] }];
    const partial = new PartialResult(r);
    const rows = (...codes: ('stable' | 'unstable' | 'border')[]) =>
      codes.map((code) => ({ cells: [{ t: 'code' as const, code }] }));
    const add = (from: number, list: ReturnType<typeof rows>) =>
      partial.add(envelope({ rows: [{ table: 'minimum', from, rows: list }] }));
    add(0, rows('stable', 'unstable'));
    add(1, rows('border', 'stable'));
    const codes = partial.snapshot().meta.tables[0]?.rows.map((row) => row.cells[0]);
    expect(codes).toEqual(rows('stable', 'border', 'stable').map((row) => row.cells[0]));
  });
});

describe('ловушка WASM', () => {
  it('вызов повторяется на новом экземпляре; вторая ловушка — отказ', () => {
    // Модуль настоящий; ловушку даёт испорченный вход экземпляра
    const { Instance } = WebAssembly;
    let broken = 1;
    const patched = function (module: WebAssembly.Module) {
      const { exports } = new Instance(module);
      const trap = broken > 0;
      broken -= 1;
      const sync = trap
        ? () => {
            throw new WebAssembly.RuntimeError('unreachable');
          }
        : exports.sync;
      return { exports: { ...exports, sync } };
    };
    const load = () => {
      const holder = globalThis.WebAssembly as { Instance: unknown };
      holder.Instance = patched;
      try {
        const wasm = loadWasm();
        const answer = wasm.ask({
          kind: 'checkField',
          draft: '2,50',
          rule: { letters: 'none', number: { kind: 'any' }, empty: false },
        });
        return { wasm, answer };
      } finally {
        holder.Instance = Instance;
      }
    };
    const once = load();
    expect(once.answer).toMatchObject({ ok: true, reply: { value: { stored: '2.5' } } });
    expect(once.wasm.traps).toBe(1);
    broken = 2;
    const twice = load();
    expect(twice.answer).toMatchObject({ ok: false, problem: { msg: 'MSG-067' } });
    expect(twice.wasm).toBeInstanceOf(WasmCore);
    expect(twice.wasm.traps).toBe(2);
  });
});

describe('сводка', () => {
  it('ядро упало при счёте: новое ядро считает сводку заново', async () => {
    const s = await open();
    s.session.run({ t: 'letters.set', letter: 'A', text: '4.07396' });
    await settle();
    s.crash();
    expect(read(s.view.status)).toMatchObject({
      problem: { problem: { msg: 'MSG-063' } },
      stability: { stale: true },
    });
    expect(read(s.view.status).stability?.text).toContain('устарело');
    s.view.setCore({ t: 'ready' });
    await s.live(300);
    const after = read(s.view.status);
    expect(after.problem).toBeUndefined();
    expect(after.stability?.stale).toBe(false);
  });

  it('падает на самой сводке: сама повторяется один раз, дальше — F9', async () => {
    const s = await open();
    s.session.run({ t: 'letters.set', letter: 'A', text: '4.07396' });
    for (let i = 0; i < 2; i += 1) {
      await settle();
      s.crash();
      s.view.setCore({ t: 'ready' });
    }
    await s.live(300);
    expect(read(s.view.status).problem?.problem.msg).toBe('MSG-063');
    s.view.run('calc.recalc');
    await s.live(300);
    expect(read(s.view.status).problem).toBeUndefined();
    expect(read(s.view.model('freq')).status).toBe('ready');
  });

  it('осторожное окно само не считает ничего, F9 считает вкладку и сводку', async () => {
    const clock = new FakeClock();
    const engine = new ManualEngine();
    const client = new CoreClient();
    const [near, far] = channel();
    client.connect(near);
    new Dispatcher(engine, clock, () => undefined).connect(far);
    const session = new DirectClient(new Session(1, core), () => ({ ok: true, version: 1 }));
    const view = new AppView({ session, core, client, clock, mac: false, version: '0', careful: true });
    await settle();
    const kinds = () => engine.started.map((x) => x.request.meta.study.kind).sort();
    expect(kinds()).toEqual([]);
    view.run('calc.recalc');
    expect(kinds()).toEqual(['nyquist', 'summary']);
  });
});

describe('«Перезапустить расчёт»', () => {
  it('отказ выключенного ядра снимается, вкладка считается сама', async () => {
    const s = await open();
    const off = problem('MSG-063', 'coreDisabled');
    s.client.lose(off, true);
    s.view.setCore({ t: 'lost', problem: off });
    s.session.run({ t: 'letters.set', letter: 'A', text: '4.07396' });
    await s.live(100);
    expect(read(s.view.model('freq'))).toMatchObject({ status: 'error', problem: { actions: ['calc.restart'] } });
    s.view.run('calc.restart');
    await s.live(300);
    const tab = read(s.view.model('freq'));
    expect([tab.status, tab.problem]).toEqual(['ready', undefined]);
    expect(read(s.view.status).problem).toBeUndefined();
  });

  /** Порт к новому ядру: приходит своей дорогой, отдельно от новости. */
  const plug = (s: Awaited<ReturnType<typeof open>>) => {
    const [near, far] = channel();
    s.client.connect(near);
    new Dispatcher(s.engine, s.clock, () => undefined).connect(far);
  };

  it('слово «готово» обогнало порт: задача ждёт его, а не отвечает «остановился»', async () => {
    for (const first of ['news', 'port']) {
      const s = await open();
      const off = problem('MSG-063', 'coreDisabled');
      follow({ t: 'lost', problem: off }, s.client, s.view);
      s.session.run({ t: 'letters.set', letter: 'A', text: '4.07396' });
      await s.live(100);
      expect(read(s.view.model('freq')).problem?.problem.reason).toBe('coreDisabled');
      follow({ t: 'starting' }, s.client, s.view);
      if (first === 'port') plug(s);
      follow({ t: 'ready' }, s.client, s.view);
      await s.live(50);
      if (first === 'news') plug(s);
      await s.live(300);
      const tab = read(s.view.model('freq'));
      expect([tab.status, tab.problem], first).toEqual(['ready', undefined]);
      expect(read(s.view.status).problem, first).toBeUndefined();
    }
  });

  it('ядро другой версии: слово «готово» отказ не снимает, задачи не ждут вечно', async () => {
    const s = await open();
    const port: PortLike<ToCore, FromCore> = {
      post: () => undefined,
      listen: (receive) => receive({ t: 'ready', version: { hash: 'чужой', core: '0' } }),
      onClose: () => undefined,
      close: () => undefined,
    };
    s.client.lose(problem('MSG-063', 'coreStopped'));
    s.client.connect(port);
    follow({ t: 'ready' }, s.client, s.view);
    s.session.run({ t: 'letters.set', letter: 'A', text: '4.07396' });
    await s.live(100);
    expect(read(s.view.model('freq')).problem?.problem.reason).toBe('contractMismatch');
  });

  it('отказ самой задачи остаётся: её повторяет пользователь', async () => {
    const s = await open();
    s.engine.behaviour = { ...NORMAL, failure: problem('MSG-007') };
    s.session.run({ t: 'letters.set', letter: 'A', text: '4.07396' });
    await s.live(200);
    s.engine.behaviour = NORMAL;
    s.view.setCore({ t: 'ready' });
    await s.live(200);
    expect(read(s.view.model('freq')).problem?.problem.msg).toBe('MSG-007');
  });
});

describe('откат ползунка (М-K-137)', () => {
  const drag = (session: Session, text: string) => session.run({ t: 'slider.move', gesture: 1, text });

  it('прежний отказ не откатывает первое движение: систему с ошибкой можно исправить', async () => {
    const s = await open();
    s.engine.behaviour = { ...NORMAL, failure: problem('MSG-011') };
    s.session.run({ t: 'letters.set', letter: 'A', text: '-1' });
    await s.live(200);
    s.engine.behaviour = NORMAL;
    s.session.run({ t: 'slider.start', gesture: 1, target: A });
    await s.live(200);
    drag(s.session, '3');
    await s.live(300);
    s.session.run({ t: 'slider.end', gesture: 1 });
    await s.live(300);
    expect(s.letter()).toBe('3');
    expect(read(s.view.notices)).toEqual([]);
  });

  it('каждый отказ жеста откатывается, и повтор того же значения тоже; сообщение одно', async () => {
    const s = await open();
    s.session.run({ t: 'slider.start', gesture: 1, target: A });
    s.engine.behaviour = { ...NORMAL, failure: problem('MSG-011') };
    for (const text of ['3', '5', '5']) {
      expect(drag(s.session, text).ok).toBe(true);
      await s.live(300);
      expect(s.letter(), text).toBe('1.01849');
    }
    s.session.run({ t: 'slider.end', gesture: 1 });
    await s.live(300);
    expect(s.letter()).toBe('1.01849');
    expect(read(s.view.notices)).toHaveLength(1);
  });

  it('отпустили раньше ответа: отказ всё равно откатывает', async () => {
    const s = await open();
    s.session.run({ t: 'slider.start', gesture: 1, target: A });
    s.engine.behaviour = { ...NORMAL, failure: problem('MSG-011') };
    drag(s.session, '3');
    s.session.run({ t: 'slider.end', gesture: 1 });
    await s.live(300);
    expect(s.letter()).toBe('1.01849');
  });

  it('жест удался — поздний отказ другого вида его не трогает', async () => {
    const s = await open();
    s.session.run({ t: 'slider.start', gesture: 1, target: A });
    drag(s.session, '3');
    s.session.run({ t: 'slider.end', gesture: 1 });
    await s.live(300);
    s.engine.behaviour = { ...NORMAL, failure: problem('MSG-011') };
    s.view.selectTab('process');
    await s.live(300);
    expect(s.letter()).toBe('3');
  });
});

describe('жест и падение окна', () => {
  it('окна не стало: жест закончен, новое окно не залипает в «движется»', () => {
    const host = new SessionHost(core, (path) => path);
    const id = host.open({ variant: WORKING, file: { name: null } })?.id ?? 0;
    host.run(id, { t: 'slider.start', gesture: 1, target: A });
    host.run(id, { t: 'slider.move', gesture: 1, text: '3' });
    expect(host.get(id)?.snapshot.sliding).not.toBeNull();
    host.windowGone(id);
    expect(host.get(id)?.snapshot).toMatchObject({ sliding: null, variant: { letters: { A: '3' } } });
    // Движение, которое ушло до падения, ничего не меняет
    host.run(id, { t: 'slider.move', gesture: 1, text: '9' });
    expect(host.get(id)?.snapshot.variant.letters.A).toBe('3');
  });

  it('новое окно считает жесты с единицы: в отмене они не склеиваются', () => {
    const s = new Session(1, core, { variant: WORKING });
    for (const [letter, text] of [['A', '3'], ['B', '7']] as const) {
      s.run({ t: 'slider.start', gesture: 1, target: target(letter) });
      s.run({ t: 'slider.move', gesture: 1, text });
      s.run({ t: 'slider.end', gesture: 1 });
    }
    s.run({ t: 'history.undo' });
    expect(s.snapshot.variant.letters).toEqual({ A: '3' });
  });
});

describe('сеанс не верит окну', () => {
  const send = (s: Session, patch: object) => {
    const command = parseCommand({ t: 'params.set', patch }) as SessionCommand | null;
    return command ? s.run(command) : null;
  };

  it('негодные параметры счёта отклоняются целиком', () => {
    const s = new Session(1, core);
    const before = s.snapshot.params;
    const range = { from: '0', to: '1', step: '1' };
    for (const patch of [
      { digits: 4_000_000_000 },
      { digits: 0 },
      { digits: 13 },
      { step: 'abc' },
      { step: '0' },
      { step: '' },
      { timeTo: '1e' },
      { timeTo: '-5' },
      { settling: '-1' },
      { locusA: { ...range, from: 'x' } },
      { routhB: { ...range, step: '-' } },
      { minimumA: { ...range, step: '0' } },
      { marks: { ...range, to: 'inf' } },
      { digits: 7, step: 'abc' },
    ])
      expect(send(s, patch)?.ok, JSON.stringify(patch)).toBe(false);
    expect(s.snapshot.params).toEqual(before);
  });

  it('годные хранятся в записи ядра', () => {
    const s = new Session(1, core);
    const patch = {
      digits: 12, step: '0,0050', timeTo: '', settling: '',
      marks: { from: '', to: '', step: '' },
      locusA: { from: '-1', to: '2,50', step: '0,5' },
    };
    expect(send(s, patch)?.ok).toBe(true);
    expect(s.snapshot.params).toMatchObject({
      digits: 12, step: '0.005', timeTo: '', locusA: { from: '-1', to: '2.5', step: '0.5' },
    });
  });

  it('защита от правки — не «Внутренняя ошибка»', () => {
    const s = new Session(1, core);
    send(s, { locked: true });
    const reply = s.run({ t: 'edit.swap' });
    if (reply.ok) throw new Error('правка прошла');
    expect(new Dictionary('ru').message(reply.problem as Problem)).toEqual({
      title: 'Вариант защищён от правки.', text: '', todo: '',
    });
    expect(send(s, { locked: false })?.ok).toBe(true);
  });
});

describe('запуск окна: новости раньше вида', () => {
  it('новость до ответа hello не теряется, старый ответ её не заменяет', () => {
    const news = new Latest<{ n: number; state: string }>(({ n }) => n);
    news.offer({ n: 2, state: 'ready' });
    news.offer({ n: 1, state: 'starting' });
    const seen: string[] = [];
    news.listen(({ state }) => seen.push(state));
    news.offer({ n: 2, state: 'повтор' });
    news.offer({ n: 3, state: 'lost' });
    expect(seen).toEqual(['ready', 'lost']);
  });
});
