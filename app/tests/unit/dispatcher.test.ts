import { describe, expect, it, vi } from 'vitest';
import type { FromCore, PortLike, Replace, TaskEvent, ToCore } from '../../contract';
import { CONTRACT_HASH, CoreClient, envelope, problem } from '../../contract';
import { CANCEL_LIMIT_MS, Dispatcher } from '../../core-host';
import { Acceptance } from '../../contract/acceptance';
import { FakeClock, ManualEngine, MINIMUM, channel, job, result } from './tools';

function stand(engine: ManualEngine, clock = new FakeClock()) {
  const stuck = vi.fn();
  const dispatcher = new Dispatcher(engine, clock, stuck);
  const open = () => {
    const client = new CoreClient();
    const [near, far] = channel();
    client.connect(near);
    dispatcher.connect(far);
    return { client, port: near };
  };
  return { dispatcher, stuck, clock, open, ...open() };
}

function starter(client: CoreClient, seen: string[]) {
  return (id: string, replace: Replace, place = 'freq.nyquist', part?: string, study = job()) =>
    client.start({
      place,
      ...(part !== undefined && { part }),
      priority: 'active',
      replace,
      request: study,
      on: (event: TaskEvent) => seen.push(`${id}:${event.t}`),
    });
}

describe('какой ответ показать (ADR-0003, 3.4; прогон arc42, 6.6)', () => {
  /** Ползунок ведут секунду, задача раз в 100 мс, отпускание — в 1000 мс. */
  function drag(cost: number): string[] {
    const clock = new FakeClock();
    // Доля миллисекунды сверху: в один миг движение приходит раньше ответа.
    const { client } = stand(new ManualEngine(clock, cost + 0.001), clock);
    const seen: string[] = [];
    const start = starter(client, seen);
    for (let n = 1; n <= 10; n += 1) {
      start(String(n), 'latest');
      clock.tick(100);
    }
    start('11', 'cancel');
    clock.tick(1000);
    return seen.filter((s) => s.endsWith(':done')).map((s) => s.split(':')[0] ?? '');
  }

  it('при 150 мс на вид показаны семь кадров, а не один', () => {
    expect(drag(150)).toEqual(['1', '2', '4', '5', '7', '8', '11']);
  });

  it('при 120 и 90 мс — девять и одиннадцать', () => {
    expect(drag(120)).toHaveLength(9);
    expect(drag(90)).toHaveLength(11);
  });

  it('семейство из 12 кривых приходит целиком, прежнее длинное не оставляет лишних', () => {
    const clock = new FakeClock();
    const { client } = stand(new ManualEngine(clock, 20), clock);
    const seen: string[] = [];
    const start = starter(client, seen);
    client.cancelPlace('freq.nyquist');
    for (let i = 0; i < 12; i += 1) start(`old${i}`, 'cancel', 'freq.nyquist', String(i));
    clock.tick(40);
    expect(seen).toHaveLength(6);
    client.cancelPlace('freq.nyquist');
    for (let i = 0; i < 5; i += 1) start(`new${i}`, 'cancel', 'freq.nyquist', String(i));
    clock.tick(1000);
    expect(seen.slice(6)).toEqual(['new0:done', 'new1:done', 'new2:done', 'new3:done', 'new4:done']);
  });

  it('два рисунка подряд: принимаются оба в любом порядке', () => {
    const engine = new ManualEngine();
    const { client } = stand(engine);
    const seen: string[] = [];
    const start = starter(client, seen);
    start('40', 'queue', 'figure');
    start('41', 'queue', 'figure');
    engine.started[1]?.emit({ t: 'done', coreMs: 1, result: result() });
    engine.started[0]?.emit({ t: 'done', coreMs: 1, result: result() });
    expect(seen).toEqual(['41:done', '40:done']);
  });

  it('правка отменяет прежнюю: её поздний ответ не показывается', () => {
    const engine = new ManualEngine();
    engine.obeys = false;
    const { client } = stand(engine);
    const seen: string[] = [];
    const start = starter(client, seen);
    start('97', 'cancel');
    start('101', 'cancel');
    engine.started[1]?.emit({ t: 'done', coreMs: 1, result: result() });
    engine.started[0]?.emit({ t: 'done', coreMs: 1, result: result() });
    expect(seen).toEqual(['101:done']);
  });

  it('ответ старше показанного не принимается даже без отмены', () => {
    const rule = new Acceptance();
    expect(rule.accepts(1, 'latest')).toBe(true);
    rule.show(3, 'latest');
    expect(rule.accepts(2, 'latest')).toBe(false);
    expect(rule.accepts(2, 'queue')).toBe(true);
    // Рисунок в очереди кривых не заслоняет
    rule.show(9, 'queue');
    expect(rule.accepts(4, 'latest')).toBe(true);
    rule.raise(5);
    expect(rule.accepts(4, 'latest')).toBe(false);
  });

  it('после Esc готовая часть принимается', () => {
    const engine = new ManualEngine();
    engine.obeys = false;
    const { client } = stand(engine);
    const seen: TaskEvent[] = [];
    const request = job(MINIMUM);
    client.start({ place: 'minimum', priority: 'active', replace: 'cancel', request, on: (e) => seen.push(e) });
    client.stop('minimum');
    expect(engine.started[0]?.cancelled).toBe(true);
    engine.started[0]?.emit({ t: 'cancelled', result: result(false) });
    expect(seen).toEqual([{ t: 'cancelled', result: result(false) }]);
    expect(client.busy('minimum')).toBe(false);
  });
});

