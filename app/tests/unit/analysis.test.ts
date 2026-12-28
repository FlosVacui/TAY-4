import katex from 'katex';
import { describe, expect, it } from 'vitest';
import type { Variant } from '../../session';
import { DEFAULT_VARIANT } from '../../session';
import { richText } from '../../view';
import { UC03, cells, open as start, read } from './real';

/** UC-07 и UC-08: реле, порядок N → R → W, τ — буква A. */
const UC08: Variant = {
  ...DEFAULT_VARIANT,
  order: 'N',
  letters: { A: '2.15' },
  elements: DEFAULT_VARIANT.elements.map((e) => {
    const own: Record<string, [number, string[]]> = {
      W: [5, ['15', '0', '2.2', '1.5']],
      R: [3, ['1', 'A']],
      N: [2, ['2.1', '1.8', '1.8', '0']],
      f: [4, ['10', '9']],
    };
    const [type, params] = own[e.position] ?? [];
    return type && params ? { ...e, type, params } : e;
  }),
};

function open(variant: Variant, view: string) {
  const p = start(variant, 'analysis');
  p.session.run({ t: 'params.set', patch: { timeTo: '50' } });
  p.view.selectView('analysis', view);
  // Размер — у каждого вида свой
  p.model().input.resize(640, 480);
  const table = () => {
    const [section] = read(p.view.indicators).sections;
    const names = section?.columns.map((c) => richText(c.label)) ?? [];
    return (section?.rows ?? []).map((row) => ({
      name: richText(row.caption),
      ...Object.fromEntries(row.cells.map((c, i) => [names[i], c.text ?? c.reason])),
      cells: row.cells,
    }));
  };
  return { ...p, table };
}

