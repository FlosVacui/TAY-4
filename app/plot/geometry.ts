import type { Range, Scale, Viewport } from '../contract';

/** Клип координат (М-H-004): точка 1e30 уходит за край, а не ломает рисунок. */
const CLIP = 16_000;
const clip = (v: number) => Math.min(CLIP, Math.max(-CLIP, v));

/** Перевод «значение ↔ точка поля» одной оси. */
export interface AxisMap {
  to(value: number): number;
  from(point: number): number;
}

/** `flip` — ось y: вверх растёт значение, а не координата. */
export function axisMap(range: Range, scale: Scale, size: number, flip: boolean): AxisMap {
  const log = scale === 'log10';
  const [a, b] = log ? [Math.log10(range.from), Math.log10(range.to)] : [range.from, range.to];
  const k = size / (b - a);
  return {
    to(value) {
      const at = ((log ? Math.log10(value) : value) - a) * k;
      return clip(flip ? size - at : at);
    },
    from(point) {
      const at = a + (flip ? size - point : point) / k;
      return log ? 10 ** at : at;
    },
  };
}

/** Равный масштаб: расширить область вокруг центра (М-H-006b, п. 5). */
export function equalize(view: Viewport, width: number, height: number): Viewport {
  const [y] = view.y;
  if (!y || width <= 0 || height <= 0) return view;
  const k = Math.max((view.x.to - view.x.from) / width, (y.to - y.from) / height);
  const around = (r: Range, size: number): Range => {
    const c = (r.from + r.to) / 2;
    return { from: c - (k * size) / 2, to: c + (k * size) / 2 };
  };
  return { x: around(view.x, width), y: [around(y, height)] };
}
