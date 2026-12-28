// Время расстановки подписей в WASM вместе с упаковкой запроса. Обычный прогон
// его не меряет — на занятой машине срок ничего не доказывает:
//   TAY4_TIME=время.txt npx --no-install vitest run tests/unit/labels-time.test.ts
import { appendFileSync } from 'node:fs';
import { expect, it } from 'vitest';
import type { Mark } from '../../contract';
import { scenario } from '../../dev/samples';
import type { Plotted } from '../../plot';
import { PlotController, plotted } from '../../plot';
import { placeLabels } from '../../plot/labels';
import { crowd } from './labels-cases';
import { loadWasm } from './wasm';

const file = process.env.TAY4_TIME;

it.skipIf(!file)('кадр 830×480: 9 кривых по 2000 точек, 54 отметки — не дольше 8 мс', () => {
  const core = loadWasm();
  const { scene, labels } = crowd(9, 2000, 6);
  const events = labels.map((l) => ({ ...l, event: String(l.point) }));
  const cases = {
    'место ищет каждая отметка': () => placeLabels(core, scene, labels),
    'частота подписана один раз': () => placeLabels(core, scene, events),
    'идёт жест': () => placeLabels(core, { ...scene, moving: true }, labels),
  };
  for (const [name, run] of Object.entries(cases)) {
    for (let i = 0; i < 20; i += 1) run();
    const times = Array.from({ length: 300 }, () => {
      const start = performance.now();
      run();
      return performance.now() - start;
    }).sort((a, b) => a - b);
    const at = (part: number) => times[Math.floor(part * (times.length - 1))] ?? NaN;
    const row = [0.5, 0.95, 1].map((p) => at(p).toFixed(2));
    appendFileSync(file as string, `${name}: медиана ${row[0]}, 95 % ${row[1]}, наибольшее ${row[2]} мс\n`);
    expect(at(0.5), name).toBeLessThan(8);
  }
});

it.skipIf(!file)('частая сетка: пять кривых по 1000 отметок — до 30 мс, по 10 000 — до 100', () => {
  const texts = { lang: 'ru' as const, axis: () => [], curve: () => [], value: () => '', point: () => '' };
  const mark = (_: unknown, text: string) => [{ text: `ω = ${text}`, style: 'normal' as const }];
  const found = scenario('uc-04').answers.flatMap(({ study, result }) => {
    const own = study.kind === 'nyquist' && 'marks' in study && study.marks && result ? plotted(result) : null;
    return own ? [own] : [];
  });
  for (const [count, limit] of [[1000, 30], [10_000, 100]] as const) {
    const all = found.slice(0, 5).map(({ diagram, columns }): Plotted => {
      const [x = new Float64Array(), y = x] = [columns[diagram.curves[0]?.x ?? 0], columns[diagram.curves[0]?.y ?? 0]];
      const marks = Array.from({ length: count }, (_, i): Mark => {
        const at = Math.floor((i * x.length) / count);
        const value = { n: (i + 1) / 1000, unit: 'radPerS' as const, format: { kind: 'shortest' as const } };
        const curve = diagram.curves[0]?.id ?? '';
        return { kind: 'frequency', axis: 0, curve, x: x[at] ?? 0, y: y[at] ?? 0, value: { quantity: 'omega', value } };
      });
      return { diagram: { ...diagram, marks }, columns };
    });
    expect(all).toHaveLength(5);
    const plot = new PlotController(loadWasm(), { ...texts, mark }, () => undefined);
    plot.show(all[0] ?? null, all.slice(1));
    const times = Array.from({ length: 20 }, (_, i) => {
      plot.resize(622 + (i % 2), 285);
      const start = performance.now();
      plot.model();
      return performance.now() - start;
    }).sort((a, b) => a - b);
    const [middle = NaN, most = NaN] = [times[10], times[19]];
    appendFileSync(file as string, `5 × ${count}: медиана ${middle.toFixed(1)}, наибольшее ${most.toFixed(1)} мс\n`);
    expect(middle, `${count}`).toBeLessThan(limit);
  }
});
