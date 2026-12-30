// Мост окна: имена каналов и типы. Путей и обращений к Node в нём нет.
import type { Problem } from '../contract';
import type { CommandReply, CoreState, ExampleId, FileLists, Snapshot, AnyCommand } from '../session';

/** Адрес окна: одно имя узла. */
export const SCHEME = 'app';
export const HOST = 'tay4';
export const ORIGIN = `${SCHEME}://${HOST}`;

export const CHANNELS = {
  /** Окно → главный: первый снимок. */
  hello: 'tay4:hello',
  command: 'tay4:command',
  /** Окно → главный: непойманное исключение. */
  fault: 'tay4:fault',
  /** Главный → окно. */
  snapshot: 'tay4:snapshot',
  core: 'tay4:core',
  /** Уведомление: сбой в главном процессе, замечания о файле. */
  notice: 'tay4:notice',
  /** Последние варианты и черновики. */
  lists: 'tay4:lists',
  /** Окно → главный: файлы брошены мышью. Пути называет мост, а не страница. */
  drop: 'tay4:drop',
  /** Вопрос о файле: ответ — командой `shell.answer`. */
  ask: 'tay4:ask',
  /** Нажат пункт системного меню: имя команды окна. */
  menu: 'tay4:menu',
  /** Порт к ядру; им же помечено сообщение внутри окна. */
  port: 'tay4:port',
} as const;

/** Состояние ядра с номером: `hello` и новости идут разными путями и в любом порядке. */
export interface CoreNews {
  n: number;
  state: CoreState;
}

/** Исключение окна: имя класса, без текста. `fatal` — страница так и не открылась. */
export interface Fault {
  name: string;
  fatal: boolean;
}

/** Уведомление главного процесса. */
export interface Notice {
  problem: Problem;
  kind: 'info' | 'ok' | 'warn' | 'error';
  /** Команды окна, которые помогут. */
  actions: ('file.saveAs' | 'file.start')[];
  /** О чём: новое уведомление о том же заменяет прежнее. */
  topic?: 'saving';
}

/** Уведомление об этом больше не верно. */
export interface Hush {
  hush: 'saving';
}

/** Открыт пример: сказать, на что в нём смотреть. */
export interface Shown {
  example: ExampleId;
}

/** Вопрос главного процесса. */
export interface Question {
  id: number;
  problem: Problem;
  /** Кнопки каталога: ответом может быть только одна из них. */
  buttons: readonly string[];
}

export interface Hello {
  snapshot: Snapshot;
  core: CoreNews;
  version: string;
  mac: boolean;
  /** Окно упало дважды за минуту: само не считает (ADR-0003, раздел 7). */
  careful: boolean;
  /** Окно открыто заново после падения. */
  reopened: boolean;
  lists: FileLists;
  /** Окно открыли без файла: место стартовому экрану. */
  start: boolean;
}

/** `window.tay4`. */
export interface Bridge {
  hello(): Promise<Hello>;
  send(command: AnyCommand): Promise<CommandReply>;
  onSnapshot(run: (snapshot: Snapshot) => void): void;
  onCore(run: (news: CoreNews) => void): void;
  onNotice(run: (notice: Notice | Hush | Shown) => void): void;
  onLists(run: (lists: FileLists) => void): void;
  /** Файлы, брошенные в окно. */
  drop(files: File[]): void;
  onAsk(run: (question: Question) => void): void;
  onMenu(run: (id: string) => void): void;
  fault(fault: Fault): void;
}
