// Раскладка А2: колонки, соседнее исследование, презентация (3.2 и 3.4, «Правила А2»).
import { describe, expect, it } from 'vitest';
import { problem } from '../../contract';
import { NORMAL } from '../../dev/fake-core';
import { createStand } from '../../dev/stand';
import { DEFAULT_SETTINGS, Session, SessionHost, parseCommand, readSettings } from '../../session';
import type { Area, FocusWish, LayoutModel, TabId } from '../../view';
import { CURRENT } from '../../view';
import { UC03, core, example, read, timed, windowOf } from './real';
import { FakeClock, MINIMUM, job } from './tools';

type Page = ReturnType<typeof timed>;

/** Окно с размером: без него команд раскладки нет. */
const sized = (width = 1280, height = 640, page: Page = timed(example('uc-04.json'), 20)) => {
  page.view.resize(width, height);
  return page;
};
const layout = (p: Page): LayoutModel => read(p.view.layout);
const seen = (p: Page) => {
  const { left, right, pair } = layout(p);
  return [left, right, pair];
};
const command = (p: Page, id: 'layout.left' | 'layout.right' | 'layout.pair' | `pair.${TabId}`) => read(p.view.commands)[id];
const key = (p: Page, code: string, area: Area, more = {}) =>
  p.view.press({ code, mod: false, shift: false, alt: false, repeat: false, ...more }, area);

