import { describe, expect, it } from 'vitest';
import type { Problem } from '../../contract';
import { problem } from '../../contract';
import { NORMAL } from '../../dev/fake-core';
import { SCENARIOS } from '../../dev/samples';
import { createStand } from '../../dev/stand';
import type { StandOptions } from '../../dev/stand';
import type { TabId, TabModel } from '../../view';
import { DirectClient } from '../../session';
import type { FocusWish } from '../../view';
import { AppView, TAB_IDS, richText } from '../../view';
import { FakeClock } from './tools';
import { loadWasm } from './wasm';

const core = loadWasm();
/** Порты стенда доставляют микрозадачами. */
const settle = async () => {
  for (let i = 0; i < 20; i += 1) await Promise.resolve();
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
  const read = <T>(store: { subscribe(run: (v: T) => void): () => void }): T => {
    let value: T | undefined;
    store.subscribe((v) => (value = v))();
    return value as T;
  };
  const tab = (id: TabId = 'freq'): TabModel => read(stand.view.model(id));
  stand.view.model('freq').subscribe(() => undefined);
  for (const id of TAB_IDS) tab(id).input.resize(560, 440);
  await live();
  return { ...stand, clock, live, read, tab };
}

describe('вкладка: шесть состояний', () => {
  it('готово: кривая, подписи и показатели', async () => {
    const { tab, read, view } = await open();
    const { status, plot } = tab();
    expect(status).toBe('ready');
    expect(plot?.curves).toHaveLength(1);
    expect(plot?.xTicks.map((t) => t.label)).toContain('0');
    // UC-05, K = 1,0185: |W| = 1 у K чуть больше 1
    const [section] = read(view.indicators).sections;
    expect(section?.columns.map((c) => richText(c.label))).toEqual(['ωс', 'γ', 'ω180', 'Gm']);
    expect(section?.rows[0]?.cells[3]?.text).toBe('20,0\u00a0дБ');
  });

  it('идёт счёт: часть кривой и ход, Esc оставляет готовое', async () => {
    const { tab, view, engine, live } = await open();
    engine.behaviour = { ...NORMAL, parts: 10, pauseAt: 4 };
    view.run('calc.recalc');
    await live(200);
    expect(tab()).toMatchObject({ status: 'computing', progress: { done: 4, total: 10, text: '4 из 10' } });
    const drawn = tab().plot?.sourcePoints;
    expect(drawn).toBeGreaterThan(50);
    view.escape('plot');
    await live();
    expect(tab().status).toBe('partial');
    expect(tab().plot?.sourcePoints).toBe(drawn);
    // Прерванное само снова не считается
    await live(500);
    expect(tab().status).toBe('partial');
    engine.behaviour = NORMAL;
    view.run('calc.recalc');
    await live();
    expect(tab().status).toBe('ready');
  });

  it('устарело: без автопересчёта числа прежние, F9 обновляет', async () => {
    const { tab, view, session, live } = await open();
    view.run('calc.auto');
    session.run({ t: 'letters.set', letter: 'A', text: '4.07396' });
    await live();
    expect(tab()).toMatchObject({ status: 'stale', statusText: 'Устарело' });
    view.run('calc.recalc');
    await live();
    expect(tab().status).toBe('ready');
  });

  it('ошибка: причина на месте диаграммы, прежняя кривая остаётся', async () => {
    const { tab, view, engine, session, live } = await open();
    engine.behaviour = { ...NORMAL, failure: problem('MSG-011') };
    session.run({ t: 'letters.set', letter: 'A', text: '-1' });
    await live();
    expect(tab()).toMatchObject({ status: 'error', problem: { problem: { msg: 'MSG-011' } } });
    expect(tab().plot?.curves).toHaveLength(1);
    engine.behaviour = NORMAL;
    view.run('calc.recalc');
    await live();
    expect(tab().status).toBe('ready');
  });

  it('пусто: долгий расчёт ждёт F9, без букв — подсказка', async () => {
    const { tab, view, live } = await open({ tab: 'minimum' });
    expect(tab('minimum')).toMatchObject({ status: 'empty', onDemand: true });
    view.run('calc.recalc');
    await live();
    expect(tab('minimum').status).toBe('ready');
    const other = await open({ scenario: 'uc-01', tab: 'minimum' });
    expect(other.tab('minimum').problem?.problem.msg).toBe('MSG-006');
  });

  it('ядро упало посреди счёта: готовая часть, MSG-063 и «Повторить»', async () => {
    const { tab, view, engine, live, crash } = await open();
    engine.behaviour = { ...NORMAL, parts: 10, pauseAt: 5 };
    view.run('calc.recalc');
    await live(200);
    crash();
    await live();
    expect(tab()).toMatchObject({
      status: 'error',
      problem: { problem: { msg: 'MSG-063' }, actions: ['calc.recalc'] },
    });
    expect(tab().plot?.sourcePoints).toBeGreaterThan(50);
  });
});

