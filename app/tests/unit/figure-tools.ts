// Рисунок обратно в числа: проверки читают готовый SVG, а не запрос к ядру.
import type { Diagram, Envelope, FigureFormat, FigureRequest, JobRequest, StudyResult } from '../../contract';
import { envelope } from '../../contract';
import { Dictionary } from '../../i18n';
import type { LegendItem } from '../../plot/figure';
import type { Plotted } from '../../plot';
import { LOCI, PlotController, defaultSize, figureRequest, plotted } from '../../plot';
import { Words } from '../../view/words';
import { core } from './real';

export interface Box {
  left: number;
  top: number;
  right: number;
  bottom: number;
}

/** Контур файла: класс, текст, ломаные по вершинам и границы, мм. */
export interface Shape {
  kind: string;
  text: string;
  lines: [number, number][][];
  box: Box;
  attributes: Record<string, string>;
}

const boxOf = (points: [number, number][]): Box => ({
  left: Math.min(...points.map(([x]) => x)),
  top: Math.min(...points.map(([, y]) => y)),
  right: Math.max(...points.map(([x]) => x)),
  bottom: Math.max(...points.map(([, y]) => y)),
});

const MARKS: Record<string, string> = { '&amp;': '&', '&lt;': '<', '&quot;': '"' };

/** Разобрать SVG рисунка. */
export function parse(bytes: Uint8Array): { width: number; height: number; field: Box; shapes: Shape[] } {
  const svg = new TextDecoder().decode(bytes);
  const attributes = (tag: string) =>
    Object.fromEntries([...tag.matchAll(/ ([\w-]+)="([^"]*)"/g)].map(([, name = '', value = '']) => [name, value]));
  const [width = 0, height = 0] = (/viewBox="0 0 ([\d. ]+)"/.exec(svg)?.[1] ?? '').split(' ').map(Number);
  const clip = attributes(/<clipPath id="field">(<rect[^>]*>)/.exec(svg)?.[1] ?? '');
  const [x = 0, y = 0, w = 0, h = 0] = ['x', 'y', 'width', 'height'].map((name) => Number(clip[name]));
  const shapes = [...svg.matchAll(/<path [^>]*>/g)].map(([tag]): Shape => {
    const own = attributes(tag);
    const lines: [number, number][][] = [];
    for (const [, step, rest = ''] of (own.d ?? '').matchAll(/([MLQZ])([^MLQZ]*)/g)) {
      const n = rest.trim().split(' ').map(Number);
      if (step === 'M') lines.push([]);
      if (step !== 'Z') lines.at(-1)?.push([n.at(-2) ?? NaN, n.at(-1) ?? NaN]);
    }
    const text = (own['aria-label'] ?? '').replace(/&\w+;/g, (mark) => MARKS[mark] ?? mark);
    return { kind: own.class ?? '', text, lines, box: boxOf(lines.flat()), attributes: own };
  });
  return { width, height, field: { left: x, top: y, right: x + w, bottom: y + h }, shapes };
}

export const of = (file: ReturnType<typeof parse>, kind: string) => file.shapes.filter((s) => s.kind === kind);

/** Насколько два прямоугольника зашли друг на друга, мм. */
export const overlap = (a: Box, b: Box): number =>
  Math.min(Math.min(a.right, b.right) - Math.max(a.left, b.left), Math.min(a.bottom, b.bottom) - Math.max(a.top, b.top));

export const words = (lang: 'ru' | 'en' = 'ru') => new Words(new Dictionary(lang), core);

/** Легенда, какой её строит вкладка: у годографа — запись на серию. */
function legendOf(plot: PlotController, w: Words): LegendItem[] {
  const locus = LOCI.has(plot.sources[0]?.diagram.kind ?? 'process');
  const seen = new Set<string>();
  return (plot.model()?.curves ?? []).flatMap(({ series, style, held, caption, quiet, dots, mark }) => {
    if (quiet || (locus && seen.has(series))) return [];
    seen.add(series);
    return [{ style, held, text: locus ? w.rich('curve.branches') : caption, ...(dots && { dots }), ...(mark && { mark }) }];
  });
}

/** Запрос рисунка диаграммы из ответа ядра. */
export function requestOf(
  shown: Plotted,
  {
    held = [],
    formats = ['svg'],
    size,
    lang = 'ru',
  }: {
    held?: Plotted[];
    formats?: FigureFormat[];
    size?: { widthMm: number; heightMm: number };
    lang?: 'ru' | 'en';
  } = {},
): [FigureRequest, Float64Array[], PlotController] {
  const w = words(lang);
  const plot = new PlotController(core, w.plot, () => undefined);
  plot.setOptions({ marginArc: true, indicatorMarks: true });
  // Окно другого размера, чем лист: на рисунок это не влияет
  plot.resize(830, 480);
  plot.show(shown, held);
  const legend = legendOf(plot, w);
  const made = figureRequest(core, plot, size ?? defaultSize(core, shown.diagram.frame === 'equal', legend), {
    formats,
    grid: true,
    legend,
  });
  if (!made || 'severity' in made) throw new Error(`рисунка нет: ${shown.diagram.kind}, легенда ${legend.length}, ${JSON.stringify(made)}`);
  return [...made, plot];
}

const SYSTEM = { order: 'R' as const, elements: [], letters: {}, randomSeed: 0 };
export const jobOf = (study: JobRequest['study'], columns: Float64Array[]): Envelope<JobRequest> =>
  envelope({ system: SYSTEM, calc: { mode: 'main', pade: 4, step: '0.01', digits: 5, historyMb: 192 }, study }, columns);

/** Файлы рисунка: считает WASM. */
export function filesOf(request: FigureRequest, columns: Float64Array[]): Uint8Array[] {
  const { meta, blobs } = core.run(jobOf({ kind: 'figure', ...request }, columns));
  if (meta.t !== 'done') throw new Error(JSON.stringify(meta));
  return blobs;
}

export const shownOf = (result: Envelope<StudyResult>): Plotted => {
  const found = plotted(result);
  if (!found) throw new Error('в ответе нет диаграммы');
  return found;
};

/** Диаграмма из одной кривой: для чисел, которых в образцах нет. */
export function made(x: number[], y: number[], patch: Partial<Diagram> = {}): Plotted {
  const finite = (list: number[]) => list.filter(Number.isFinite);
  const range = (list: number[]) => {
    const [from, to] = [Math.min(...finite(list)), Math.max(...finite(list))];
    return from < to ? { from, to } : { from: from - 1, to: to + 1 };
  };
  const axis = { quantity: 'signal', unit: 'none', scale: 'linear', ticks: 'nice125' } as const;
  return {
    columns: [Float64Array.from(x), Float64Array.from(y)],
    diagram: {
      kind: 'process',
      frame: 'plain',
      x: { ...axis, quantity: 'time', unit: 's' },
      y: [axis],
      curves: [{ id: 'y', role: 'main', axis: 0, x: 0, y: 1, join: 'line', runs: [], jumps: [], subject: [] }],
      marks: [],
      guides: [],
      home: { x: range(x), y: [range(y)] },
      zoom: 'free',
      ...patch,
    },
  };
}
