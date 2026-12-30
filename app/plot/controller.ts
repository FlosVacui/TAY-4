import type {
  CursorPart,
  Curve,
  Diagram,
  DiagramKind,
  Envelope,
  Guide,
  Mark,
  MarkKind,
  PointCode,
  Quantity,
  Range,
  StudyResult,
  SyncCore,
  Unit,
  ViewAction,
  Viewport,
} from '../contract';
import { streamOf } from '../contract';
import type { Rich } from '../i18n';
import type { AxisMap } from './geometry';
import { axisMap, equalize } from './geometry';
import type { FieldLabel } from './labels';
import { placeLabels } from './labels';
import type { CurveStyle, GuideKind, PlotInput, PlotMetrics, PlotModel, Tick } from './model';
import { thin } from './thin';
import type { Points } from './trace';
import { markersAlong, nearest, trace, within } from './trace';

/** Слова диаграммы: их даёт `view`, сам слой словаря не знает. */
export interface PlotTexts {
  lang: 'ru' | 'en';
  /** Название оси: обозначение и единица. */
  axis(quantity: Quantity, unit: Unit): Rich;
  curve(diagram: Diagram, curve: Curve): Rich;
  /** «ω = 1,671 рад/с» строкой. */
  value(quantity: Quantity, unit: Unit, text: string): string;
  /** Почему точка особая; пусто — слова нет. */
  point(code: PointCode): string;
  /** То же подписью у отметки. */
  mark(quantity: Quantity, text: string): Rich;
}

/** Диаграмма с её столбцами. */
export interface Plotted {
  diagram: Diagram;
  columns: Float64Array[];
  /** Серия снимка; у текущей не задана. */
  series?: string;
  /** Стиль всей серии. Не задан — стили по порядку кривых. */
  style?: CurveStyle;
  /** Подпись у конца кривой: значение A у семейства. */
  tag?: Rich;
  /** Прежний ответ, пока считается новый: кривая видна, чисел её на поле нет. */
  stale?: boolean;
}

/** Имя текущей серии. */
const CURRENT = 'current';

/** Что показать помимо самих кривых. */
export interface PlotOptions {
  /** Единичная окружность и дуга запаса по фазе. */
  marginArc: boolean;
  /** Отметки показателей. */
  indicatorMarks: boolean;
  /** Параметр тянут ползунком: подписи — только обязательные (`labels.md`). */
  moving?: boolean;
  /** Провести оси через ноль и −180° (3.4, разделы 8 и 10). */
  axes?: boolean;
  /** Цвета нет: ветви годографа — одна линия и один маркер, как при снимках. */
  mono?: boolean;
}

interface Shown {
  curve: Curve;
  points: Points;
  param: Float64Array | null;
  style: CurveStyle;
  caption: Rich;
  held: boolean;
  series: string;
  tag?: Rich;
  stale: boolean;
  diagram: Diagram;
}

interface Cursor {
  /** Номер в списке показанных кривых. */
  curve: number;
  index: number;
  /**
   * Где он поставлен: ω или A, а у кривой без параметра — абсцисса. По нему
   * курсор находит место в новом ответе: сетка там другая. Нет — точки ничем не
   * помечены.
   */
  at: number | null;
}

/** Ближайшая к щелчку точка. */
interface Hit {
  curve: number;
  index: number;
  far: number;
}

/** Точки без линий, уже разложенные по клеткам поля. */
interface Cloud {
  /** Столбец x: пара столбцов растёт вместе, но заменить могут и один. */
  x: object;
  /** Для какой области и размера. */
  field: string;
  cell: number;
  /** Сколько точек разложено. */
  count: number;
  seen: Uint8Array;
  spots: Float32Array;
  length: number;
}

/** Больше стольких точек — и клетка, где видна одна, крупнее самой точки экрана. */
const DENSE = 2000;
/** Сторона крупной клетки, точек экрана: меньше самой отметки. */
const CELL = 3;
/** Отметок в облаке: рисуется каждая, и больше кадр не выдержит. Клетка растёт. */
const SPOTS = 3000;
/**
 * Точек у ветви после прореживания. У корней на пределе точности ветвь мечется
 * по облаку, и отрезки закрасили бы его сплошь: тогда рисуются сами точки.
 */
const PATH = 6000;

/** Радиус прилипания, точек (М-H-017). */
const SNAP = 20;
/** Рамка меньше этого — щелчок (М-H-013). */
const BOX = 4;
const STYLES = 9;
/** Подписей об участках без значения — не больше этого: остальное в замечаниях. */
const HOLES = 4;
/**
 * Радиусы отметок вместе с обводкой: токены `plot.marker-r`, `marker-r-small` и
 * `crit-r`. Корень рисуется в 0,6 радиуса.
 */
const RADIUS = { mark: 4.75, root: 3.15, small: 3.4, critical: 4.5 };
const radiusOf = (kind: MarkKind) => (kind === 'root' ? RADIUS.root : RADIUS.mark);
/** Ближе этого числа сетки и среза совпадают во всех знаках подписи сетки. */
const NEAR = 5e-4;
/** Высота, которую у поля отнимает строка замечаний, с переносом на вторую. */
const NOTE = 64;
const EMPTY = new Float64Array();
const EMPTY_SPOTS = new Float32Array();
/** Стиль фона: последний, у лучших вариантов его не бывает. */
const QUIET = STYLES - 1;

