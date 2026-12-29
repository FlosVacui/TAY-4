import { describe, expect, it } from 'vitest';
import { axisMap, equalize } from '../../plot/geometry';
import type { Envelope, StudyResult } from '../../contract';
import { PartialResult } from '../../contract/partial';
import { PlotController, plotted } from '../../plot';
import { markersAlong, trace } from '../../plot/trace';
import { loadWasm } from './wasm';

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

  it('маркеры — только внутри поля', () => {
    const line = Float32Array.from({ length: 400 }, (_, i) => (i % 2 ? 50 : i));
    const marks = markersAlong([line], 20, 0, width, 100);
    expect(marks.length).toBeGreaterThan(4);
    expect(Math.max(...marks.filter((_, i) => i % 2 === 0))).toBeLessThanOrEqual(width);
  });
});

describe('маркеры (R-4.6-4, 6)', () => {
  it('дребезжащая линия не превращается в ленту маркеров', () => {
    // Вверх-вниз на всю высоту через каждую точку поля
    const line = Float32Array.from({ length: 1200 }, (_, i) => (i % 2 ? 100 * ((i >> 1) % 2) : (i >> 1) / 2));
    const marks = markersAlong([line], 60, 0, 300, 100);
    expect(marks.length).toBeGreaterThan(8);
    for (let i = 0; i < marks.length; i += 2) {
      for (let j = 0; j < i; j += 2) {
        const far = Math.hypot((marks[i] ?? 0) - (marks[j] ?? 0), (marks[i + 1] ?? 0) - (marks[j + 1] ?? 0));
        expect(far).toBeGreaterThanOrEqual(20);
      }
    }
  });

  it('одинокая точка на краю поля видна, хотя округление вынесло её за край', () => {
    const dot = (x: number, y: number) => Float32Array.of(x, y, x, y);
    const marks = markersAlong([dot(-3e-6, 50), dot(300.00003, 100.00001), dot(-1, 50)], 60, 0, 300, 100);
    expect([...marks]).toEqual([0, 50, 300, 100]);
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

describe('слова у разрывов', () => {
  it('только у выбранной серии и только у нынешнего ответа', () => {
    const words = { lang: 'ru' as const, axis: () => [], curve: () => [], value: () => '', mark: () => [], point: () => 'полюс' };
    const axis = { quantity: 'omega', unit: 'none', scale: 'linear', ticks: 'nice125' } as const;
    /** Кривая с одним разрывом: у каждой — в своём месте. */
    const source = (at: number) => ({
      diagram: {
        kind: 'magnitude' as const, frame: 'plain' as const, x: axis, y: [axis],
        curves: [{
          id: 'main', role: 'main' as const, axis: 0, x: 0, y: 1, join: 'line' as const,
          runs: [{ from: at, to: at, code: 'pole' as const, empty: true }], jumps: [], subject: [],
        }],
        marks: [], guides: [], home: { x: { from: 0, to: 1 }, y: [{ from: 0, to: 1 }] }, zoom: 'free' as const,
      },
      columns: [Float64Array.from({ length: 11 }, (_, i) => i / 10), Float64Array.from({ length: 11 }, (_, i) => (i === at ? NaN : at / 10))],
    });
    const c = new PlotController(loadWasm(), words, () => undefined);
    c.resize(600, 400);
    const pin = { ...source(7), series: 'pin-1' };
    c.show(source(3), [pin]);
    const ys = () => c.model()?.labels.length;
    const cells = () => c.model()?.labels.map((l) => (l.y < 200 ? 'верх' : 'низ'));
    expect([ys(), cells()]).toEqual([1, ['низ']]);
    c.select('pin-1');
    expect([ys(), cells()]).toEqual([1, ['верх']]);
    c.show(source(3), [{ ...pin, stale: true }]);
    expect(ys()).toBe(0);
    expect(c.model()?.curves.map((curve) => curve.stale ?? false)).toEqual([false, true]);
  });
});

describe('облако корней: растёт порциями', () => {
  const core = loadWasm();
  const texts = {
    lang: 'ru' as const,
    axis: () => [],
    curve: () => [],
    value: () => '',
    mark: () => [],
    point: () => '',
  };
  const axis = { quantity: 're', unit: 'none', scale: 'linear', ticks: 'nice125' } as const;
  const frame = (join: 'line' | 'none', n = 0): Envelope<StudyResult> => ({
    meta: {
      diagrams: [
        {
          kind: 'rootLocus', frame: 'plain', x: axis, y: [axis],
          curves: [{ id: 'roots', role: 'branch', axis: 0, x: 0, y: 1, join, runs: [], jumps: [], subject: [] }],
          marks: [], guides: [], home: { x: { from: 0, to: 1 }, y: [{ from: 0, to: 1 }] }, zoom: 'free',
        },
      ],
      tables: [], indicators: [], notes: [], formulas: [], complete: false,
    },
    columns: [new Float64Array(n), new Float64Array(n)],
    blobs: [],
  });
  /** Псевдослучайные точки поля; каждая пятая — за краем. */
  const noise = (from: number, n: number) =>
    [7919, 104729].map((k) =>
      Float64Array.from({ length: n }, (_, i) => ((((from + i) * k) % 9973) / 9973) * ((from + i) % 5 === 0 ? 3 : 1)),
    ) as [Float64Array, Float64Array];
  const plot = () => {
    const c = new PlotController(core, texts, () => undefined);
    c.resize(400, 300);
    return c;
  };
  const spots = (c: PlotController, data: Envelope<StudyResult>) => {
    c.show(plotted(data));
    return [...(c.model()?.curves[0]?.markers ?? [])];
  };

  it('сменилась область — точки разложены заново', () => {
    const whole = frame('none');
    whole.columns = noise(0, 1200);
    const c = plot();
    const home = spots(c, whole);
    const fresh = plot();
    fresh.show(plotted(whole));
    for (const one of [c, fresh]) one.wheel(200, 150, 1);
    const near = spots(c, whole);
    expect(near).toEqual(spots(fresh, whole));
    expect(near).not.toEqual(home);
    c.back();
    expect(spots(c, whole)).toEqual(home);
  });

  it('по кускам — то же, что целиком, а прежние точки не перебираются', () => {
    const grown = new PartialResult(frame('none'));
    const c = plot();
    const step = 400;
    for (let from = 0; from < 1600; from += step) {
      const [x, y] = noise(from, step);
      grown.add({ meta: { points: [{ curve: 'roots', from, x: 0, y: 1 }] }, columns: [x, y], blobs: [] });
      const whole = frame('none');
      whole.columns = noise(0, from + step);
      expect(spots(c, grown.snapshot())).toEqual(spots(plot(), whole));
    }
    // Точка поля — одна на клетку, за краем — ни одной
    const now = spots(c, grown.snapshot());
    expect(now.length / 2).toBeLessThan(1600 * 0.85);
    expect(now.every((v, i) => v >= 0 && v <= (i % 2 ? 300 : 400))).toBe(true);
  });

  it('шестьсот тысяч точек: отметок не больше трёх тысяч, кусок — доли миллисекунды', () => {
    const grown = new PartialResult(frame('none'));
    const c = plot();
    let slowest = 0;
    for (let from = 0; from < 600_000; from += 6000) {
      const [x, y] = noise(from, 6000);
      grown.add({ meta: { points: [{ curve: 'roots', from, x: 0, y: 1 }] }, columns: [x, y], blobs: [] });
      const start = performance.now();
      expect(spots(c, grown.snapshot()).length).toBeLessThanOrEqual(6000);
      if (from > 60_000) slowest = Math.max(slowest, performance.now() - start);
    }
    // Полный перебор на последнем куске стоил бы десятки миллисекунд, а клетки в
    // объектах, как было, — секунды
    expect(slowest).toBeLessThan(process.env.CI ? 100 : 20);
  });

  it('то же для готового облака с первого раза', () => {
    const whole = frame('none');
    // Поле заполнено ровно: 400 × 300 точек
    const at = (i: number) => [((i % 400) + 0.5) / 400, (Math.floor(i / 400) + 0.5) / 300] as const;
    whole.columns = [0, 1].map((k) => Float64Array.from({ length: 120_000 }, (_, i) => at(i)[k as 0 | 1]));
    const count = spots(plot(), whole).length / 2;
    expect(count).toBeGreaterThan(500);
    expect(count).toBeLessThanOrEqual(3000);
  });

  it('курсор обходит разрывы: у вставленной точки та же частота, а места нет', () => {
    const along = (omega: number[], x: number[]): Envelope<StudyResult> => {
      const data = frame('line');
      const curve = data.meta.diagrams[0]?.curves[0];
      if (curve) curve.param = { quantity: 'omega', col: 2 };
      data.columns = [x, x, omega].map((c) => Float64Array.from(c));
      return data;
    };
    const c = plot();
    c.show(plotted(along([1, 2, 3], [0.2, 0.5, 0.8])));
    c.click(200, 150, false);
    expect(c.model()?.cursors[0]).toMatchObject({ x: 200, y: 150 });
    // В новом ответе у ω = 2 сначала разрыв, потом сама точка
    c.show(plotted(along([1, 2, 2, 3], [0.1, NaN, 0.6, 0.9])));
    expect(c.model()?.cursors[0]).toMatchObject({ x: 240, y: 120 });
  });

  it('переписанные точки раскладываются заново', () => {
    const grown = new PartialResult(frame('none'));
    const c = plot();
    const add = (from: number, x: number[], y: number[]) => {
      const columns = [Float64Array.from(x), Float64Array.from(y)];
      grown.add({ meta: { points: [{ curve: 'roots', from, x: 0, y: 1 }] }, columns, blobs: [] });
    };
    add(0, [0.5, 0.25], [0.5, 0.5]);
    expect(spots(c, grown.snapshot())).toEqual([200, 150, 100, 150]);
    add(1, [0.75], [0.5]);
    expect(spots(c, grown.snapshot())).toEqual([200, 150, 300, 150]);
  });

  it('ветвь, которая мечется по облаку, рисуется точками, обычная — линией', () => {
    const tangled = frame('line');
    tangled.columns = noise(0, 20_000);
    const c = plot();
    c.show(plotted(tangled));
    const curve = c.model()?.curves[0];
    expect(curve?.lines).toEqual([]);
    expect(curve?.markers.length).toBeGreaterThan(1000);
    const smooth = frame('line');
    smooth.columns = [0, 0.5].map((shift) => Float64Array.from({ length: 20_000 }, (_, i) => shift + i / 50_000));
    c.show(plotted(smooth));
    expect(c.model()?.curves[0]?.lines).toHaveLength(1);
  });
});