describe('колонки', () => {
  it('сворачиваются и возвращаются; помнят их настройки программы, а не вариант', () => {
    const p = sized();
    const { variant, file, params } = p.session.snapshot;
    expect(seen(p)).toEqual(['full', 'open', null]);
    p.view.run('layout.left');
    p.view.run('layout.right');
    expect(seen(p)).toEqual(['icons', 'closed', null]);
    expect(p.session.snapshot.settings).toMatchObject({ leftColumn: 'icons', rightColumn: 'closed' });
    expect(p.session.snapshot).toMatchObject({ variant, file, params, undo: null });
    p.view.run('layout.left');
    p.view.run('layout.right');
    expect(seen(p)).toEqual(['full', 'open', null]);
  });

  it('ширина по умолчанию — по размеру окна (3.4), своя — в пределах', () => {
    const p = sized();
    const widths = (): [number, number] => [layout(p).leftWidth, layout(p).rightWidth];
    expect(widths()).toEqual([94, 356]);
    p.view.resize(1920, 1080);
    expect(widths()).toEqual([110, 420]);
    layout(p).resize('left', 130.4);
    layout(p).resize('right', 5000);
    expect(widths()).toEqual([130, 560]);
    layout(p).resize('left', -7);
    expect(widths()[0]).toBe(94);
    // Окно сузили: диаграмме остаётся не меньше 480, а выбранная ширина не забыта
    p.view.resize(1000, 640);
    const [left, right] = widths();
    expect([1000 - left - right, layout(p).limits.right.max]).toEqual([480, 426]);
    p.view.resize(1920, 1080);
    expect(widths()[1]).toBe(560);
  });

  it('уже 960 или ниже 495 колонка открывается поверх поля, слева — значки', () => {
    const p = sized(959, 640);
    expect(seen(p)).toEqual(['icons', 'closed', null]);
    p.view.resize(960, 495);
    expect(seen(p)).toEqual(['full', 'open', null]);
    p.view.resize(960, 494);
    p.view.run('layout.right');
    expect(seen(p)).toEqual(['icons', 'overlay', null]);
    // Настройку узкое окно не меняет: в широком колонка на прежнем месте
    expect(p.session.snapshot.settings.rightColumn).toBe('open');
    expect(command(p, 'layout.left')).toMatchObject({ enabled: false, reason: 'В узком окне остаются одни значки, в презентации колонки нет.' });
    p.view.resize(1280, 640);
    expect(seen(p)).toEqual(['full', 'open', null]);
    p.view.resize(700, 400);
    expect(seen(p)[1]).toBe('closed');
  });

  it('Esc убирает колонку поверх поля раньше, чем прерывает счёт, и возвращает фокус', async () => {
    const p = sized(800, 400);
    await p.live(300);
    const wishes: FocusWish[] = [];
    p.view.onFocus((wish) => wishes.push(wish));
    // К схеме из диаграммы: колонка закрыта, её надо показать
    expect(key(p, 'Digit1', 'plot', { alt: true })).toBe(true);
    expect([layout(p).right, wishes.at(-1)?.areas]).toEqual(['overlay', ['scheme']]);
    // Запомнить прежнее место надо раньше, чем фокус уйдёт
    expect(wishes.map((w) => w.opener)).toEqual(['keep', undefined]);
    p.view.recalc();
    expect(p.model('freq').status).toBe('computing');
    key(p, 'Escape', 'scheme');
    expect([layout(p).right, p.model('freq').status]).toEqual(['closed', 'computing']);
    // Фокус был в самой колонке: он возвращается туда, откуда пришёл
    expect(wishes.at(-1)).toMatchObject({ areas: ['plot', 'table', 'tabs'], lost: false, opener: 'back' });
    expect(wishes.at(-1)?.button).toBeUndefined();
    // A остаётся внизу окна: ради него колонку не открывают
    key(p, 'Digit3', 'plot', { alt: true });
    expect([layout(p).right, wishes.at(-1)?.areas]).toEqual(['closed', ['values']]);
  });

  it('колонку открыли кнопкой — после Esc фокус на этой кнопке (3.2, раздел 6, п. 5)', () => {
    const p = sized(800, 400);
    const wishes: FocusWish[] = [];
    p.view.onFocus((wish) => wishes.push(wish));
    // Прежнее место не помнится
    key(p, 'Digit1', 'tabs', { alt: true });
    key(p, 'Escape', 'scheme');
    expect(wishes.at(-1)?.areas).toEqual(['tabs', 'plot', 'table']);
    wishes.length = 0;
    p.view.run('layout.right');
    expect(wishes).toEqual([{ stops: [], areas: [], lost: false, opener: 'keep' }]);
    key(p, 'Escape', 'values');
    // Кнопку строят заново: её находят по имени команды, а нет её — в исследовании
    const back = { areas: ['plot', 'table', 'tabs'], opener: 'back', button: 'layout.right' };
    expect(wishes.at(-1)).toMatchObject({ ...back, lost: false });
    // Человек сам перешёл на диаграмму: Esc убирает колонку, а фокус не трогает
    p.view.run('layout.right');
    key(p, 'Escape', 'plot');
    expect(wishes.at(-1)).toMatchObject({ ...back, lost: true });
  });

  it('«Исходная раскладка» возвращает всё', () => {
    const p = sized(1920, 1080);
    for (const id of ['layout.left', 'layout.right', 'pair.roots', 'layout.presentation'] as const) p.view.run(id);
    layout(p).resize('right', 500);
    p.view.run('layout.reset');
    expect(layout(p)).toMatchObject({ left: 'full', right: 'open', leftWidth: 110, rightWidth: 420, pair: null, presentation: false });
    expect(p.session.snapshot.settings).toEqual(DEFAULT_SETTINGS);
  });

  it('прежний вид размера не сообщает: команд раскладки у него нет, причина названа', () => {
    const p = timed(UC03);
    for (const id of ['layout.left', 'layout.right', 'layout.pair', 'pair.roots'] as const) {
      p.view.run(id);
      expect(command(p, id)).toMatchObject({ enabled: false, reason: 'В этом окне команда не действует.' });
    }
    expect(seen(p)).toEqual(['full', 'open', null]);
    const groups = read(p.view.menu).sections.flatMap((s) => s.groups.flat()).map((c) => c.id);
    expect(groups.filter((id) => /^(layout|pair|focus)\./.test(id))).toEqual([]);
  });
});

