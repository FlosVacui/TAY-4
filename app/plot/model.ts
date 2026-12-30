import type { CurveRole, LabelReason, MarkKind, Scale } from '../contract';
import type { Rich } from '../i18n';

/** По роли и номеру берутся токены: цвет, штрих, маркер. */
export interface CurveStyle {
  /**
   * `family` — семейство: один свой цвет, тонкие линии, значения подписаны у концов.
   * Кривые семейства номером не различают.
   */
  role: CurveRole | 'family';
  /** 0…8: ноль — у текущей серии, снимки — с единицы. */
  index: number;
  /** Вторая кривая семейства: у остальных это говорит роль `second`. */
  second?: boolean;
}

export interface Tick {
  at: number;
  /** Пусто — промежуточное деление без подписи. */
  label: string;
}

/**
 * Опорная линия: стиль — по виду. `leader` — выноска от отметки к её подписи, `axis`
 * — ось через ноль, а у фазы −180°: пока только на рисунке в файл.
 */
export type GuideKind =
  | 'criticalPoint'
  | 'unitCircle'
  | 'marginArc'
  | 'level'
  | 'band'
  | 'vertical'
  | 'leader'
  | 'axis';

/**
 * Диаграмма, готовая к рисованию. Всё — в логических точках поля, начало — его
 * левый верхний угол. Чисел здесь нет: подписи уже строки.
 */
export interface PlotModel {
  frame: { width: number; height: number };
  xTicks: Tick[];
  /** По каждой оси y: первая слева, вторая справа. */
  yTicks: Tick[][];
  /** Оси x, y и вторая y. */
  axisNames: Rich[];
  curves: {
    /** Чья кривая и её маркеры: `id` серии, `current` или `pin-7`. */
    series: string;
    style: CurveStyle;
    caption: Rich;
    /** Закреплённая — рисуется тоньше. */
    held: boolean;
    /** Один из сотен вариантов перебора: фон, в легенде его нет. */
    quiet?: boolean;
    /** Кривая — прежняя, рисуется бледно: у текущей — с её отметками, у снимка их нет. */
    stale?: boolean;
    /** Ломаные x0, y0, x1, y1…; разрыв — новая ломаная. */
    lines: Float32Array[];
    /** Места маркеров: x0, y0, x1, y1… */
    markers: Float32Array;
    /** Точки не соединены: полюсы, узлы. Видны маркерами. */
    dots?: boolean;
    /** Точки кривой стоят ещё и отметками этого вида: полюсы, нули, корни. */
    mark?: MarkKind;
  }[];
  /** Места нашло ядро (`placeLabels`): сдвигать нельзя. Выноски — среди `guides`. */
  labels: { x: number; y: number; text: Rich; leader?: [number, number] }[];
  /** Подписи, которым места не нашлось. `required` — без неё рисунок неполон. */
  missed?: {
    /** Чья: имя серии. Нет — подпись общая или запись за многих. */
    series?: string;
    text: Rich;
    /** `thinned` — сетка частот слишком частая, `failed` — ядро отказало. */
    reason: LabelReason | 'thinned' | 'failed';
    required: boolean;
    /** Одной записью за всех: сколько их. Текста у такой нет. */
    count?: number;
  }[];
  /**
   * Отметки показателей — только у выбранной серии, сетка частот — у всех. `kind` — знак:
   * корень самой системы на годографе (`current`) — та же залитая точка, что и корень.
   */
  marks: { series: string; kind: MarkKind; current?: boolean; x: number; y: number; style: CurveStyle }[];
  guides: { kind: GuideKind; line: Float32Array; closed: boolean }[];
  cursors: { series: string; x: number; y: number; text: string }[];
  /** Точек после прореживания. */
  drawnPoints: number;
  /** Из скольких точек ответа. */
  sourcePoints: number;
  /** Область изменена: «Масштаб назад» доступен. */
  zoomed: boolean;
}

/** Размеры из токенов, от которых зависит геометрия. */
export interface PlotMetrics {
  /** Шаг маркеров вдоль кривой, точек. */
  markerStep: number;
  /** Кегль подписей поля. */
  fontSize: number;
  /** Наименьший кегль индекса. Не задан — 12, как на экране; у печати границы нет. */
  leastScript?: number;
  /** Точек рисунка на логическую точку: у печати они мельче, и прореживание тоже. */
  detail?: number;
}

/** Жесты. Координаты — от левого верхнего угла поля. */
export interface PlotInput {
  resize(width: number, height: number): void;
  metrics(metrics: PlotMetrics): void;
  /** Деления колеса: больше нуля — к себе. */
  wheel(x: number, y: number, steps: number): void;
  drag(
    phase: 'start' | 'move' | 'end' | 'cancel',
    x: number,
    y: number,
    mode: 'pan' | 'box',
  ): void;
  /** `add` — второй маркер. Ответ — серия под указателем: её можно выбрать. */
  click(x: number, y: number, add: boolean): string | null;
  /** Ответ — серия, на кривой которой теперь курсор. */
  key(key: 'left' | 'right' | 'up' | 'down', byPixel: boolean): string | null;
}

export type AxisScale = Scale;
