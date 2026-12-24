import { describe, expect, it, vi } from 'vitest';
import type { Problem, SyncCore } from '../../contract';
import { problem } from '../../contract';
import type { Snapshot } from '../../session';
import { AUTOSAVE, Autosave, HISTORY_LIMIT, Session, SessionHost, selected } from '../../session';
import { FakeClock, WORKING } from './tools';
import { loadWasm } from './wasm';

const core = loadWasm();
const make = (use: SyncCore = core) => new Session(1, use);
const param = (text: string, index = 0, type = 1) =>
  ({ t: 'edit.param', position: 'W', type, index, text }) as const;

describe('правка варианта', () => {
  it('поле нормализует ядро, снимок не меняется на месте', () => {
    const s = make();
    const before = s.snapshot;
    expect(s.run(param(' 00,50 '))).toEqual({ ok: true, version: 2 });
    expect(selected(s.snapshot.variant, 'W').params).toEqual(['0.5']);
    expect(selected(before.variant, 'W').params).toEqual([]);
    expect(s.snapshot.file.dirty).toBe(true);
  });

  it('отказ называет поле и знак, вариант цел', () => {
    const s = make();
    const reply = s.run(param('12ABC'));
    expect(reply).toMatchObject({
      ok: false,
      problem: { reason: 'unexpectedChar', at: { position: 'W', type: 1, param: 0, char: 3 } },
    });
    expect(s.snapshot.version).toBe(1);
    expect(s.run(param('C'))).toMatchObject({ problem: { reason: 'letterNotAllowed' } });
  });

  it('прежнее значение — не правка', () => {
    const s = make();
    s.run(param('2'));
    s.run(param('2.0'));
    expect(s.snapshot.version).toBe(2);
  });

  it('параметры прежнего типа ждут возврата (FR-SCH-007)', () => {
    const s = make();
    s.run(param('2'));
    s.run({ t: 'edit.type', position: 'W', type: 3 });
    expect(selected(s.snapshot.variant, 'W')).toMatchObject({ type: 3, params: [] });
    s.run({ t: 'edit.type', position: 'W', type: 1 });
    expect(selected(s.snapshot.variant, 'W').params).toEqual(['2']);
    expect(s.snapshot.variant.elements.filter((e) => e.position === 'W' && e.selected)).toHaveLength(1);
  });

  it('запоздалая правка другого окна не попадает в новый тип', () => {
    const s = make();
    s.run({ t: 'edit.type', position: 'W', type: 3 });
    expect(s.run(param('5'))).toMatchObject({ ok: false, problem: { reason: 'typeChanged' } });
  });

  it('защита от правки держит всё, кроме параметров сеанса', () => {
    const s = make();
    s.run({ t: 'params.set', patch: { locked: true } });
    expect(s.run(param('5'))).toMatchObject({ problem: { reason: 'locked' } });
    expect(s.run({ t: 'params.set', patch: { locked: false } }).ok).toBe(true);
    expect(s.run(param('5')).ok).toBe(true);
  });

  it('негодные команды окна отклоняются', () => {
    const s = make();
    const bad = [
      { t: 'edit.type', position: 'W', type: 99 },
      { t: 'edit.type', position: 'N', type: 13 },
      { t: 'edit.param', position: 'W', type: 1, index: 20, text: '1' },
      { t: 'edit.seed', seed: -1 },
      { t: 'constructor' },
      { t: 'params.set', patch: { pade: 3 } },
    ];
    for (const command of bad) expect(s.run(command as never).ok, JSON.stringify(command)).toBe(false);
    expect(s.snapshot.version).toBe(1);
  });
});

