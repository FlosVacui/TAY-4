// Готовые файлы — рисунки и кривые: диалог, запрос на замену, запись (FR-OUT-014,
// 015, 019, 020). Байты посчитало ядро. Electron здесь нет: диалог и сообщения
// передаёт `program.ts`.
import { mkdir, stat } from 'node:fs/promises';
import { basename, dirname, extname, join } from 'node:path';
import type { Clock, Problem } from '../contract';
import { problem } from '../contract';
import type { ExportFile, ShellCommand } from '../session';
import type { Hush, Notice } from './bridge';
import type { Hooks, Task } from './disk';
import { DiskError, ask, diskProblem, writeAtomic } from './disk';
import { patient } from './pulse';

/** Что умеет только оболочка. `id` — номер сеанса. */
export interface ExportScreen {
  /** Системный диалог; `null` — закрыли. О замене файла он спрашивает сам. */
  pick(id: number, path: string, formats: readonly ExportFile['format'][]): Promise<string | null>;
  ask(id: number, reason: Problem): Promise<unknown>;
  notify(id: number, notice: Notice | Hush): void;
  log(action: 'write', code: string): void;
}

/** Дольше диалог папку не ждёт, мс: на живом диске она готова раньше. */
const FOLDER_WAIT = 200;

export type ExportCommand = Extract<ShellCommand, { t: 'shell.export' }>;

export class Exports {
  readonly #clock: Clock;
  readonly #screen: ExportScreen;
  /** С какой папки начать: сначала — папка данных, потом — куда писали в прошлый раз. */
  #folder: string;
  readonly #hooks: Hooks | undefined;
  /** У кого диалог на экране: второй не нужен. */
  readonly #busy = new Set<number>();

  constructor(clock: Clock, screen: ExportScreen, folder: string, hooks?: Hooks) {
    this.#clock = clock;
    this.#screen = screen;
    this.#folder = folder;
    this.#hooks = hooks;
  }

  async run(id: number, { kind, name, files }: ExportCommand): Promise<void> {
    if (this.#busy.has(id)) return;
    this.#busy.add(id);
    try {
      const formats = files.map(({ format }) => format);
      const folder = this.#folder;
      await this.#prepare(folder);
      let suggested = join(folder, `${name}.${formats[0]}`);
      for (;;) {
        const picked = await this.#screen.pick(id, suggested, formats);
        if (picked === null) return;
        const { path, file } = target(picked, files);
        // Диск может отвечать долго: пусть видно, что запись идёт
        const saving: Problem = { reason: 'saving', args: { name: basename(path) }, severity: 'info' };
        this.#screen.notify(id, { problem: saving, kind: 'info', actions: [], topic: 'saving' });
        try {
          // О замене этого файла система не спрашивала: пусть спросит
          if (path !== picked && (await this.#exists(path))) {
            suggested = path;
            this.#screen.notify(id, { hush: 'saving' });
            continue;
          }
          await patient(this.#clock, (task) =>
            writeAtomic(path, file.bytes, { task, ...(this.#hooks && { hooks: this.#hooks }) }),
          );
        } catch (error) {
          if (!(error instanceof DiskError || (error instanceof Error && 'code' in error))) throw error;
          const { reason, args } = diskProblem(error);
          this.#screen.log('write', reason);
          this.#screen.notify(id, { hush: 'saving' });
          await this.#screen.ask(id, problem('MSG-025', reason, { args: { ...args, name: basename(path) } }));
          return;
        }
        this.#screen.log('write', 'ok');
        this.#folder = dirname(path);
        const args = { name: basename(path) };
        const saved: Problem =
          kind === 'figure' ? problem('MSG-021', undefined, { args, severity: 'info' }) : { reason: 'curvesSaved', args, severity: 'info' };
        this.#screen.notify(id, { problem: saved, kind: 'ok', actions: [], topic: 'saving' });
        return;
      }
    } finally {
      this.#busy.delete(id);
    }
  }

  /** Папки ещё нет — диалог откроется в своей; о беде с диском скажет запись. */
  async #prepare(folder: string): Promise<void> {
    let timer: unknown;
    const late = new Promise<void>((done) => (timer = this.#clock.setTimeout(done, FOLDER_WAIT)));
    const made = this.#patient(folder, () => mkdir(folder, { recursive: true })).catch(() => undefined);
    await Promise.race([made, late]);
    this.#clock.clearTimeout(timer);
  }

  #patient<T>(path: string, work: () => Promise<T>): Promise<T> {
    return patient(this.#clock, (task: Task) => ask(task, path, work));
  }

  async #exists(path: string): Promise<boolean> {
    try {
      await this.#patient(path, () => stat(path));
      return true;
    } catch (error) {
      if (error instanceof DiskError) throw error;
      return false;
    }
  }
}

/** Формат — по расширению; без него или с чужим дописывается первый. */
function target(picked: string, files: readonly ExportFile[]): { path: string; file: ExportFile } {
  const extension = extname(picked).slice(1).toLowerCase();
  const file = files.find(({ format }) => format === extension);
  if (file) return { path: picked, file };
  const first = files[0] as ExportFile;
  return { path: `${picked}.${first.format}`, file: first };
}
