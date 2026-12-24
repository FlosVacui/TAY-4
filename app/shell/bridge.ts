// Мост окна: имена каналов и типы. Путей и обращений к Node в нём нет.
import type { Problem } from '../contract';
import type { CommandReply, CoreState, Snapshot, AnyCommand } from '../session';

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
  /** Уведомление: сбой в главном процессе. */
  notice: 'tay4:notice',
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

export interface Hello {
  snapshot: Snapshot;
  core: CoreNews;
  version: string;
  mac: boolean;
  /** Окно упало дважды за минуту: само не считает (ADR-0003, раздел 7). */
  careful: boolean;
  /** Окно открыто заново после падения. */
  reopened: boolean;
}

/** `window.tay4`. */
export interface Bridge {
  hello(): Promise<Hello>;
  send(command: AnyCommand): Promise<CommandReply>;
  onSnapshot(run: (snapshot: Snapshot) => void): void;
  onCore(run: (news: CoreNews) => void): void;
  onNotice(run: (reason: Problem) => void): void;
  fault(fault: Fault): void;
}
