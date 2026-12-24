import type { AnyCommand, CommandReply, FileCommand, ShellCommand } from './commands';
import type { Session } from './session';
import type { CoreState, Snapshot } from './snapshot';

/**
 * Сеанс глазами окна (ADR-0005, раздел 1). Реализаций две: IPC в Electron и
 * прямая — в вебе и на стенде.
 */
export interface SessionClient {
  readonly snapshot: Snapshot;
  /** Вызывается сразу и при каждом изменении. Возвращает отписку. */
  subscribe(run: (snapshot: Snapshot) => void): () => void;
  send(command: AnyCommand): Promise<CommandReply>;
}

/** Что оболочка сообщает окну помимо снимка. */
export interface ShellNews {
  core: CoreState;
}

/** Прямая связь с сеансом на той же странице. */
export class DirectClient implements SessionClient {
  readonly #session: Session;
  readonly #outside: (command: FileCommand | ShellCommand) => CommandReply;

  /** `outside` выполняет команды, которых сеанс не знает: файлы, выход. */
  constructor(session: Session, outside: (command: FileCommand | ShellCommand) => CommandReply) {
    this.#session = session;
    this.#outside = outside;
  }

  get snapshot(): Snapshot {
    return this.#session.snapshot;
  }

  subscribe(run: (snapshot: Snapshot) => void): () => void {
    return this.#session.subscribe(run);
  }

  send(command: AnyCommand): Promise<CommandReply> {
    return Promise.resolve(isOutside(command) ? this.#outside(command) : this.#session.run(command));
  }
}

export const isOutside = (command: AnyCommand): command is FileCommand | ShellCommand =>
  command.t.startsWith('file.') || command.t.startsWith('shell.');