describe('пересчёт', () => {
  it('считаются видимая вкладка и «на виду», остальные ждут показа', async () => {
    const { tab, view, live } = await open();
    expect(tab('process').status).toBe('empty');
    view.selectTab('process');
    await live();
    expect(tab('process').status).toBe('ready');
    view.run('show.keep');
    view.selectTab('freq');
    await live();
    view.send({ t: 'letters.set', letter: 'A', text: '4.07396' });
    await live();
    expect(tab('process').status).toBe('ready');
    expect(tab('process').kept).toBe(true);
  });

  it('ползунок: не чаще раза в 100 мс, вид устаревшим не помечается', async () => {
    const { tab, session, engine, live } = await open();
    let asked = 0;
    engine.onAnswer = (study) => {
      if (study.kind === 'nyquist') asked += 1;
    };
    session.run({ t: 'slider.start', gesture: 1, target: { by: 'letter', letter: 'A' } });
    for (let i = 1; i <= 100; i += 1) {
      session.run({ t: 'slider.move', gesture: 1, text: String(1 + i / 100) });
      await live(10);
      expect(tab().status).toBe('ready');
    }
    expect(asked).toBeGreaterThan(5);
    expect(asked).toBeLessThanOrEqual(11);
    session.run({ t: 'slider.end', gesture: 1 });
    await live(300);
    expect(tab().status).toBe('ready');
  });

  it('медленный вид ждёт отпускания ползунка и сразу помечен вместе с панелью (М-K-136)', async () => {
    const { tab, session, engine, view, live, read } = await open();
    const stale = () => read(view.indicators).sections[0]?.stale;
    engine.behaviour = { ...NORMAL, delay: 200 };
    for (let i = 0; i < 2; i += 1) {
      view.run('calc.recalc');
      await live(300);
    }
    expect([tab().status, stale()]).toEqual(['ready', false]);
    let asked = 0;
    engine.onAnswer = (study) => {
      if (study.kind === 'nyquist') asked += 1;
    };
    session.run({ t: 'slider.start', gesture: 1, target: { by: 'letter', letter: 'A' } });
    for (let i = 1; i <= 30; i += 1) {
      session.run({ t: 'slider.move', gesture: 1, text: String(1 + i / 100) });
      await live(10);
      expect([tab().status, stale()]).toEqual(['stale', true]);
    }
    expect(asked).toBe(0);
    session.run({ t: 'slider.end', gesture: 1 });
    await live(400);
    expect(asked).toBe(1);
    expect([tab().status, stale()]).toEqual(['ready', false]);
  });

  it('один выброс счёта вид до конца жеста не выключает', async () => {
    const { tab, session, engine, view, live } = await open();
    engine.behaviour = { ...NORMAL, delay: 400 };
    view.run('calc.recalc');
    await live(500);
    engine.behaviour = { ...NORMAL, delay: 20 };
    let asked = 0;
    engine.onAnswer = (study) => {
      if (study.kind === 'nyquist') asked += 1;
    };
    session.run({ t: 'slider.start', gesture: 1, target: { by: 'letter', letter: 'A' } });
    for (let i = 1; i <= 50; i += 1) {
      // Посреди жеста — ещё один выброс
      engine.behaviour = { ...NORMAL, delay: i === 20 ? 250 : 20 };
      session.run({ t: 'slider.move', gesture: 1, text: String(1 + i / 100) });
      await live(20);
    }
    expect(asked).toBeGreaterThan(5);
    expect(tab().status).toBe('ready');
    session.run({ t: 'slider.end', gesture: 1 });
    await live(300);
    expect(tab().status).toBe('ready');
  });

  it('ответ отстал от ползунка на 0,3 с — помечен, пришёл новый — пометка снята', async () => {
    const { tab, session, engine, view, live, read } = await open();
    const stale = () => read(view.indicators).sections[0]?.stale;
    engine.behaviour = { ...NORMAL, delay: 1000 };
    session.run({ t: 'slider.start', gesture: 1, target: { by: 'letter', letter: 'A' } });
    session.run({ t: 'slider.move', gesture: 1, text: '2' });
    await live(200);
    expect([tab().status, stale()]).toEqual(['ready', false]);
    await live(200);
    expect([tab().status, stale()]).toEqual(['stale', true]);
    await live(800);
    expect([tab().status, stale()]).toEqual(['ready', false]);
  });

  it('панель помечена, пока ответ не на нынешний запрос: счёт, отказ (FR-QLT-007)', async () => {
    const { tab, session, engine, view, live, read } = await open();
    const stale = () => read(view.indicators).sections[0]?.stale;
    expect(stale()).toBe(false);
    engine.behaviour = { ...NORMAL, delay: 140 };
    session.run({ t: 'letters.set', letter: 'A', text: '3' });
    await live(80);
    expect([tab().status, stale()]).toEqual(['computing', false]);
    // Дольше 0,1 с — числа уже успевают прочесть
    await live(40);
    expect([tab().status, stale()]).toEqual(['computing', true]);
    await live(100);
    expect([tab().status, stale()]).toEqual(['ready', false]);
    engine.behaviour = { ...NORMAL, failure: problem('MSG-013') };
    session.run({ t: 'letters.set', letter: 'A', text: '0' });
    await live();
    expect([tab().status, stale()]).toEqual(['error', true]);
    // Числа те же, что были: без пометки их приняли бы за нынешние
    expect(read(view.indicators).sections[0]?.rows.length).toBeGreaterThan(0);
  });

  it('быстрый счёт пометкой не мелькает; правки подряд срок не продлевают', async () => {
    const { tab, session, engine, view, live, read } = await open();
    const seen: (boolean | undefined)[] = [];
    view.indicators.subscribe((m) => seen.push(m.sections[0]?.stale));
    engine.behaviour = { ...NORMAL, delay: 60 };
    for (let i = 1; i <= 12; i += 1) {
      session.run({ t: 'letters.set', letter: 'A', text: String(i + 1) });
      await live(80);
    }
    // Отпущенный ползунок досчитывает последнее значение — тоже без пометки
    session.run({ t: 'slider.start', gesture: 1, target: { by: 'letter', letter: 'A' } });
    session.run({ t: 'slider.move', gesture: 1, text: '2' });
    await live(20);
    session.run({ t: 'slider.end', gesture: 1 });
    await live(200);
    expect(tab().status).toBe('ready');
    expect(seen).not.toContain(true);
    // Каждая правка отменяет прежний счёт: ответ на экране стареет, хотя счёт быстрый
    for (let i = 1; i <= 6; i += 1) {
      session.run({ t: 'letters.set', letter: 'A', text: String(20 + i) });
      await live(30);
    }
    expect(read(view.indicators).sections[0]?.stale).toBe(true);
    await live(100);
    expect(read(view.indicators).sections[0]?.stale).toBe(false);
  });

  it('другая схема и медленный вид помечены сразу', async () => {
    const { tab, session, engine, view, live, read } = await open();
    const stale = () => read(view.indicators).sections[0]?.stale;
    session.run({ t: 'edit.type', position: 'H', type: 3 });
    await live(20);
    expect([tab().status, stale()]).toEqual(['computing', true]);
    await live(300);
    engine.behaviour = { ...NORMAL, delay: 200 };
    for (let i = 0; i < 2; i += 1) {
      view.run('calc.recalc');
      await live(300);
    }
    expect(stale()).toBe(false);
    session.run({ t: 'letters.set', letter: 'A', text: '3' });
    await live(20);
    expect([tab().status, stale()]).toEqual(['computing', true]);
  });

  it('показанный ответ уже позади следующего: отставание считается заново', async () => {
    const { tab, session, engine, live } = await open();
    engine.behaviour = { ...NORMAL, delay: 600 };
    session.run({ t: 'slider.start', gesture: 1, target: { by: 'letter', letter: 'A' } });
    session.run({ t: 'slider.move', gesture: 1, text: '2' });
    await live(150);
    // Второе значение ждёт в очереди; ползунок стоит, но не отпущен
    session.run({ t: 'slider.move', gesture: 1, text: '3' });
    await live(500);
    expect(tab().status).toBe('ready');
    await live(350);
    expect(tab().status).toBe('stale');
    await live(400);
    expect(tab().status).toBe('ready');
  });

  it('Esc: вкладка отвечает сразу, не дожидаясь ядра', async () => {
    const { tab, view, engine, live } = await open();
    engine.behaviour = { ...NORMAL, delay: 40, parts: 10, pauseAt: 4 };
    view.run('calc.recalc');
    await live(300);
    expect(tab().status).toBe('computing');
    view.run('calc.stop');
    expect(tab().status).toBe('partial');
    expect(tab().progress).toBeUndefined();
    await live(100);
    expect(tab().status).toBe('partial');
  });

  it('семейство: вкладка занята, пока считаются закрепляемые; новое снимает прежнее', async () => {
    const { tab, view, engine, session, live } = await open();
    engine.behaviour = { ...NORMAL, delay: 100 };
    let asked = 0;
    engine.onAnswer = (study) => {
      if (study.kind === 'nyquist') asked += 1;
    };
    const now = session.snapshot.variant.letters.A ?? '';
    // Последняя кривая уже на экране: считаются только остальные
    view.tab.family(['2', '3', '4', '5', '6', '7', now]);
    await live(50);
    expect(tab()).toMatchObject({ status: 'computing', progress: { done: 0, total: 6 } });
    view.tab.family(['2', now]);
    await live(400);
    expect(tab().status).toBe('ready');
    expect(view.tab.pins).toHaveLength(1);
    // Три части прежнего уже шли, три ещё ждали: ждавшие не посчитаны
    expect(asked).toBeLessThanOrEqual(4);
  });

  it('прерванное до первой точки само снова не считается', async () => {
    const { tab, view, engine, session, live } = await open();
    engine.behaviour = { ...NORMAL, delay: 5000 };
    session.run({ t: 'letters.set', letter: 'A', text: '3' });
    await live(50);
    let asked = 0;
    engine.onAnswer = () => (asked += 1);
    view.run('calc.stop');
    await live(100);
    expect(tab().status).toBe('stale');
    // Перерисовка и смена настроек вида — не повод считать
    view.run('show.grid');
    await live(100);
    expect(asked).toBe(0);
  });

  it('отказ при движении возвращает прежнее значение, сообщение — одно', async () => {
    const { session, engine, view, read, live } = await open();
    session.run({ t: 'slider.start', gesture: 1, target: { by: 'letter', letter: 'A' } });
    engine.behaviour = { ...NORMAL, failure: problem('MSG-011') };
    session.run({ t: 'slider.move', gesture: 1, text: '3' });
    await live(300);
    expect(session.snapshot.variant.letters.A).toBe('1.01849');
    expect(read(view.notices).filter((n) => n.text.title === 'Пересчёт не удался')).toHaveLength(1);
  });

  it('другой вариант: ответы и закрепления прежнего не остаются', async () => {
    const { tab, view, live, open: load } = await open();
    view.run('curves.hold');
    expect(tab().plot?.curves).toHaveLength(2);
    load('uc-04');
    await live();
    expect(tab()).toMatchObject({ status: 'ready' });
    expect(tab().plot?.curves).toHaveLength(1);
    expect(tab().legend[0]?.text.map((p) => p.text).join('')).toContain('A = 0');
  });
});