describe('соседнее исследование', () => {
  it('считается вместе с текущим; у каждого своя серия и свой раздел показателей', async () => {
    const p = sized();
    await p.live(300);
    p.view.run('curves.hold');
    p.session.run({ t: 'letters.set', letter: 'A', text: '0.3' });
    p.view.run('pair.process');
    await p.live(500);
    expect(p.model('process').status).toBe('ready');
    p.view.selectSeries('process', 'pin-1');
    expect([p.model('freq').selected, p.model('process').selected]).toEqual([CURRENT, 'pin-1']);
    expect(read(p.view.indicators).sections.map((s) => [s.tab, s.held])).toEqual([['freq', false], ['process', false]]);
    // Правка возвращает выбор в обоих и пересчитывает оба
    p.session.run({ t: 'letters.set', letter: 'A', text: '0.4' });
    await p.live(500);
    expect([p.model('process').selected, p.model('process').status, p.model('freq').status]).toEqual([CURRENT, 'ready', 'ready']);
    expect(p.asked('process')).toContain('0.4');
    p.view.run('layout.pair');
    p.session.run({ t: 'letters.set', letter: 'A', text: '0.5' });
    await p.live(500);
    expect(p.asked('process')).not.toContain('0.5');
  });

  it('совпало с текущим: исследования меняются местами, ничего не считается заново', async () => {
    const p = sized();
    p.view.run('pair.process');
    await p.live(500);
    const count = p.count();
    p.view.selectTab('process');
    await p.live(300);
    expect([read(p.view.tabs).active, layout(p).pair, p.count()]).toEqual(['process', 'freq', count]);
    // Само с собой исследование рядом не встаёт
    expect(command(p, 'pair.process')).toMatchObject({ enabled: false, reason: 'Это исследование уже на экране.' });
    p.view.pair('process');
    expect(layout(p).pair).toBe('freq');
    // Другое исследование соседа не трогает
    p.view.selectTab('roots');
    expect([read(p.view.tabs).active, layout(p).pair]).toEqual(['roots', 'freq']);
  });

  it('команда без имени убирает соседа и возвращает прежнего', () => {
    const p = sized();
    p.view.run('layout.pair');
    expect(layout(p).pair).toBe('process');
    p.view.run('pair.roots');
    p.view.run('pair.roots');
    expect(layout(p).pair).toBeNull();
    p.view.run('layout.pair');
    expect(layout(p).pair).toBe('roots');
    p.view.run('layout.pair');
    p.view.selectTab('roots');
    p.view.run('layout.pair');
    expect(layout(p).pair).toBe('freq');
  });

  it('клавиши и команды достаются тому, что в фокусе', async () => {
    const p = sized();
    p.view.run('pair.process');
    await p.live(500);
    const status = () => [p.model('freq').status, p.model('process').status];
    p.view.focusTab('process');
    expect(layout(p).focused).toBe('process');
    key(p, 'F9', 'plot');
    expect(status()).toEqual(['ready', 'computing']);
    expect(read(p.view.menu).main.id).toBe('calc.stop');
    // Прервано тоже соседнее: на экране остаётся прежний ответ, а сводка досчитается
    const { running } = p.load();
    key(p, 'Escape', 'plot');
    expect([...status(), p.load().running]).toEqual(['ready', 'ready', running - 1]);
    await p.live(300);
    p.view.focusTab('freq');
    key(p, 'F9', 'plot');
    expect(status()[0]).toBe('computing');
    await p.live(300);
    // Вид листает тоже тот, кто в фокусе
    p.view.focusTab('freq');
    const before = p.model('freq').activeView;
    key(p, 'PageDown', 'plot', { mod: true });
    expect(p.model('freq').activeView).not.toBe(before);
    // Чужое исследование фокуса не получает
    p.view.focusTab('minimum');
    expect(layout(p).focused).toBe('freq');
    // Соседа убрали: клавиши — снова у текущего
    p.view.focusTab('process');
    p.view.focusTab('minimum');
    expect(layout(p).focused).toBe('process');
    const wishes: FocusWish[] = [];
    p.view.onFocus((wish) => wishes.push(wish));
    p.view.run('layout.pair');
    expect(layout(p).focused).toBe('freq');
    expect(wishes).toMatchObject([{ stops: [{ area: 'plot', tab: 'freq' }, { area: 'table', tab: 'freq' }, { area: 'tabs' }], lost: true }]);
  });

  it('вкладку сменили клавишей из соседа: клавиши — у новой текущей', () => {
    const p = sized();
    p.view.run('pair.process');
    p.view.focusTab('process');
    key(p, 'Digit1', 'plot', { mod: true });
    expect([read(p.view.tabs).active, layout(p).pair, layout(p).focused]).toEqual(['system', 'process', 'system']);
  });

  it('Ctrl+F6 обходит оба исследования и называет, чья область', () => {
    const p = sized();
    p.view.run('pair.process');
    const wishes: FocusWish[] = [];
    p.view.onFocus((wish) => wishes.push(wish));
    const next = (area: Area) => {
      key(p, 'F6', area, { mod: true });
      return wishes.at(-1)?.stops.map(({ area: a, tab }) => (tab ? `${tab}.${a}` : a)) ?? [];
    };
    expect(next('tabs')).toEqual([
      ...['settings', 'plot', 'table'].map((a) => `freq.${a}`),
      ...['settings', 'plot', 'table'].map((a) => `process.${a}`),
      'scheme', 'properties', 'values', 'indicators', 'tabs',
    ]);
    expect(next('table')[0]).toBe('process.settings');
    p.view.focusTab('process');
    expect(next('table')[0]).toBe('scheme');
  });

  it('узкое окно: одно под другим, а совсем малое соседа прячет, но помнит', async () => {
    const p = sized(1920, 1080);
    p.view.run('pair.process');
    expect([layout(p).pair, layout(p).pairAt]).toEqual(['process', 'beside']);
    p.view.resize(1280, 640);
    expect([layout(p).pair, layout(p).pairAt]).toEqual(['process', 'below']);
    p.view.focusTab('process');
    p.view.resize(1280, 639);
    expect([layout(p).pair, layout(p).pairAt, layout(p).focused]).toEqual([null, null, 'freq']);
    expect(command(p, 'layout.pair')).toMatchObject({ enabled: false, reason: expect.stringContaining('Окно мало') as string });
    // Спрятанное не считается
    await p.live(300);
    p.session.run({ t: 'letters.set', letter: 'A', text: '0.6' });
    await p.live(300);
    expect(p.asked('process')).not.toContain('0.6');
    p.view.resize(1280, 640);
    await p.live(300);
    // Сосед вернулся, а фокус к нему сам — нет
    expect([layout(p).pair, layout(p).focused]).toEqual(['process', 'freq']);
    expect(p.asked('process')).toContain('0.6');
  });

  it('текущее считается первым: снимки соседа ждут, пока оно считается', async () => {
    const p = sized(1280, 640, timed(example('uc-04.json'), 100));
    for (const text of ['0.1', '0.2', '0.3']) {
      p.session.run({ t: 'letters.set', letter: 'A', text });
      p.view.run('curves.hold');
    }
    p.view.selectTab('process');
    p.view.run('pair.roots');
    p.view.selectView('roots', 'rootTable');
    p.seen.length = 0;
    p.session.run({ t: 'letters.set', letter: 'A', text: '0.4' });
    const kinds = () => p.seen.map((r) => r.study.kind).filter((kind) => kind === 'process' || kind === 'rootTable');
    await p.live(2000);
    // Сначала текущая серия текущего, за ней — соседнего; снимки соседа — после всех снимков текущего
    expect(kinds()).toEqual(['process', 'rootTable', 'process', 'process', 'process', 'rootTable', 'rootTable', 'rootTable']);
    expect(p.model('roots').series.some((s) => s.pending)).toBe(false);
  });

  it('долгое место одно: сосед уступает его и досчитывает потом сам', async () => {
    const p = sized(1280, 640, timed(example('uc-04.json'), 400, 0, true));
    await p.live(900);
    p.view.run('pair.process');
    await p.live(100);
    expect(p.model('process').status).toBe('computing');
    // Текущему понадобилось то же место
    p.view.selectView('freq', 'bode');
    await p.live(450);
    expect([p.model('freq').status, p.model('process').status]).toEqual(['ready', 'computing']);
    await p.live(450);
    expect(p.model('process').status).toBe('ready');
  });

  it('обоим нужно долгое место: первым его берёт текущее, сосед не начинает зря', async () => {
    const p = sized(1280, 640, timed(example('uc-04.json'), 100, 0, true));
    p.view.selectTab('process');
    p.view.selectView('roots', 'rootTable');
    p.view.run('pair.roots');
    await p.live(600);
    p.seen.length = 0;
    p.session.run({ t: 'letters.set', letter: 'A', text: '0.4' });
    await p.live(600);
    expect(p.seen.map((r) => r.study.kind).filter((kind) => kind !== 'summary')).toEqual(['process', 'rootTable']);
  });

  it('начатый по F9 поиск соседа место не уступает', async () => {
    const p = sized(1280, 640, timed(UC03, 400, 0, true));
    p.session.run({ t: 'params.set', patch: { settling: '10', minimumA: { from: '1', to: '2', step: '1' } } });
    await p.live(900);
    p.view.run('pair.minimum');
    p.view.focusTab('minimum');
    p.view.recalc();
    await p.live(100);
    p.view.selectView('freq', 'bode');
    await p.live(50);
    // Чего ждут — сказано, и это можно прервать (R-6.0c-6)
    expect(p.model('freq')).toMatchObject({ status: 'computing', statusText: 'Ждёт, пока закончится расчёт «Минимум»' });
    expect(p.model('minimum').waiting).toBeUndefined();
    await p.live(300);
    expect([p.model('minimum').status, p.model('freq').status]).toEqual(['ready', 'computing']);
    // Место освободилось: теперь считается само
    expect(p.model('freq')).toMatchObject({ statusText: 'Идёт счёт' });
    expect(p.model('freq').waiting).toBeUndefined();
  });

  it('«Стоп» у ожидания прерывает чужой поиск, а своё начинается (R-6.0c-6)', async () => {
    const p = sized(1280, 640, timed(UC03, 400, 0, true));
    p.session.run({ t: 'params.set', patch: { settling: '10', minimumA: { from: '1', to: '2', step: '1' } } });
    await p.live(900);
    p.view.selectTab('minimum');
    p.view.recalc();
    await p.live(50);
    // Поиск не рядом, а на закрытой вкладке: ждут его так же
    p.view.selectTab('freq');
    p.view.selectView('freq', 'bode');
    await p.live(50);
    const wishes: FocusWish[] = [];
    p.view.onFocus((wish) => wishes.push(wish));
    p.model('freq').waiting?.stop?.();
    expect(p.model('freq').waiting).toBeUndefined();
    // Кнопка исчезла вместе с ожиданием (R-esc-2)
    expect(wishes).toMatchObject([{ areas: ['plot', 'table', 'tabs'], lost: true }]);
    await p.live(420);
    expect([p.model('freq').status, p.model('minimum').status]).toEqual(['ready', 'empty']);
  });

  it('ждут и другого вида той же вкладки: назван вид, «Стоп» прерывает его, а не свой счёт', async () => {
    const p = sized(1280, 640, timed(UC03, 400, 0, ['dPartition1', 'poleZero']));
    p.view.selectView('analysis', 'dPartition1');
    p.view.selectTab('analysis');
    p.view.recalc();
    await p.live(50);
    p.view.selectView('analysis', 'poleZero');
    await p.live(50);
    expect(p.model('analysis').statusText).toBe('Ждёт, пока закончится расчёт «D-разбиение по одной букве»');
    // Быстрому счёту долгий не мешает: он идёт, а не ждёт
    p.view.selectView('analysis', 'nichols');
    await p.live(50);
    expect(p.model('analysis')).toMatchObject({ status: 'computing', statusText: 'Идёт счёт' });
    p.view.selectView('analysis', 'poleZero');
    p.model('analysis').waiting?.stop?.();
    await p.live(420);
    expect(p.model('analysis').status).toBe('ready');
    p.view.selectView('analysis', 'dPartition1');
    expect(p.model('analysis').status).toBe('empty');
  });

  it('три долгих: названо то, что считается, а начатое никого не ждёт (R-6.0c-11)', async () => {
    const p = sized(1280, 640, timed(UC03, 400, 0, ['dPartition1', 'minimum', 'nyquist']));
    p.session.run({ t: 'params.set', patch: { settling: '10', minimumA: { from: '1', to: '2', step: '1' } } });
    await p.live(900);
    p.view.selectView('analysis', 'dPartition1');
    p.view.selectTab('analysis');
    p.view.recalc();
    await p.live(20);
    p.view.selectTab('freq');
    p.view.run('pair.minimum');
    p.view.focusTab('minimum');
    p.view.recalc();
    p.view.focusTab('freq');
    p.session.run({ t: 'letters.set', letter: 'A', text: '3' });
    await p.live(20);
    const says = () => [p.model('freq').statusText, p.model('minimum').statusText];
    const wait = 'Ждёт, пока закончится расчёт';
    expect(says()).toEqual([`${wait} «Анализ»`, `${wait} «Анализ»`]);
    // D-разбиение кончилось: место взяло текущее, хотя поиск начат раньше
    await p.live(400);
    expect(says()).toEqual(['Идёт счёт', `${wait} «Частотные»`]);
    expect(p.model('freq').waiting).toBeUndefined();
    p.model('minimum').waiting?.stop?.();
    await p.live(420);
    expect([p.model('freq').status, p.model('minimum').status]).toEqual(['stale', 'ready']);
  });

  it('место держит снимок закрытой вкладки: назван, «Стоп» прерывает его одного (R-6.0c-12)', async () => {
    const p = sized(1280, 640, timed(UC03, 400, 0, ['process', 'nyquist']));
    await p.live(500);
    p.view.selectView('freq', 'magnitude');
    p.view.selectTab('process');
    for (const text of ['2', '3']) {
      p.view.run('curves.hold');
      p.session.run({ t: 'letters.set', letter: 'A', text });
    }
    await p.live(500);
    expect(p.model('process').series.map((s) => s.pending)).toEqual([false, true, true]);
    p.view.selectView('freq', 'nyquist');
    p.view.selectTab('freq');
    await p.live(20);
    expect(p.model('freq').statusText).toBe('Ждёт, пока посчитается снимок в исследовании «Процесс»');
    p.model('freq').waiting?.stop?.();
    expect(p.model('freq').statusText).toBe('Идёт счёт');
    p.view.selectTab('process');
    const problems = () => p.model('process').series.map((s) => s.problem?.problem.reason);
    expect(problems()).toEqual([undefined, 'interrupted', undefined]);
  });

  it('место держит другое окно: сказано, но остановить его отсюда нельзя (R-6.0c-12)', async () => {
    const p = sized(1280, 640, timed(UC03, 400, 0, ['minimum', 'bode']));
    await p.live(500);
    p.neighbour().start({ place: 'x', priority: 'visible', replace: 'cancel', request: job(MINIMUM), on: () => undefined });
    p.view.selectView('freq', 'bode');
    await p.live(20);
    expect(p.model('freq').waiting).toEqual({ text: 'Ждёт, пока закончится расчёт в другом окне' });
    await p.live(400);
    expect(p.model('freq').statusText).toBe('Идёт счёт');
  });

  it('прежний отказ долгого расчёта рядом ползунка не откатывает', async () => {
    const clock = new FakeClock();
    const { view, engine, session } = createStand(core, clock, { scenario: 'uc-05', tab: 'freq' });
    const live = async () => {
      for (let i = 0; i < 30; i += 1) {
        for (let n = 0; n < 20; n += 1) await Promise.resolve();
        clock.tick(10);
      }
    };
    view.resize(1280, 640);
    view.run('pair.minimum');
    await live();
    engine.behaviour = { ...NORMAL, failure: problem('MSG-015') };
    view.focusTab('minimum');
    view.recalc();
    await live();
    expect(read(view.model('minimum')).status).toBe('error');
    engine.behaviour = NORMAL;
    session.run({ t: 'slider.start', gesture: 1, target: { by: 'letter', letter: 'A' } });
    session.run({ t: 'slider.move', gesture: 1, text: '3' });
    await live();
    expect(session.snapshot.variant.letters.A).toBe('3');
  });

  it('два окна одного сеанса: сосед, фокус и показ — у каждого свои, колонки — общие', () => {
    const session = new Session(1, core, { variant: UC03 });
    const [a, b] = [sized(1920, 1080, windowOf(session)), sized(1920, 1080, windowOf(session))];
    a.view.run('pair.roots');
    a.view.focusTab('roots');
    a.view.run('layout.presentation');
    expect(layout(b)).toMatchObject({ pair: null, focused: 'freq', presentation: false });
    a.view.run('layout.presentation');
    a.view.run('layout.left');
    expect([layout(a).left, layout(b).left]).toEqual(['icons', 'icons']);
  });

  it('другой вариант в том же окне соседа не закрывает', async () => {
    const p = sized();
    p.view.run('pair.process');
    await p.live(300);
    p.session.load({ variant: UC03, file: { name: 'b.json' } });
    await p.live(300);
    expect([layout(p).pair, p.model('process').status]).toEqual(['process', 'ready']);
  });
});

