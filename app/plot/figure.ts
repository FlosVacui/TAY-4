// Рисунок в файл: та же модель поля, что у окна, но размером с лист. Кривые,
// отметки, деления и места подписей второй раз не считаются по другим правилам —
// меняется только размер поля.
import type { FigureFormat, FigureRequest, FigureStyle, MarkKind, Problem, SyncCore } from '../contract';
import type { Rich } from '../i18n';
import type { PlotController } from './controller';
import { LOCI } from './controller';
import { column } from './labels';
import type { CurveStyle } from './model';

/** Логических точек в миллиметре: 96 на дюйм, поэтому 9 pt — это 12 точек экрана. */
const PX = 96 / 25.4;
/** Метки вдоль кривой — через 20 мм (3.4, раздел 10). */
const STEP = 20 * PX;
/** Прореживание — по точкам PNG: 300 на дюйм против 96. */
const DETAIL = 3;
/** Строк легенды, которые помещаются в обычную высоту рисунка. */
const ROWS = 2;
/** Лист не выше, мм: столько принимает и ядро. */
const MOST = 500;
/** Высота строки легенды, мм: полтора кегля. */
const ROW = 18 / PX;

/** Образец в легенде: линия с маркером, а без линии (`dots`) — только знак. */
export interface LegendItem {
  style: CurveStyle;
  text: Rich;
  held: boolean;
  dots?: boolean;
  mark?: MarkKind;
}

export interface FigureSize {
  widthMm: number;
  heightMm: number;
}

/**
 * Номера стилей на бумаге. В окне у семейства один свой цвет, а номера его кривых
 * совпадают с номерами снимков. На бумаге цвета нет, поэтому семейство берёт номера,
 * которых у снимков нет; кончились — по кругу (3.4, раздел 4).
 */
function paperIndex(styles: readonly CurveStyle[]): (style: CurveStyle) => number {
  const taken = new Set(styles.flatMap(({ role, index }) => (role === 'family' ? [] : [index])));
  const all = [1, 2, 3, 4, 5, 6, 7, 8];
  const free = all.some((n) => !taken.has(n)) ? all.filter((n) => !taken.has(n)) : all;
  const own = [...new Set(styles.flatMap(({ role, index }) => (role === 'family' ? [index] : [])))];
  return ({ role, index }) => (role === 'family' ? (free[own.indexOf(index) % free.length] ?? index) : index);
}

/**
 * Размер по умолчанию: во всю ширину текста, у равных осей — квадрат (3.4, раздел
 * 10). Легенда длиннее двух строк удлиняет рисунок, а не отнимает место у поля.
 */
export function defaultSize(core: SyncCore, equal: boolean, legend: readonly LegendItem[]): FigureSize {
  const size = equal ? { widthMm: 120, heightMm: 120 } : { widthMm: 165, heightMm: 100 };
  // Лист с запасом: считаются только строки
  const answer = core.ask({ kind: 'figureLayout', ...size, heightMm: MOST, yLabels: [], legend: legend.map((l) => l.text) });
  const rows = answer.ok ? new Set(answer.reply.layout.legend.map(({ at }) => at.y)).size : 0;
  return { ...size, heightMm: Math.min(MOST, size.heightMm + Math.max(0, rows - ROWS) * ROW) };
}

/** Запрос рисунка и его столбцы; `Problem` — такой не построить, `null` — рисовать нечего. */
export function figureRequest(
  core: SyncCore,
  plot: PlotController,
  size: FigureSize,
  options: { formats: FigureFormat[]; grid: boolean; legend: readonly LegendItem[] },
): [FigureRequest, Float64Array[]] | Problem | null {
  const { formats, grid, legend } = options;
  const sheet = plot.twin();
  // Место под числа зависит от чисел, а они — от размера поля. Все уже виденные
  // числа остаются в счёте, поэтому поле только сужается и повторы кончаются
  const yLabels: string[][] = [[], []];
  for (;;) {
    const answer = core.ask({ kind: 'figureLayout', ...size, yLabels, legend: legend.map((l) => l.text) });
    if (!answer.ok) return answer.problem;
    const { layout } = answer.reply;
    sheet.metrics({ markerStep: STEP, fontSize: layout.font, leastScript: 0, detail: DETAIL });
    sheet.resize(layout.field.width, layout.field.height);
    const model = sheet.model();
    if (!model) return null;
    const fresh = model.yTicks.map((ticks, axis) =>
      ticks.map(({ label }) => label).filter((label) => label !== '' && !yLabels[axis]?.includes(label)),
    );
    if (fresh.some((labels) => labels.length > 0)) {
      fresh.forEach((labels, axis) => yLabels[axis]?.push(...labels));
      continue;
    }
    // Корни годографа — маркеры своей ветви: отметок гуще трети шага, и другим знаком
    // они закрыли бы её стиль. Полюсы, нули, корни самой системы и выход на границу —
    // своими знаками
    const locus = LOCI.has(plot.sources[0]?.diagram.kind ?? 'process');
    const isRoot = ({ kind, current }: { kind: MarkKind; current?: boolean }) => locus && kind === 'root' && !current;
    const rooted = new Set<string>();
    const rootsOf = (series: string, dots?: boolean) => {
      if (rooted.has(series)) return [];
      rooted.add(series);
      // Облако корней и так нарисовано точками
      return dots ? [] : model.marks.filter((m) => isRoot(m) && m.series === series).flatMap(({ x, y }) => [x, y]);
    };
    const indexOf = paperIndex(model.curves.map(({ style }) => style));
    const styleOf = (style: CurveStyle, held: boolean): FigureStyle => ({
      index: indexOf(style),
      held,
      second: style.role === 'second' || style.second === true,
    });
    const columns: Float64Array[] = [];
    const add = (points: Float64Array) => columns.push(points) - 1;
    const request: FigureRequest = {
      formats,
      ...size,
      layout,
      grid,
      xTicks: model.xTicks,
      yTicks: model.yTicks,
      axisNames: model.axisNames,
      curves: model.curves.map(({ series, style, held, quiet, lines, markers, mark, dots }) => ({
        style: styleOf(style, held),
        quiet: quiet ?? false,
        line: add(column(lines)),
        // Два знака на одной точке на бумаге слились бы: цвета нет
        markers: add(mark && !isRoot({ kind: mark }) ? new Float64Array() : Float64Array.of(...markers, ...rootsOf(series, dots))),
      })),
      guides: model.guides.map(({ kind, line, closed }) => ({ kind, line: add(Float64Array.from(line)), closed })),
      marks: model.marks.filter((m) => !isRoot(m)).map(({ kind, x, y, style }) => ({ kind, index: indexOf(style), at: { x, y } })),
      labels: model.labels.map(({ x, y, text }) => ({ at: { x, y }, text })),
      legend: legend.map(({ style, held, dots, mark }) => ({
        style: styleOf(style, held),
        line: !dots,
        // Точка мельче выхода на границу: тот на бумаге тоже залит
        ...(mark && !isRoot({ kind: mark }) && { mark: locus && mark === 'current' ? ('root' as const) : mark }),
      })),
    };
    return [request, columns];
  }
}