describe('поля', () => {
  it('ошибка называет знак, принятое значение показано с запятой', async () => {
    const { tab, live, session } = await open({ tab: 'process' });
    const field = () => tab('process').settings.find((f) => f.id === 'timeTo');
    expect(field()?.check('1e')).toMatchObject({ ok: false, char: 3 });
    expect(field()?.check('-5')).toMatchObject({ ok: false, problem: { reason: 'notPositive' } });
    field()?.commit('12,50');
    await live();
    expect(session.snapshot.params.timeTo).toBe('12.5');
    expect(field()?.text).toBe('12,5');
  });
});

describe('диаграмма', () => {
  it('колесо держит точку, «Назад» и «Исходный» возвращают область', async () => {
    const { tab, view } = await open();
    const ticks = () => tab().plot?.xTicks.map((t) => t.label);
    const before = ticks();
    tab().input.wheel(280, 220, -5);
    expect(ticks()).not.toEqual(before);
    expect(tab().plot?.zoomed).toBe(true);
    view.press({ code: 'Backspace', mod: false, shift: false, alt: false, repeat: false }, 'plot');
    expect(ticks()).toEqual(before);
  });

  it('щелчок прилипает к кривой, стрелки идут по точкам, Esc снимает', async () => {
    const { tab, view } = await open({ tab: 'process' });
    const curve = tab('process').plot?.curves[0]?.lines[0];
    const [x = 0, y = 0] = [curve?.[200], curve?.[201]];
    tab('process').input.click(x + 5, y, false);
    const first = tab('process').plot?.cursors[0];
    expect(first?.text).toMatch(/^t = [\d,]+\u00a0с {3}y = /);
    tab('process').input.key('right', false);
    expect(tab('process').plot?.cursors[0]?.x).toBeGreaterThan(first?.x ?? Infinity);
    tab('process').input.click(5, 5, false);
    expect(tab('process').plot?.cursors).toEqual([]);
    tab('process').input.click(x, y, false);
    view.escape('plot');
    expect(tab('process').plot?.cursors).toEqual([]);
  });

  it('равный масштаб: единичная окружность — круг', async () => {
    const { tab } = await open({ scenario: 'uc-04' });
    const circle = tab().plot?.guides.find((g) => g.kind === 'unitCircle')?.line;
    const xs = circle?.filter((_, i) => i % 2 === 0) ?? [];
    const ys = circle?.filter((_, i) => i % 2 === 1) ?? [];
    const size = (v: ArrayLike<number>) => Math.max(...Array.from(v)) - Math.min(...Array.from(v));
    expect(size(xs)).toBeCloseTo(size(ys), 2);
  });
});

