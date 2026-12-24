// Время расстановки подписей в WASM вместе с упаковкой запроса. Обычный прогон
// его не меряет — на занятой машине срок ничего не доказывает:
//   TAY4_TIME=время.txt npx --no-install vitest run tests/unit/labels-time.test.ts
import { appendFileSync } from 'node:fs';
import { expect, it } from 'vitest';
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