describe('очереди', () => {
  it('быстрых сразу три, долгая одна, и долгая не держит быстрых', () => {
    const engine = new ManualEngine();
    const { client, dispatcher } = stand(engine);
    const start = starter(client, []);
    start('m1', 'cancel', 'minimum', undefined, job(MINIMUM));
    start('m2', 'cancel', 'routh', undefined, job(MINIMUM));
    for (const place of ['a', 'b', 'c', 'd']) start(place, 'cancel', place);
    expect(dispatcher.load).toEqual({ waiting: 2, running: 4 });
    engine.started[0]?.emit({ t: 'done', coreMs: 1, result: result() });
    expect(dispatcher.load).toEqual({ waiting: 1, running: 4 });
  });

  it('порядок: активная, видимая, «на виду», открепленная; смена учитывается', () => {
    const engine = new ManualEngine();
    const { client } = stand(engine);
    const order: string[] = [];
    const start = (place: string, priority: 'active' | 'visible' | 'held' | 'detached') =>
      client.start({ place, priority, replace: 'cancel', request: job(MINIMUM), on: ({ t }) => t === 'done' && order.push(place) });
    start('first', 'detached');
    start('detached', 'detached');
    start('held', 'held');
    start('visible', 'visible');
    const late = start('raised', 'detached');
    client.setPriority(late, 'active');
    for (let i = 0; i < 5; i += 1) engine.started[i]?.emit({ t: 'done', coreMs: 1, result: result() });
    expect(order).toEqual(['first', 'raised', 'visible', 'held', 'detached']);
  });

  it('ждущему долгого места сказано, кто его держит; своё окно, чужое, место получено (R-6.0c-11)', () => {
    const engine = new ManualEngine();
    const { client, open } = stand(engine);
    const news: [string, number | null][] = [];
    const start = (own: CoreClient, place: string, priority: 'active' | 'visible', study = MINIMUM) =>
      own.start({ place, priority, replace: 'cancel', request: job(study), on: (e) => e.t === 'waits' && news.push([place, e.by]) }).id;
    const other = open().client;
    const first = start(client, 'first', 'visible');
    // Быстрой задаче долгая не помеха, даже если ждёт и она: у быстрых места свои
    for (let i = 0; i < 4; i += 1) start(client, `fast${i}`, 'active', { kind: 'summary' });
    start(client, 'late', 'visible');
    const urgent = start(client, 'urgent', 'active');
    start(other, 'other', 'visible');
    expect(news.splice(0)).toEqual([['late', first], ['urgent', first], ['other', 0]]);
    const finish = (n: number) => engine.started[n]?.emit({ t: 'done', coreMs: 1, result: result() });
    // Начато: поиск и три быстрых
    expect(engine.started).toHaveLength(4);
    // Место берёт не тот, кто раньше начат, а тот, кто важнее
    finish(0);
    expect(news.splice(0)).toEqual([['urgent', null], ['late', urgent]]);
    finish(4);
    expect(news.splice(0)).toEqual([['late', null]]);
    finish(5);
    expect(news.splice(0)).toEqual([['other', null]]);
  });

  it('при движении ползунка кусков нет, а при обычном счёте есть', () => {
    const engine = new ManualEngine();
    const { client } = stand(engine);
    const seen: string[] = [];
    const start = starter(client, seen);
    start('latest', 'latest', 'a');
    start('cancel', 'cancel', 'b');
    for (const s of engine.started) s.emit({ t: 'begin', frame: result(false) });
    expect(seen).toEqual(['cancel:partial']);
  });

  it('ползунок не ждёт задачу, которую уже отменили', () => {
    const engine = new ManualEngine();
    engine.obeys = false;
    const { client } = stand(engine);
    const start = starter(client, []);
    start('1', 'cancel');
    client.stop('freq.nyquist');
    start('2', 'latest');
    expect(engine.started).toHaveLength(2);
  });

  it('на порту одно завершающее событие, что бы ни прислало ядро', () => {
    const engine = new ManualEngine();
    const dispatcher = new Dispatcher(engine, new FakeClock(), () => undefined);
    const [near, far] = channel();
    const got: string[] = [];
    near.listen((m) => got.push(m.t));
    dispatcher.connect(far);
    near.post({ t: 'start', id: 1, place: 'p', priority: 'active', replace: 'cancel', request: job() });
    const emit = engine.started[0]?.emit;
    emit?.({ t: 'done', coreMs: 1, result: result() });
    emit?.({ t: 'failed', problem: problem('MSG-067') });
    emit?.({ t: 'progress', done: 1, total: 2 });
    expect(got).toEqual(['ready', 'done']);
  });

  it('после завершающего события других нет', () => {
    const engine = new ManualEngine();
    const { client } = stand(engine);
    const seen: string[] = [];
    starter(client, seen)('1', 'cancel');
    const emit = engine.started[0]?.emit;
    emit?.({ t: 'done', coreMs: 1, result: result() });
    emit?.({ t: 'failed', problem: problem('MSG-067') });
    emit?.({ t: 'done', coreMs: 1, result: result() });
    expect(seen).toEqual(['1:done']);
  });

  it('исключение ядра — отказ задачи, а не диспетчера', () => {
    const engine = new ManualEngine();
    engine.start = () => {
      throw new Error('нет');
    };
    const { client, dispatcher } = stand(engine);
    const seen: string[] = [];
    starter(client, seen)('1', 'cancel');
    expect(seen).toEqual(['1:failed']);
    expect(dispatcher.load).toEqual({ waiting: 0, running: 0 });
  });
});

