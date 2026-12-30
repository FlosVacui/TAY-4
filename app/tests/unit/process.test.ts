import { describe, expect, it } from 'vitest';
import type { IndicatorId, JobRequest } from '../../contract';
import { createStand } from '../../dev/stand';
import { STATES } from '../../dev/states';
import type { Variant } from '../../session';
import { DEFAULT_VARIANT } from '../../session';
import { richText } from '../../view';
import { UC03, core, open as start, read } from './real';
import { FakeClock } from './tools';

/** UC-07: реле с зоной, N → R → W, τ — буква A. */
const UC07: Variant = {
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

/** Схема, где u ходит через запаздывание вокруг N, порядок N → R; `own` — тип и параметры. */
type Links = Record<string, [number, string[], string?]>;
const looped = (own: Links): Variant => ({
  ...DEFAULT_VARIANT,
  order: 'N',
  elements: DEFAULT_VARIANT.elements.map((e) => {
    const all: Links = { W: [3, ['1', '1']], R: [1, ['1']], H: [1, ['0']], ...own };
    const found = all[e.position];
    if (!found) return e;
    const [type, params, formula] = found;
    return { ...e, type, params, ...(formula !== undefined && { formula }) };
  }),
});

/** RV-5.6-bug007-1: кусочно-постоянный u (`map.py`) и ломаная с 74 пересечениями (X_1#42). */
const SQUARE = looped({ G: [20, ['1', '0.1']], N: [7, ['0', '1.9']], f: [1, ['1']] });
const TABLE = ['-1952', '-2013', '-781', '486.4', '-0.7536', '0', '0.7536', '0', '781', '-520.1', '1952', '2541'];
const BROKEN = looped({
  G: [21, [], '12.81/(p^2+0.861*p)'],
  N: [12, TABLE],
  f: [1, ['0']],
  v: [3, ['447.1', '3.563']],
});

type Opened = ReturnType<typeof start>;

function open(variant: Variant): Opened {
  const p = start(variant, 'process');
  p.model().input.resize(560, 440);
  return p;
}

/** Клетка показателя `id` в строке `row`: 0 — текущая кривая. */
function cell({ view }: Opened, id: IndicatorId, row = 0) {
  const [section] = read(view.indicators).sections;
  const at = section?.columns.findIndex((c) => c.id === id) ?? -1;
  return section?.rows[row]?.cells[at];
}

const last = (p: Opened): number => p.view.tab.runner.answer?.data.columns[0]?.at(-1) ?? NaN;
const first = (p: Opened): number => p.view.tab.runner.answer?.data.columns[0]?.[0] ?? NaN;

describe('процесс на настоящем ядре', () => {
  it('UC-05: числа панели, их опора и подпись полосы', async () => {
    const p = open({ ...UC03, letters: { A: '2.0370' } });
    p.session.run({ t: 'params.set', patch: { timeTo: '40' } });
    await p.live();
    expect(p.model().status).toBe('ready');
    expect(cell(p, 'overshoot')).toMatchObject({ text: '24,2\u00a0%', source: 'exactLimit', sourceText: 'точный предел' });
    expect(cell(p, 'settlingTime')?.text).toBe('4,9975\u00a0с');
    expect(cell(p, 'integral1')?.sourceText).toBe('посчитан вместе с кривой');
    const [section] = read(p.view.indicators).sections;
    const label = section?.columns.find((c) => c.id === 'settlingTime')?.label ?? [];
    expect(richText(label)).toBe('tр (±5 %)');
    // Щелчок по числу ставит курсор на его точку
    cell(p, 'settlingTime')?.goTo?.();
    expect(p.model().plot?.cursors[0]?.text).toMatch(/^t = 5\sс/);
    // Пустая клетка — с причиной
    p.session.run({ t: 'letters.set', letter: 'A', text: '0.01' });
    await p.live();
    expect(cell(p, 'peakTime')).toMatchObject({ text: null, reason: expect.stringMatching(/\S/) as string });
  });

  it('кривая гарантирована не до конца: замечание есть, чисел с неё нет', async () => {
    for (const [variant, to, from] of [
      [SQUARE, '10', /гарантирована до t = 4,/],
      [BROKEN, '30', /гарантирована до t = [89],/],
    ] as const) {
      const p = open(variant);
      p.session.run({ t: 'params.set', patch: { timeTo: to } });
      await p.live();
      const notes = p.model().notes.join('\n');
      expect(notes).toMatch(from);
      expect(notes).toContain('судите о характере процесса, а не о числах');
      for (const id of ['steadyState', 'settlingTime', 'integral1', 'integral2', 'cycleAmplitude'] as const) {
        expect(cell(p, id), id).toMatchObject({ text: null, reason: expect.stringContaining('гарантирована не до конца') as string });
      }
    }
    // Портрет: у каждой траектории свой момент
    const portrait = start(SQUARE, 'analysis');
    portrait.view.selectView('analysis', 'phasePortrait');
    portrait.model().input.resize(560, 440);
    await portrait.live(400);
    expect(portrait.model().notes.filter((n) => n.includes('гарантирована до t = '))).toHaveLength(5);
  });

  it('ползунок: в жесте — черновик без проверки, отпустили — полный счёт с замечанием (R-bug007-10)', async () => {
    const p = open(looped({ W: [3, ['A', '1']], G: [20, ['1', '0.1']], N: [7, ['0', '1.9']], f: [1, ['1']] }));
    p.session.run({ t: 'letters.set', letter: 'A', text: '1' });
    p.session.run({ t: 'params.set', patch: { timeTo: '10' } });
    await p.live();
    const notes = () => p.model().notes.join('\n');
    const draft = () => (JSON.parse(p.view.tab.runner.answer?.key ?? '{}') as JobRequest).draft ?? false;
    const reason = () => cell(p, 'integral1')?.reason;
    expect(notes()).toContain('гарантирована до t = 4,');
    p.session.run({ t: 'slider.start', gesture: 1, target: { by: 'letter', letter: 'A' } });
    // Ползунок взяли, но не сдвинули: готовый ответ остаётся
    await p.live();
    expect([draft(), notes()]).toEqual([false, expect.stringContaining('гарантирована до t = 4,') as string]);
    for (const text of ['1.1', '1.2', '1.3']) {
      p.session.run({ t: 'slider.move', gesture: 1, text });
      await p.live(200);
      expect(draft()).toBe(true);
      // Ни «проверено», ни чисел: сказано, что это черновик
      expect(notes()).not.toContain('гарантирована');
      expect(notes()).toContain('Черновик: кривая ещё не проверена');
      expect(cell(p, 'integral1')?.text).toBeNull();
      expect(reason()).toContain('Черновик');
    }
    p.session.run({ t: 'slider.end', gesture: 1 });
    await p.live();
    expect([p.model().status, draft()]).toEqual(['ready', false]);
    expect(notes()).toContain('гарантирована до t = 4,');
    expect(notes()).not.toContain('Черновик');
    expect(reason()).toContain('гарантирована не до конца');
  });

  it('автопересчёт выключили посреди жеста: после отпускания — полный счёт (R-imp009-3)', async () => {
    const p = open(UC07);
    await p.live();
    const answer = () => JSON.parse(p.view.tab.runner.answer?.key ?? '{}') as JobRequest;
    p.session.run({ t: 'slider.start', gesture: 1, target: { by: 'letter', letter: 'A' } });
    p.session.run({ t: 'slider.move', gesture: 1, text: '2.2' });
    await p.live(200);
    p.session.run({ t: 'settings.set', patch: { autoRecalc: false } });
    p.session.run({ t: 'slider.move', gesture: 1, text: '2.3' });
    await p.live(200);
    // В жесте выключенный автопересчёт уже действует: нового черновика нет
    expect([answer().draft, answer().system.letters.A]).toEqual([true, '2.2']);
    p.session.run({ t: 'slider.end', gesture: 1 });
    await p.live();
    expect([answer().draft, answer().system.letters.A, p.model().status]).toEqual([undefined, '2.3', 'ready']);
    expect(p.model().notes.join('\n')).not.toContain('Черновик');
    expect(cell(p, 'integral1')?.text).toMatch(/\d/);
    // Дальше — как при выключенном: правка ждёт F9
    p.session.run({ t: 'letters.set', letter: 'A', text: '2.4' });
    await p.live();
    expect([answer().system.letters.A, p.model().status]).toEqual(['2.3', 'stale']);
  });

  it('ползунок: верная кривая после отпускания получает числа, линейная их не теряет', async () => {
    const slide = async (p: Opened, text: string) => {
      p.session.run({ t: 'slider.start', gesture: 1, target: { by: 'letter', letter: 'A' } });
      p.session.run({ t: 'slider.move', gesture: 1, text });
      await p.live(200);
      const inside = cell(p, 'integral1');
      p.session.run({ t: 'slider.end', gesture: 1 });
      await p.live();
      return [inside?.text, cell(p, 'integral1')?.text];
    };
    const relay = open(UC07);
    await relay.live();
    expect(await slide(relay, '2.2')).toEqual([null, expect.stringMatching(/\d/) as string]);
    const linear = open({ ...UC03, letters: { A: '2' } });
    await linear.live();
    const [inside, after] = await slide(linear, '2.1');
    expect(inside).toMatch(/\d/);
    expect(after).toBe(inside);
  });

  it('«Продолжить» сдвигает окно, «Повторить» начинает заново (UC-07)', async () => {
    const p = open(UC07);
    p.session.run({ t: 'params.set', patch: { timeTo: '50' } });
    await p.live();
    const before = [cell(p, 'cycleAmplitude')?.text, cell(p, 'cycleFrequency')?.text];
    expect(before[0]).toMatch(/^4,4/);
    expect([first(p), last(p)]).toEqual([0, 50]);
    const next = () => read(p.view.commands)['calc.continue'];
    expect([next().enabled, p.model().actions]).toEqual([true, ['calc.continue']]);
    next().run();
    await p.live();
    expect([p.model().status, first(p), last(p)]).toEqual(['ready', 50, 100]);
    expect(p.model().plot?.xTicks.map((t) => t.label)).toEqual(expect.arrayContaining(['60', '80', '100']));
    next().run();
    await p.live();
    expect([first(p), last(p)]).toEqual([100, 150]);
    p.view.recalc();
    await p.live();
    expect([first(p), last(p)]).toEqual([0, 50]);
    expect([cell(p, 'cycleAmplitude')?.text, cell(p, 'cycleFrequency')?.text]).toEqual(before);
  });

  it('другая буква или параметры — процесс с начала, полоса окна не трогает', async () => {
    const p = open(UC07);
    await p.live();
    const go = async () => {
      p.view.run('calc.continue');
      await p.live();
    };
    await go();
    expect(first(p)).toBe(10);
    p.session.run({ t: 'params.set', patch: { band: 'two' } });
    await p.live();
    expect(first(p)).toBe(10);
    p.session.run({ t: 'letters.set', letter: 'A', text: '1' });
    await p.live();
    expect(first(p)).toBe(0);
    // Возврат к прежней букве — не возврат в прежнее окно
    p.session.run({ t: 'letters.set', letter: 'A', text: '2.15' });
    await p.live();
    expect(first(p)).toBe(0);
    await go();
    p.session.run({ t: 'params.set', patch: { step: '0.02' } });
    await p.live();
    expect(first(p)).toBe(0);
  });

  it('полоса ±2 % — и у закреплённых: tр по ней, σ и предел прежние (FR-QLT-002)', async () => {
    const p = open({ ...UC03, letters: { A: '4.0740' } });
    p.session.run({ t: 'params.set', patch: { timeTo: '40' } });
    await p.live();
    p.view.run('curves.hold');
    p.session.run({ t: 'letters.set', letter: 'A', text: '2.0370' });
    await p.live();
    const row = (at: number) => (['settlingTime', 'overshoot', 'steadyState'] as const).map((id) => cell(p, id, at)?.text);
    const [mine, held] = [row(0), row(1)];
    expect(held).toEqual(['7,1383\u00a0с', '46,5\u00a0%', '0,80292']);
    p.session.run({ t: 'params.set', patch: { band: 'two' } });
    // Пока ядро считает, числа по прежней полосе помечены
    expect(read(p.view.indicators).sections[0]?.stale).toBe(true);
    await p.live();
    expect(read(p.view.indicators).sections[0]?.stale).toBe(false);
    for (const [at, was] of [mine, held].entries()) {
      const now = row(at);
      expect(now[0]).not.toBe(was[0]);
      expect(now.slice(1)).toEqual(was.slice(1));
      expect(cell(p, 'settlingTime', at)?.source).toBe('exactLimit');
    }
  });

  it('закрепление названо режимом и окном: I₁ и I₂ зависят от него (R-4.3c-35)', async () => {
    const p = open({ ...UC03, letters: { A: '2.0370' } });
    p.session.run({ t: 'params.set', patch: { timeTo: '10' } });
    await p.live();
    p.view.run('curves.hold');
    const caption = () => {
      const [section] = read(p.view.indicators).sections;
      return richText(section?.rows[1]?.caption ?? []);
    };
    expect(caption()).not.toMatch(/режим|окно/);
    p.session.run({ t: 'params.set', patch: { mode: 'compat11' } });
    await p.live();
    expect(caption()).toContain('основной режим');
    expect(caption()).not.toMatch(/запаздывание|окно/);
    p.session.run({ t: 'params.set', patch: { mode: 'main', timeTo: '3' } });
    await p.live();
    expect(caption()).toContain('окно 0…10 с');
    // Вернули окно — отличия нет; «Продолжить» его снова сдвигает
    p.session.run({ t: 'params.set', patch: { timeTo: '10' } });
    await p.live();
    expect(caption()).not.toContain('окно');
    p.view.run('calc.continue');
    await p.live();
    expect(first(p)).toBe(10);
    expect(caption()).toContain('окно 0…10 с');
  });

  it('другое окно — процесс с начала; у устаревшего ответа продолжать нечего', async () => {
    const p = open(UC07);
    await p.live();
    p.view.run('calc.continue');
    await p.live();
    expect(first(p)).toBe(10);
    p.session.run({ t: 'params.set', patch: { timeTo: '20' } });
    await p.live();
    expect([first(p), last(p)]).toEqual([0, 20]);
    // Без автопересчёта на экране остаётся ответ прежней буквы
    p.view.run('calc.auto');
    p.session.run({ t: 'letters.set', letter: 'A', text: '1' });
    await p.live();
    expect([p.model().status, p.model().actions]).toEqual(['stale', []]);
    p.view.run('calc.continue');
    await p.live();
    expect([first(p), last(p), p.model().status]).toEqual([0, 20, 'stale']);
  });

  it('снятое закрепление не возвращается с ответом о полосе', async () => {
    const p = open({ ...UC03, letters: { A: '2.0370' } });
    await p.live();
    p.view.run('curves.hold');
    // Ответ ещё в пути, а закрепление уже сняли
    p.session.run({ t: 'params.set', patch: { band: 'two' } });
    p.view.run('curves.clear');
    await p.live();
    expect(p.view.tab.pins).toEqual([]);
    expect(p.model().legend.filter((l) => l.held)).toEqual([]);
  });

  it('опора «по хвосту» и колебания, которые не установились, названы своими словами', async () => {
    const elements = UC03.elements.map((e) => (e.position === 'N' ? { ...e, type: 8, params: ['1', '5'] } : e));
    const settled = open({ ...UC03, letters: { A: '1' }, elements });
    settled.session.run({ t: 'params.set', patch: { timeTo: '40' } });
    await settled.live();
    expect(cell(settled, 'steadyState')).toMatchObject({ source: 'tail', sourceText: 'по хвосту кривой' });
    const p = open({ ...UC07, letters: { A: '5.5' } });
    p.session.run({ t: 'params.set', patch: { timeTo: '50' } });
    await p.live();
    expect(cell(p, 'cycleAmplitude')).toMatchObject({ text: null });
    expect(cell(p, 'cycleAmplitude')?.reason).toMatch(/ещё не установились: размах за последний период изменился на −2,\d %/);
    // Совет верен: окно сдвинуто — колебания установились
    p.view.run('calc.continue');
    await p.live();
    expect(cell(p, 'cycleAmplitude')?.text).toMatch(/^2,9/);
  });

  it('скользящий режим: причина, готовая часть и совет — режим 1.1', async () => {
    const elements = DEFAULT_VARIANT.elements.map((e) => {
      const own: Record<string, [number, string[]]> = { W: [3, ['1', '1']], R: [1, ['1']], N: [10, ['1']], f: [1, ['0.7']] };
      const [type, params] = own[e.position] ?? [];
      return type && params ? { ...e, type, params } : e;
    });
    const p = open({ ...DEFAULT_VARIANT, elements });
    await p.live();
    const { status, problem, plot, actions } = p.model();
    expect([status, problem?.problem.reason, actions]).toEqual(['error', 'slidingMode', []]);
    expect(plot?.curves).toHaveLength(1);
    expect(cell(p, 'overshoot')?.text).toBeNull();
    expect(problem?.actions).toContain('calc.compat');
    p.view.run('calc.compat');
    await p.live();
    expect(p.model().status).toBe('ready');
  });
});

describe('процесс в витрине', () => {
  it('прервано — «Продолжить» досчитывает; UC-07 — следующее окно', async () => {
    const clock = new FakeClock();
    const pass = async (ms: number) => {
      for (let left = ms; left > 0; left -= 10) {
        for (let i = 0; i < 20; i += 1) await Promise.resolve();
        clock.tick(10);
      }
    };
    const show = async (id: string) => {
      const spec = STATES.find((s) => s.id === id);
      if (!spec) throw new Error(id);
      const stand = createStand(core, clock, spec.options);
      await spec.prepare?.(stand, pass);
      await pass(300);
      return stand;
    };
    const stopped = await show('process-partial');
    const model = () => read(stopped.view.model('process'));
    expect([model().status, model().actions]).toEqual(['partial', ['calc.continue']]);
    stopped.engine.behaviour = { ...stopped.engine.behaviour, parts: 0 };
    stopped.view.run('calc.continue');
    await pass(300);
    expect(model().status).toBe('ready');
    const next = await show('special-continued');
    expect(next.view.tab.runner.answer?.data.columns[0]?.[0]).toBe(50);
    const sliding = await show('special-sliding');
    expect(read(sliding.view.model('process'))).toMatchObject({ status: 'error', problem: { problem: { reason: 'slidingMode' } } });
    const doubtful = await show('special-sensitive');
    expect(read(doubtful.view.model('process')).notes.join(' ')).toContain('Кривая гарантирована до t = ');
  });
});