describe('команды', () => {
  it('у каждой есть подпись на двух языках, сочетания не повторяются', async () => {
    const { view, read } = await open();
    const all = read(view.menu).sections.flatMap((s) => s.groups.flat());
    // Команды вне меню: переход по вкладкам, видам и областям
    const areas = ['focus.scheme', 'focus.properties', 'focus.values', 'focus.next'];
    const hidden = ['tab.next', 'tab.prev', 'view.next', 'view.prev', ...areas];
    expect(all.map((c) => c.id).concat(hidden as never[]).sort()).toEqual([...view.commandIds].sort());
    const keys = Object.values(read(view.commands)).map((c) => c.key).filter(Boolean);
    expect(new Set(keys).size).toBe(keys.length);
    view.run('lang.en');
    const english = Object.values(read(view.commands));
    for (const { id, label } of english) {
      if (id !== 'lang.ru') expect(richText(label), id).not.toMatch(/[а-яё]/i);
    }
    expect(richText(english.find((c) => c.id === 'calc.recalc')?.label ?? [])).toBe('Recalculate');
  });

  it('отмена называет правку: «K в W»', async () => {
    const { view, read, session } = await open();
    session.run({ t: 'edit.param', position: 'W', type: 5, index: 2, text: '0.8' });
    const undo = read(view.menu).sections.flatMap((s) => s.groups.flat()).find((c) => c.id === 'edit.undo');
    expect(richText(undo?.label ?? [])).toBe('Отменить: T1 в W');
  });

  it('рисунок: пока нет figure, F7 честно отвечает отказом', async () => {
    const { view, read, live } = await open();
    view.press({ code: 'F7', mod: false, shift: false, alt: false, repeat: false }, 'plot');
    await live();
    expect(read(view.notices)[0]?.text.text).toContain('ещё не подключён');
  });
});

