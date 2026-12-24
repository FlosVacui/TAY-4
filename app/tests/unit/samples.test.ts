// Подставное ядро отвечает образцом той же схемы, а не похожим по букве (R-4.3-8).
import { describe, expect, it } from 'vitest';
import type { JobRequest, Study } from '../../contract';
import { pick } from '../../dev/fake-core';
import { scenario } from '../../dev/samples';
import { job } from './tools';

const MARKS = { from: '0', to: '1.5', step: '0.25' };
const nyquist: Study = { kind: 'nyquist', open: 'h', popov: false };

function ask(id: string, study: Study, a: string, h?: string) {
  const { system } = scenario(id);
  const elements = system.elements.map((e) => (e.position === 'H' && h !== undefined ? { ...e, params: [h] } : e));
  const request: JobRequest = { ...job(study).meta, system: { ...system, elements, letters: { A: a } } };
  return pick(scenario(id), request);
}

describe('выбор образца', () => {
  it('UC-02: H = 0 — отказ «нет разомкнутой», H = 1 — кривая того же ξ', () => {
    const none = ask('uc-02', nyquist, '0.35');
    expect(none?.result).toBeNull();
    expect(none?.problem?.msg).toBe('MSG-013');
    const curve = ask('uc-02', nyquist, '0.35', '1');
    expect(curve?.letters.A).toBe('0.35');
    expect(curve?.result?.meta.diagrams[0]?.kind).toBe('nyquist');
  });

  it('отметки частот — только если их просят, на заданных ω', () => {
    const marks = (study: Study) =>
      (ask('uc-02', study, '0.35', '1')?.result?.meta.diagrams[0]?.marks ?? []).filter((m) => m.kind === 'frequency');
    expect(marks(nyquist)).toEqual([]);
    // Порядок ответов в файле не важен
    const uc = scenario('uc-02');
    const { system } = uc;
    const elements = system.elements.map((e) => (e.position === 'H' ? { ...e, params: ['1'] } : e));
    const request: JobRequest = { ...job(nyquist).meta, system: { ...system, elements, letters: { A: '0.35' } } };
    const reversed = pick({ ...uc, answers: [...uc.answers].reverse() }, request);
    expect(reversed?.study).toMatchObject({ kind: 'nyquist' });
    expect((reversed?.study as { marks?: unknown }).marks ?? null).toBeNull();
    expect(marks({ ...nyquist, marks: MARKS }).map((m) => m.value?.value.n)).toEqual([
      // Ряд начинается с наименьшей частоты, а не с нуля (FR-INP-018)
      0.000001, 0.250001, 0.500001, 0.750001, 1.000001, 1.250001, 1.500001,
    ]);
  });

  it('UC-06: интегратор и числа use-cases.md', () => {
    const answer = ask('uc-06', { kind: 'process', band: 'five' }, '0.92058');
    const items = answer?.result?.meta.indicators[0]?.items ?? [];
    const n = (id: string) => items.find((i) => i.id === id)?.value?.n ?? NaN;
    expect(n('overshoot')).toBeCloseTo(24.142, 3);
    expect(n('settlingTime')).toBeCloseTo(7.704, 3);
    expect(n('steadyState')).toBe(1);
  });

  it('вторая кривая процесса — у запроса с ней', () => {
    const curves = (second?: 'u') =>
      ask('uc-07', { kind: 'process', band: 'five', ...(second && { second }) }, '1')?.result?.meta.diagrams[0]?.curves;
    expect(curves()?.map((c) => c.role)).toEqual(['main']);
    expect(curves('u')?.map((c) => c.role)).toEqual(['main', 'second']);
  });
});
