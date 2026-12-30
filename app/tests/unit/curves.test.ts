// Вкладки «Корни» и «Частотные» на настоящем ядре: UC-01…UC-04 так, как их видит
// студент, — строки таблиц, показатели, курсор, закрепления.
import { describe, expect, it } from 'vitest';
import type { SyncReply } from '../../contract';
import type { SessionParams, Variant } from '../../session';
import type { TabModel } from '../../view';
import { richText } from '../../view';
import { TABS } from '../../view/studies';
import { UC03, cells, core, open, read } from './real';
import { EXAMPLES } from './schemas';

/** Пример из поставки, как его открывает программа. */
function example(name: string): Variant {
  const answer = core.ask({ kind: 'parseVariant', name }, [], [EXAMPLES.get(name) ?? new Uint8Array()]);
  const reply = (answer.ok ? answer.reply : null) as SyncReply | null;
  if (reply?.kind !== 'parseVariant') throw new Error(`пример ${name} не прочитан`);
  return reply.variant as unknown as Variant;
}

type Page = ReturnType<typeof open>;
const show = async (p: Page, view: string, patch: Partial<SessionParams> = {}) => {
  const tab = p.model('analysis').views.some((v) => v.id === view) ? 'analysis' : p.model('roots').views.some((v) => v.id === view) ? 'roots' : 'freq';
  p.view.selectTab(tab);
  p.view.selectView(tab, view);
  p.model(tab).input.resize(600, 500);
  if (Object.keys(patch).length > 0) p.session.run({ t: 'params.set', patch });
  await p.live();
  return p.model(tab);
};
const letter = async (p: Page, text: string) => {
  p.session.run({ t: 'letters.set', letter: 'A', text });
  await p.live();
};
/** Показатели панели: `ωс` → «0,98544 рад/с», у строки `row`. */
const panel = (p: Page, row = 0) => {
  const [section] = read(p.view.indicators).sections;
  return Object.fromEntries(
    (section?.columns ?? []).map((c, i) => {
      const cell = section?.rows[row]?.cells[i];
      return [c.id, cell?.text ?? cell?.reason];
    }),
  );
};
/** Курсор — на точку первой ветви, где параметр равен `at`. */
const aim = (p: Page, at: number, series?: string) => {
  const { tab } = p.view;
  const data = series ? tab.lines.find((line) => line.id === series)?.data : tab.runner.answer?.data;
  const curve = data?.meta.diagrams[0]?.curves[0];
  const col = (n?: number): number[] => [...(data?.columns[n ?? -1] ?? [])];
  const k = col(curve?.param?.col).indexOf(at);
  tab.plot.point(col(curve?.x)[k] ?? NaN, col(curve?.y)[k] ?? NaN, series);
};
const labels = (m: TabModel) => (m.plot?.labels ?? []).map((l) => richText(l.text));

describe('UC-01', () => {
  it('срез, запас и резонанс — в панели; курсор называет ω', async () => {
    const p = open(example('uc-01.json'), 'freq');
    const bode = await show(p, 'bode');
    expect(bode.status).toBe('ready');
    expect(panel(p)).toMatchObject({
      gainCrossover: '0,98544\u00a0рад/с',
      phaseMargin: '24,8°',
      phaseCrossover: 'Фаза не доходит до −180°.',
    });
    // Щелчок по показателю ставит курсор точно на срез
    read(p.view.indicators).sections[0]?.rows[0]?.cells[0]?.goTo?.();
    expect(p.model('freq').plot?.cursors[0]?.text).toMatch(/^ω = 0,985437\sрад\/с {3}L = /);

    const table = await show(p, 'freqTable');
    expect(cells(table)).toEqual([['0,98544', '0', '\u2212155,24']]);

    p.session.run({ t: 'edit.param', position: 'H', type: 1, index: 0, text: '0' });
    await show(p, 'magnitude');
    expect(panel(p)).toMatchObject({
      resonanceFrequency: '0,54943\u00a0рад/с',
      peakModulus: '4,1378',
      resonancePeak: '2,0689',
    });
  });

  it('отметка запрошенной частоты: ω и координаты', async () => {
    const p = open(example('uc-01.json'), 'freq');
    const marks = { from: '0.4499', to: '0.4499', step: '1' };
    const m = await show(p, 'nyquist', { marks });
    expect(labels(m)).toContain('ω = 0,4499');
    const mark = m.plot?.marks.find((k) => k.kind === 'frequency');
    m.input.click(mark?.x ?? 0, mark?.y ?? 0, false);
    expect(p.model('freq').plot?.cursors[0]?.text).toMatch(/^ω = 0,4499\sрад\/с {3}Re = 2,607\d+ {3}Im = −2,414\d+$/);
  });
});

