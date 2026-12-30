import type { Letter, Position, Problem, ProcessPath, StepGrid } from '../contract';
import type { ExampleId } from './examples';
import type { Pin, SessionParams, Settings, SliderTarget, Variant } from './snapshot';

/**
 * Команды сеанса: другого способа изменить состояние у окна нет. Команда правки
 * параметра называет и тип звена: запоздалая правка не попадёт в новый тип.
 */
export type SessionCommand =
  | { t: 'edit.param'; position: Position; type: number; index: number; text: string }
  | { t: 'edit.formula'; position: Position; text: string }
  | { t: 'edit.type'; position: Position; type: number }
  | { t: 'edit.swap' }
  | { t: 'edit.title'; text: string }
  | { t: 'edit.seed'; seed: number }
  | { t: 'letters.set'; letter: Letter; text: string }
  /** «Принять» с годографа, из Рауса или из таблицы минимума. */
  | { t: 'letters.accept'; values: { letter: Letter; text: string }[] }
  | { t: 'slider.start'; gesture: number; target: SliderTarget }
  | { t: 'slider.move'; gesture: number; text: string }
  | { t: 'slider.end'; gesture: number }
  /** Вид не посчитался по новому значению: вернуть прежнее (М-K-137).
   * `sliding` — номер жеста из снимка: он у сеанса свой. */
  | { t: 'slider.rollback'; sliding: number }
  | { t: 'params.set'; patch: Partial<SessionParams> }
  | { t: 'settings.set'; patch: Partial<Settings> }
  /** Закрепить нынешний вариант. `resume` — окно процесса, если его сдвинули. */
  | { t: 'pins.hold'; resume: ProcessPath | null }
  /** Кривая семейства — отдельным снимком: новое семейство её уже не снимет. */
  | { t: 'pins.copy'; id: string }
  /** Семейство по A: все значения, кроме последнего, — снимки, последнее — буква A. */
  | { t: 'pins.family'; texts: string[]; range: StepGrid }
  /** Снять снимок; снимок семейства — вместе со всем семейством. */
  | { t: 'pins.remove'; id: string }
  | { t: 'pins.clear' }
  /** «Сделать текущим»: одна отменяемая правка. */
  | { t: 'pins.restore'; id: string; resume: ProcessPath | null }
  | { t: 'history.undo' }
  | { t: 'history.redo' };

export type CommandReply = { ok: true; version: number } | { ok: false; problem: Problem };

/** Действия с файлами: выполняет главный процесс, путь окно не называет. */
export type FileCommand =
  | { t: 'file.new' }
  | { t: 'file.open'; window: 'same' | 'new' }
  | { t: 'file.save' }
  | { t: 'file.saveAs' }
  /** Разовая выгрузка для CONTROL 2: текущий файл не меняется (FR-FIL-010). */
  | { t: 'file.saveControl2' }
  /** Открыть последний вариант. `id` — из списка `FileLists`. */
  | { t: 'file.recent'; id: number }
  /** Убрать запись из списка последних; сам файл цел. */
  | { t: 'file.forget'; id: number }
  /** Открыть пример как вариант «без имени». Имя — из закрытого списка. */
  | { t: 'file.example'; id: ExampleId }
  | { t: 'file.draft'; id: string; action: 'open' | 'remove' };

/** Готовый файл на запись: байты посчитало ядро. */
export interface ExportFile {
  format: 'svg' | 'pdf' | 'png' | 'csv';
  bytes: Uint8Array;
}

/** Прочее, что умеет только оболочка. */
export type ShellCommand =
  | { t: 'shell.quit' }
  | { t: 'shell.restartCore' }
  | { t: 'shell.saveLog' }
  /** Новое окно варианта. */
  | { t: 'shell.window' }
  /** Ответ на вопрос главного процесса: имя нажатой кнопки или `null` — закрыли. */
  | { t: 'shell.answer'; id: number; button: string | null }
  /** Текст в буфер обмена: у окна такого права нет. */
  | { t: 'shell.copy'; text: string }
  /** Рисунок PNG в буфер обмена. */
  | { t: 'shell.copyPicture'; png: Uint8Array }
  /**
   * Рисунок или кривые в файл. Папку, имя и один из форматов выбирает пользователь в
   * системном диалоге, `name` — подсказка: короткое имя вида.
   */
  | { t: 'shell.export'; kind: 'figure' | 'curves'; name: string; files: ExportFile[] }
  /** macOS: меню рисует система. Нажатый пункт возвращается окну именем команды. */
  | { t: 'shell.menu'; sections: SystemMenu };

/** Команда системного меню. */
export interface SystemItem {
  id: string;
  label: string;
  /** Сочетание Electron; пусто — у команды его нет или оно действует не во всём окне. */
  key: string;
  enabled: boolean;
  /** `null` — отметки у команды не бывает. */
  checked: boolean | null;
}

/** Меню окна для системы: `null` — черта. */
export type SystemMenu = { title: string; items: (SystemItem | { title: string; items: SystemItem[] } | null)[] }[];

export type AnyCommand = SessionCommand | FileCommand | ShellCommand;

/** Открыть вариант: только внутри главного процесса. */
export interface Load {
  variant: Variant;
  pins?: readonly Pin[];
  file: { name: string | null; path?: string };
  /** Черновик: в файле этой работы нет. */
  dirty?: boolean;
  /** Пример: параметры сеанса — исходные. Он обещает картину, а чужие «t до» и режим её меняют. */
  fresh?: boolean;
}