describe('окна и порты', () => {
  it('два окна с одинаковыми номерами и видами не мешают друг другу', () => {
    const engine = new ManualEngine();
    const { client, open } = stand(engine);
    const other = open().client;
    const [mine, theirs]: string[][] = [[], []];
    starter(client, mine ?? [])('1', 'cancel');
    starter(other, theirs ?? [])('1', 'cancel');
    client.stop('freq.nyquist');
    engine.started[1]?.emit({ t: 'done', coreMs: 1, result: result() });
    expect(mine).toEqual(['1:cancelled']);
    expect(theirs).toEqual(['1:done']);
  });

  it('закрытое окно освобождает очередь', () => {
    const engine = new ManualEngine();
    const { client, port, open, dispatcher } = stand(engine);
    const start = starter(client, []);
    start('m', 'cancel', 'minimum', undefined, job(MINIMUM));
    start('m2', 'cancel', 'routh', undefined, job(MINIMUM));
    const next: string[] = [];
    starter(open().client, next)('x', 'cancel', 'minimum', undefined, job(MINIMUM));
    expect(engine.started).toHaveLength(1);
    port.close();
    expect(engine.started[0]?.cancelled).toBe(true);
    expect(engine.started).toHaveLength(2);
    expect(dispatcher.load).toEqual({ waiting: 0, running: 1 });
  });

  it('отмена без ответа за 2 с — процесс завершает себя; ответил — нет', () => {
    const deaf = new ManualEngine();
    deaf.obeys = false;
    const one = stand(deaf);
    starter(one.client, [])('1', 'cancel');
    one.client.stopAll();
    one.clock.tick(CANCEL_LIMIT_MS - 1);
    expect(one.stuck).not.toHaveBeenCalled();
    one.clock.tick(1);
    expect(one.stuck).toHaveBeenCalledOnce();

    const good = stand(new ManualEngine());
    starter(good.client, [])('1', 'cancel');
    good.client.stopAll();
    good.clock.tick(CANCEL_LIMIT_MS * 2);
    expect(good.stuck).not.toHaveBeenCalled();
    expect(good.clock.pending).toBe(0);
  });
});

