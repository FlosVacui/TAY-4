import type { FieldPoint, LabelRequest, LabelSide, LabelSpec, SyncCore } from '../contract';
import type { Rich } from '../i18n';
import type { PlotModel, Tick } from './model';

/** Подпись поля: слова готовы, место найдёт ядро. */
export interface FieldLabel {
  /** Имя, которое не меняется от перерисовки к перерисовке. */
  id: string;
  /** Чья: имя серии. Общая для всех — не задана. */
  owner?: string;
  /**
   * 1 — критическое место, 2 — выбор пользователя, 3 — сравнение, 4 — повторы.
   * Подписи 1 и 2 обязательны.
   */
  priority: 1 | 2 | 3 | 4;
  /** Номер кривой в легенде и точки на ней: порядок среди равных. */
  series: number;
  point: number;
  /** Общее имя подписей об одном и том же: из них на поле встаёт одна. */
  event?: string;
  x: number;
  y: number;
  /** Радиус своей отметки; отметки нет — 0. */
  radius: number;
  /** Свободная сторона экстремума. */
  free?: LabelSide;
  text: Rich;
}

/** Что нарисовано на поле: подписи это обходят. */
export interface FieldScene {
  width: number;
  height: number;
  fontSize: number;
  /** Ломаные каждой кривой. */
  curves: Float32Array[][];
  guides: PlotModel['guides'];
  /** Отметки по размерам: радиус и места x0, y0, x1, y1… */
  markers: { radius: number; at: ArrayLike<number> }[];
  xTicks: Tick[];
  yTicks: Tick[];
  /** Идёт жест: только обязательные и без выносок. */
  moving: boolean;
}

export interface PlacedLabels {
  labels: PlotModel['labels'];
  /** Выноски: опорные линии вида `leader`. */
  leaders: PlotModel['guides'];
  /** Кто не вошёл и почему. */
  missed: NonNullable<PlotModel['missed']>;
}

/** Сдвиги индекса в кеглях — те же, что у рисующего кода. */
const SCRIPT = { sub: 0.25, sup: 0.35 };
/** Кегль индекса: три четверти, но не мельче 12 точек и не крупнее самой подписи. То же у ядра. */
const scriptOf = (size: number) => Math.max(0.75 * size, Math.min(size, 12));
/** Отступы — `labels.md`, «Геометрия». */
const GAPS = { edge: 6, text: 6, data: 4, own: 6, padX: 4, padY: 2, leader: 2, shoulder: 12 };
/** Длина выноски: в малом поле и в широком. */
const REACH = { small: 96, wide: 160 };
/** Ширина широкого поля. Считается по полю, а не по окну: у файла окна нет (R-uib-34). */
const WIDE = 1000;
/** Линии данных: подпись их не закрывает. Дуга запаса лежит на той же окружности. */
const DATA = new Set<PlotModel['guides'][number]['kind']>(['unitCircle', 'marginArc']);

/** Ломаные одним столбцом; за каждой — пара NaN, это разрыв. */
export function column(lines: readonly ArrayLike<number>[]): Float64Array {
  const out = new Float64Array(lines.reduce((n, line) => n + line.length + 2, 0));
  let at = 0;
  for (const line of lines) {
    out.set(line, at);
    at += line.length;
    out[at] = out[at + 1] = NaN;
    at += 2;
  }
  return out;
}

const spec = ({ id, priority, series, point, event, x, y, radius, free, text }: FieldLabel): LabelSpec => ({
  id,
  priority,
  // Пока выбранной бывает только текущая кривая: её подписи выше приоритетом
  series,
  point,
  ...(event !== undefined && { event }),
  at: { x, y },
  radius,
  ...(free && { free }),
  text,
});

/** Запрос `placeLabels` и его столбцы. */
export function labelRequest(scene: FieldScene, labels: readonly FieldLabel[]): [LabelRequest, Float64Array[]] {
  const { width, height, fontSize: size } = scene;
  const columns: Float64Array[] = [];
  const col = (lines: readonly ArrayLike<number>[]) => columns.push(column(lines)) - 1;
  const places = (ticks: Tick[]) => ticks.map((t) => t.at);
  // Точка (−1, j0) — отметка, прочие опорные — линии
  const guides = scene.guides.filter((g) => g.kind !== 'criticalPoint');
  const request: LabelRequest = {
    width,
    height,
    font: { size, script: scriptOf(size), sub: SCRIPT.sub * size, sup: SCRIPT.sup * size },
    gaps: { ...GAPS, reach: width >= WIDE ? REACH.wide : REACH.small },
    lines: [
      ...scene.curves.map((lines) => ({ col: col(lines), kind: 'data' as const })),
      ...guides.map(({ kind, line, closed }) => ({
        col: col([closed ? [...line, ...line.subarray(0, 2)] : line]),
        kind: DATA.has(kind) ? ('data' as const) : ('guide' as const),
      })),
    ],
    // У отметок разрывов нет: лишняя точка стала бы отметкой
    markers: scene.markers.map(({ radius, at }) => ({ col: columns.push(Float64Array.from(at)) - 1, radius })),
    gridX: places(scene.xTicks),
    gridY: places(scene.yTicks),
    // Шкалы и названия осей стоят за полем, на самом поле занятых мест пока нет
    busy: [],
    labels: labels.map(spec),
    moving: scene.moving,
    // Полосу пояснений под полем окно пока не рисует
    strip: { kind: 'off' },
  };
  return [request, columns];
}

/** Расставить подписи по правилам ядра: свой сдвиг здесь не считается. */
export function placeLabels(core: SyncCore, scene: FieldScene, all: readonly FieldLabel[]): PlacedLabels {
  // Без слов показывать нечего
  const labels = all.filter((l) => l.text.some((part) => part.text !== ''));
  if (labels.length === 0) return { labels: [], leaders: [], missed: [] };
  const [request, columns] = labelRequest(scene, labels);
  const own = new Map(labels.map((l) => [l.id, l]));
  const textOf = (id: string) => own.get(id)?.text ?? [];
  const answer = core.ask({ kind: 'placeLabels', request }, columns);
  if (!answer.ok) {
    const missed = labels.map(({ text, owner, priority }) => ({
      ...(owner !== undefined && { series: owner }),
      text,
      reason: 'failed' as const,
      required: priority <= 2,
    }));
    return { labels: [], leaders: [], missed };
  }
  const { placed, missed } = answer.reply.placement;
  // Частота не вошла ни у одной кривой — это одна подпись, а не пять
  const lost = new Set<string>();
  const once = (id: string) => {
    const name = own.get(id)?.event ?? id;
    return !lost.has(name) && lost.add(name);
  };
  const flat = (points: FieldPoint[]) => Float32Array.from(points.flatMap(({ x, y }) => [x, y]));
  return {
    labels: placed.map(({ id, at }) => ({ x: at.x, y: at.y, text: textOf(id) })),
    leaders: placed
      .filter((p) => p.leader.length > 0)
      .map((p) => ({ kind: 'leader' as const, line: flat(p.leader), closed: false })),
    // Повтор — не потеря: то же число стоит у другой кривой
    missed: missed
      .filter((m) => m.reason !== 'repeated' && once(m.id))
      .map(({ id, reason, required }) => {
        const series = own.get(id)?.owner;
        return { ...(series !== undefined && { series }), text: textOf(id), reason, required };
      }),
  };
}