describe('отмена (ADR-0005, раздел 2)', () => {
  it('возвращает снимки по шагам, новая правка стирает «Вернуть»', () => {
    const s = make();
    s.run(param('1'));
    s.run({ t: 'edit.swap' });
    expect(s.snapshot.undo).toEqual({ t: 'order' });
    s.run({ t: 'history.undo' });
    expect(s.snapshot.variant.order).toBe('R');
    expect(s.snapshot.redo).toEqual({ t: 'order' });
    s.run({ t: 'history.redo' });
    expect(s.snapshot.variant.order).toBe('N');
    s.run({ t: 'history.undo' });
    s.run({ t: 'letters.set', letter: 'A', text: '3' });
    expect(s.snapshot.redo).toBeNull();
    s.run({ t: 'history.undo' });
    s.run({ t: 'history.undo' });
    s.run({ t: 'history.undo' });
    expect(selected(s.snapshot.variant, 'W').params).toEqual([]);
  });

  it('хранит не больше 500 записей', () => {
    const s = make();
    for (let i = 1; i <= HISTORY_LIMIT + 5; i += 1) s.run({ t: 'edit.seed', seed: i });
    for (let i = 0; i < HISTORY_LIMIT + 5; i += 1) s.run({ t: 'history.undo' });
    expect(s.snapshot.variant.randomSeed).toBe(5);
  });

  it('другой вариант очищает историю, параметры сеанса остаются', () => {
    const s = make();
    s.run(param('1'));
    s.run({ t: 'params.set', patch: { pade: 2 } });
    s.load({ variant: { ...s.snapshot.variant, title: 'другой' }, file: { name: 'b.json' } });
    expect(s.snapshot).toMatchObject({ undo: null, file: { name: 'b.json', dirty: false }, params: { pade: 2 } });
  });
});

describe('ползунок', () => {
  const slide = (s: Session, gesture: number, text: string) => s.run({ t: 'slider.move', gesture, text });

  it('жест — одна запись отмены, все окна видят движение', () => {
    const s = new Session(1, core, { variant: WORKING });
    s.run({ t: 'letters.set', letter: 'A', text: '1' });
    s.run({ t: 'slider.start', gesture: 7, target: { by: 'letter', letter: 'A' } });
    expect(s.snapshot.sliding).not.toBeNull();
    for (const v of ['1.1', '1.2', '1.3']) slide(s, 7, v);
    s.run({ t: 'slider.end', gesture: 7 });
    expect(s.snapshot).toMatchObject({ sliding: null, variant: { letters: { A: '1.3' } } });
    expect(slide(s, 7, '9')).toMatchObject({ ok: true });
    expect(s.snapshot.variant.letters.A).toBe('1.3');
    s.run({ t: 'history.undo' });
    expect(s.snapshot.variant.letters.A).toBe('1');
  });

  it('запоздалое движение прошлого жеста не попадает в новый', () => {
    const s = new Session(1, core, { variant: WORKING });
    const target = { by: 'letter', letter: 'A' } as const;
    s.run({ t: 'slider.start', gesture: 1, target });
    s.run({ t: 'slider.end', gesture: 1 });
    s.run({ t: 'slider.start', gesture: 2, target: { by: 'letter', letter: 'B' } });
    slide(s, 1, '7');
    expect(s.snapshot.variant.letters).toEqual({});
    s.run({ t: 'slider.end', gesture: 1 });
    expect(s.snapshot.sliding).toBe(2);
  });

  it('значение, с которым система не собирается, не записывается (М-K-137)', () => {
    const s = new Session(1, core, { variant: WORKING });
    s.run({ t: 'slider.start', gesture: 1, target: { by: 'letter', letter: 'B' } });
    slide(s, 1, '1');
    const { version } = s.snapshot;
    // K_R·K_G = −1: MSG-011, в схеме остаётся прежнее
    expect(slide(s, 1, '-1')).toEqual({
      ok: false,
      problem: {
        msg: 'MSG-057',
        reason: 'loopZeroCharacteristic',
        args: { value: '-1', old: '1' },
        severity: 'error',
      },
    });
    expect(s.snapshot).toMatchObject({ version, variant: { letters: { B: '1' } } });
    // Та же строка — не движение: ни отмены, ни записи
    expect(slide(s, 1, '1.0')).toEqual({ ok: true, version });
  });

  it('вид не посчитался — откат возвращает значение до жеста', () => {
    const s = new Session(1, core, { variant: WORKING });
    s.run({ t: 'letters.set', letter: 'A', text: '1' });
    s.run({ t: 'slider.start', gesture: 2, target: { by: 'letter', letter: 'A' } });
    slide(s, 2, '5');
    s.run({ t: 'slider.rollback', sliding: s.snapshot.sliding ?? 0 });
    expect(s.snapshot.variant.letters.A).toBe('1');
    expect(s.snapshot.undo).toEqual({ t: 'letter', letter: 'A' });
  });
});