describe('UC-02', () => {
  it('семейство по ξ: четыре кривые одним действием, показатели — строкой на кривую', async () => {
    const variant = example('uc-02.json');
    const p = open(variant, 'freq');
    await show(p, 'magnitude');
    p.view.open('family');
    const form = read(p.view.dialog);
    if (form?.kind !== 'form') throw new Error('нет формы');
    const set = (id: string, text: string) => {
      const now = read(p.view.dialog);
      if (now?.kind === 'form') now.fields.find((f) => f.id === id)?.commit(text);
    };
    set('from', '0,2');
    set('to', '0,8');
    set('step', '0,2');
    const ready = read(p.view.dialog);
    if (ready?.kind === 'form') ready.ok();
    expect(read(p.view.dialog)).toBeNull();
    await p.live();
    const m = p.model('freq');
    expect(m.legend.map((l) => richText(l.text))).toEqual([
      'A(ω), A = 0,8',
      'A(ω), A = 0,2',
      'A(ω), A = 0,4',
      'A(ω), A = 0,6',
    ]);
    expect(p.session.snapshot.variant.letters.A).toBe('0.8');
    expect(panel(p, 0)).toMatchObject({ resonanceFrequency: expect.stringMatching(/^Резонанса нет/) as string, resonancePeak: '1' });
    expect(panel(p, 1)).toMatchObject({ resonanceFrequency: '0,79931\u00a0рад/с', resonancePeak: '2,5516' });
    // Больше двенадцати кривых — отказ в самой форме
    p.view.open('family');
    set('step', '0,01');
    const refused = read(p.view.dialog);
    if (refused?.kind === 'form') refused.ok();
    const after = read(p.view.dialog);
    expect(after?.kind === 'form' && after.problem?.problem.msg).toBe('MSG-032');
  });

  it('значение, при котором кривой нет, названо; остальные построены', async () => {
    const formula = {
      ...UC03,
      elements: UC03.elements.map((e) => (e.position === 'W' ? { ...e, type: 21, params: [], formula: '1/(A*(p+1))' } : e)),
    };
    const p = open(formula, 'freq');
    await show(p, 'bode');
    p.view.tab.family(['-1', '0', '1', '2']);
    await p.live();
    expect(p.model('freq').legend).toHaveLength(6);
    expect(read(p.view.notices).map((n) => n.text.title)).toEqual([expect.stringMatching(/^A = 0: /)]);
  });

  it('новое семейство отменяет прежнее; исходная область видит закреплённые', async () => {
    const p = open(example('uc-02.json'), 'freq');
    await show(p, 'magnitude');
    p.view.tab.family(['0.3', '0.35', '0.4', '0.45', '0.5']);
    p.view.tab.family(['0.2', '0.8']);
    await p.live();
    const m = p.model('freq');
    expect(m.status).toBe('ready');
    expect(m.legend.map((l) => richText(l.text))).toEqual(['A(ω), A = 0,8', 'A(ω), A = 0,2']);
    // Пик закреплённой — 10,7: он в поле, хотя у текущей наибольшее — 4,2
    expect(Math.min(...(m.plot?.curves[1]?.lines[0] ?? []).filter((_, i) => i % 2 === 1))).toBeGreaterThanOrEqual(0);
  });

  it('без A в звеньях семейства нет, у годографа команда недоступна', async () => {
    const p = open(example('uc-01.json'), 'freq');
    await show(p, 'bode');
    p.view.open('family');
    expect(read(p.view.dialog)).toBeNull();
    expect(read(p.view.notices)[0]?.text.title).toBe('Семейство строится по букве A');
    const q = open(UC03, 'roots');
    await show(q, 'rootLocus');
    const items = read(q.view.menu).sections.flatMap((m) => m.groups.flat());
    expect(items.find((i) => i.id === 'study.family')?.enabled).toBe(false);
  });
});

