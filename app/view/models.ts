// Модели для `ui` (docs/architecture/ui-boundary.md, раздел 2.2). Слова и числа
// в них уже готовы: на нужном языке, с нужным числом цифр.
import type {
  CellCode,
  IndicatorId,
  IndicatorSource,
  Letter,
  Position,
  Problem,
  StabilityState,
} from '../contract';
import type { MessageText, Rich } from '../i18n';
import type { CurveStyle, PlotInput, PlotModel } from '../plot';
import type { CommandId } from './command-ids';
import type { TabId, ViewId } from './studies';

export type FieldCheck = { ok: true; stored: string } | { ok: false; problem: Problem; char?: number };

/** Поле ввода. Черновик живёт в компоненте до фиксации. */
export interface FieldModel {
  id: string;
  label: Rich;
  hint: string;
  unit: string;
  kind: 'number' | 'letterOrNumber' | 'choice' | 'switch' | 'formula';
  /** Принятое значение: у переключателя — `on` или пусто, у выбора — `value`. */
  text: string;
  choices?: { value: string; label: string }[];
  /** Правило ядра, отвечает сразу. */
  check(draft: string): FieldCheck;
  commit(draft: string): void;
  /** Править нельзя, по любой причине. */
  disabled: boolean;
  /**
   * «Защита от правки»: значение читают, а не прячут. `disabled` тогда тоже `true`,
   * и компонент, который этого признака не знает, правку не пропустит.
   */
  readonly: boolean;
}

export type TabStatus = 'empty' | 'computing' | 'ready' | 'stale' | 'partial' | 'error';

/** Причина, готовая к показу. */
export interface ProblemModel {
  problem: Problem;
  text: MessageText;
  /** Выбрать на схеме звено, в котором причина. */
  goTo?: () => void;
  actions: CommandId[];
}

export interface TabModel {
  id: TabId;
  status: TabStatus;
  /** Состояние словами. */
  statusText: string;
  progress?: { done: number; total: number; text: string };
  /** Показать на месте диаграммы; прежний ответ остаётся под пометкой. */
  problem?: ProblemModel;
  /** Замечания к ответу: «запаздывание заменено дробью Паде». */
  notes: string[];
  /** «A = 2,5»: при каких буквах посчитано. Сказано и в `notes`. */
  subject?: string;
  /** Полоса настроек, порядок важен. */
  settings: FieldModel[];
  views: { id: ViewId; label: string }[];
  activeView: ViewId;
  plot?: PlotModel;
  /** Подпись «A = 0,1755» и стиль — по кривой. */
  legend: { style: CurveStyle; text: Rich; held: boolean }[];
  table?: TableModel;
  formulas?: FormulaModel[];
  input: PlotInput;
  /** Кнопки у готового ответа: «Продолжить» процесс. */
  actions: CommandId[];
  /** Долгий расчёт: сам не запускается. */
  onDemand: boolean;
  /** Раздел показателей закреплён «на виду». */
  kept: boolean;
}

export interface FormulaModel {
  name: Rich;
  /** Строка KaTeX из ядра. */
  latex: string;
  text: string;
}

export interface TableModel {
  columns: { label: Rich; align: 'left' | 'right' }[];
  rows: {
    cells: {
      text: string;
      hint?: string;
      code?: CellCode;
      /** Клетка Рауса: корни на мнимой оси или рядом (звёздочка уже в `text`)
       * либо близость не определена — тогда звёздочки может не хватать. */
      near?: 'near' | 'unknown';
      /** «Принять» A и B этой клетки: есть, когда столбцы — значения A. */
      accept?: () => void;
      /** Клетка нынешних A и B. */
      current?: boolean;
    }[];
    current: boolean;
    /** «Принять» A, B этой строки. */
    accept?: () => void;
  }[];
}

export interface SchemeModel {
  order: 'R' | 'N';
  selected: Position | null;
  locked: boolean;
  label: string;
  blocks: {
    position: Position;
    role: string;
    type: number;
    /** Короткий вид: формула KaTeX или «тип 5». */
    latex: string;
    caption: string;
    letters: Letter[];
    delay: boolean;
    problem?: ProblemModel;
  }[];
  flags: { NL: boolean; NG: boolean };
  select(position: Position | null): void;
}