describe('сторона окна', () => {
  const frame = () => {
    const r = result(false, [new Float64Array(), new Float64Array()]);
    const axis = { quantity: 'time', unit: 's', scale: 'linear', ticks: 'nice125' } as const;
    r.meta.diagrams = [
      {
        kind: 'process',
        frame: 'plain',
        x: axis,
        y: [axis],
        curves: [
          { id: 'y', role: 'main', axis: 0, x: 0, y: 1, join: 'line', runs: [], jumps: [], subject: [] },
        ],
        marks: [],
        guides: [],
        home: { x: { from: 0, to: 1 }, y: [{ from: 0, to: 1 }] },
        zoom: 'process',
      },
    ];
    return r;
  };
  const points = (from: number, x: number[]) =>
    envelope({ points: [{ curve: 'y', from, x: 0, y: 1 }] }, [Float64Array.from(x), Float64Array.from(x)]);

  it('ядро упало: на экране готовая часть из кусков, новый порт начинает номера заново', () => {
    const engine = new ManualEngine();
    const { client, dispatcher } = stand(engine);
    const seen: TaskEvent[] = [];
    const start = () =>
      client.start({ place: 'p', priority: 'active', replace: 'cancel', request: job(), on: (e) => seen.push(e) });
    start();
    start();
    const emit = engine.started[1]?.emit;
    emit?.({ t: 'begin', frame: frame() });
    emit?.({ t: 'chunk', part: points(0, [1, 2]) });
    const early = seen.at(-1);
    emit?.({ t: 'chunk', part: points(2, [3]) });
    client.lose(problem('MSG-063', 'coreStopped'));
    const last = seen.at(-1);
    expect(last).toMatchObject({ t: 'failed', problem: { msg: 'MSG-063' }, result: { meta: { complete: false } } });
    if (last?.t !== 'failed') throw new Error();
    expect([...(last.result?.columns[1] ?? [])]).toEqual([1, 2, 3]);
    // Показанный раньше снимок не поменялся
    if (early?.t !== 'partial') throw new Error();
    expect([...(early.result.columns[1] ?? [])]).toEqual([1, 2]);

    // Пока порта нет, задача ждёт; с новым портом её номер снова первый.
    const ticket = start();
    expect(ticket.id).toBe(1);
    const [near, far] = channel();
    client.connect(near);
    dispatcher.connect(far);
    engine.started.at(-1)?.emit({ t: 'done', coreMs: 1, result: result() });
    expect(seen.at(-1)?.t).toBe('done');
  });

  it('паника посреди счёта: отказ приходит без части, её добавляет окно', () => {
    const engine = new ManualEngine();
    const { client } = stand(engine);
    const seen: TaskEvent[] = [];
    client.start({ place: 'p', priority: 'active', replace: 'cancel', request: job(), on: (e) => seen.push(e) });
    const emit = engine.started[0]?.emit;
    emit?.({ t: 'begin', frame: frame() });
    emit?.({ t: 'chunk', part: points(0, [1, 2, 3]) });
    const shown = seen.at(-1);
    // Кусок с повтором точек не портит уже показанный снимок
    emit?.({ t: 'chunk', part: points(1, [9]) });
    emit?.({ t: 'failed', problem: problem('MSG-067') });
    const last = seen.at(-1);
    if (last?.t !== 'failed' || shown?.t !== 'partial') throw new Error();
    expect([...(last.result?.columns[0] ?? [])]).toEqual([1, 9]);
    expect([...(shown.result.columns[0] ?? [])]).toEqual([1, 2, 3]);
  });

  it('ядро собрано не с этой программой: задачи получают MSG-064', () => {
    const client = new CoreClient();
    const [near, far] = channel();
    client.connect(near);
    const seen: TaskEvent[] = [];
    const start = () =>
      client.start({ place: 'p', priority: 'active', replace: 'cancel', request: job(), on: (e) => seen.push(e) });
    start();
    far.post({ t: 'ready', version: { hash: `${CONTRACT_HASH}!`, core: '0' } });
    start();
    const refusal = { t: 'failed', problem: problem('MSG-064', 'contractMismatch') };
    expect(seen).toEqual([refusal, refusal]);
  });

  it('порт мёртвого ядра после «расчёты выключены» отказа не снимает (R-4.3c-26)', () => {
    const client = new CoreClient();
    const version = { hash: CONTRACT_HASH, core: '0' };
    const off = problem('MSG-063', 'coreDisabled');
    const seen: TaskEvent[] = [];
    const start = () =>
      client.start({ place: 'p', priority: 'active', replace: 'cancel', request: job(), on: (e) => seen.push(e) });
    // Окно было занято: ядро поднялось и упало в третий раз, а порт пришёл после новости
    client.lose(off, true);
    const [dead, gone] = channel();
    let closed = false;
    gone.onClose(() => (closed = true));
    client.connect(dead);
    start();
    expect(seen).toEqual([{ t: 'failed', problem: off }]);
    expect(closed).toBe(true);
    // «Перезапустить расчёт»: новость, порт, «готово»
    client.expect();
    const [near, far] = channel();
    const got: ToCore[] = [];
    far.listen((m) => got.push(m));
    client.connect(near);
    start();
    far.post({ t: 'ready', version });
    expect([seen.length, got.length]).toEqual([1, 1]);
    // Чужая версия порт не закрывает: следующий может быть своим
    client.lose(problem('MSG-064', 'contractMismatch'), true);
    expect(seen).toHaveLength(2);
    const [own, core] = channel();
    client.connect(own);
    core.post({ t: 'ready', version });
    start();
    expect(seen).toHaveLength(2);
  });

  it('до готовности ядра задачи ждут и уходят по порядку', () => {
    const client = new CoreClient();
    const [near, far]: [PortLike<ToCore, FromCore>, PortLike<FromCore, ToCore>] = channel();
    client.connect(near);
    starter(client, [])('1', 'cancel');
    starter(client, [])('2', 'cancel');
    const got: ToCore[] = [];
    far.listen((m) => got.push(m));
    expect(got).toEqual([]);
    far.post({ t: 'ready', version: { hash: CONTRACT_HASH, core: '0' } });
    expect(got.map((m) => m.t === 'start' && m.id)).toEqual([1, 2]);
  });
});