describe('UC-03', () => {
  it('Re W(jω₁) по отметке; годограф и таблица корней', async () => {
    const p = open(example('uc-03a.json'), 'freq');
    const m = await show(p, 'nyquist', { marks: { from: '2.6801', to: '2.6801', step: '1' } });
    const mark = m.plot?.marks.find((k) => k.kind === 'frequency');
    m.input.click(mark?.x ?? 0, mark?.y ?? 0, false);
    // Курсор стоит на ближайшей точке: это сама отметка или ω180 рядом с ней
    expect(p.model('freq').plot?.cursors[0]?.text).toMatch(/ω = 2,6801\d*\sрад\/с {3}Re = −0,09818/);
    expect(panel(p)).toMatchObject({ phaseCrossover: '2,6801\u00a0рад/с' });

    const locus = await show(p, 'rootLocus', { locusA: { from: '0', to: '12', step: '1' } });
    expect(locus.plot?.curves).toHaveLength(3);
    expect(locus.notes.join()).toContain('Aкр = 10,1849, ω = 2,68014 рад/с: корни уходят вправо; дальше система неустойчива.');
    expect(panel(p)).toMatchObject({ criticalA: '10,185', criticalFrequency: '2,6801\u00a0рад/с' });
    // У A = 0 все корни вещественные: затухания нет, а не «ноль»
    aim(p, 0);
    expect(panel(p).damping).toBe('Все левые корни вещественные: периода у затухания нет.');
    expect(labels(locus)).toContain('A = 10,185');

    await letter(p, '10.1849');
    const table = await show(p, 'rootTable');
    const all = cells(table);
    expect(all[0]?.[0]).toBe('Знаменатель');
    expect(all[1]?.slice(0, 4)).toEqual(['3', '0,31602', expect.stringMatching(/e−\d|^−?0,0000|^\d/), '2,6801']);
    expect(all[5]?.[0]).toBe('Числитель');
    // Подсказка — число со всеми цифрами
    expect(table.table?.rows[1]?.cells[1]?.hint).toContain('0,316017');
  });

  it('схема без букв: на годографе один набор корней', async () => {
    const p = open(example('uc-01.json'), 'roots');
    const m = await show(p, 'rootLocus');
    expect(m.status).toBe('ready');
    expect(m.plot?.marks.filter((k) => k.kind === 'root')).toHaveLength(2);
  });
});

