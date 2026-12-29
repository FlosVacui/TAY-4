// Поля для расстановки подписей: сверка N-API и WASM, замер, проверки.
import type { LabelRequest, SyncRequest } from '../../contract';
import type { FieldLabel, FieldScene } from '../../plot/labels';
import { labelRequest } from '../../plot/labels';

/**
 * Семейство годографов с запаздыванием в точках поля: `curves` спиралей по
 * `points` точек, на каждой `marks` отметок частот.
 */
export function crowd(curves: number, points: number, marks: number, width = 830, height = 480) {
  const spiral = (c: number, t: number): [number, number] => {
    const [r, a] = [0.9 * height * Math.exp(-0.55 * t), -(1.1 + 0.35 * c) * t];
    return [0.55 * width + r * Math.cos(a), 0.45 * height - r * Math.sin(a)];
  };
  const lines = Array.from({ length: curves }, (_, c) =>
    Float32Array.from(Array.from({ length: points }, (__, i) => spiral(c, (6 * i) / (points - 1))).flat()),
  );
  const labels = lines.flatMap((_, series) =>
    Array.from({ length: marks }, (__, point): FieldLabel => {
      const [x, y] = spiral(series, (3 * (point + 1)) / marks);
      return {
        id: `mark-${series}-${point}`,
        priority: series === 0 ? 3 : 4,
        series,
        point,
        x,
        y,
        radius: 4.75,
        text: [
          { text: 'ω', style: 'italic' },
          { text: ` = 0,${2786 * (point + 1)}`, style: 'normal' },
        ],
      };
    }),
  );
  const ticks = (size: number, step: number) =>
    Array.from({ length: Math.floor(size / step) }, (_, i) => ({ at: (i + 0.5) * step, label: '' }));
  const scene: FieldScene = {
    width,
    height,
    fontSize: 12,
    leastScript: 12,
    curves: lines.map((line) => [line]),
    guides: [
      { kind: 'criticalPoint', line: Float32Array.of(0.4 * width, 0.45 * height), closed: false },
      { kind: 'level', line: Float32Array.of(0, 0.45 * height, width, 0.45 * height), closed: false },
    ],
    markers: [
      { radius: 4.75, at: labels.flatMap(({ x, y }) => [x, y]) },
      { radius: 4.5, at: [0.4 * width, 0.45 * height] },
      // Отличительные маркеры через 90 точек
      ...lines.map((line) => ({ radius: 3.4, at: line.filter((_, i) => Math.floor(i / 2) % 160 === 80) })),
    ],
    xTicks: ticks(width, 80),
    yTicks: ticks(height, 50),
    moving: false,
  };
  return { scene, labels };
}

const ask = (request: LabelRequest, columns: Float64Array[]) => ({
  request: { kind: 'placeLabels', request } satisfies SyncRequest,
  columns,
});

/** Запросы, на которых сверяются N-API и WASM. */
export const LABEL_CASES = [
  [9, 2000, 6, 830, 480] as const,
  [5, 700, 6, 620, 290] as const,
  [3, 300, 12, 260, 220] as const,
].flatMap(([curves, points, marks, width, height]) => {
  const { scene, labels } = crowd(curves, points, marks, width, height);
  const [request, columns] = labelRequest(scene, labels);
  const required = request.labels.map((l) => ({ ...l, priority: 1 + (l.point % 4) }));
  const events = request.labels.map((l) => ({ ...l, event: String(l.point) }));
  return [
    ask(request, columns),
    ask({ ...request, labels: events }, columns),
    ask({ ...request, labels: required, strip: { kind: 'auto' } }, columns),
    ask({ ...request, labels: required, strip: { kind: 'fixed', height: 60 } }, columns),
    ask({ ...request, labels: required, moving: true }, columns),
  ];
});
