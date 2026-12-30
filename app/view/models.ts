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
import type { CurveStyle, LegendItem, PlotInput, PlotModel } from '../plot';
import type { ExampleId } from '../session';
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

/** Параметр по частям: ничего из этого не повторяется в другом поле. */
export interface ParamModel {
  /** Звено; нет — это не параметр звена: режим, окно, буква в нескольких местах. */
  position?: Position;
  /** Обозначение; пусто — его нет, есть только название. */
  symbol: Rich;
  name: string;
  value: string;
  unit: string;
}

/**
 * Серия: строка сравнения, кривая диаграммы (или группа ветвей) и набор показателей.
 * Имя у всех трёх одно.
 */
export interface SeriesModel {
  /** `current` или `pin-7`: живёт до снятия, номер не переиспользуется. */
  id: string;
  current: boolean;
  style: CurveStyle;
  /** Коротко: «τ = 0,1755». */
  title: Rich;
  /** Все отличия снимка от текущего варианта. */
  differences: ParamModel[];
  /**
   * Лежит точно под текущей: отличий в этом исследовании нет, а ответы обоих —
   * нынешние. Пока текущая устарела или считается, — `false`.
   */
  same: boolean;
  /**
   * Последний ответ — не на нынешний вопрос. У текущей прежние кривая, таблица и числа
   * остаются. У снимка чисел нигде нет, а прежняя кривая видна, только пока считается новая.
   */
  stale: boolean;
  stability: { state: StabilityState; text: string } | null;
  /** В этом исследовании ещё считается или ждёт очереди. */
  pending: boolean;
  /** Не посчиталась, прервана или в этом исследовании не строится. */
  problem?: ProblemModel;
  /** Семейство: `id` из `TabModel.families`. */
  group?: string;
  remove?: () => void;
  /** «Сделать текущим»: одна отмена. Под защитой от правки его нет. */
  restore?: () => void;
  /** Кривую семейства — отдельным снимком. */
  hold?: () => void;
}

/** Семейство по A: заголовок группы и действия с ней целиком. */
export interface FamilyModel {
  id: string;
  /** «Семейство A = 1…4 · 7 кривых»; начало и конец — те, что посчитаны. */
  title: Rich;
  /** Что ввели: «от, до, шаг». */
  range: { from: string; to: string; step: string };
  /** Кривых вместе с текущей, пока она — последняя в семействе. */
  curves: number;
  /** Текущая серия — последняя кривая семейства. */
  current: boolean;
  /** Готово снимков в этом исследовании и сколько их всего. */
  ready: number;
  total: number;
  style: CurveStyle;
  /** Снять целиком: одна отмена. */
  remove(): void;
}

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
  /**
   * Счёт ещё не начат: единственное место для долгих занято. `stop` прерывает того, кто его
   * держит; у другого окна её нет — остановить его можно только там.
   */
  waiting?: { text: string; stop?: () => void };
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
  legend: LegendItem[];
  /** Текущая — первой, остальные — в порядке закрепления. Список у всех видов один. */
  series: SeriesModel[];
  /** Закреплено вручную и сколько можно: «3/8». Семейство не в счёт. */
  held: number;
  limit: number;
  /** Семейства среди серий: сейчас не больше одного. */
  families: FamilyModel[];
  /** Чьи показатели, отметки, таблица и формулы показаны: `id` серии. */
  selected: string;
  /** Чьи это данные: «Снимок · τ = 0,702», «Текущий · τ = 0,1755». Есть у всех видов. */
  whose: Rich;
  /** Два главных показателя: крупно и столбцами сравнения. */
  summary: IndicatorId[];
  /** Почему этот вид серии не сравнивает; пусто — сравнивает. */
  noCompare: string;
  /** «Продолжить» — только у процесса. */
  resumable: boolean;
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
    /** Параметры выбранного типа по порядку. */
    params: ParamModel[];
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
  params: (FieldModel & { group?: 'num' | 'den'; slider?: SliderModel; param?: ParamModel })[];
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
    param: ParamModel;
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

