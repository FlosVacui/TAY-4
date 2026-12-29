import type { AxisMap } from './geometry';

/** Столбцы одной кривой. */
export interface Points {
  x: Float64Array;
  y: Float64Array;
}

const growing = new WeakMap<Float64Array, boolean>();

/** Абсциссы не убывают; ответ запоминается: столбец не меняется. */
function isGrowing(x: Float64Array): boolean {
  let known = growing.get(x);
  if (known === undefined) {
    known = true;
    let last = -Infinity;
    for (const v of x) {
      if (Number.isNaN(v)) continue;
      if (v < last) {
        known = false;
        break;
      }
      last = v;
    }
    growing.set(x, known);
  }
  return known;
}

/** Расстояние, ближе которого точку произвольной кривой не видно. */
const NEAR = 0.5;

/**
 * Ломаные кривой. Нечисловая точка рвёт линию (М-H-018, п. 4). Прореживание
 * только выбирает из готовых точек: в каждом столбце экрана остаются первая,
 * последняя и крайние по высоте, то есть не больше четырёх. `detail` — столбцов в
 * одной точке поля.
 */
export function trace({ x, y }: Points, mx: AxisMap, my: AxisMap, width: number, detail = 1): Float32Array[] {
  const lines: Float32Array[] = [];
  let path: number[] = [];
  const close = () => {
    if (path.length > 2) lines.push(Float32Array.from(path));
    else if (path.length === 2) lines.push(Float32Array.of(...path, ...path));
    path = [];
  };
  const add = (i: number) => path.push(mx.to(x[i] ?? NaN), my.to(y[i] ?? NaN));
  const simple = isGrowing(x);
  const right = Math.ceil(width * detail) + 1;
  // Столбец экрана: всё левее поля — один, всё правее — тоже один
  const columnOf = (i: number) => {
    const px = mx.to(x[i] ?? NaN);
    return px < 0 ? -1 : px > width ? right : Math.floor(px * detail);
  };

  let column = NaN;
  let first = 0;
  let last = -1;
  let low = 0;
  let high = 0;
  const flush = () => {
    if (last < first) return;
    if (column === -1) add(last);
    else if (column === right) add(first);
    else for (const i of new Set([first, low, high, last].sort((a, b) => a - b))) add(i);
    last = -1;
    first = 0;
  };
  let near: [number, number] | null = null;

  for (let i = 0; i < x.length; i += 1) {
    if (!Number.isFinite(x[i]) || !Number.isFinite(y[i])) {
      if (simple) flush();
      close();
      column = NaN;
      near = null;
      continue;
    }
    if (!simple) {
      const at: [number, number] = [mx.to(x[i] ?? 0), my.to(y[i] ?? 0)];
      const end = i + 1 === x.length || !Number.isFinite(x[i + 1]) || !Number.isFinite(y[i + 1]);
      if (near && !end && Math.hypot(at[0] - near[0], at[1] - near[1]) < NEAR / detail) continue;
      path.push(...at);
      near = at;
      continue;
    }
    const next = columnOf(i);
    if (next !== column) {
      flush();
      column = next;
      first = low = high = i;
    }
    last = i;
    if ((y[i] ?? 0) < (y[low] ?? 0)) low = i;
    if ((y[i] ?? 0) > (y[high] ?? 0)) high = i;
  }
  if (simple) flush();
  close();
  return lines;
}

/** Точка на самом краю поля из-за округления бывает чуть за ним. */
const EDGE = 0.01;
/** Место на поле шириной `size`; `NaN` — за полем. */
export const within = (v: number, size: number) => (v >= -EDGE && v <= size + EDGE ? Math.min(size, Math.max(0, v)) : NaN);

/**
 * Маркеры вдоль кривой через `step` точек пути, начало сдвинуто по номеру
 * кривой. Рисунок в файл берёт их отсюда же, со своим шагом. Ближе трети шага к
 * отметкам `marks` (x0, y0, x1, y1…) и к другому маркеру этой кривой маркер не
 * ставится (3.4, раздел 4): дребезжащая линия на миллиметр поля проходит много.
 */
export function markersAlong(
  lines: Float32Array[],
  step: number,
  index: number,
  width: number,
  height: number,
  marks: readonly number[] = [],
): Float32Array {
  const out: number[] = [];
  const near = (x: number, y: number) => {
    for (const taken of [marks, out]) {
      for (let i = 0; i < taken.length; i += 2) {
        if (Math.hypot((taken[i] ?? 0) - x, (taken[i + 1] ?? 0) - y) < step / 3) return true;
      }
    }
    return false;
  };
  let path = step * (0.35 + 0.07 * index);
  for (const line of lines) {
    // Одинокая точка между разрывами: линии у неё нет, без маркера её не видно
    const [ax = 0, ay = 0, bx, by] = line;
    if (line.length === 4 && ax === bx && ay === by) {
      const [x, y] = [within(ax, width), within(ay, height)];
      if (!Number.isNaN(x) && !Number.isNaN(y)) out.push(x, y);
    }
    for (let i = 2; i + 1 < line.length; i += 2) {
      const [x0 = 0, y0 = 0, x1 = 0, y1 = 0] = line.subarray(i - 2, i + 2);
      path += Math.hypot(x1 - x0, y1 - y0);
      if (path < step) continue;
      if (x1 < 0 || x1 > width || y1 < 0 || y1 > height || near(x1, y1)) continue;
      path = 0;
      out.push(x1, y1);
    }
  }
  return Float32Array.from(out);
}

/** Ближайшая к точке экрана точка кривой: номер и квадрат расстояния. */
export function nearest(
  { x, y }: Points,
  mx: AxisMap,
  my: AxisMap,
  px: number,
  py: number,
): { index: number; far: number } | null {
  let best: { index: number; far: number } | null = null;
  for (let i = 0; i < x.length; i += 1) {
    if (!Number.isFinite(x[i]) || !Number.isFinite(y[i])) continue;
    const far = (mx.to(x[i] ?? 0) - px) ** 2 + (my.to(y[i] ?? 0) - py) ** 2;
    if (!best || far < best.far) best = { index: i, far };
  }
  return best;
}
