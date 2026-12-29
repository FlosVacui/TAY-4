// Последние варианты (FR-FIL-011): до восьми, новый — первым. Пропавший файл — не
// ошибка: в списке остаётся запись с причиной, и файл ещё может вернуться.
import { stat } from 'node:fs/promises';
import { basename } from 'node:path';
import type { Clock, Problem } from '../contract';
import type { RecentFile } from '../session';
import { ask, diskProblem } from './disk';
import { patient } from './pulse';

export const RECENT_LIMIT = 8;

export class Recent {
  readonly #clock: Clock;
  /** Список сменился. `store` — и в файле настроек тоже. */
  readonly #changed: (store: boolean) => void;
  #files: RecentFile[] = [];
  #next = 1;
  #loaded = false;

  constructor(clock: Clock, changed: (store: boolean) => void) {
    this.#clock = clock;
    this.#changed = changed;
  }

  get list(): readonly RecentFile[] {
    return this.#files;
  }

  /** Что хранит файл настроек. */
  get paths(): string[] {
    return this.#files.map(({ path }) => path);
  }

  /**
   * Настройки прочитаны. Файл мог ответить поздно: открытое до этого — первым. До
   * чтения список не пишется, иначе прежний пропал бы.
   */
  load(raw: unknown): void {
    const known = this.paths;
    const old = Array.isArray(raw) ? raw.filter((path): path is string => typeof path === 'string' && path !== '') : [];
    const added = [...new Set(old)].filter((path) => !known.includes(path)).map((path) => this.#entry(path));
    this.#files = [...this.#files, ...added].slice(0, RECENT_LIMIT);
    this.#loaded = true;
    this.#changed(known.length > 0);
  }

  /** Файл открыт или записан под новым именем. `first` — вынести наверх. */
  add(path: string, first = true): void {
    const at = this.#files.findIndex((file) => file.path === path);
    const own = this.#files[at];
    if (own && !own.problem && (at === 0 || !first)) return;
    const entry = this.#entry(path, own?.id);
    if (own && !first) this.#files = this.#files.map((file) => (file === own ? entry : file));
    else this.#files = [entry, ...this.#files.filter((file) => file !== own)].slice(0, RECENT_LIMIT);
    this.#changed(this.#loaded);
  }

  remove(id: number): void {
    const left = this.#files.filter((file) => file.id !== id);
    if (left.length === this.#files.length) return;
    this.#files = left;
    this.#changed(this.#loaded);
  }

  pathOf(id: number): string | null {
    return this.#files.find((file) => file.id === id)?.path ?? null;
  }

  /** На месте ли файл. Причина остаётся в списке. */
  async check(id: number): Promise<Problem | null> {
    const own = this.#files.find((file) => file.id === id);
    if (!own) return null;
    const { path } = own;
    const reason = await patient(this.#clock, (task) => ask(task, path, () => stat(path))).then(
      () => null,
      (error: unknown): Problem => ({ ...diskProblem(error), severity: 'info' }),
    );
    if (reason?.reason === own.problem?.reason) return reason;
    // Пока диск отвечал, список мог смениться
    const checked = { ...this.#entry(path, id), ...(reason && { problem: reason }) };
    this.#files = this.#files.map((file) => (file.id === id ? checked : file));
    this.#changed(false);
    return reason;
  }

  /** Проверить все, по одному: молчащий диск займёт один поток, а не восемь. */
  async checkAll(): Promise<void> {
    for (const { id } of [...this.#files]) await this.check(id);
  }

  #entry(path: string, id = this.#next++): RecentFile {
    return { id, name: basename(path), path };
  }
}