describe('презентация', () => {
  it('колонки свёрнуты, A вводится, выход — той же командой или Esc', async () => {
    const p = sized(1920, 1080);
    await p.live(300);
    const presenting = () => [layout(p).presentation, ...seen(p).slice(0, 2)];
    p.view.run('layout.presentation');
    expect(presenting()).toEqual([true, 'hidden', 'closed']);
    // Поле занимает всё окно
    expect(layout(p).leftWidth).toBe(0);
    const { settings } = p.session.snapshot;
    read(p.view.values).letters[0]?.field.commit('0,5');
    expect(p.session.snapshot.variant.letters.A).toBe('0.5');
    // Колонка — поверх поля; первый Esc убирает её, второй — счёт, третий — показ
    p.view.run('layout.right');
    expect(presenting()).toEqual([true, 'hidden', 'overlay']);
    for (const next of [[true, 'hidden', 'closed'], [true, 'hidden', 'closed'], [false, 'full', 'open']]) {
      key(p, 'Escape', 'plot');
      expect(presenting()).toEqual(next);
    }
    expect(p.model('freq').status).toBe('stale');
    // Между запусками не помнится: в настройках её нет
    expect(p.session.snapshot.settings).toBe(settings);
    expect(Object.keys(settings).filter((name) => /present/i.test(name))).toEqual([]);
  });
});