describe('UC-04', () => {
  it('запасы по запаздыванию; закреплённые кривые и дуга запаса', async () => {
    const p = open(example('uc-04.json'), 'freq');
    await letter(p, '0');
    const marks = { from: '0.27857', to: '1.6714', step: '0.27857' };
    await show(p, 'nyquist', { marks, marginArc: true });
    const margins = [panel(p).phaseMargin];
    for (const tau of ['0.1755', '0.3510', '0.5265', '0.7020']) {
      p.view.run('curves.hold');
      await letter(p, tau);
      margins.push(panel(p).phaseMargin);
    }
    expect(margins).toEqual(['34,7°', '17,9°', '1,1°', '\u221215,7°', '\u221232,5°']);
    const m = p.model('freq');
    expect(m.plot?.curves).toHaveLength(5);
    const guides = m.plot?.guides.map((g) => g.kind).filter((kind) => kind !== 'leader');
    expect(guides).toEqual(['criticalPoint', 'unitCircle', 'marginArc']);
    // Сетка частот — на каждой кривой, подпись частоты — одна на всех
    expect(m.plot?.marks.filter((k) => k.kind === 'frequency')).toHaveLength(30);
    expect(labels(m).filter((text) => text === 'ω = 0,8357')).toHaveLength(1);
    // Запаздывание точное: о дроби Паде говорить нечего
    expect(m.notes.join()).not.toContain('Паде');
    p.session.run({ t: 'params.set', patch: { mode: 'compat11', pade: 2 } });
    await letter(p, '0.3510');
    expect(p.model('freq').notes.join()).toContain('дробью Паде порядка 2');
    p.view.run('curves.clear');
    expect(p.model('freq').plot?.curves).toHaveLength(1);
  });

  it('ползунок тянут — подписаны только срез, ω180 и «−1», отпустили — вся сетка частот', async () => {
    const p = open(example('uc-04.json'), 'freq');
    await letter(p, '0.1755');
    await show(p, 'nyquist', { marks: { from: '0.27857', to: '1.6714', step: '0.27857' } });
    const full = labels(p.model('freq'));
    // Узел 1,671 совпал со срезом 1,6714
    expect(full).toHaveLength(8);
    p.slider().toggle();
    p.slider().start();
    expect(labels(p.model('freq'))).toHaveLength(3);
    expect(p.model('freq').notes.join()).not.toContain('Не поместилось');
    p.slider().end();
    await p.live();
    expect(labels(p.model('freq'))).toEqual(full);
  });

  it('подписи не вошли — сказано сколько', async () => {
    const p = open(example('uc-04.json'), 'freq');
    const marks = { from: '0.02', to: '2', step: '0.02' };
    const m = await show(p, 'nyquist', { marks });
    // Точка и запятая разной высоты: на другом языке может войти другое число
    const lost = ({ plot }: TabModel) => (plot?.missed ?? []).reduce((n, one) => n + (one.count ?? 1), 0);
    expect(lost(m)).toBeGreaterThan(50);
    expect(m.notes).toContain(`Не поместилось подписей: ${lost(m)}.`);
    p.view.run('lang.en');
    const en = p.model('freq');
    expect(en.notes).toContain(`Labels that did not fit: ${lost(en)}.`);
  });

  it('ползунок τ: видимое пересчитано, запасы следуют', async () => {
    const p = open(example('uc-04.json'), 'freq');
    await show(p, 'bode');
    p.slider().toggle();
    p.slider().start();
    p.slider().move(0);
    await p.live();
    const before = panel(p).phaseMargin;
    p.slider().move(200);
    await p.live();
    expect(p.model('freq').status).toBe('ready');
    p.slider().end();
    await p.live();
    // Отрезок по умолчанию — от половины до полутора значений
    expect(p.model('freq').subject).toBe('A = 0,2632');
    expect(panel(p).phaseMargin).not.toBe(before);
    expect(read(p.view.notices)).toEqual([]);
  });
});

describe('чего на кривой нет', () => {
  const formula = (text: string): Variant => ({
    ...UC03,
    letters: {},
    elements: UC03.elements.map((e) => {
      if (e.position === 'W') return { ...e, type: 21, params: [], formula: text };
      return e.position === 'R' ? { ...e, type: 1, params: ['1'] } : e;
    }),
  });

  it('неопределённый участок: линия рвётся, рядом — слово, над графиком — границы', async () => {
    const p = open(formula('1/(p^2+0.1*p+1)^30'), 'freq');
    const m = await show(p, 'bode');
    expect(m.plot?.curves[0]?.lines.length).toBe(2);
    expect(labels(m)).toContain('не определено');
    expect(m.notes.join(' ')).toMatch(/При ω от 0,9\d+ до 1,1\d+ рад\/с значение не определено/);
  });

  it('полюс и нуль на оси частот названы; у курсора видна недостоверность', async () => {
    const p = open(formula('(p^2+4)/((p^2+1)*(p+1))'), 'freq');
    const m = await show(p, 'bode');
    expect(m.plot?.curves[0]?.lines.length).toBe(3);
    expect(labels(m)).toEqual(expect.arrayContaining(['полюс', 'нулевой модуль']));
    const table = await show(p, 'rootTable', { rootsOf: 'openH' });
    expect(table.status).toBe('ready');
    const doubt = open(formula('1/(p+1)^4'), 'roots');
    const roots = await show(doubt, 'rootTable', { rootsOf: 'openH' });
    expect(cells(roots)[1]?.[2]).toMatch(/^−1\u00a0\?$/);
    expect(roots.notes.join()).toContain('точность корня снижена');
  });

  it('все виды анализа частот и корней считаются', async () => {
    const p = open(example('uc-03a.json'), 'analysis');
    for (const view of ['poleZero', 'rootLocusK', 'nichols', 'closedBode', 'sensitivity']) {
      const m = await show(p, view);
      expect(m.status, view).toBe('ready');
      expect(m.plot?.curves.length, view).toBeGreaterThan(0);
    }
    expect(panel(p).sensitivityPeak).toMatch(/^\d/);
    const map = await show(p, 'poleZero');
    expect(map.notes).toContain('Полюсы разомкнутой: 3 (слева 3, на оси 0, справа 0).');
    const nichols = await show(p, 'nichols');
    expect(nichols.plot?.guides.filter((g) => g.kind === 'criticalPoint')).toHaveLength(1);
  });
});