describe('список сеансов', () => {
  const host = () => new SessionHost(core, (path) => path.toLowerCase());

  it('один файл — один сеанс', () => {
    const h = host();
    const variant = make().snapshot.variant;
    const file = { name: 'r.json', path: 'C:/Doc/R.json' };
    expect(h.open({ variant, file })?.id).toBe(1);
    expect(h.open({ variant, file: { ...file, path: 'c:/doc/r.JSON' } })).toBeNull();
    const second = h.open();
    expect(h.claim(second?.id ?? 0, 'C:/doc/r.json', 'r.json')).toMatchObject({
      problem: { msg: 'MSG-071', args: { name: 'r.json' } },
    });
    h.close(1);
    expect(h.claim(second?.id ?? 0, 'C:/doc/r.json', 'r.json').ok).toBe(true);
    expect(h.ownerOf('C:/DOC/r.json')).toBe(second?.id);
  });

  it('сеансы независимы, настройки общие, чужой номер — отказ', () => {
    const h = host();
    const [a, b] = [h.open(), h.open()];
    h.run(1, param('7'));
    expect(selected(b?.snapshot.variant ?? (a as Session).snapshot.variant, 'W').params).toEqual([]);
    h.run(1, { t: 'settings.set', patch: { lang: 'en' } });
    expect(b?.snapshot.settings.lang).toBe('en');
    expect(h.open()?.snapshot.settings.lang).toBe('en');
    expect(h.run(99, param('7')).ok).toBe(false);
  });

  it('подписка получает снимок сразу и после правки', () => {
    const h = host();
    h.open();
    const seen: Snapshot[] = [];
    const off = h.subscribe(1, (s) => seen.push(s));
    h.run(1, param('7'));
    off();
    h.run(1, param('8'));
    expect(seen.map((s) => s.version)).toEqual([1, 2]);
  });
});

describe('автозапись (FR-FIL-006)', () => {
  function stand(fail = false) {
    const clock = new FakeClock();
    const state = { fail };
    const failure = problem('MSG-060', 'fileError');
    const write = vi.fn((): Promise<Problem | null> => Promise.resolve(state.fail ? failure : null));
    const report = vi.fn();
    return { clock, state, write, report, auto: new Autosave(clock, write, report) };
  }
  const settle = () => new Promise<void>((done) => void setTimeout(done, 0));

  it('правка пишется через секунду, беглый ввод её не откладывает', async () => {
    const { clock, write, auto } = stand();
    auto.touch();
    clock.tick(900);
    auto.touch();
    expect(write).not.toHaveBeenCalled();
    clock.tick(100);
    expect(write).toHaveBeenCalledOnce();
    await settle();
    expect(auto.pending).toBe(false);
  });

  it('ползунок пишется через 1,5 с после последнего движения', () => {
    const { clock, write, auto } = stand();
    for (let i = 0; i < 20; i += 1) {
      auto.touch(true);
      clock.tick(100);
    }
    expect(write).not.toHaveBeenCalled();
    clock.tick(AUTOSAVE.slider);
    expect(write).toHaveBeenCalledOnce();
  });

  it('после отказа — повтор через 30 с, правка остаётся незаписанной', async () => {
    const { clock, write, report, state, auto } = stand(true);
    auto.touch();
    clock.tick(1000);
    await settle();
    expect(report).toHaveBeenLastCalledWith(expect.objectContaining({ msg: 'MSG-060' }));
    expect(auto.pending).toBe(true);
    state.fail = false;
    clock.tick(AUTOSAVE.retry - 1);
    expect(write).toHaveBeenCalledOnce();
    clock.tick(1);
    await settle();
    expect(report).toHaveBeenLastCalledWith(null);
    expect(auto.pending).toBe(false);
  });

  it('после отказа ползунок не отодвигает повтор', async () => {
    const { clock, write, auto } = stand(true);
    auto.touch();
    clock.tick(1000);
    await settle();
    for (let i = 0; i < 30; i += 1) {
      auto.touch(true);
      clock.tick(1000);
    }
    expect(write).toHaveBeenCalledTimes(2);
  });

  it('файл изменён снаружи — записи нет до решения пользователя', async () => {
    const { clock, write, auto } = stand();
    auto.touch();
    auto.stop();
    clock.tick(60_000);
    await auto.flush();
    expect(write).not.toHaveBeenCalled();
    auto.touch();
    auto.resume();
    clock.tick(1000);
    expect(write).toHaveBeenCalledOnce();
  });
});