/** Стартовый экран. Есть сам, пока в окне ничего не сделали, и по команде `file.start`. */
export interface StartModel {
  /** `reason` — почему файл сейчас не открыть: запись остаётся, нажать её можно. */
  recent: { id: number; name: string; path: string; reason?: string; forget(): void }[];
  /** Почему списка последних нет: переносный режим. */
  noRecent: string | null;
  /** Примеры моделей: `note` — одна строка, на что смотреть. */
  examples: { id: ExampleId; title: string; note: string }[];
  drafts: { id: string; name: string | null; time: string }[];
  /** MSG-070 над черновиками; `null` — их нет. */
  unsaved: MessageText | null;
  /** Прошлый запуск кончился аварией. */
  crashed: boolean;
  open(what: { recent: number } | { example: ExampleId } | { draft: string }): void;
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
    /** Держится на виду, хотя вкладка не активна. У соседнего исследования — `false`. */
    held: boolean;
    stale: boolean;
    /** Почему раздел пуст. */
    empty: string;
    columns: { id: IndicatorId; label: Rich; info: string }[];
    rows: {
      /** Чья строка: `id` серии. У годографа и линеаризации строк у серии несколько. */
      series: string;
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

/**
 * Раскладка окна. Колонки и ширины — из настроек программы: одни на все окна. Остальное —
 * этого окна, и между запусками не помнится.
 */
export interface LayoutModel {
  /** Исследования: с подписями, одни значки или, в презентации, ничего. */
  left: 'full' | 'icons' | 'hidden';
  /** `overlay` — поверх поля; `closed` — внизу окна остаются A и кнопка колонки. */
  right: 'open' | 'overlay' | 'closed';
  /** Сколько точек CSS занимает колонка сейчас. */
  leftWidth: number;
  rightWidth: number;
  /** Пределы ширины при нынешнем размере окна. */
  limits: { left: { min: number; max: number }; right: { min: number; max: number } };
  /** Соседнее исследование: его модель — тот же `useTab(id)`. */
  pair: TabId | null;
  /** Где его поставить: справа от текущего или под ним; `null` — окно мало. */
  pairAt: 'beside' | 'below' | null;
  /** Чьи клавиши, главная кнопка и команды: текущее исследование или соседнее. */
  focused: TabId;
  /** Вид для показа: без колонок, крупным кеглем. A остаётся внизу. */
  presentation: boolean;
  /** Новая ширина — когда границу отпустили. За пределы не выходит. */
  resize(column: 'left' | 'right', width: number): void;
}

/** Единственная строка уведомлений (А2): что в ней сейчас. */
export interface NoticeLine {
  notice: NoticeModel | null;
  /** Сколько ещё незакрытых: они в `noticeLog`. */
  others: number;
  /** Строку читают: пока указатель или фокус на ней, время стоит. */
  hold(by: 'pointer' | 'focus', on: boolean): void;
}

export interface NoticeModel {
  id: number;
  kind: 'info' | 'ok' | 'warn' | 'error';
  text: MessageText;
  /** Подпись, клавиша и доступность — в хранилище `commands`. */
  actions: CommandId[];
  /** О чём: новое о том же заменяет прежнее. */
  topic?: string;
  /** Убрать с экрана: в списке `noticeLog` остаётся. Так уходит по времени. */
  hide(): void;
  /** Закрыть совсем. */
  close(): void;
}

export interface StatusModel {
  /** `partial` — записано не всё: снимков в файле нет. При закрытии программа спросит. */
  file: { name: string; path?: string; dirty: boolean; problem?: string; partial?: string };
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
  /** Почему недоступна: есть у каждой недоступной команды. */
  reason?: string;
  checked?: boolean;
  run(): void;
}

/** Все команды по имени, вместе с теми, которых нет в меню и на панели. */
export type CommandsModel = Readonly<Record<CommandId, CommandModel>>;

/** Подменю: «Рядом с… ▸». Глубже меню не бывает. */
export interface SubmenuModel {
  title: string;
  items: CommandModel[];
}

export interface MenuModel {
  sections: {
    title: string;
    /** Всё меню 3.2; между группами — черта. */
    items: (CommandModel | SubmenuModel)[][];
    /** Для прежнего вида: без подменю и без команд, которых ещё нет. */
    groups: CommandModel[][];
  }[];
  toolbar: CommandModel[][];
  /** Главная кнопка: «Стоп», пока идёт счёт, «Продолжить» прерванный процесс, иначе «Пересчитать». */
  main: CommandModel;
}