describe('что именно просит каждый вид', () => {
  /** Запрос вида при этих параметрах сеанса. */
  const study = (view: string, params: Partial<SessionParams>) => {
    const { snapshot } = open(UC03, 'freq').session;
    const spec = TABS.flatMap((tab) => tab.views).find((v) => v.id === view);
    return spec?.study({ ...snapshot.params, ...params }, snapshot.variant);
  };

  it('точка размыкания: у Николса, S и T — от ЛАЧХ, у карты и годографа по K — от Найквиста', () => {
    const points = { openNyquist: 'h', openBode: 'x', openSystem: 'h' } as const;
    for (const view of ['bode', 'freqTable', 'nichols', 'sensitivity']) {
      expect(study(view, points), view).toMatchObject({ open: 'x' });
      expect(study(view, { ...points, openNyquist: 'x', openBode: 'h' }), view).toMatchObject({ open: 'h' });
    }
    for (const view of ['nyquist', 'poleZero', 'rootLocusK']) {
      expect(study(view, points), view).toMatchObject({ open: 'h' });
      expect(study(view, { ...points, openNyquist: 'x', openBode: 'h' }), view).toMatchObject({ open: 'x' });
    }
  });

  it('окно ЛАЧХ: четыре декады до 10ˢ (FR-FRQ-014), и подпись говорит то же', () => {
    const window = (bodeShift: SessionParams['bodeShift']) => study('bode', { bodeShift });
    expect(window('1')).toMatchObject({ decades: { from: -3, to: 1 } });
    expect(window('2')).toMatchObject({ decades: { from: -2, to: 2 } });
    expect(window('3')).toMatchObject({ decades: { from: -1, to: 3 } });
    expect(window('auto')).not.toHaveProperty('decades');
    const p = open(UC03, 'freq');
    p.view.selectView('freq', 'bode');
    const field = p.model('freq').settings.find((f) => f.id === 'bodeShift');
    expect(field?.choices?.map((c) => c.label)).toEqual(['авто', '0,001…10', '0,01…100', '0,1…1000']);
  });

  it('окно на экране — то, что выбрано', async () => {
    const p = open(UC03, 'freq');
    const m = await show(p, 'bode', { bodeShift: '1' });
    const labels = m.plot?.xTicks.map((t) => t.label).filter(Boolean);
    expect([labels?.[0], labels?.at(-1)]).toEqual(['0,001', '10']);
  });
});