describe('«Анализ» на настоящем ядре', () => {
  it('UC-08: решения названы устойчивостью, рядом — процесс', async () => {
    const p = open(UC08, 'harmonic');
    await p.live();
    expect(p.model().status).toBe('ready');
    const [low, high, own] = p.table();
    expect(low).toMatchObject({ name: 'неустойчивое', a: '1,9703', ωа: '0,90794\u00a0рад/с' });
    expect(high).toMatchObject({ name: 'устойчивое', a: '4,4252', ay: '4,4252' });
    expect(own?.name).toBe('процесс');
    expect(own).toMatchObject({ ay: expect.stringMatching(/^4,4/) });
    // Число ведёт к отметке: курсор встаёт на решение
    high?.cells[0]?.goTo?.();
    expect(p.model().plot?.cursors[0]?.text).toMatch(/Re/);
    const notes = p.model().notes.join('\n');
    expect(notes).toMatch(/Метод против процесса: амплитуда y — −0,\d+ %, частота — 0,\d+ %/);
    expect(notes).toMatch(/Метод считает при f = 0\. Процесс — с воздействиями схемы, 0…50 с/);
    expect(p.model().legend.map((l) => richText(l.text))).toEqual(['Wраз(jω)', '−1/N(a)']);
  });

  it('число процесса — то же, что на вкладке «Процесс»', async () => {
    const p = open(UC08, 'harmonic');
    await p.live();
    const { ay } = p.table()[2] as unknown as { ay: string };
    p.view.selectTab('process');
    await p.live();
    const [section] = read(p.view.indicators).sections;
    const at = section?.columns.findIndex((c) => c.id === 'cycleAmplitude') ?? -1;
    expect(section?.rows[0]?.cells[at]?.text).toBe(ay);
  });

  it('окно процесса — с вкладки «Процесс»', async () => {
    const p = open(UC08, 'harmonic');
    p.session.run({ t: 'params.set', patch: { timeTo: '80' } });
    await p.live();
    expect(p.model().notes.join(' ')).toContain('Процесс — с воздействиями схемы, 0…80 с');
  });

  it('область свою букву меняет сама: её значение и число знаков ответа не старят', async () => {
    const p = open(UC08, 'cycleRegion');
    p.session.run({ t: 'params.set', patch: { cycleBy: 'A', cycleFrom: '0.1', cycleTo: '1' } });
    p.view.recalc();
    await p.live();
    const before = cells(p.model());
    p.session.run({ t: 'letters.set', letter: 'A', text: '3' });
    p.session.run({ t: 'letters.set', letter: 'C', text: '0.5' });
    p.session.run({ t: 'params.set', patch: { digits: 7, step: '0.05' } });
    await p.live();
    expect(p.model().status).toBe('ready');
    expect(cells(p.model())).toEqual(before);
    p.session.run({ t: 'params.set', patch: { cycleTo: '2' } });
    await p.live();
    expect(p.model().status).toBe('stale');
    // Усиление меняет схему с нынешней A: там буква важна
    p.session.run({ t: 'params.set', patch: { cycleBy: 'K', cycleFrom: '0.5', cycleTo: '1' } });
    p.view.recalc();
    await p.live();
    expect(p.model().notes.join(' ')).toMatch(/начинаются при усилении \d,\d+ от нынешнего|найдены, — \d,\d+ от нынешнего|не определено/);
    p.session.run({ t: 'letters.set', letter: 'A', text: '2' });
    await p.live();
    expect(p.model().status).toBe('stale');
  });

  it('область по τ: оба расчёта, границы числом; ниже — «нет» с отрезком', async () => {
    const p = open(UC08, 'cycleRegion');
    p.session.run({ t: 'params.set', patch: { cycleBy: 'A', cycleFrom: '0.01', cycleTo: '10' } });
    await p.live();
    expect(p.model()).toMatchObject({ status: 'empty', onDemand: true });
    p.view.recalc();
    await p.live();
    const rows = cells(p.model());
    const borders = rows.filter((r) => r[3] === 'граница области').map((r) => r[1]);
    expect(borders).toEqual(['0,5838', '5,6526', '0,58368', '5,6538']);
    expect(rows.map((r) => r[0]).filter(Boolean)).toEqual(['по формуле', 'по закону процесса']);
    p.session.run({ t: 'params.set', patch: { cycleTo: '0.5' } });
    p.view.recalc();
    await p.live();
    expect(p.model().notes).toContain('По формуле: автоколебаний нет ни при каком A от 0,01 до 0,5.');
  });

  it('N не включена: не ошибка, а «для этой схемы не строится»', async () => {
    for (const view of ['harmonic', 'describingFunction', 'cycleRegion']) {
      const p = open(UC03, view);
      await p.live();
      const { status, statusText, problem } = p.model();
      expect([status, statusText]).toEqual(['empty', 'Для этой схемы не строится']);
      expect(problem?.text.text).toContain('Нелинейность N не включена');
    }
    // N выключили: «Метод против процесса» было о прежней схеме
    const p = open(UC08, 'harmonic');
    await p.live();
    expect(p.model().notes.join(' ')).toContain('Метод против процесса');
    p.session.run({ t: 'edit.type', position: 'N', type: 1 });
    await p.live();
    expect(p.model().status).toBe('empty');
    expect(p.model().notes.join(' ')).not.toContain('Метод');
  });

  it('переходная по корням: кривая, численные точки и формула', async () => {
    const p = open(UC03, 'stepByRoots');
    await p.live();
    const { plot, legend } = p.model();
    expect(legend.map((l) => richText(l.text))).toEqual(['h(t) по корням, A = 1', 'h(t) численно, A = 1']);
    // Численная — точками, без линии
    expect(plot?.curves[1]?.lines).toEqual([]);
    expect(p.table()[0]).toMatchObject({ 'y∞': '0,5', name: 'A = 1' });
    p.view.selectView('analysis', 'stepFormula');
    await p.live();
    const [formula] = p.model().formulas ?? [];
    // В нуле — ноль: 0,5 − 0,37864 − 0,12136
    expect(formula?.text).toBe(
      '0,5 + e^(−0,7908·t)·(−0,37864·cos(1,1253·t) − 0,62691·sin(1,1253·t)) − 0,12136·e^(−3,3457·t)',
    );
    expect(formula?.latex).toContain('\\cos\\left(');
    // N включена — отказ с причиной
    const q = open(UC08, 'stepByRoots');
    await q.live();
    expect(q.model().problem?.text.text).toContain('только у линейной системы');
  });

  it('формула h(t) при кратных полюсах: по-русски и по-английски', async () => {
    /** Φ = W: обратная связь разомкнута. */
    const formula = async (w: string, lang: 'ru' | 'en') => {
      const elements = DEFAULT_VARIANT.elements.map((e) => {
        if (e.position === 'W') return { ...e, type: 21, params: [], formula: w };
        if (e.position === 'H') return { ...e, type: 1, params: ['0'] };
        return e.position === 'R' ? { ...e, type: 1, params: ['1'] } : e;
      });
      const p = open({ ...DEFAULT_VARIANT, elements }, 'stepFormula');
      p.session.run({ t: 'settings.set', patch: { lang } });
      await p.live();
      const { formulas, notes, problem } = p.model();
      const [one] = formulas ?? [];
      if (one) expect(() => katex.renderToString(one.latex, { throwOnError: true, strict: 'error' })).not.toThrow();
      return { text: one?.text.replaceAll('\u2212', '-'), notes, problem: problem?.text.text };
    };
    const cases = [
      ['1/(p+1)^2', '1 - e^(-t) - t·e^(-t)'],
      ['1/(p*(p+1)^2)', '-2 + t + 2·e^(-t) + t·e^(-t)'],
      ['1/p^2', '0,5·t^2'],
      ['1/(p^2+1)^2', '1 - cos(t) - 0,5·t·sin(t)'],
    ] as const;
    for (const [w, text] of cases) {
      expect(await formula(w, 'ru')).toEqual({ text, notes: [], problem: undefined });
      expect((await formula(w, 'en')).text).toBe(text.replaceAll(',', '.'));
    }
    // Близкие полюсы записаны одним: пометка словами
    const close = '1/((p+1)*(1.0001*p+1)*(1.0002*p+1)*(1.0003*p+1))';
    expect((await formula(close, 'ru')).notes.join('\n')).toMatch(/Формула приближённая.*примерно на 2,5E−6 %/);
    expect((await formula(close, 'en')).notes.join('\n')).toMatch(/The formula is approximate.*about 2\.5E−6 %/);
    // От 1 % — уже не «приближённая»
    const many = `1/(${Array.from({ length: 16 }, (_, k) => `(p+${(1 + 0.05 * k).toFixed(2)})`).join('*')})`;
    const unfit = (await formula(many, 'ru')).notes.join('\n');
    expect(unfit).toMatch(/Формула для этой системы не годится.*примерно на \d\d %.*Верна кривая/);
    expect(unfit).not.toContain('приближённая');
    expect((await formula(many, 'en')).notes.join('\n')).toMatch(/The formula is unusable.*about \d\d %.*The curve is correct/);
    // Верных цифр не остаётся — отказ со своей причиной
    const crowd = '1/(p^2+0.02*p+1)^12';
    expect((await formula(crowd, 'ru')).problem).toContain('Слишком много полюсов рядом');
    expect((await formula(crowd, 'en')).problem).toContain('Too many poles lie close together');
  });
});
