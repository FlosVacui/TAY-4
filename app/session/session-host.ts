import type { SyncCore } from '../contract';
import { problem } from '../contract';
import type { CommandReply, Load, SessionCommand } from './commands';
import { Session } from './session';
import type { Settings, Snapshot } from './snapshot';
import { DEFAULT_SETTINGS } from './snapshot';

/**
 * Список сеансов программы: по одному на окно варианта (ADR-0005, раздел 1).
 * Проверяет номер сеанса, следит, чтобы один файл не открыли дважды.
 */
export class SessionHost {
  readonly #core: SyncCore;
  readonly #sessions = new Map<number, Session>();
  /**
   * Занятые пути. Диска здесь нет, поэтому сравниваются сами строки; один ли файл
   * за двумя разными путями, решает `shell/documents.ts` до обращения сюда.
   */
  readonly #paths = new Map<string, number>();
  #settings: Settings;
  readonly #changed: (patch: Partial<Settings>) => void;
  /** Что пользователь сменил за этот запуск. */
  #own: Partial<Settings> = {};
  #next = 1;

  /** `changed` — что сменил пользователь: владелец это запишет. */
  constructor(core: SyncCore, settings = DEFAULT_SETTINGS, changed: (patch: Partial<Settings>) => void = () => undefined) {
    this.#core = core;
    this.#settings = settings;
    this.#changed = changed;
  }

  get settings(): Settings {
    return this.#settings;
  }

  /** Настройки прочитались позже, чем открылось окно: то, что уже сменили, остаётся. */
  adopt(settings: Settings): void {
    this.#settings = { ...settings, ...this.#own };
    for (const session of this.#sessions.values()) session.setSettings(this.#settings);
  }

  /** Новый сеанс. Файл уже открыт — `null`: владелец активирует то окно. */
  open(load?: Load): Session | null {
    const path = load?.file.path;
    if (path !== undefined && this.ownerOf(path) !== null) return null;
    const session = new Session(this.#next++, this.#core, { ...load, settings: this.#settings });
    this.#sessions.set(session.id, session);
    if (path !== undefined) this.#paths.set(path, session.id);
    return session;
  }

  /** Сеанс, который держит файл. */
  ownerOf(path: string): number | null {
    return this.#paths.get(path) ?? null;
  }

  /** Все занятые пути и их сеансы. */
  get held(): [path: string, id: number][] {
    return [...this.#paths];
  }

  /**
   * «Сохранить как» и «Вариант N»: занять имя до первой записи. Занято другим
   * окном — MSG-071.
   */
  claim(id: number, path: string, name: string): CommandReply {
    const session = this.#sessions.get(id);
    if (!session) return unknownSession;
    const owner = this.ownerOf(path);
    if (owner !== null && owner !== id) {
      return { ok: false, problem: problem('MSG-071', undefined, { args: { name } }) };
    }
    this.release(id);
    this.#paths.set(path, id);
    session.setFile({ name, path });
    return { ok: true, version: session.snapshot.version };
  }

  /** Окно сеанса упало: сеанс жив, но начатый в окне жест закончить некому. */
  windowGone(id: number): void {
    this.#sessions.get(id)?.endGesture();
  }

  close(id: number): void {
    this.release(id);
    this.#sessions.delete(id);
  }

  get(id: number): Session | null {
    return this.#sessions.get(id) ?? null;
  }

  get ids(): number[] {
    return [...this.#sessions.keys()];
  }

  subscribe(id: number, run: (snapshot: Snapshot) => void): () => void {
    return this.#sessions.get(id)?.subscribe(run) ?? (() => undefined);
  }

  /** Команда окна. Чужой номер сеанса — отказ. */
  run(id: number, command: SessionCommand): CommandReply {
    const session = this.#sessions.get(id);
    if (!session) return unknownSession;
    const reply = session.run(command);
    if (reply.ok && command.t === 'settings.set') {
      this.#settings = session.snapshot.settings;
      for (const other of this.#sessions.values()) {
        if (other !== session) other.setSettings(this.#settings);
      }
      this.#own = { ...this.#own, ...command.patch };
      this.#changed(command.patch);
    }
    return reply;
  }

  /** Сеанс больше не держит файла: вариант стал «без имени». */
  release(id: number): void {
    for (const [path, owner] of this.#paths) if (owner === id) this.#paths.delete(path);
  }
}

const unknownSession: CommandReply = { ok: false, problem: problem('MSG-067', 'badRequest') };