describe('все образцы', () => {
  it.each(SCENARIOS.map((s) => s.id))('%s: каждый вид открывается на двух языках', async (id) => {
    const { view, live, tab, read } = await open({ scenario: id });
    const problems: Problem[] = [];
    for (const lang of ['lang.ru', 'lang.en'] as const) {
      view.run(lang);
      for (const name of TAB_IDS) {
        view.selectTab(name);
        for (const { id: kind } of tab(name).views) {
          view.selectView(name, kind);
          view.run('calc.recalc');
          await live(60);
          const model = tab(name);
          expect(['ready', 'error', 'empty'], `${name}.${kind}`).toContain(model.status);
          if (model.status === 'error' && model.problem) problems.push(model.problem.problem);
          const text = JSON.stringify([model.table, model.legend, read(view.indicators), read(view.status)]);
          expect(text, `${name}.${kind}`).not.toMatch(/NaN|undefined|Infinity/);
        }
      }
    }
    expect(problems.filter((p) => p.msg === 'MSG-067')).toEqual([]);
  });
});

describe('годограф UC-04 на стенде', () => {
  it('два образца: весь путь и крупно; ответ — на ту сетку, которую спросили', async () => {
    const { view, session, read, live } = await open({ scenario: 'uc-04', tab: 'roots' });
    const seen = () => read(view.indicators).sections[0]?.rows.map((r) => [richText(r.caption), r.cells[0]?.text]);
    view.selectView('roots', 'rootLocus');
    await live();
    expect(seen()).toEqual([['A = 0', '0,36223'], ['A = 0,702', '0,36223']]);
    session.run({ t: 'params.set', patch: { locusA: { from: '0.34', to: '0.38', step: '0.002' } } });
    await live();
    expect(seen()).toEqual([['A = 0,34', '0,36223'], ['A = 0,38', '0,36223']]);
  });
});