describe('Esc по фокусу (3.2, раздел 6)', () => {
  const AREAS: Area[] = ['plot', 'table', 'settings', 'tabs', 'indicators', 'values', 'properties', 'scheme', 'other'];
  /** Идёт счёт, на диаграмме курсор, презентация и колонка поверх поля. */
  const all = async () => {
    const p = sized(1280, 640, timed(example('uc-04.json'), 400));
    p.model('freq').input.resize(600, 500);
    await p.live(1500);
    const [x = 0, y = 0] = p.model('freq').plot?.curves[0]?.lines[0]?.slice(40) ?? [];
    p.model('freq').input.click(x, y, false);
    p.view.run('layout.presentation');
    p.view.run('layout.right');
    p.view.recalc();
    const has = () => ({
      column: layout(p).right === 'overlay',
      count: p.model('freq').status === 'computing',
      cursor: (p.model('freq').plot?.cursors.length ?? 0) > 0,
      show: layout(p).presentation,
    });
    return { p, has };
  };
  const names = (now: object) => Object.entries(now).flatMap(([name, on]) => (on ? [name] : []));

  it('на диаграмме, в таблице и настройках: колонка, счёт, курсор, презентация — по одному за нажатие', async () => {
    for (const area of ['plot', 'table'] as const) {
      const { p, has } = await all();
      expect(names(has()), area).toEqual(['column', 'count', 'cursor', 'show']);
      for (const left of [['count', 'cursor', 'show'], ['cursor', 'show'], ['show'], [], []]) {
        key(p, 'Escape', area);
        expect(names(has()), area).toEqual(left);
        // Удержание — всё то же нажатие
        key(p, 'Escape', area, { repeat: true });
        expect(names(has()), area).toEqual(left);
      }
    }
  });

  it('счёт прерывают только диаграмма, таблица и настройки исследования', async () => {
    const stops: Area[] = [];
    for (const area of AREAS) {
      const { p, has } = await all();
      key(p, 'Escape', area);
      expect(has(), area).toMatchObject({ column: false, count: true });
      key(p, 'Escape', area);
      if (!has().count) stops.push(area);
    }
    expect(stops).toEqual(['plot', 'table', 'settings']);
  });

  it('поля ввода: курсор и презентацию Esc из них не трогает', async () => {
    for (const area of ['values', 'properties', 'settings'] as const) {
      const { p, has } = await all();
      for (let i = 0; i < 5; i += 1) key(p, 'Escape', area);
      expect(names(has()), area).toEqual(area === 'settings' ? ['cursor', 'show'] : ['count', 'cursor', 'show']);
    }
  });

  it('из ряда исследований и сравнения: счёт идёт, а курсор и презентация уходят по одному', async () => {
    for (const area of ['tabs', 'indicators', 'other'] as const) {
      const { p, has } = await all();
      for (const left of [['count', 'cursor', 'show'], ['count', 'show'], ['count'], ['count']]) {
        key(p, 'Escape', area);
        expect(names(has()), area).toEqual(left);
      }
    }
  });

  it('F4 фокуса не двигает; пропала область вместе с колонкой — возвращает', () => {
    const p = sized();
    const wishes: FocusWish[] = [];
    p.view.onFocus((wish) => wishes.push(wish));
    key(p, 'F4', 'values');
    // A остаётся внизу: просят сначала туда, и только если фокус потерян
    expect(wishes).toMatchObject([{ areas: ['values', 'plot', 'table', 'tabs'], lost: true }]);
    key(p, 'F4', 'plot');
    expect(wishes.at(-1)).toMatchObject({ areas: ['plot', 'table', 'tabs'], lost: true });
  });

  it('R-esc-1. В широком окне колонку открыли — фокус в неё, закрыли — на её кнопку', () => {
    const p = sized();
    const wishes: { right: string; wish: FocusWish }[] = [];
    // Модель к этому времени уже новая
    p.view.onFocus((wish) => wishes.push({ right: layout(p).right, wish }));
    p.view.run('layout.right');
    p.view.run('layout.right');
    const [closed, open, ...more] = wishes;
    expect(closed).toMatchObject({ right: 'closed', wish: { areas: ['plot', 'table', 'tabs'], lost: true, button: 'layout.right' } });
    expect(open).toMatchObject({ right: 'open', wish: { areas: ['scheme', 'properties', 'values', 'indicators'], lost: true } });
    // Прежнего места здесь не запоминали: искать его нечего
    expect([closed?.wish.opener, open?.wish.opener, open?.wish.button, more]).toEqual([undefined, undefined, undefined, []]);
    // Правка раскладки не касается — и просьбы нет
    p.view.run('calc.auto');
    expect(wishes).toHaveLength(2);
  });

  it('R-esc-2. «Стоп» прервал счёт и исчез — фокус в исследование', async () => {
    const p = sized();
    await p.live(300);
    const wishes: { status: string; wish: FocusWish }[] = [];
    p.view.onFocus((wish) => wishes.push({ status: p.model('freq').status, wish }));
    for (const id of ['calc.stop', 'calc.stopAll'] as const) {
      p.view.recalc();
      expect(p.model('freq').status).toBe('computing');
      p.view.run(id);
      expect(p.model('freq').status).not.toBe('computing');
      expect(wishes.splice(0), id).toMatchObject([
        { status: p.model('freq').status, wish: { areas: ['plot', 'table', 'tabs'], stops: [{ tab: 'freq' }, { tab: 'freq' }, {}], lost: true } },
      ]);
    }
  });
});

