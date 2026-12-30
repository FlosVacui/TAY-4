// Состояние сеанса, как его видят окна (ADR-0005, раздел 1).
import type {
  Band,
  BlockOrder,
  CalcMode,
  DecimalSign,
  ExtraField,
  FieldRule,
  Lang,
  Letter,
  OpenAt,
  Position,
  Problem,
  ProcessPath,
  RootsOf,
  Signal,
  StepGrid,
} from '../contract';

/** Девять позиций схемы в порядке обхода. */
export const POSITIONS: readonly Position[] = ['W', 'R', 'H', 'G', 'N', 'f', 'g', 'v', 'z'];
export const LETTERS: readonly Letter[] = ['A', 'B', 'C', 'D'];

/** Запись звена: одна на пару «позиция, тип» (variant-v3, раздел 3). */
export interface ElementRecord {
  readonly position: Position;
  readonly type: number;
  readonly selected: boolean;
  /** Параметры текстом, с точкой; недостающие пусты. */
  readonly params: readonly string[];
  readonly formula?: string;
  /** Незнакомые поля файла: возвращаются в него дословно. */
  readonly unknown?: readonly ExtraField[];
}

/** Вариант: то, что меняет систему и лежит в файле. */
export interface Variant {
  readonly title: string;
  /** `null` — в файле порядка нет: действует R → N, см. `orderOf`. */
  readonly order: BlockOrder | null;
  /** `null` — не задано, считается нулём. */
  readonly randomSeed: number | null;
  readonly letters: Readonly<Partial<Record<Letter, string>>>;
  readonly elements: readonly ElementRecord[];
  /** Незнакомые поля корня файла. */
  readonly unknown?: readonly ExtraField[];
}

/** Порядок блоков для расчёта и схемы. */
export const orderOf = ({ order }: Variant): BlockOrder => order ?? 'R';

/** Параметры сеанса: помнятся до выхода, в файл не пишутся. */
export interface SessionParams {
  readonly mode: CalcMode;
  readonly pade: number;
  readonly step: string;
  readonly digits: number;
  readonly openNyquist: OpenAt;
  readonly openBode: OpenAt;
  readonly openSystem: OpenAt;
  /** Отметки ω; пустые поля — без отметок. */
  readonly marks: StepGrid;
  readonly marginArc: boolean;
  readonly popov: boolean;
  readonly bodeShift: 'auto' | '1' | '2' | '3';
  readonly magnitudeLog: boolean;
  readonly rootsOf: RootsOf;
  readonly locusA: StepGrid;
  readonly routhA: StepGrid;
  readonly routhB: StepGrid;
  readonly minimumA: StepGrid;
  readonly minimumB: StepGrid;
  /** t_рег поиска минимума; пусто — не задано. */
  readonly settling: string;
  /** Номер варианта, чью кривую показать; пусто — только лучшие. */
  readonly minimumVariant: string;
  readonly second: Signal | 'none';
  /** Длительность процесса; пусто — подбирает ядро. */
  readonly timeTo: string;
  readonly band: Band;
  readonly partitionLetter: Letter;
  /** D-разбиение: диапазоны букв и число узлов — по одной букве и на сторону
   * сетки (FR-ANL-008, FR-ANL-009). */
  readonly partitionAFrom: string;
  /** «До» пусто — 2·|значение| буквы, у нуля — 1: подставляет ядро. */
  readonly partitionATo: string;
  readonly partitionBFrom: string;
  readonly partitionBTo: string;
  readonly partitionNodes1: number;
  readonly partitionNodes2: number;
  /** Область автоколебаний: по усилению K или букве, и отрезок (FR-ANL-006). */
  readonly cycleBy: 'K' | 'A' | 'B';
  readonly cycleFrom: string;
  readonly cycleTo: string;
  /** Защита от правки. */
  readonly locked: boolean;
}

/**
 * Параметры, от которых зависит сама кривая: снимок хранит их вместе со схемой.
 * Остальные — отметки, полоса, вторая кривая — у всех серий общие.
 */
export const PIN_PARAMS = [
  'mode',
  'pade',
  'step',
  'openNyquist',
  'openBode',
  'openSystem',
  'timeTo',
  'locusA',
] as const satisfies readonly (keyof SessionParams)[];
export type PinParams = Pick<SessionParams, (typeof PIN_PARAMS)[number]>;

/** Вручную закрепляется не больше стольких снимков; семейство — сверх них (FR-GRF-028). */
export const PIN_LIMIT = 8;
/** Кривых в семействе вместе с текущей (FR-GRF-029). */
export const FAMILY_LIMIT = 12;

/** Семейство по A: снимки одной команды. Последняя кривая — текущая (FR-GRF-029). */
export interface PinGroup {
  readonly id: string;
  /** Что ввели: «от, до, шаг». */
  readonly range: StepGrid;
  /** Значение последней кривой: при нём текущая — тоже из семейства. */
  readonly last: string;
}