describe('подпись закреплённой кривой называет отличия', () => {
  const legend = (p: Page, tab: 'freq' | 'roots' = 'freq') => p.model(tab).legend.map((l) => richText(l.text));

  it('точка размыкания, режим и Паде, параметр звена', async () => {
    const p = open(example('uc-04.json'), 'freq');
    await letter(p, '0.702');
    await show(p, 'nyquist');
    p.view.run('curves.hold');
    // Пока ничего не изменено, кроме букв, отличий нет
    expect(legend(p)[1]).toBe('Wраз(jω), A = 0,702');
    p.session.run({ t: 'params.set', patch: { mode: 'compat11', pade: 2 } });
    await p.live();
    expect(legend(p)[1]).toBe('Wраз(jω), A = 0,702, точное запаздывание');
    p.view.run('curves.hold');
    p.session.run({ t: 'params.set', patch: { mode: 'main', pade: 4 } });
    p.session.run({ t: 'edit.param', position: 'R', type: 3, index: 0, text: '2' });
    p.session.run({ t: 'params.set', patch: { openNyquist: 'x' } });
    await p.live();
    const [, first, second] = legend(p);
    expect(first).toBe('Wраз(jω), A = 0,702, R: K = 4,07396, точка h');
    expect(second).toBe('Wраз(jω), A = 0,702, R: K = 4,07396, точка h, метод 1.1, Паде 2');
    // В панели — те же слова: три строки «A = 0,702» больше не сливаются
    const rows = read(p.view.indicators).sections[0]?.rows.map((r) => richText(r.caption));
    expect(rows).toEqual([
      'A = 0,702',
      'A = 0,702, R: K = 4,07396, точка h',
      'A = 0,702, R: K = 4,07396, точка h, метод 1.1, Паде 2',
    ]);
    // Вернули всё как было — отличий снова нет
    p.session.run({ t: 'edit.param', position: 'R', type: 3, index: 0, text: '4.07396' });
    p.session.run({ t: 'params.set', patch: { openNyquist: 'h' } });
    await p.live();
    expect(legend(p)[1]).toBe('Wраз(jω), A = 0,702');
  });

  it('другой тип звена, много отличий и другой порядок', async () => {
    const p = open(UC03, 'freq');
    await show(p, 'bode');
    p.view.run('curves.hold');
    p.session.run({ t: 'edit.type', position: 'R', type: 1 });
    p.session.run({ t: 'edit.param', position: 'R', type: 1, index: 0, text: '1' });
    await p.live();
    expect(legend(p)[2]).toContain('A = 1, R: тип 10');
    for (const [index, text] of [[1, '0.1'], [2, '0.5'], [3, '0.2']] as const) {
      p.session.run({ t: 'edit.param', position: 'W', type: 5, index, text });
    }
    await p.live();
    expect(legend(p)[2]).toContain('A = 1, прежняя схема 1');
    // Вторая, тоже далёкая схема — под своим номером: числа у них разные
    p.view.run('curves.hold');
    for (const [index, text] of [[1, '0.3'], [2, '0.9'], [3, '0.7']] as const) {
      p.session.run({ t: 'edit.param', position: 'W', type: 5, index, text });
    }
    p.session.run({ t: 'edit.param', position: 'R', type: 1, index: 0, text: '2' });
    await p.live();
    const held = legend(p).filter((text) => text.includes('прежняя схема'));
    expect(new Set(held.map((text) => /прежняя схема \d/.exec(text)?.[0]))).toEqual(
      new Set(['прежняя схема 1', 'прежняя схема 2']),
    );
  });

  it('формула звена и дробь Паде у корней названы', async () => {
    const p = open(UC03, 'freq');
    p.session.run({ t: 'edit.type', position: 'R', type: 21 });
    p.session.run({ t: 'edit.formula', position: 'R', text: '1/(1.17*p+1)' });
    await show(p, 'nyquist');
    p.view.run('curves.hold');
    p.session.run({ t: 'edit.formula', position: 'R', text: '1/(2*p+1)' });
    await p.live();
    expect(legend(p)[1]).toMatch(/A = 1, R: .*формула/);
    // Корни запаздывание видят только дробью Паде: её порядок — отличие
    const q = open(example('uc-04.json'), 'roots');
    await show(q, 'rootLocus', { locusA: { from: '0', to: '1', step: '0.1' }, pade: 6 });
    q.view.run('curves.hold');
    q.session.run({ t: 'params.set', patch: { pade: 4 } });
    await q.live();
    expect(legend(q, 'roots').at(-1)).toContain('Паде 6');
    // А частотным видам в основном режиме она не нужна
    await show(q, 'nyquist');
    q.view.run('curves.hold');
    q.session.run({ t: 'params.set', patch: { pade: 2 } });
    await q.live();
    expect(legend(q)[1]).not.toContain('Паде');
  });

  it('годограф: диапазон A в подписи, своё A у каждой строки показателей', async () => {
    const p = open(UC03, 'roots');
    await show(p, 'rootLocus', { locusA: { from: '0', to: '10', step: '1' } });
    p.view.run('curves.hold');
    p.session.run({ t: 'params.set', patch: { locusA: { from: '0', to: '4', step: '0.5' } } });
    await p.live();
    // При снимках ветви одной серии — одного цвета, и запись у них одна (R-4.6-1)
    expect(legend(p, 'roots')).toEqual(['ветви', 'ветви — A = 0…10, шаг 1']);
    const rows = read(p.view.indicators).sections[0]?.rows.map((r) => richText(r.caption));
    expect(rows).toEqual(['A = 1', 'A = 0…10, шаг 1 — A = 1']);
  });

  it('показатели годографа — при нынешнем A, у выбранной точки — при её', async () => {
    const p = open(UC03, 'roots');
    await letter(p, '1.018');
    const locusA = { from: '0', to: '12', step: '1' };
    const row = (n = 0) => {
      const it = read(p.view.indicators).sections[0]?.rows[n];
      return [it && richText(it.caption), panel(p, n).stabilityDegree, panel(p, n).rightRoots];
    };
    /** Те же числа у таблицы корней при этом A. */
    const table = async (a: string) => {
      const q = open(UC03, 'roots');
      await letter(q, a);
      await show(q, 'rootTable');
      return [panel(q).stabilityDegree, panel(q).rightRoots];
    };
    await show(p, 'rootLocus', { locusA });
    // 1,018 — не узел сетки; η сверена с mpmath: 0,78720, а у A = 0,1 — 1,0564
    expect(row()[1]).toMatch(/^0,787/);
    expect(row()).toEqual(['A = 1,018', ...(await table('1.018'))]);
    for (const a of [4, 11]) {
      aim(p, a);
      expect(p.model('roots').plot?.cursors[0]?.text).toContain(`A = ${a}`);
      expect(row(), `${a}`).toEqual([`A = ${a}`, ...(await table(String(a)))]);
      // Kкр — у всего годографа
      expect(panel(p).criticalA).toBe('10,185');
    }
    // Сетку сменили, узла 11 больше нет: курсор — на ближайшем, числа — его же
    p.session.run({ t: 'params.set', patch: { locusA: { from: '0', to: '12', step: '3' } } });
    await p.live();
    const under = /A = (\d+)/.exec(p.model('roots').plot?.cursors[0]?.text ?? '')?.[1] ?? '';
    expect(['9', '12']).toContain(under);
    expect(row()).toEqual([`A = ${under}`, ...(await table(under))]);
    p.session.run({ t: 'params.set', patch: { locusA } });
    await p.live();
    p.view.tab.plot.clearCursor();
    expect(row()[0]).toBe('A = 1,018');
    // Вне диапазона: показатели есть, отметки нет
    const current = () => p.model('roots').plot?.marks.filter((m) => m.current).length;
    expect(current()).toBe(3);
    await letter(p, '30');
    expect(row()).toEqual(['A = 30', ...(await table('30'))]);
    expect(current()).toBe(0);

    // Снимок — при своём A, и точка на его ветви меняет только его строку
    await letter(p, '2');
    p.view.run('curves.hold');
    await letter(p, '1.018');
    await p.live();
    const before = row();
    const own = row(1);
    expect(own.slice(1)).toEqual(await table('2'));
    aim(p, 7, 'pin-1');
    expect(row()).toEqual(before);
    expect(row(1)[0]).toMatch(/A = 7$/);
    expect(row(1).slice(1)).toEqual(await table('7'));
  });

  it('годограф по K: показатели при K = 1, у точки — при её K', async () => {
    const p = open(UC03, 'analysis');
    await show(p, 'rootLocusK');
    const caption = () => {
      const it = read(p.view.indicators).sections[0]?.rows[0];
      return it && richText(it.caption);
    };
    const before = panel(p);
    expect(before.rightRoots).toBe('0');
    expect(caption()).not.toContain('K =');
    aim(p, 1000);
    expect(caption()).toContain('K = 1000');
    expect(panel(p).rightRoots).toBe('2');
    aim(p, 1);
    expect(panel(p)).toEqual(before);
  });

  it('корни при K = 1 и нынешнем A — залитые точки, и в легенде рисунка они названы (R-bug010-7)', async () => {
    const p = open(UC03, 'analysis');
    // W = 2·(0,5p + 1)·(0,2p + 1)/(p·(p + 1)·(2p + 1)): нули у объекта есть
    p.session.run({ t: 'edit.type', position: 'W', type: 21 });
    p.session.run({ t: 'edit.formula', position: 'W', text: 'A*(0.5*p+1)*(0.2*p+1)/(p*(p+1)*(2*p+1))' });
    const names = () => p.view.tab.paperLegend.map(({ text, mark }) => [mark, richText(text)]);
    const signs = (tab: 'roots' | 'analysis') => {
      const marks = p.model(tab).plot?.marks ?? [];
      return { filled: marks.filter((m) => m.current).map((m) => m.kind), zeros: marks.filter((m) => m.kind === 'zero') };
    };
    await letter(p, '1.5');
    await show(p, 'rootLocusK');
    expect(new Set(signs('analysis').filled)).toEqual(new Set(['root']));
    expect(signs('analysis').zeros).toHaveLength(2);
    expect(names()).toContainEqual(['zero', 'нули']);
    expect(names()).toContainEqual(['current', 'корни при нынешних значениях']);
    p.view.run('lang.en');
    expect(names()).toContainEqual(['current', 'roots at the current values']);
    p.view.run('lang.ru');
    await show(p, 'rootLocus', { locusA: { from: '0', to: '3', step: '0.1' } });
    expect(signs('roots').filled).toEqual(['root', 'root', 'root', 'root']);
    expect(names()).toContainEqual(['current', 'корни при нынешних значениях']);
  });

  it('схему изменили, пока семейство считалось: снимки — от прежней схемы, и это названо', async () => {
    const p = open(example('uc-02.json'), 'freq');
    await show(p, 'magnitude');
    p.view.tab.family(['0.2', '0.4', '0.6', '0.8']);
    p.session.run({ t: 'edit.param', position: 'W', type: 9, index: 0, text: '1' });
    await p.live();
    // Семейство — варианты системы: правка текущего их не касается
    expect(p.model('freq').status).toBe('ready');
    expect(legend(p).slice(1).map((text) => /A = 0,\d.*$/.exec(text)?.[0])).toEqual(
      ['0,2', '0,4', '0,6'].map((a) => `A = ${a}, W: K = 4,2`),
    );
    expect(read(p.view.notices)).toEqual([]);
  });

  it('пока семейство считается, вкладка занята', async () => {
    const p = open(example('uc-02.json'), 'freq');
    await show(p, 'magnitude');
    p.view.tab.family(['0.2', '0.4', '0.6', '0.8']);
    // Кривая при A = 0,2 уже на экране: её ответ снимку подходит, второй раз она не считается
    expect(p.model('freq')).toMatchObject({ status: 'computing', progress: { done: 1, total: 3 } });
    expect(p.view.tab.busy).toBe(true);
    await p.live();
    expect(p.view.tab.busy).toBe(false);
    // Закрепление помнит свой запрос, а не нынешний
    expect(p.view.tab.pins.map((pin) => pin.request.system.letters.A)).toEqual(['0.2', '0.4', '0.6']);
    // Каждая закреплённая кривая — от своего ξ: M сверена с формулой UC-02
    const m = (row: number) => panel(p, row).resonancePeak;
    expect([m(1), m(2), m(3)]).toEqual(['2,5516', '1,3639', '1,0417']);
  });
});

