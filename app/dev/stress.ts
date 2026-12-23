import type { Diagram, Envelope, StudyResult } from '../contract';
import { envelope } from '../contract';
import type { SampleAnswer } from './samples';

/**
 * 100 000 точек для проверки прореживания и скорости. Единственный ответ стенда,
 * который создаётся не ядром: в JSON он занял бы 4 МБ. К расчёту отношения не
 * имеет, в подписи источника так и сказано.
 */
export function stress(points = 100_000): SampleAnswer {
  const x = Float64Array.from({ length: points }, (_, i) => (i * 50) / (points - 1));
  const y = x.map((t) => 1 - Math.exp(-t / 12) * Math.cos(40 * t));
  const diagram: Diagram = {
    kind: 'process',
    frame: 'plain',
    x: { quantity: 'time', unit: 's', scale: 'linear', ticks: 'nice125' },
    y: [{ quantity: 'signal', unit: 'none', scale: 'linear', ticks: 'nice125' }],
    curves: [
      { id: 'y', role: 'main', axis: 0, x: 0, y: 1, join: 'line', runs: [], jumps: [], subject: [] },
    ],
    marks: [],
    guides: [],
    home: { x: { from: 0, to: 50 }, y: [{ from: 0, to: 2 }] },
    zoom: 'process',
  };
  const result: Envelope<StudyResult> = envelope(
    { diagrams: [diagram], tables: [], indicators: [], notes: [], formulas: [], complete: true },
    [x, y],
  );
  return {
    source: { kind: 'staged', from: 'синтетика стенда: 100 000 точек, не расчёт' },
    letters: {},
    elements: [],
    study: { kind: 'process', band: 'five' },
    result,
    problem: null,
  };
}