/** Снимок: закреплённый вариант системы. Виден во всех исследованиях. */
export interface Pin {
  /** `pin-7`: за сеанс не повторяется. */
  readonly id: string;
  readonly variant: Variant;
  readonly params: PinParams;
  /** Процесс закрепили после «Продолжить»: какое это окно. */
  readonly resume: ProcessPath | null;
  /** Семейство: снимается целиком. */
  readonly group: PinGroup | null;
  /**
   * Номер стиля, с единицы: ноль — у текущей серии. Чужое снятие его не меняет. У
   * семейства счёт свой: и стиль у него свой.
   */
  readonly slot: number;
}

export const pinParams = (params: SessionParams): PinParams =>
  Object.fromEntries(PIN_PARAMS.map((name) => [name, params[name]])) as unknown as PinParams;

/** Настройки программы: одни на все сеансы. */
export interface Settings {
  readonly lang: Lang;
  readonly theme: 'light' | 'dark' | 'hc' | 'system';
  readonly autoRecalc: boolean;
  readonly grid: boolean;
  readonly thickLines: boolean;
  readonly indicatorMarks: boolean;
  readonly csvSign: DecimalSign;
  /** Колонки окна. Раскрытая поверх поля, соседнее исследование и презентация — не здесь: они у окна. */
  readonly leftColumn: 'full' | 'icons';
  readonly rightColumn: 'open' | 'closed';
  /** Ширина в точках CSS; ноль — по размеру окна. */
  readonly leftWidth: number;
  readonly rightWidth: number;
}

/** Пределы ширины колонок. Окну в 960 точек хватает и самых широких левой и узкой правой. */
export const COLUMN = { left: { min: 94, max: 160 }, right: { min: 320, max: 560 } } as const;

/** Что отменяет запись истории. Слова подбирает `view`. */
export type HistoryLabel =
  | { readonly t: 'param'; readonly position: Position; readonly type: number; readonly index: number }
  | { readonly t: 'formula'; readonly position: Position }
  | { readonly t: 'type'; readonly position: Position }
  | { readonly t: 'order' | 'title' | 'seed' }
  | { readonly t: 'letter'; readonly letter: Letter }
  | { readonly t: 'accept'; readonly letters: readonly Letter[] }
  /** «Сделать текущим». */
  | { readonly t: 'restore' }
  | { readonly t: 'hold' | 'unhold' | 'family' }
  | { readonly t: 'slider'; readonly target: SliderTarget };

/** Что двигает ползунок. */
export type SliderTarget =
  | { readonly by: 'letter'; readonly letter: Letter }
  | { readonly by: 'param'; readonly position: Position; readonly type: number; readonly index: number };

/** Файл варианта. Полный путь — только для показа: обратно он не принимается. */
export interface FileState {
  /** `null` — «без имени». */
  readonly name: string | null;
  readonly path?: string;
  /** Есть незаписанные изменения. */
  readonly dirty: boolean;
  /** Почему запись не идёт. */
  readonly problem?: Problem;
  /** Записано не всё: снимков в файле нет или часть их не поместилась. */
  readonly partial?: Problem;
}

/** Списки файлов программы: одни на все окна. */
export interface FileLists {
  /** Последние варианты, новый — первым; `null` — в переносном режиме списка нет (FR-FIL-011). */
  readonly recent: readonly RecentFile[] | null;
  /** Работа прошлых запусков, которой нет ни в одном файле (MSG-070). */
  readonly drafts: readonly DraftFile[];
  /** Прошлый запуск кончился аварией. */
  readonly crashed: boolean;
}

export interface RecentFile {
  /** Имя для команд: за запуск не повторяется. */
  readonly id: number;
  readonly name: string;
  /** Полный путь — только для показа. */
  readonly path: string;
  /** Почему файл сейчас не открыть; нет — он на месте или ещё не проверен. */
  readonly problem?: Problem;
}

export interface DraftFile {
  readonly id: string;
  /** Имя файла, из которого работа; `null` — «без имени». */
  readonly name: string | null;
  /** Когда записан, мс с 1970 года. */
  readonly at: number;
}

/** Состояние расчётного ядра. */
export type CoreState =
  | { readonly t: 'starting' }
  | { readonly t: 'ready' }
  | { readonly t: 'lost'; readonly problem: Problem };

/** Неизменяемый снимок сеанса. */
export interface Snapshot {
  readonly session: number;
  /** Растёт с каждым изменением. */
  readonly version: number;
  /** Растёт, когда в сеансе открыт другой вариант: вид начинает заново. */
  readonly opened: number;
  readonly variant: Variant;
  readonly params: SessionParams;
  readonly settings: Settings;
  readonly file: FileState;
  /** Снимки в порядке закрепления. Лежат в файле вместе с вариантом (variant-v3, 3.1). */
  readonly pins: readonly Pin[];
  readonly undo: HistoryLabel | null;
  readonly redo: HistoryLabel | null;
  /** Номер жеста, пока ползунок движется: его выдаёт сеанс, видят все его окна. */
  readonly sliding: number | null;
  /** Последние принятые буквы: поле коротко выделяется. */
  readonly accepted: { readonly version: number; readonly letters: readonly Letter[] } | null;
  /**
   * Последнее «Сделать текущим», его отмена или повтор: окно процесса сдвигает сам вид,
   * поэтому оно здесь.
   */
  readonly adopted: { readonly version: number; readonly resume: ProcessPath | null } | null;
}

