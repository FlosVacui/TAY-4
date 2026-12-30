// Файл настроек (FR-UI-003; ADR-0005, раздел 4): читается при запуске, после смены в него
// пишется только то, что сменил пользователь. Ни порча файла, ни папка «только для чтения»,
// ни замолчавший диск программу не держат.
import { mkdir, rename } from 'node:fs/promises';
import { dirname } from 'node:path';
import type { Clock, Problem } from '../contract';
import { problem } from '../contract';
import type { Settings } from '../session';
import type { Task } from './disk';
import { ask, diskProblem, readBytes, removeStale, writeAtomic } from './disk';
import { patient } from './pulse';

const VERSION = 1;
/**
 * Сколько запуск ждёт настройки, мс. Живой диск отвечает за единицы, а чтение начинается
 * раньше, чем готов Electron: ждать обычно нечего. Столько же даётся диску и при выходе.
 */
export const FIRST_WAIT = 1000;

type Raw = Record<string, unknown>;
/** Что пишется в файл. Последние варианты — не настройка окна: снимку сеанса они не нужны. */
export type Patch = Partial<Settings> & { readonly recent?: readonly string[] };

export class Preferences {
  readonly #path: string;
  readonly #clock: Clock;
  readonly #failed: (reason: Problem) => void;
  /** Сменил пользователь, а в файле этого ещё нет. */
  #changes: Patch | null = null;
  #writing: Promise<void> | null = null;
  #told = false;
  /** Папка настроек — у другой запущенной программы: файл только читается (ADR-0005, раздел 3). */
  readonly #foreign: boolean;

  /** `failed` — записать не удалось: один раз, пока запись снова не удастся. */
  constructor(path: string, clock: Clock, failed: (reason: Problem) => void, foreign = false) {
    this.#foreign = foreign;
    this.#path = path;
    this.#clock = clock;
    this.#failed = failed;
  }

  /** Что в файле, как есть; `null` — его нет или он не прочитался. */
  async read(): Promise<Raw | null> {
    // Программу могли снять посреди записи: временный файл с того раза остался
    if (!this.#foreign) void patient(this.#clock, (task) => removeStale(this.#path, Date.now(), task)).catch(() => undefined);
    try {
      return await patient(this.#clock, (task) => this.#load(task).then(({ raw }) => raw));
    } catch {
      return null;
    }
  }

  /** Записать смену. Записи идут по одной; неудавшаяся ждёт следующей смены или выхода. */
  write(patch: Patch): void {
    if (this.#foreign) {
      if (!this.#told) this.#failed(problem('MSG-066', 'settings_elsewhere', { severity: 'warning' }));
      this.#told = true;
      return;
    }
    this.#changes = { ...this.#changes, ...patch };
    this.#writing ??= this.#drain().finally(() => (this.#writing = null));
  }

  /** Перед выходом: что не записалось раньше, пробуется ещё раз. Срок — у того, кто ждёт. */
  async finish(): Promise<void> {
    await this.idle();
    if (this.#changes) this.write({});
    await this.idle();
  }

  /** Всё записано или отклонено. Сколько ждать, решает тот, кто спрашивает. */
  async idle(): Promise<void> {
    while (this.#writing) await this.#writing;
  }

  async #drain(): Promise<void> {
    while (this.#changes) {
      const own = this.#changes;
      this.#changes = null;
      try {
        await patient(this.#clock, (task) => this.#save(own, task));
        this.#told = false;
      } catch (error) {
        const { reason, args } = diskProblem(error);
        if (!this.#told) this.#failed(problem('MSG-066', reason, { args, severity: 'warning' }));
        this.#told = true;
        const newer = this.#changes as Patch | null;
        this.#changes = { ...own, ...newer };
        if (!newer) return;
      }
    }
  }

  /**
   * Файл перечитывается перед каждой записью: незнакомые поля, значения новой версии и
   * смены другой запущенной программы остаются. Не прочитался — не пишется.
   */
  async #save(own: Patch, task: Task): Promise<void> {
    const folder = dirname(this.#path);
    await ask(task, folder, () => mkdir(folder, { recursive: true }));
    for (;;) {
      const { raw, text } = await this.#load(task);
      const data = { ...raw, version: raw.version ?? VERSION, ...own };
      const bytes = new TextEncoder().encode(`${JSON.stringify(data, null, 2)}\n`);
      const unchanged = async () => (await this.#text(task)) === text;
      if (await writeAtomic(this.#path, bytes, { task, unchanged })) return;
    }
  }

  /** `text: null` — файла нет. Битый отложен в `.bad`, и его тоже уже нет. */
  async #load(task: Task): Promise<{ raw: Raw; text: string | null }> {
    const text = await this.#text(task);
    if (text === null) return { raw: {}, text };
    const raw = parse(text);
    if (raw) return { raw, text };
    if (this.#foreign) return { raw: {}, text };
    // Другая программа могла успеть отложить его сама и записать хороший
    if ((await this.#text(task)) !== text) return this.#load(task);
    await ask(task, this.#path, () => rename(this.#path, `${this.#path}.bad`));
    return { raw: {}, text: null };
  }

  /** Метку порядка байт ставит Блокнот: `TextDecoder` её пропускает. */
  async #text(task: Task): Promise<string | null> {
    const bytes = await readBytes(this.#path, undefined, task);
    return bytes && new TextDecoder().decode(bytes);
  }
}

function parse(text: string): Raw | null {
  try {
    const raw: unknown = JSON.parse(text);
    return typeof raw === 'object' && raw !== null && !Array.isArray(raw) ? (raw as Raw) : null;
  } catch {
    return null;
  }
}
