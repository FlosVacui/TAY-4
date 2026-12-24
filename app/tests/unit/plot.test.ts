import { describe, expect, it } from 'vitest';
import { axisMap, equalize } from '../../plot/geometry';
import { markersAlong, pointsInside, trace } from '../../plot/trace';

const width = 100;
const mx = axisMap({ from: 0, to: 1 }, 'linear', width, false);
const my = axisMap({ from: -1, to: 1 }, 'linear', 200, true);
const points = (x: number[], y: number[]) => ({ x: Float64Array.from(x), y: Float64Array.from(y) });

describe('прореживание', () => {
  it('в столбце экрана остаются крайние: выброс не теряется ни вверх, ни вниз', () => {
    const n = 10_000;
    const x = Array.from({ length: n }, (_, i) => i / (n - 1));
    const y = x.map((_, i) => (i === 4321 ? 0.9 : i === 7654 ? -0.9 : 0));
    const [line] = trace(points(x, y), mx, my, width);
    const ys = [...(line ?? [])].filter((_, i) => i % 2 === 1);
    expect(Math.min(...ys)).toBeCloseTo(my.to(0.9), 3);
    expect(Math.max(...ys)).toBeCloseTo(my.to(-0.9), 3);
    expect((line?.length ?? 0) / 2).toBeLessThanOrEqual(4 * (width + 2));
  });

  it('нечисловая точка рвёт линию, одиночная точка остаётся видна', () => {
    const lines = trace(points([0, 0.2, 0.4, 0.6, 0.8, 1], [0, 0, NaN, 0, NaN, 0]), mx, my, width);
    expect(lines).toHaveLength(3);
    const back = trace(points([0, 1, 0.5, 0.2], [0, 1, NaN, 0]), mx, my, width);
    expect(back).toHaveLength(2);
  });

  it('скачок остаётся вертикалью', () => {
    const [line] = trace(points([0, 0.5, 0.5, 1], [-1, -1, 1, 1]), mx, my, width);
    expect([...(line ?? [])]).toEqual([0, 200, 50, 200, 50, 0, 100, 0]);
  });

  it('точка 1e30 уходит за край, а не ломает рисунок', () => {
    const [line] = trace(points([0, 1], [0, 1e30]), mx, my, width);
    expect(line?.[3]).toBe(-16_000);
  });

  it('кривая без линий видна всеми точками поля', () => {
    const lines = [[10, 20, 10, 20], [-5, 20, -5, 20], [100, 200, 100, 200]].map((l) => Float32Array.from(l));
    expect([...pointsInside(lines, 100, 200)]).toEqual([10, 20, 100, 200]);
  });

  it('маркеры — только внутри поля', () => {
    const line = Float32Array.from({ length: 400 }, (_, i) => (i % 2 ? 50 : i));
    const marks = markersAlong([line], 20, 0, width, 100);
    expect(marks.length).toBeGreaterThan(4);
    expect(Math.max(...marks.filter((_, i) => i % 2 === 0))).toBeLessThanOrEqual(width);
  });
});

describe('оси', () => {
  it('туда и обратно, линейно и в декадах', () => {
    for (const scale of ['linear', 'log10'] as const) {
      const map = axisMap({ from: 0.01, to: 100 }, scale, 400, true);
      for (const v of [0.02, 1, 77]) expect(map.from(map.to(v))).toBeCloseTo(v, 9);
    }
    expect(axisMap({ from: 0.01, to: 100 }, 'log10', 400, false).to(1)).toBeCloseTo(200, 9);
  });

  it('равный масштаб расширяет область вокруг центра (М-H-006b)', () => {
    const view = equalize({ x: { from: -0.5, to: 10.5 }, y: [{ from: -0.05, to: 1.05 }] }, 500, 500);
    expect(view.x).toEqual({ from: -0.5, to: 10.5 });
    expect(view.y[0]?.from).toBeCloseTo(-5, 12);
    expect(view.y[0]?.to).toBeCloseTo(6, 12);
  });
});