/** Правило поля параметра: A и B — везде, C и D — только у воздействий. */
export function paramRule(position: Position): FieldRule {
  const signal = 'fgvz'.includes(position);
  return { letters: signal ? 'abcd' : 'ab', number: { kind: 'any' }, empty: true };
}

/** Правило поля значения буквы: число или пусто. */
export const LETTER_RULE: FieldRule = { letters: 'none', number: { kind: 'any' }, empty: true };

const REQUIRED: FieldRule = { letters: 'none', number: { kind: 'any' }, empty: false };
const POSITIVE: FieldRule = { ...REQUIRED, number: { kind: 'positive' } };

/** Правила числовых параметров сеанса: одни для полей окна и для сеанса. */
export const NUMBER_RULES = {
  step: POSITIVE,
  digits: { ...REQUIRED, number: { kind: 'integer', min: 1, max: 12 } },
  timeTo: { ...POSITIVE, empty: true },
  settling: { ...REQUIRED, number: { kind: 'nonNegative' }, empty: true },
  // Узлов у буквы не больше 10 001
  minimumVariant: { ...REQUIRED, number: { kind: 'integer', min: 0, max: 100_020_000 }, empty: true },
  partitionAFrom: REQUIRED,
  partitionATo: { ...REQUIRED, empty: true },
  partitionBFrom: REQUIRED,
  partitionBTo: { ...REQUIRED, empty: true },
  cycleFrom: REQUIRED,
  cycleTo: REQUIRED,
  partitionNodes1: { ...REQUIRED, number: { kind: 'integer', min: 2, max: 400 } },
  partitionNodes2: { ...REQUIRED, number: { kind: 'integer', min: 2, max: 60 } },
} as const satisfies Partial<Record<keyof SessionParams, FieldRule>>;

const RANGE: Record<keyof StepGrid, FieldRule> = { from: REQUIRED, to: REQUIRED, step: POSITIVE };
/** Отметки необязательны: пустые поля их убирают. */
const MARKS: FieldRule = { ...REQUIRED, empty: true };

export const GRID_RULES = {
  marks: { from: MARKS, to: MARKS, step: MARKS },
  locusA: RANGE,
  routhA: RANGE,
  routhB: RANGE,
  minimumA: RANGE,
  minimumB: RANGE,
} as const satisfies Partial<Record<keyof SessionParams, Record<keyof StepGrid, FieldRule>>>;

/** Выбранное звено позиции. */
export function selected(variant: Variant, position: Position): ElementRecord {
  return (
    variant.elements.find((e) => e.position === position && e.selected) ?? {
      position,
      type: 1,
      selected: true,
      params: [],
    }
  );
}

/** Вариант по умолчанию (FR-SCH-008): H = 1, f — единичная ступенька. */
export const DEFAULT_VARIANT: Variant = {
  title: '',
  order: 'R',
  randomSeed: null,
  letters: {},
  elements: POSITIONS.map((position) => ({
    position,
    type: 1,
    selected: true,
    params: position === 'H' || position === 'f' ? ['1'] : [],
  })),
};

const EMPTY_GRID: StepGrid = { from: '', to: '', step: '' };

export const DEFAULT_PARAMS: SessionParams = {
  mode: 'main',
  pade: 4,
  step: '0.01',
  digits: 5,
  openNyquist: 'h',
  openBode: 'h',
  openSystem: 'h',
  marks: EMPTY_GRID,
  marginArc: false,
  popov: false,
  bodeShift: 'auto',
  magnitudeLog: false,
  rootsOf: 'closed',
  locusA: { from: '0', to: '10', step: '1' },
  routhA: { from: '0', to: '10', step: '1' },
  routhB: { from: '0', to: '0', step: '1' },
  minimumA: { from: '0', to: '10', step: '1' },
  minimumB: { from: '0', to: '0', step: '1' },
  settling: '',
  minimumVariant: '',
  second: 'none',
  timeTo: '',
  band: 'five',
  partitionLetter: 'A',
  partitionAFrom: '0',
  partitionATo: '',
  partitionBFrom: '0',
  partitionBTo: '',
  partitionNodes1: 200,
  partitionNodes2: 40,
  cycleBy: 'K',
  cycleFrom: '0.1',
  cycleTo: '10',
  locked: false,
};

export const DEFAULT_SETTINGS: Settings = {
  lang: 'ru',
  theme: 'system',
  autoRecalc: true,
  grid: true,
  thickLines: false,
  indicatorMarks: true,
  csvSign: 'comma',
  leftColumn: 'full',
  rightColumn: 'open',
  leftWidth: 0,
  rightWidth: 0,
};