/** Рядовой вариант поиска минимума. */
const quietly = ({ kind }: Diagram, { role }: Curve): boolean => kind === 'minimumError' && role === 'branch';
/** Индекс на экране не мельче, точек (R-uib-33). */
const SCREEN_SCRIPT = 12;
const MINUS_ONE: Rich = [{ text: '\u22121', style: 'normal' }];
/** Годографы: ветви одной серии — одна система при разных A или K. */
export const LOCI: ReadonlySet<DiagramKind> = new Set(['rootLocus', 'rootLocusK']);
/** Опорные линии, общие для всех серий. */
const COMMON = new Set<Guide['kind']>(['criticalPoint', 'criticalLevel', 'unitCircle']);
const INDICATOR_MARKS = new Set([
  'gainCrossover',
  'phaseCrossover',
  'resonance',
  'bandwidth',
  'peak',
  'settling',
  'critical',
]);

/**
 * Приоритет подписи отметки (`labels.md`, «Что показывать»). У прочих — 3:
 * сетка частот и остальные характеристики кривой.
 */
const PRIORITY: Partial<Record<MarkKind, 1 | 2>> = {
  critical: 1,
  gainCrossover: 2,
  phaseCrossover: 2,
  peak: 2,
  settling: 2,
  stableCycle: 2,
  unstableCycle: 2,
};
/** Экстремумы: над максимумом свободно. */
const EXTREMA = new Set<MarkKind>(['peak', 'resonance']);

/** Отметка в точках поля. */
interface FieldMark {
  mark: Mark;
  /** Постоянное имя: номер расчёта и отметки в нём. */
  id: string;
  /** Номер кривой в легенде. */
  series: number;
  /** Чья: имя серии. */
  owner: string;
  point: number;
  x: number;
  y: number;
  style: CurveStyle;
}

/** Параметр вдоль кривой: ω, A, время; без него — растущая абсцисса. */
const alongOf = ({ param, points, curve }: Shown): Float64Array | null =>
  param ?? (curve.join === 'line' ? points.x : null);

/** Номер точки, чей параметр ближе всего к `at`; точки без значения не в счёт. */
function closest(shown: Shown, at: number): number | null {
  const along = alongOf(shown);
  if (!along) return null;
  const { y } = shown.points;
  let best: number | null = null;
  let far = Infinity;
  for (let i = 0; i < along.length; i += 1) {
    const d = Math.abs((along[i] ?? NaN) - at);
    if (d < far && Number.isFinite(y[i])) [best, far] = [i, d];
  }
  return best;
}

/** Взять диаграмму из ответа. */
export const plotted = (result: Envelope<StudyResult>, index = 0): Plotted | null => {
  const diagram = result.meta.diagrams[index];
  return diagram ? { diagram, columns: result.columns } : null;
};

/**
 * Геометрия одной диаграммы: видимая область и её история, курсоры, перевод в
 * точки поля. Деления, область после жеста и числа даёт ядро.
 */
export class PlotController implements PlotInput {
  readonly #core: SyncCore;
  readonly #changed: () => void;
  #texts: PlotTexts;
  #options: PlotOptions = { marginArc: false, indicatorMarks: true };
  #size = { width: 0, height: 0 };
  #metrics: PlotMetrics = { markerStep: 90, fontSize: 12 };
  #current: Plotted | null = null;
  #held: Plotted[] = [];
  /** Чьи показатели отмечены на поле. */
  #selected = CURRENT;
  #view: Viewport | null = null;
  #history: Viewport[] = [];
  #cursors: Cursor[] = [];
  #drag: { x: number; y: number; view: Viewport } | null = null;
  /** Поле сейчас двигают мышью. */
  #panning = false;
  #cache: PlotModel | null = null;
  /** Курсоры в `#cache` — нынешние. */
  #aimed = true;
  /** Модель пересобирается из-за нового размера поля, а не новой картины. */
  #resized = false;
  /** Поле, на котором не вошли подписи, и сколько их. */
  #crowded: { width: number; height: number; count: number } | null = null;
  /** Разложенные облака: растущему столбцу досчитываются только новые точки. */
  readonly #clouds = new WeakMap<object, Cloud>();
  /** Ломаные вариантов перебора по столбцу y. */
  readonly #lines = new WeakMap<Float64Array, { field: string; lines: Float32Array[] }>();

  /** `changed` вызывается, когда жест изменил модель. */
  constructor(core: SyncCore, texts: PlotTexts, changed: () => void) {
    this.#core = core;
    this.#texts = texts;
    this.#changed = changed;
  }

  setTexts(texts: PlotTexts): void {
    this.#texts = texts;
    this.#cache = null;
  }

  setOptions(options: PlotOptions): void {
    const now = this.#options;
    const same =
      options.marginArc === now.marginArc &&
      options.indicatorMarks === now.indicatorMarks &&
      (options.moving ?? false) === (now.moving ?? false);
    if (same) return;
    this.#options = options;
    this.#cache = null;
  }

  /** Новый ответ. Область пользователя остаётся, пока вид диаграммы тот же. */
  show(next: Plotted | null, held: Plotted[] = []): void {
    if (next === this.#current && held === this.#held) return;
    const before = this.#lead?.diagram.kind;
    this.#current = next;
    this.#held = held;
    if (this.#lead?.diagram.kind !== before) this.#forget();
    const shown = this.#shown();
    this.#cursors = this.#cursors.flatMap((c) => {
      const s = shown[c.curve];
      if (!s) return [];
      const index = c.at === null ? c.index : closest(s, c.at);
      return index === null || index >= s.points.x.length ? [] : [{ ...c, index }];
    });
    this.#cache = null;
  }

  /** Выбрать серию: её отметки показаны вместо отметок текущей. */
  select(series: string): void {
    if (series === this.#selected) return;
    this.#selected = series;
    this.#cache = null;
  }

  /** По чему построены оси: текущая, а пока её нет — выбранный или первый снимок. */
  get #lead(): Plotted | null {
    return this.#current ?? this.#held.find((h) => h.series === this.#selected) ?? this.#held[0] ?? null;
  }