describe('команды по имени: действия уведомлений и ошибок', () => {
  it('подпись, клавиша, доступность и запуск — у любой команды, даже вне меню', async () => {
    const { view, read, live, tab } = await open();
    const all = () => read(view.commands);
    expect(Object.keys(all()).sort()).toEqual([...view.commandIds].sort());
    const shown = read(view.menu);
    const inMenu = [...shown.sections.flatMap((s) => s.groups.flat()), ...shown.toolbar.flat()].map((c) => c.id);
    expect(inMenu).not.toContain('view.next');
    expect(all()['view.next']).toMatchObject({ key: 'Ctrl+PgDn', enabled: true });
    expect(richText(all()['view.next'].label)).toBe('Следующий вид');
    const before = tab().activeView;
    all()['view.next'].run();
    expect(tab().activeView).not.toBe(before);
    // Доступность меняется: хранилище сообщает новую
    expect(all()['calc.restart'].enabled).toBe(false);
    view.setCore({ t: 'lost', problem: problem('MSG-063', 'coreDisabled') });
    expect(all()['calc.restart'].enabled).toBe(true);
    await live();
  });
});

describe('защита от правки (R-ui1-13)', () => {
  it('поля звена и букв — только для чтения; настройки вкладки правятся', async () => {
    const { view, session, read, tab } = await open();
    const fields = () => [
      ...(read(view.properties)?.params ?? []),
      ...read(view.values).letters.map((row) => row.field),
    ];
    session.run({ t: 'edit.type', position: 'R', type: 21 });
    read(view.scheme).select('R');
    expect(fields().map((f) => f.kind)).toContain('formula');
    expect(fields().every((f) => !f.readonly && !f.disabled)).toBe(true);
    view.run('scheme.lock');
    expect(fields().length).toBeGreaterThan(1);
    // Кто признака не знает, видит `disabled` и правку не пропустит
    expect(fields().every((f) => f.readonly && f.disabled)).toBe(true);
    expect(tab().settings.length).toBeGreaterThan(0);
    expect(tab().settings.every((f) => !f.readonly && !f.disabled)).toBe(true);
  });

  it('команды, которые правят вариант, недоступны и сами ничего не делают (R-4.3c-28)', async () => {
    const { view, session, read, tab, live } = await open();
    session.run({ t: 'letters.set', letter: 'A', text: '3' });
    session.run({ t: 'letters.set', letter: 'A', text: '9' });
    session.run({ t: 'history.undo' });
    await live();
    const ids = ['edit.undo', 'edit.redo', 'study.family'] as const;
    const enabled = () => ids.map((id) => read(view.commands)[id].enabled);
    expect(enabled()).toEqual([true, true, true]);
    view.run('scheme.lock');
    expect(enabled()).toEqual([false, false, false]);
    for (const id of ids) view.run(id);
    await live();
    expect(session.snapshot.variant.letters.A).toBe('3');
    expect(read(view.dialog)).toBeNull();
    expect(tab().legend.filter((l) => l.held)).toEqual([]);
    view.run('scheme.lock');
    expect(enabled()).toEqual([true, true, true]);
  });
});

