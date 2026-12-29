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
/** Отметок на кривой у редкой сетки: ни прореживания, ни запасных кривых. */
const REFERENCE = 20;
/** Во сколько раз частая сетка может быть дороже: измерено 4,0–4,7 и 7,2–8,0. */
const OFTEN = 8;
const DENSE = 16;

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

/**
 * Частая сетка — против редкой на тех же кривых, вперемешку: нагрузка машины бьёт по
 * обеим одинаково, и на занятой машине порог не срывается. До прореживания
 * (R-6.0b-3) 5 × 1000 были дороже редкой раз в сто.
 */
it.skipIf(!file)('частая сетка дороже редкой в разы, а не на порядки', () => {
  const texts = { lang: 'ru' as const, axis: () => [], curve: () => [], value: () => '', point: () => '' };
  const mark = (_: unknown, text: string) => [{ text: `ω = ${text}`, style: 'normal' as const }];
  const found = scenario('uc-04').answers.flatMap(({ study, result }) => {
    const own = study.kind === 'nyquist' && 'marks' in study && study.marks && result ? plotted(result) : null;
    return own ? [own] : [];
  });
  const plotOf = (count: number) => {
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
    return plot;
  };
  const runs = [REFERENCE, 1000, 10_000].map((count) => ({ count, plot: plotOf(count), times: [] as number[] }));
  for (let i = 0; i < 40; i += 1) {
    for (const { plot, times } of runs) {
      plot.resize(622 + (i % 2), 285);
      const start = performance.now();
      plot.model();
      if (i >= 10) times.push(performance.now() - start);
    }
  }
  const middle = runs.map(({ times }) => times.sort((a, b) => a - b)[times.length >> 1] ?? NaN);
  const [rare = NaN, often = NaN, dense = NaN] = middle;
  runs.forEach(({ count, times }, i) =>
    appendFileSync(file as string, `5 × ${count}: медиана ${middle[i]?.toFixed(1)}, наибольшее ${times.at(-1)?.toFixed(1)} мс, к редкой ${((middle[i] ?? NaN) / rare).toFixed(1)}\n`),
  );
  expect(often / rare).toBeLessThan(OFTEN);
  expect(dense / rare).toBeLessThan(DENSE);
});