  /** Другой вариант: область и курсоры — от прежней диаграммы. */
  reset(): void {
    this.#forget();
    this.#current = null;
    this.#held = [];
    this.#selected = CURRENT;
    this.#cache = null;
  }

  get source(): Plotted | null {
    return this.#lead;
  }

  /** Диаграмма выбранной серии: её берут рисунок и таблица кривых. `null` — её ещё нет. */
  get chosen(): Plotted | null {
    if (this.#selected === CURRENT) return this.#current;
    return this.#held.find((h) => h.series === this.#selected && !h.stale) ?? null;
  }

  /**
   * Та же картина для листа: область, серии и показатели — нынешние, а размер поля
   * свой. Курсоров и жестов на ней нет.
   */
  twin(): PlotController {
    const twin = new PlotController(this.#core, this.#texts, () => undefined);
    twin.#options = { ...this.#options, moving: false, axes: true, mono: true };
    twin.#current = this.#current;
    twin.#held = this.#held;
    twin.#selected = this.#selected;
    twin.#view = this.#view;
    return twin;
  }

  /** Видимая область: для «Выбора области». */
  get viewport(): Viewport | null {
    const diagram = this.#lead?.diagram;
    if (!diagram) return null;
    const { width, height } = this.#size;
    const view = this.#view ?? this.#home(diagram.home);
    return diagram.frame === 'equal' ? equalize(view, width, height) : view;
  }

  /** Исходная область: в ней видны и закреплённые кривые (FR-GRF-028). */
  #home(own: Viewport): Viewport {
    const kind = this.#lead?.diagram.kind;
    const span = (a: Range, b: Range | undefined): Range =>
      b ? { from: Math.min(a.from, b.from), to: Math.max(a.to, b.to) } : a;
    return this.#held
      .filter((h) => h.diagram.kind === kind)
      .reduce<Viewport>(
        (all, { diagram: { home } }) => ({ x: span(all.x, home.x), y: all.y.map((y, i) => span(y, home.y[i])) }),
        own,
      );
  }

  #forget(): void {
    this.#view = null;
    this.#history = [];
    this.#cursors = [];
    this.#drag = null;
    this.#panning = false;
  }

  // ---------------------------------------------------------------- жесты

  resize(width: number, height: number): void {
    if (width === this.#size.width && height === this.#size.height) return;
    this.#size = { width, height };
    this.#resized = true;
    this.#update();
  }

  metrics(metrics: PlotMetrics): void {
    const same = (Object.keys(metrics) as (keyof PlotMetrics)[]).every(
      (name) => metrics[name] === this.#metrics[name],
    );
    if (same) return;
    this.#metrics = metrics;
    this.#update();
  }

  wheel(x: number, y: number, steps: number): void {
    const maps = this.#maps();
    if (!maps || steps === 0) return;
    this.#apply({ kind: 'wheel', x: maps.x.from(x), y: maps.y.map((m) => m.from(y)), steps });
  }

  drag(phase: 'start' | 'move' | 'end' | 'cancel', x: number, y: number, mode: 'pan' | 'box'): void {
    const view = this.viewport;
    if (phase === 'start') {
      this.#drag = view ? { x, y, view } : null;
      return;
    }
    const from = this.#drag;
    if (!from) return;
    if (phase === 'cancel') {
      this.#drag = null;
      this.#panning = false;
      if (mode === 'pan') this.#restore(from.view);
      return;
    }
    // Поле могло остаться без размера: жест всё равно кончился
    if (phase === 'end') {
      this.#drag = null;
      this.#panning = false;
    }
    const maps = this.#maps(from.view);
    if (!maps) return;
    if (mode === 'pan') {
      if (phase === 'move') this.#panning = true;
      const moved = this.#apply(
        {
          kind: 'pan',
          fromX: maps.x.from(from.x),
          toX: maps.x.from(x),
          fromY: maps.y.map((m) => m.from(from.y)),
          toY: maps.y.map((m) => m.from(y)),
        },
        from.view,
        phase === 'end',
      );
      // Отпустили: подписи расставляются полностью, даже если область прежняя
      if (!moved && phase === 'end') this.#update();
      return;
    }
    if (phase !== 'end') return;
    if (Math.abs(x - from.x) < BOX || Math.abs(y - from.y) < BOX) {
      this.click(from.x, from.y, false);
      return;
    }
    const next: Viewport = {
      x: { from: maps.x.from(from.x), to: maps.x.from(x) },
      y: maps.y.map((m) => ({ from: m.from(from.y), to: m.from(y) })),
    };
    this.#apply({ kind: 'set', view: next });
  }

  /** Серия под указателем; `null` — кривой рядом нет. */
  click(x: number, y: number, add: boolean, only?: string): string | null {
    const maps = this.#maps();
    if (!maps) return null;
    let best: Hit | null = null;
    const all = this.#shown();
    all.forEach((shown, curve) => {
      const my = maps.y[shown.curve.axis];
      const found = my && (only === undefined || shown.series === only) && nearest(shown.points, maps.x, my, x, y);
      if (found && (!best || found.far < best.far)) best = { curve, ...found };
    });
    const hit = best as Hit | null;
    const near = hit !== null && hit.far <= SNAP ** 2;
    if (!near) this.#cursors = [];
    else {
      const cursor = this.#cursorAt(hit.curve, hit.index);
      this.#cursors = add ? [...this.#cursors.slice(0, 1), cursor] : [cursor];
    }
    this.#aim();
    return near ? (all[hit.curve]?.series ?? null) : null;
  }