describe('фокус по областям (3.2, раздел 6)', () => {
  const press = (view: AppView, code: string, area: Parameters<AppView['press']>[1], more = {}) =>
    view.press({ code, mod: false, shift: false, alt: false, repeat: false, ...more }, area);

  it('Alt+1…3 и Ctrl+F6 — когда есть кому переносить фокус', async () => {
    const { view, read } = await open();
    const keys = () => {
      view.open('keys');
      const dialog = read(view.dialog);
      view.show(null);
      return dialog?.kind === 'keys' ? dialog.list.map((k) => k.key) : [];
    };
    // Компонент ещё не подписан: клавиша свободна, в списке F2 её нет
    expect(press(view, 'Digit3', 'plot', { alt: true })).toBe(false);
    expect(keys()).not.toContain('Alt+3');
    expect(read(view.commands)['focus.next'].enabled).toBe(false);

    const wishes: FocusWish[] = [];
    const off = view.onFocus((wish) => wishes.push(wish));
    expect(keys()).toEqual(expect.arrayContaining(['Alt+1', 'Alt+2', 'Alt+3', 'Ctrl+F6']));
    for (const digit of [1, 2, 3]) expect(press(view, `Digit${digit}`, 'plot', { alt: true })).toBe(true);
    expect(wishes.splice(0)).toEqual(
      ['scheme', 'properties', 'values'].map((area) => ({ areas: [area], lost: false })),
    );
    // По кругу: следующая область — первая, нынешняя — последняя
    press(view, 'F6', 'values', { mod: true });
    press(view, 'F6', 'indicators', { mod: true });
    press(view, 'F6', 'other', { mod: true });
    const rounds = wishes.splice(0).map((w) => [w.areas[0], w.areas.at(-1), w.areas.length]);
    expect(rounds).toEqual([
      ['tabs', 'values', 8],
      ['scheme', 'indicators', 8],
      ['scheme', 'indicators', 8],
    ]);
    // Из открытого диалога фокус не уходит
    view.open('about');
    press(view, 'Digit1', 'dialog', { alt: true });
    expect(wishes).toEqual([]);
    view.show(null);
    off();
    expect(press(view, 'Digit1', 'plot', { alt: true })).toBe(false);
  });

  it('вкладку сменили клавишей с диаграммы: фокус просят вернуть в тело новой', async () => {
    const { view, live } = await open();
    const wishes: FocusWish[] = [];
    view.onFocus((wish) => wishes.push(wish));
    press(view, 'Digit2', 'plot', { mod: true });
    await live(300);
    expect(wishes.splice(0)).toContainEqual({ areas: ['plot', 'table', 'tabs'], lost: true });
    // Вид «Таблица частот» приходит с ответом: просьба повторяется, когда он есть
    view.selectTab('freq');
    view.selectView('freq', 'bode');
    await live(300);
    expect(wishes).toEqual([]);
    press(view, 'PageDown', 'plot', { mod: true });
    const first = wishes.length;
    while (view.tab.view.show !== 'table') press(view, 'PageDown', 'plot', { mod: true });
    await live(300);
    expect(first).toBe(1);
    expect(view.tab.model.value.table).toBeDefined();
    expect(wishes.length).toBeGreaterThan(first);
    // Ответ пришёл: дальше чужой фокус не трогают
    wishes.length = 0;
    view.run('calc.recalc');
    await live(300);
    expect(wishes).toEqual([]);
    // Из поля «Значений» вкладку сменили — поле осталось на месте
    press(view, 'Digit2', 'values', { mod: true });
    await live(300);
    expect(wishes).toEqual([]);
  });

  it('через «Систему»: следующая клавиша возвращает фокус с кнопки вкладки в тело (R-4.3c-27)', async () => {
    const { view, live, read } = await open();
    const wishes: FocusWish[] = [];
    view.onFocus((wish) => wishes.push(wish));
    press(view, 'Digit1', 'plot', { mod: true });
    await live(300);
    // У «Системы» диаграммы нет: фокус — на кнопке вкладки
    expect(wishes[0]).toEqual({ areas: ['plot', 'table', 'tabs'], lost: true });
    wishes.length = 0;
    press(view, 'ControlLeft', 'tabs', { mod: true });
    press(view, 'Digit2', 'tabs', { mod: true });
    // Не потерян, а застрял: уводить надо и с кнопки
    expect(wishes[0]).toEqual({ areas: ['plot', 'table', 'tabs'], lost: false });
    // Ещё раз и дальше — то же
    press(view, 'Digit1', 'plot', { mod: true });
    press(view, 'Digit1', 'tabs', { mod: true });
    wishes.length = 0;
    press(view, 'Digit4', 'tabs', { mod: true });
    expect(wishes[0]?.areas[0]).toBe('plot');
    await live(300);
    // Tab до кнопок вкладок человек дошёл сам: фокус остаётся на них
    press(view, 'Tab', 'plot');
    wishes.length = 0;
    press(view, 'Digit2', 'tabs', { mod: true });
    expect(wishes[0]).toEqual({ areas: ['tabs', 'plot', 'table'], lost: true });
    // И мышью — тоже
    press(view, 'Digit1', 'plot', { mod: true });
    read(view.tabs).items.find((t) => t.id === 'system')?.select();
    wishes.length = 0;
    press(view, 'Digit2', 'tabs', { mod: true });
    expect(wishes[0]?.areas[0]).toBe('tabs');
  });

  it('содержимое пришло с ответом: фокус уводят и с кнопки вкладки, куда он попал сам', async () => {
    const { view, live } = await open();
    const wishes: FocusWish[] = [];
    view.onFocus((wish) => wishes.push(wish));
    press(view, 'Digit3', 'plot', { mod: true });
    expect(view.tab.model.value.table).toBeUndefined();
    expect(wishes.splice(0)).toEqual([{ areas: ['plot', 'table', 'tabs'], lost: true }]);
    await live(300);
    expect(view.tab.model.value.table).toBeDefined();
    expect(wishes).toEqual([{ areas: ['plot', 'table', 'tabs'], lost: true, from: 'tabs' }]);
  });

  it('macOS: Ctrl+1 — область, Cmd+1 — вкладка, Ctrl+Tab — следующая вкладка', async () => {
    const { session, client, clock } = await open();
    const view = new AppView({
      session: new DirectClient(session, () => ({ ok: true, version: 1 })),
      core,
      client,
      clock,
      mac: true,
      version: '0',
    });
    const wishes: FocusWish[] = [];
    view.onFocus((wish) => wishes.push(wish));
    const active = () => {
      let id = '';
      view.tabs.subscribe((m) => (id = m.active))();
      return id;
    };
    // Ctrl+F6 там занято системой: в списке F2 — Cmd+F6, работают оба (R-4.3c-29)
    let key = '';
    view.commands.subscribe((all) => (key = all['focus.next'].key))();
    expect(key).toBe('Cmd+F6');
    for (const own of [{ mod: true }, { ctrl: true }]) press(view, 'F6', 'other', own);
    expect(wishes.splice(0)).toHaveLength(2);
    press(view, 'Digit1', 'other', { ctrl: true });
    expect([wishes.length, active()]).toEqual([1, 'freq']);
    press(view, 'Digit1', 'other', { mod: true });
    expect(active()).toBe('system');
    press(view, 'Tab', 'other', { ctrl: true });
    expect(active()).toBe('roots');
    // Прежний App.svelte сливает Ctrl и Cmd в `mod`: Ctrl+Tab работает и с ним
    press(view, 'Tab', 'other', { mod: true });
    expect(active()).toBe('routh');
  });
});