export interface PropertiesModel {
  position: Position;
  role: string;
  locked: boolean;
  type: number;
  types: { type: number; name: string; latex: string; icon: string }[];
  chooseType(type: number): void;
  latex: string;
  params: (FieldModel & { group?: 'num' | 'den'; slider?: SliderModel })[];
  /** Тип 21: приведённый вид или почему его нет. */
  reduced?:
    | {
        latex: string;
        num: number;
        den: number;
        delay: string | null;
        /** «A = 2,5»: при каких буквах показано; пусто — букв в формуле нет. */
        letters: string;
        /** Вид есть, но звено не годится своей позиции: система не соберётся. */
        warning?: string;
      }
    | { problem: Problem; char?: number };
}

export interface ValuesModel {
  letters: {
    letter: Letter;
    field: FieldModel;
    /** «W: K», «R: T». */
    usedIn: Rich;
    scope: 'all' | 'process';
    slider?: SliderModel;
    /** Только что принято с годографа или из Рауса. */
    accepted: boolean;
  }[];
}

export interface SliderModel {
  open: boolean;
  toggle(): void;
  from: FieldModel;
  to: FieldModel;
  position: number;
  /** Делений: 200. */
  steps: number;
  start(): void;
  move(position: number): void;
  end(): void;
  revert(): void;
  problem?: ProblemModel;
}

export interface StartModel {
  recent: { id: number; name: string; path: string }[];
  examples: { id: string; title: string; note: string }[];
  drafts: { id: string; name: string | null; time: string }[];
  open(what: { recent: number } | { example: string } | { draft: string }): void;
  removeDraft(id: string): void;
}

export type DialogModel =
  | {
      kind: 'message';
      text: MessageText;
      buttons: { label: string; main: boolean; run(): void }[];
      close(): void;
    }
  | {
      kind: 'form';
      title: string;
      fields: FieldModel[];
      problem?: ProblemModel;
      ok(): void;
      cancel(): void;
    }
  | {
      kind: 'page';
      /** blob: SVG листа; пусто — рисунка ещё нет. */
      preview: string;
      fields: FieldModel[];
      problem?: ProblemModel;
      ok(): void;
      cancel(): void;
    }
  | { kind: 'about'; version: string; close(): void }
  | { kind: 'keys'; list: { key: string; label: Rich }[]; close(): void };

export interface IndicatorsModel {
  sections: {
    tab: TabId;
    title: string;
    /** Держится на виду, хотя вкладка не активна. */
    held: boolean;
    stale: boolean;
    /** Почему раздел пуст. */
    empty: string;
    columns: { id: IndicatorId; label: Rich; info: string }[];
    rows: {
      style: CurveStyle;
      caption: Rich;
      current: boolean;
      cells: {
        /** Число с единицей; `null` — нет, см. `reason`. */
        text: string | null;
        reason?: string;
        source?: IndicatorSource;
        /** Опора словами: «точный предел», «по хвосту кривой». */
        sourceText?: string;
        goTo?: () => void;
      }[];
    }[];
  }[];
  /** Текст для буфера обмена. */
  copyText: string;
}

export interface NoticeModel {
  id: number;
  kind: 'info' | 'ok' | 'warn' | 'error';
  text: MessageText;
  /** Подпись, клавиша и доступность — в хранилище `commands`. */
  actions: CommandId[];
  close(): void;
}

export interface StatusModel {
  file: { name: string; path?: string; dirty: boolean; problem?: string };
  /** `null` — сводка ещё не пришла. */
  stability: {
    state: StabilityState;
    text: string;
    /** Число — о прежней системе: новая не посчиталась. Сказано и в тексте. */
    stale: boolean;
  } | null;
  openAt: string;
  mode: string;
  /** Состояние счёта словами. */
  calc: string;
  busy: boolean;
  problem?: ProblemModel;
}

/** Пункт меню, кнопка или строка палитры: всё из одного реестра. */
export interface CommandModel {
  id: CommandId;
  label: Rich;
  /** Сочетание для показа: «Ctrl+S». */
  key: string;
  enabled: boolean;
  checked?: boolean;
  run(): void;
}

/** Все команды по имени, вместе с теми, которых нет в меню и на панели. */
export type CommandsModel = Readonly<Record<CommandId, CommandModel>>;

export interface MenuModel {
  sections: { title: string; groups: CommandModel[][] }[];
  toolbar: CommandModel[][];
}