  /** Серия, на кривой которой стоит курсор. */
  key(key: 'left' | 'right' | 'up' | 'down', byPixel: boolean): string | null {
    this.#move(key, byPixel);
    const now = this.#cursors.at(-1);
    return (now && this.#shown()[now.curve]?.series) ?? null;
  }

  #move(key: 'left' | 'right' | 'up' | 'down', byPixel: boolean): void {
    const maps = this.#maps();
    const shown = this.#shown();
    if (!maps || shown.length === 0) return;
    const now = this.#cursors.at(-1);
    if (!now) {
      this.#cursors = [this.#cursorAt(0, this.#visible(shown[0], maps, 0, 1) ?? 0)];
      this.#aim();
      return;
    }
    const from = shown[now.curve];
    const my = from && maps.y[from.curve.axis];
    if (!from || !my) return;
    const px = maps.x.to(from.points.x[now.index] ?? 0);
    const py = my.to(from.points.y[now.index] ?? 0);
    let next: Cursor | null = null;
    if (key === 'up' || key === 'down') {
      const curve = (now.curve + (key === 'up' ? -1 : 1) + shown.length) % shown.length;
      const to = shown[curve];
      const axis = to && maps.y[to.curve.axis];
      const found = to && axis && nearest(to.points, maps.x, axis, px, py);
      if (found) next = this.#cursorAt(curve, found.index);
    } else {
      const step = key === 'left' ? -1 : 1;
      let index: number | null = now.index;
      do {
        index = this.#visible(from, maps, index + step, step);
        if (index === null) break;
        const moved = Math.hypot(
          maps.x.to(from.points.x[index] ?? 0) - px,
          my.to(from.points.y[index] ?? 0) - py,
        );
        if (!byPixel || moved >= 1) break;
      } while (index !== null);
      if (index !== null) next = this.#cursorAt(now.curve, index);
    }
    if (!next) return;
    this.#cursors = [...this.#cursors.slice(0, -1), next];
    this.#aim();
  }