describe('раскрытая колонка и презентация', () => {
  it('колонка, раскрытая в презентации, после неё не остаётся', () => {
    const p = sized();
    for (const id of ['layout.presentation', 'layout.right', 'layout.presentation', 'layout.right'] as const) p.view.run(id);
    expect(seen(p)).toEqual(['full', 'closed', null]);
  });
});

describe('настройки раскладки приходят извне', () => {
  it('негодные из окна не проходят', () => {
    const ok = (patch: object) => parseCommand({ t: 'settings.set', patch }) !== null;
    expect(ok({ leftColumn: 'icons', rightColumn: 'closed', leftWidth: 0, rightWidth: 400 })).toBe(true);
    for (const patch of [
      { leftColumn: 'overlay' },
      { rightColumn: 'overlay' },
      { leftWidth: 93 },
      { leftWidth: 161 },
      { rightWidth: 319 },
      { rightWidth: 561 },
      { rightWidth: 400.5 },
      { rightWidth: '400' },
      { rightWidth: Infinity },
      { presentation: true },
      { pair: 'roots' },
    ])
      expect(ok(patch), JSON.stringify(patch)).toBe(false);
  });

  it('старые и испорченные настройки: годное остаётся, остальное — по умолчанию', () => {
    const own = { ...DEFAULT_SETTINGS, lang: 'en' as const };
    expect(readSettings({ theme: 'dark', grid: false }, own)).toEqual({ ...own, theme: 'dark', grid: false });
    expect(readSettings({ theme: 'pink', rightWidth: 9, leftColumn: 'icons', lang: 7, extra: 1 }, own)).toEqual({
      ...own,
      leftColumn: 'icons',
    });
    for (const bad of [null, undefined, 5, 'x', [], [1]]) expect(readSettings(bad, own)).toEqual(own);
  });

  it('смена настроек доходит до всех сеансов и до владельца', () => {
    const saved: unknown[] = [];
    const host = new SessionHost(core, DEFAULT_SETTINGS, (patch) => saved.push(patch));
    const [a, b] = [host.open()?.id ?? 0, host.open()?.id ?? 0];
    host.run(a, { t: 'settings.set', patch: { rightColumn: 'closed' } });
    host.run(a, { t: 'edit.swap' });
    expect(host.get(b)?.snapshot.settings.rightColumn).toBe('closed');
    expect(saved).toEqual([{ rightColumn: 'closed' }]);
    // Прочитанное с опозданием получают все, но сменённое за это время остаётся
    host.adopt({ ...DEFAULT_SETTINGS, rightColumn: 'open', theme: 'dark' });
    for (const id of [a, b]) expect(host.get(id)?.snapshot.settings).toMatchObject({ rightColumn: 'closed', theme: 'dark' });
    expect(host.settings.theme).toBe('dark');
    expect(saved).toHaveLength(1);
  });
});