describe('диаграмма', () => {
  it('курсор держит частоту, а не номер точки', async () => {
    const p = open(example('uc-04.json'), 'freq');
    await letter(p, '0');
    await show(p, 'nyquist');
    read(p.view.indicators).sections[0]?.rows[0]?.cells[0]?.goTo?.();
    const omega = () => /ω = ([\d,]+)/.exec(p.model('freq').plot?.cursors[0]?.text ?? '')?.[1];
    expect(omega()).toBe('1,6714');
    for (const tau of ['0.1', '0.351', '0.702', '0']) {
      await letter(p, tau);
      expect(omega(), tau).toBe('1,6714');
    }
  });

  it('фаза ЛАЧХ с запаздыванием: поле пять клеток, вся — колесом; частоты на месте', async () => {
    const p = open(example('uc-04.json'), 'freq');
    await letter(p, '0.702');
    const m = await show(p, 'bode');
    const phase = () => p.model('freq').plot?.yTicks[1]?.map((t) => t.label).filter(Boolean) ?? [];
    expect([phase()[0], phase().at(-1)]).toEqual(['\u2212450', '0']);
    expect(m.notes.join()).toContain('показана часть');
    const left = m.plot?.xTicks[0]?.at;
    m.input.wheel(300, 0, 8);
    expect(p.model('freq').plot?.zoomed).toBe(true);
    expect(p.model('freq').plot?.xTicks[0]?.at).toBe(left);
    expect(Number(phase()[0]?.replace('\u2212', '-').replace(/\s/g, ''))).toBeLessThan(-1500);
    // «Выбор области»: уровень и фаза, частоты задаёт настройка
    p.view.open('limits');
    const form = read(p.view.dialog);
    expect(form?.kind === 'form' && form.fields.map((f) => f.id)).toEqual(['ymin', 'ymax', 'ymin2', 'ymax2']);
  });
});