  #cursorAt(curve: number, index: number): Cursor {
    const shown = this.#shown()[curve];
    const along = shown && alongOf(shown);
    return { curve, index, at: along?.[index] ?? null };
  }

  /** Первая видимая точка от `index` в сторону `step` (М-H-017, п. 3). */
  #visible(
    shown: Shown | undefined,
    maps: { x: AxisMap; y: AxisMap[] },
    index: number,
    step: number,
  ): number | null {
    const my = shown && maps.y[shown.curve.axis];
    if (!shown || !my) return null;
    const { x, y } = shown.points;
    const { width, height } = this.#size;
    for (let i = index; i >= 0 && i < x.length; i += step) {
      if (!Number.isFinite(x[i]) || !Number.isFinite(y[i])) continue;
      const [px, py] = [maps.x.to(x[i] ?? 0), my.to(y[i] ?? 0)];
      if (px >= 0 && px <= width && py >= 0 && py <= height) return i;
    }
    return null;
  }

  /** Поставить курсор на точку с этими координатами: щелчок по показателю. */
  point(x: number, y: number, series?: string): void {
    const maps = this.#maps();
    if (maps) this.click(maps.x.to(x), (maps.y[0] as AxisMap).to(y), false, series);
  }

  /** Все серии поля: текущая и снимки того же вида. */
  get sources(): Plotted[] {
    const kind = this.#lead?.diagram.kind;
    return [...(this.#current ? [this.#current] : []), ...this.#held].filter((s) => s.diagram.kind === kind);
  }

  get hasCursor(): boolean {
    return this.#cursors.length > 0;
  }

  /** Выбранная точка кривой с параметром: у годографа — чья она и при каком A или K. */
  get pointed(): { series: string; at: number } | null {
    const cursor = this.#cursors.at(-1);
    const shown = cursor && this.#shown()[cursor.curve];
    // Именно точка под курсором: после смены сетки он стоит на ближайшей к прежней
    const at = cursor && shown?.param?.[cursor.index];
    return shown && at !== undefined ? { series: shown.series, at } : null;
  }

  clearCursor(): void {
    if (!this.hasCursor) return;
    this.#cursors = [];
    this.#aim();
  }

  /** «Масштаб назад». */
  back(): void {
    const last = this.#history.pop();
    if (last) this.#restore(last);
  }

  /** «Исходный масштаб». */
  home(): void {
    if (!this.#view) return;
    this.#view = null;
    this.#history = [];
    this.#update();
  }

  /** «Выбор области»: `true` — область принята. */
  limits(view: Viewport): boolean {
    return this.#apply({ kind: 'set', view });
  }

  #restore(view: Viewport): void {
    this.#view = null;
    // Вернулись к исходной области — она снова следует за ответом
    if (this.#history.length > 0 || JSON.stringify(view) !== JSON.stringify(this.viewport)) this.#view = view;
    this.#update();
  }

  #apply(action: ViewAction, from = this.viewport, remember = true): boolean {
    const diagram = this.#lead?.diagram;
    if (!diagram || !from) return false;
    const answer = this.#core.ask({
      kind: 'applyView',
      view: from,
      action,
      zoom: diagram.zoom,
      xScale: diagram.x.scale,
    });
    const next = answer.ok ? answer.reply.view : null;
    if (!next) return false;
    if (remember) this.#history.push(from);
    this.#view = next;
    this.#update();
    return true;
  }

  #update(): void {
    this.#cache = null;
    this.#changed();
  }

  /** Сдвинулся только курсор: места подписей от него не зависят. */
  #aim(): void {
    this.#aimed = false;
    this.#changed();
  }

  // ---------------------------------------------------------------- модель

  #maps(view = this.viewport): { x: AxisMap; y: AxisMap[] } | null {
    const diagram = this.#lead?.diagram;
    const { width, height } = this.#size;
    if (!diagram || !view || width <= 0 || height <= 0) return null;
    return {
      x: axisMap(view.x, diagram.x.scale, width, false),
      y: view.y.map((range, i) => axisMap(range, diagram.y[i]?.scale ?? 'linear', height, true)),
    };
  }

  #shown(): Shown[] {
    const lead = this.#lead;
    if (!lead) return [];
    const all: Shown[] = [];
    const held = this.#held.filter((h) => h.diagram.kind === lead.diagram.kind);
    const sources = [...(this.#current ? [this.#current] : []), ...held];
    // Серия — один стиль. Пока снимков нет, стили делят кривые самого расчёта
    const styled = held.some((h) => h.style) || (this.#options.mono === true && LOCI.has(lead.diagram.kind));
    let index = 0;
    sources.forEach((source, n) => {
      const { diagram, columns } = source;
      const series = source === this.#current ? CURRENT : (source.series ?? `held-${n}`);
      const whole = styled ? (source.style?.index ?? 0) : null;
      const family = source.style?.role === 'family';
      // У ЛАЧХ обе кривые одного расчёта — одного цвета, у семейства — разного
      const own = diagram.y.length > 1 && diagram.curves.length === 2;
      diagram.curves.forEach((curve, i) => {
        const col = (k: number) => columns[k] ?? EMPTY;
        const number = quietly(diagram, curve) ? QUIET : (whole ?? (index + (own ? 0 : i)) % STYLES);
        const second = curve.role === 'second';
        all.push({
          curve,
          points: { x: col(curve.x), y: col(curve.y) },
          param: curve.param ? col(curve.param.col) : null,
          style: family ? { role: 'family', index: number, ...(second && { second }) } : { role: curve.role, index: number },
          caption: this.#texts.curve(diagram, curve),
          held: source !== this.#current,
          series,
          ...(source.tag && i === 0 && { tag: source.tag }),
          stale: source.stale ?? false,
          diagram,
        });
      });
      index += own ? 1 : diagram.curves.length;
    });
    return all;
  }

  /** Модель для рисования. `undefined` — рисовать нечего или поле без размера. */
  model(): PlotModel | undefined {
    if (this.#cache && this.#aimed) return this.#cache;
    const source = this.#lead;
    const view = this.viewport;
    const maps = this.#maps();
    if (!source || !view || !maps) return undefined;
    const { width, height } = this.#size;
    const shown = this.#shown();
    this.#aimed = true;
    if (this.#cache) {
      this.#cache = { ...this.#cache, cursors: this.#cursorTexts(shown, maps) };
      return this.#cache;
    }
    // Дуга запаса, полоса, предел — выбранной серии; на поле её нет — только общие
    const chosen = shown.find((s) => s.series === this.#selected && !s.stale)?.diagram;
    const { drawn: marks, named, left } = thin(this.#marks(shown, maps), (series) => {
      const { diagram: own, curve } = shown[series] ?? {};
      return (own?.marks ?? []).findIndex((m) => m.kind === 'frequency' && m.curve === curve?.id);
    });
    const curves = shown.map((s, n) => {
      const my = maps.y[s.curve.axis] as AxisMap;
      // Кривая из одних точек видна только маркерами
      const line = s.curve.join === 'line';
      const quiet = quietly(s.diagram, s.curve);
      const path = quiet ? this.#background(s.points, maps.x, my) : line ? trace(s.points, maps.x, my, width, this.#metrics.detail) : [];
      const tangled = s.curve.role === 'branch' && path.reduce((n, l) => n + l.length / 2, 0) > PATH;
      const lines = tangled ? [] : path;
      // Сотни одинаковых линий: ни цветов, ни маркеров на них не хватит
      if (quiet) {
        return { series: s.series, style: s.style, caption: s.caption, held: true, quiet: true, lines, markers: EMPTY_SPOTS };
      }
      const markers =
        line && !tangled
          ? markersAlong(
              lines,
              this.#metrics.markerStep,
              s.style.index,
              width,
              height,
              marks.flatMap((m) => (m.series === n ? [m.x, m.y] : [])),
            )
          : this.#spots(s.points, maps.x, my);
      const stale = s.stale && { stale: true };
      // Полюсы и нули — кривые из одних точек: у выбранной серии на них стоят отметки
      const mark = !line && marks.find((m) => m.series === n)?.mark.kind;
      return { series: s.series, style: s.style, caption: s.caption, held: s.held, ...stale, lines, markers, ...(!line && { dots: true }), ...(mark && { mark }) };
    });
    const xTicks = this.#ticks(view, maps.x, -1);
    const yTicks = maps.y.map((m, i) => this.#ticks(view, m, i));
    const { diagram } = source;
    const own = (chosen ?? diagram).guides.filter((g) => chosen || COMMON.has(g.kind));
    const axes = this.#axes(diagram, maps);
    const lines = own.flatMap((g) => this.#guide(g, maps) ?? []);
    const guides = [...(this.#options.axes ? axes : []), ...lines];
    const holes = this.#holes(shown, maps);
    const placed = placeLabels(
      this.#core,
      {
        width,
        height,
        fontSize: this.#metrics.fontSize,
        leastScript: this.#metrics.leastScript ?? SCREEN_SCRIPT,
        curves: curves.map((c) => c.lines),
        // Оси обходят и там, где их не рисуют: места у окна и файла одни
        guides: [...axes, ...lines],
        markers: [
          ...curves.map((c) => ({ radius: RADIUS.small, at: c.markers })),
          ...[RADIUS.mark, RADIUS.root].map((radius) => ({
            radius,
            at: marks.flatMap(({ mark, x, y }) => (radiusOf(mark.kind) === radius ? [x, y] : [])),
          })),
          ...guides.filter((g) => g.kind === 'criticalPoint').map((g) => ({ radius: RADIUS.critical, at: g.line })),
        ],
        xTicks,
        yTicks: yTicks[0] ?? [],
        moving: this.#panning || (this.#options.moving ?? false),
      },
      [...this.#critical(own, maps), ...this.#labels(named), ...holes.labels, ...this.#ends(shown, maps)],
    );
    const model: PlotModel = {
      frame: { width, height },
      xTicks,
      yTicks,
      axisNames: [diagram.x, ...diagram.y].map((a) => this.#texts.axis(a.quantity, a.unit)),
      curves,
      labels: placed.labels,
      missed: [
        ...placed.missed,
        ...holes.rest,
        ...(left > 0 ? [{ text: [], reason: 'thinned' as const, required: false, count: left }] : []),
      ],
      marks: marks.map(({ mark, owner, x, y, style }) => ({
        series: owner,
        ...(mark.kind === 'current' && LOCI.has(diagram.kind) ? { kind: 'root', current: true } : { kind: mark.kind }),
        x,
        y,
        style,
      })),
      guides: [...guides, ...placed.leaders],
      cursors: this.#cursorTexts(shown, maps),
      drawnPoints: curves.reduce(
        (n, c) => n + (c.lines.length > 0 ? c.lines.reduce((m, l) => m + l.length / 2, 0) : c.markers.length / 2),
        0,
      ),
      sourcePoints: shown.reduce((n, s) => n + s.points.x.length, 0),
      zoomed: this.#history.length > 0,
    };
    this.#countLost(model.missed ?? [], model.frame);
    this.#cache = model;
    return model;
  }

  /**
   * Вариант перебора: пока поле то же, готовую ломаную незачем строить заново — на
   * каждом куске счёта их сотни, а новых единицы.
   */
  #background(points: Points, mx: AxisMap, my: AxisMap): Float32Array[] {
    const { width, height } = this.#size;
    const field = [width, height, mx.from(0), mx.from(width), my.from(0), my.from(height)].join();
    const known = this.#lines.get(points.y);
    if (known?.field === field) return known.lines;
    const lines = trace(points, mx, my, width);
    this.#lines.set(points.y, { field, lines });
    return lines;
  }

  /**
   * Точки без линий: в одной клетке поля — одна. У растущего столбца новые
   * точки добавляются к разложенным: на долгом годографе их сотни тысяч, и
   * перебирать все на каждом куске нельзя.
   */
  #spots({ x, y }: Points, mx: AxisMap, my: AxisMap): Float32Array {
    const { width, height } = this.#size;
    const field = [width, height, mx.from(0), mx.from(width), my.from(0), my.from(height)].join();
    const key = streamOf(y);
    let cloud = this.#clouds.get(key);
    if (cloud?.x !== streamOf(x)) cloud = undefined;
    const known = cloud?.field === field ? cloud.cell : 1;
    const crowded = cloud && cloud.length / 2 > SPOTS ? 2 * known : known;
    const cell = x.length > DENSE ? Math.max(CELL, crowded) : known;
    const columns = Math.ceil(width / cell) + 1;
    if (!cloud || cloud.field !== field || cloud.cell !== cell || cloud.count > x.length) {
      const seen = new Uint8Array(columns * (Math.ceil(height / cell) + 1));
      cloud = { x: streamOf(x), field, cell, count: 0, seen, spots: new Float32Array(256), length: 0 };
      this.#clouds.set(key, cloud);
    }
    for (let i = cloud.count; i < x.length; i += 1) {
      const [px, py] = [within(mx.to(x[i] ?? NaN), width), within(my.to(y[i] ?? NaN), height)];
      if (Number.isNaN(px) || Number.isNaN(py)) continue;
      const at = Math.floor(py / cell) * columns + Math.floor(px / cell);
      if (cloud.seen[at]) continue;
      cloud.seen[at] = 1;
      if (cloud.length + 2 > cloud.spots.length) {
        // Прежние модели смотрят в старый буфер: он не меняется
        const next = new Float32Array(2 * cloud.spots.length);
        next.set(cloud.spots);
        cloud.spots = next;
      }
      cloud.spots[cloud.length] = px;
      cloud.spots[cloud.length + 1] = py;
      cloud.length += 2;
    }
    cloud.count = x.length;
    // Клетка мала для такого облака: разложить заново, крупнее
    if (cloud.length / 2 > SPOTS && x.length > DENSE) return this.#spots({ x, y }, mx, my);
    return cloud.spots.subarray(0, cloud.length);
  }

  /** Сколько подписей не вошло. Пока поле двигают — сколько было до этого. */
  get unnamed(): number {
    return this.#crowded?.count ?? 0;
  }

  /**
   * Запомнить, сколько подписей не вошло. Строка об этом сама отнимает у поля
   * высоту, и на меньшем поле подписи могут войти. Тогда число держится: без
   * строки поле выросло бы, подписи снова не вошли бы, и окно мигало бы.
   */
  #countLost(missed: NonNullable<PlotModel['missed']>, { width, height }: PlotModel['frame']): void {
    const resized = this.#resized;
    this.#resized = false;
    if (missed.some((m) => m.reason === 'moving')) return;
    const count = missed.reduce((n, m) => n + (m.count ?? 1), 0);
    const was = this.#crowded;
    const near = was?.width === width && was.height >= height && was.height - height <= NOTE;
    if (count > 0) this.#crowded = { width, height, count };
    else if (!resized || !near) this.#crowded = null;
  }

  #ticks(view: Viewport, map: AxisMap, axis: number): Tick[] {
    const diagram = this.#lead?.diagram;
    const range = axis < 0 ? view.x : view.y[axis];
    const spec = axis < 0 ? diagram?.x : diagram?.y[axis];
    if (!range || !spec) return [];
    const { width, height } = this.#size;
    const answer = this.#core.ask({
      kind: 'ticks',
      range,
      scale: spec.scale,
      rule: spec.ticks,
      direction: axis < 0 ? 'x' : 'y',
      size: axis < 0 ? width : height,
      lang: this.#texts.lang,
    });
    if (!answer.ok) return [];
    return answer.reply.ticks.map(({ at, label }) => ({ at: map.to(at), label }));
  }

  /** Отметки выбранной серии, у остальных — только заказанная сетка частот. */
  #marks(shown: Shown[], maps: { x: AxisMap; y: AxisMap[] }): FieldMark[] {
    const { width, height } = this.#size;
    // Хозяин — серия: у равных снимков диаграмма одна
    const owners = new Map(shown.flatMap((s) => (s.stale ? [] : [[s.series, s.diagram]])));
    return [...owners].flatMap(([name, diagram], n) =>
      diagram.marks.flatMap((mark, point) => {
        if (!this.#options.indicatorMarks && INDICATOR_MARKS.has(mark.kind)) return [];
        if (name !== this.#selected && mark.kind !== 'frequency') return [];
        const my = maps.y[mark.axis];
        if (!my) return [];
        const [x, y] = [within(maps.x.to(mark.x), width), within(my.to(mark.y), height)];
        if (Number.isNaN(x) || Number.isNaN(y)) return [];
        const owner = shown.findIndex((s) => s.series === name && s.curve.id === mark.curve);
        const style = shown[owner]?.style ?? { role: 'main' as const, index: 0 };
        return [{ mark, id: `mark-${n}-${point}`, series: Math.max(0, owner), owner: name, point, x, y, style }];
      }),
    );
  }

  /** Подписи отметок. Место каждой найдёт ядро. */
  #labels(marks: FieldMark[]): FieldLabel[] {
    const all = marks.flatMap((m) => (m.mark.value ? [{ ...m, value: m.mark.value }] : []));
    // Срез на частоте сетки назван точнее: «ω = 1,671» рядом с «ω = 1,6714» — повтор
    const exact = all.filter((m) => m.mark.kind !== 'frequency' && m.value.quantity === 'omega').map((m) => m.value.value.n);
    const near = (n: number) => exact.some((other) => Math.abs(other - n) <= NEAR * Math.abs(n));
    const named = all.filter((m) => m.mark.kind !== 'frequency' || !near(m.value.value.n));
    if (named.length === 0) return [];
    const answer = this.#core.ask({
      kind: 'formatNumber',
      values: named.map(({ value }) => value.value),
      lang: this.#texts.lang,
    });
    if (!answer.ok) return [];
    // То же число ещё раз — повтор: сначала место у остальных
    const known = new Set<string>();
    return named.flatMap(({ mark, value, id, owner, series, point, x, y }, i): FieldLabel[] => {
      const text = answer.reply.texts[i];
      if (text === undefined) return [];
      const event = `${mark.kind} ${value.value.n}`;
      const priority = known.has(event) ? 4 : (PRIORITY[mark.kind] ?? 3);
      known.add(event);
      const free = mark.kind === 'peak' && mark.y < 0 ? 'below' : 'above';
      return [
        {
          id,
          owner,
          priority,
          series,
          point,
          // Частота сетки подписана один раз на все кривые, срез — и на ЛФЧХ тоже
          ...(mark.kind === 'frequency' && { event }),
          x,
          y,
          radius: radiusOf(mark.kind),
          ...(EXTREMA.has(mark.kind) && { free }),
          text: this.#texts.mark(value.quantity, text),
        },
      ];
    });
  }

  /** Значения A у концов семейства: стиль у его кривых один (FR-GRF-029). */
  #ends(shown: Shown[], maps: { x: AxisMap; y: AxisMap[] }): FieldLabel[] {
    return shown.flatMap((s, series): FieldLabel[] => {
      const map = maps.y[s.curve.axis];
      const last = s.tag && this.#visible(s, maps, s.points.x.length - 1, -1);
      if (!s.tag || !map || last === undefined || last === null) return [];
      const [x, y] = [maps.x.to(s.points.x[last] ?? 0), map.to(s.points.y[last] ?? 0)];
      return [{ id: `end-${s.series}`, owner: s.series, priority: 3, series, point: last, x, y, radius: 0, text: s.tag }];
    });
  }

  /**
   * Участки без значения подписаны у края линии: разрыв виден, и рядом сказано,
   * почему. Подпись — у последней точки перед участком, а если её нет в поле — у
   * первой после него. Сверх `HOLES` — в списке невошедших.
   */
  #holes(shown: Shown[], maps: { x: AxisMap; y: AxisMap[] }) {
    const { width, height } = this.#size;
    const labels: FieldLabel[] = [];
    const rest: NonNullable<PlotModel['missed']> = [];
    shown.forEach((s, series) => {
      if (s.series !== this.#selected || s.stale) return;
      for (const run of s.curve.runs) {
        const word = run.empty ? this.#texts.point(run.code) : '';
        if (!word) continue;
        const edges = [run.from - 1, run.to + 1].map((i) => [
          maps.x.to(s.points.x[i] ?? NaN),
          maps.y[s.curve.axis]?.to(s.points.y[i] ?? NaN) ?? NaN,
        ]);
        const inside = ([x = NaN, y = NaN]: number[]) => x >= 0 && x <= width && y >= 0 && y <= height;
        const [x, y] = edges.find(inside) ?? [];
        if (x === undefined || y === undefined) continue;
        const text: Rich = [{ text: word, style: 'normal' }];
        if (labels.length >= HOLES) {
          rest.push({ series: s.series, text, reason: 'noRoom', required: true });
          continue;
        }
        const id = `hole-${series}-${run.from}`;
        labels.push({ id, owner: s.series, priority: 1, series, point: run.from, x, y, radius: 0, text });
      }
    });
    return { labels, rest };
  }

  /** «−1» у критической точки Найквиста: подписана всегда, когда видна (R-uib-33). */
  #critical(guides: Guide[], maps: { x: AxisMap; y: AxisMap[] }): FieldLabel[] {
    if (!guides.some((g) => g.kind === 'criticalPoint')) return [];
    const [x, y] = [maps.x.to(-1), (maps.y[0] as AxisMap).to(0)];
    const { width, height } = this.#size;
    if (x < 0 || x > width || y < 0 || y > height) return [];
    return [{ id: 'critical', priority: 1, series: 0, point: 0, x, y, radius: RADIUS.critical, text: MINUS_ONE }];
  }

  /** Оси через ноль; у фазы — через −180°. */
  #axes({ x, y }: Diagram, maps: { x: AxisMap; y: AxisMap[] }): PlotModel['guides'] {
    const { width, height } = this.#size;
    const zeros = y.map(({ quantity }) => (quantity === 'phase' ? -180 : 0));
    const lines = [
      ...(x.scale === 'linear' ? [this.#guide({ kind: 'vertical', x: x.quantity === 'phase' ? -180 : 0 }, maps)] : []),
      ...zeros.map((at, axis) => this.#guide({ kind: 'level', axis, y: at }, maps)),
    ];
    // По краю поля идёт рамка
    const inside = ({ line: [x0 = 0, y0 = 0, x1 = 0] }: PlotModel['guides'][number]) =>
      x0 === x1 ? x0 > 0 && x0 < width : y0 > 0 && y0 < height;
    return lines.flatMap((line) => (line && inside(line) ? [{ ...line, kind: 'axis' as const }] : []));
  }

  #guide(guide: Guide, maps: { x: AxisMap; y: AxisMap[] }) {
    const { width, height } = this.#size;
    const line = (kind: GuideKind, points: number[], closed = false) => ({
      kind,
      line: Float32Array.from(points),
      closed,
    });
    const main = maps.y[0] as AxisMap;
    const arc = (from: number, to: number, kind: GuideKind, closed: boolean) => {
      const steps = 96;
      const points = Array.from({ length: steps + 1 }, (_, i) => {
        const a = ((from + ((to - from) * i) / steps) * Math.PI) / 180;
        return [maps.x.to(Math.cos(a)), main.to(Math.sin(a))];
      });
      return line(kind, points.flat(), closed);
    };
    switch (guide.kind) {
      case 'criticalPoint':
        return line('criticalPoint', [maps.x.to(-1), main.to(0)]);
      case 'criticalLevel':
        return line('criticalPoint', [maps.x.to(guide.phase), main.to(0)]);
      case 'unitCircle':
        return this.#options.marginArc ? arc(0, 360, 'unitCircle', true) : null;
      case 'marginArc':
        // Фаза развёрнута и бывает −836°: дуга — до того же направления, не больше оборота
        return this.#options.marginArc ? arc(-180, guide.phase - 360 * Math.ceil(guide.phase / 360), 'marginArc', false) : null;
      case 'level': {
        const y = maps.y[guide.axis]?.to(guide.y);
        return y === undefined || y < 0 || y > height ? null : line('level', [0, y, width, y]);
      }
      case 'band': {
        const map = maps.y[guide.axis];
        if (!map) return null;
        const [a, b] = [map.to(guide.from), map.to(guide.to)];
        return line('band', [0, a, width, a, width, b, 0, b], true);
      }
      case 'vertical': {
        const x = maps.x.to(guide.x);
        return x < 0 || x > width ? null : line('vertical', [x, 0, x, height]);
      }
    }
  }

  #cursorTexts(shown: Shown[], maps: { x: AxisMap; y: AxisMap[] }): PlotModel['cursors'] {
    return this.#cursors.flatMap(({ curve, index }) => {
      const s = shown[curve];
      const [x, y] = [s?.points.x[index], s?.points.y[index]];
      const axis = s?.diagram.y[s.curve.axis];
      const my = s && maps.y[s.curve.axis];
      if (!s || !axis || !my || x === undefined || y === undefined) return [];
      const parts: CursorPart[] = [
        { quantity: s.diagram.x.quantity, unit: s.diagram.x.unit, n: x },
        { quantity: axis.quantity, unit: axis.unit, n: y },
      ];
      const param = s.param?.[index];
      if (s.curve.param && param !== undefined) {
        const { quantity } = s.curve.param;
        const unit: Unit = quantity === 'omega' ? 'radPerS' : quantity === 'time' ? 's' : 'none';
        parts.unshift({ quantity, unit, n: param });
      }
      const answer = this.#core.ask({ kind: 'cursorText', parts, lang: this.#texts.lang });
      if (!answer.ok) return [];
      // У вариантов перебора подписей в легенде нет: чья это кривая, говорит курсор
      const name = s.diagram.kind === 'minimumError' ? [s.caption.map((part) => part.text).join('')] : [];
      const text = name
        .concat(answer.reply.parts.map((p) => this.#texts.value(p.quantity, p.unit, p.text)))
        .concat(s.curve.runs.flatMap((r) => (r.from <= index && index <= r.to ? this.#texts.point(r.code) : [])))
        .filter(Boolean)
        .join('   ');
      return [{ series: s.series, x: maps.x.to(x), y: my.to(y), text }];
    });
  }
}
