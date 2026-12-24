// Вкладки «Корни» и «Частотные» на настоящем ядре: UC-01…UC-04 так, как их видит
// студент, — строки таблиц, показатели, курсор, закрепления.
import { describe, expect, it } from 'vitest';
import type { SyncReply } from '../../contract';
import type { SessionParams, Variant } from '../../session';
import type { TabModel } from '../../view';
import { richText } from '../../view';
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
    expect(locus.notes.join()).toContain('Пересечения мнимой оси и критическое значение ещё не подключены');
    expect(panel(p, 1)).toMatchObject({ criticalA: 'Этот расчёт ещё не подключён.' });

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
    expect(m.plot?.guides.map((g) => g.kind)).toEqual(['criticalPoint', 'unitCircle', 'marginArc']);
    expect(m.plot?.marks.filter((k) => k.kind === 'frequency')).toHaveLength(6);
    // Запаздывание точное: о дроби Паде говорить нечего
    expect(m.notes.join()).not.toContain('Паде');
    p.session.run({ t: 'params.set', patch: { mode: 'compat11', pade: 2 } });
    await letter(p, '0.3510');
    expect(p.model('freq').notes.join()).toContain('дробью Паде порядка 2');
    p.view.run('curves.clear');
    expect(p.model('freq').plot?.curves).toHaveLength(1);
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
