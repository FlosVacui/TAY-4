// Файл одного сеанса: что в нём было, в каком он формате и как его заменить
// (variant-v3, раздел 6). Байты делает ядро, диск — `disk.ts`. Окон и Electron
// здесь нет: вопросы пользователю задаёт `documents.ts`.
import { mkdir, unlink } from 'node:fs/promises';
import { basename, dirname, extname, join } from 'node:path';
import type { FileFormat, Problem, SaveRule, SyncCore } from '../contract';
import { problem } from '../contract';
import type { Variant } from '../session';
import { dataOf } from '../session';
import type { Hooks } from './disk';
import {
  DiskError,
  MAX_FILE,
  backup,
  createNew,
  digest,
  digestOf,
  diskProblem,
  readBytes,
  writable,
  writeAtomic,
} from './disk';

/** Прочитанный файл. */
export interface ReadFile {
  path: string;
  format: FileFormat;
  /** Содержимое, как на диске. */
  data: Uint8Array;
  variant: Variant;
  warnings: Problem[];
}

/** Чем кончилась запись. */
export type Saved =
  /** Записано (или то же самое там уже лежит). `losses` — чего формат не хранит. */
  | { t: 'saved'; path: string; moved: boolean; losses: Problem[]; notes: Problem[] }
  /** Файла у варианта нет. */
  | { t: 'unnamed' }
  /** Файл изменила другая программа, или имя тем временем занято (MSG-068). */
  | { t: 'external' }
  /** Пользователь отказался, узнав о потерях (MSG-059). */
  | { t: 'cancelled' }
  | { t: 'failed'; problem: Problem };

const same = (a: Uint8Array | null, b: Uint8Array | null): boolean =>
  a === b || (a !== null && b !== null && Buffer.compare(a, b) === 0);
const EMPTY = new Uint8Array();

/** Отказ чтения или записи вместе с именем файла. */
export function fileProblem(msg: 'MSG-027' | 'MSG-060', path: string, error: unknown): Problem {
  const { reason, args } = diskProblem(error);
  return problem(msg, reason, { args: { ...args, name: basename(path) } });
}

/** Прочитать и разобрать файл. Отказ — сообщение с причиной и местом. */
export async function readVariant(core: SyncCore, path: string): Promise<ReadFile | { problem: Problem }> {
  let data: Uint8Array | null;
  try {
    data = await readBytes(path);
  } catch (error) {
    return { problem: fileProblem('MSG-027', path, error) };
  }
  if (data === null) return { problem: fileProblem('MSG-027', path, new DiskError('file_not_found')) };
  const name = basename(path);
  const answer = core.ask({ kind: 'parseVariant', name }, [], [data]);
  if (!answer.ok) {
    const { reason, at, args } = answer.problem;
    const msg = reason === 'version_newer' ? 'MSG-061' : 'MSG-027';
    return { problem: problem(msg, reason, { args: { ...args, name }, ...(at && { at }) }) };
  }
  const { variant, format, warnings } = answer.reply;
  return { path, format, data, variant, warnings };
}

type Hold = (path: string, work: () => Promise<boolean>) => Promise<boolean>;

/** Файл сеанса. Действия идут строго по одному. */
export class Document {
  readonly #core: SyncCore;
  readonly #hooks: Hooks | undefined;
  /** Сделать работу, пока имя занято этим окном. `false` — его держит другое. */
  readonly #hold: Hold;
  #path: string | null = null;
  #format: FileFormat = 'v3';
  /** Последнее известное содержимое; `null` — файл ещё не создан. */
  #known: Uint8Array | null = null;
  /** Это содержимое записало окно, а не только прочитало. */
  #written = false;
  /** SHA-256 всего, что окно записало: прочитав такое снова, оно узнаёт свою работу. */
  readonly #mine = new Set<string>();
  /** Имя выбрала программа: занятое меняется на следующее. */
  #numbered = false;
  /** Содержимое, у которого копия `.bak` уже есть. */
  readonly #copies = new Set<string>();
  /** О потерях этого файла уже сказано. */
  #lossesSaid = false;
  #queue: Promise<unknown> = Promise.resolve();

  constructor(core: SyncCore, hold: Hold, hooks?: Hooks) {
    this.#core = core;
    this.#hold = hold;
    this.#hooks = hooks;
  }

  get path(): string | null {
    return this.#path;
  }

  /** Файл прочитан: он становится текущим. */
  opened({ path, format, data }: ReadFile): void {
    this.#become(path, format, data, this.#mine.has(digestOf(data)));
  }

  /** «Новый вариант»: имя выбрано, файла ещё нет. `null` — «без имени». */
  assign(path: string | null): void {
    this.#become(path, 'v3', null, false);
    this.#numbered = path !== null;
  }

  #become(path: string | null, format: FileFormat, known: Uint8Array | null, written: boolean): void {
    this.#path = path;
    this.#format = format;
    this.#known = known;
    this.#written = written;
    if (written && known) this.#mine.add(digestOf(known));
    this.#numbered = false;
    this.#lossesSaid = false;
  }

  #next<T>(work: () => Promise<T>): Promise<T> {
    const result = this.#queue.then(work, work);
    this.#queue = result.catch(() => undefined);
    return result;
  }

  /** Дождаться идущей записи. */
  async idle(): Promise<void> {
    await this.#queue;
  }

  /**
   * Автозапись и «Сохранить». `replace` — пользователь решил заменить то, что
   * записала другая программа: её содержимое сначала копируется.
   */
  save(variant: Variant, replace = false): Promise<Saved> {
    return this.#next(async () => {
      const path = this.#path;
      if (path === null) return { t: 'unnamed' };
      try {
        const current = this.#known === null ? await readBytes(path).catch(absent) : await readBytes(path);
        if (current !== null && !replace && !same(current, this.#known)) {
          if (this.#known !== null || !this.#numbered) return { t: 'external' };
          return await this.#aside(variant, numbered(path));
        }
        const plan = this.#plan(variant, this.#format, path, 'keep', current);
        if (plan.newJson) return await this.#aside(variant, beside(path));
        const data = Buffer.from(plan.text, 'utf8');
        const losses = this.#lossesSaid ? [] : plan.losses;
        if (!same(current, data)) {
          const copy = replace || plan.backup;
          if (!(await this.#put(path, data, current, copy))) {
            // Имя нового варианта заняли между чтением и созданием
            if (current === null && this.#known === null && this.#numbered) {
              return await this.#aside(variant, numbered(path));
            }
            return { t: 'external' };
          }
        }
        this.#format = plan.format;
        this.#known = data;
        this.#written = true;
        this.#mine.add(digestOf(data));
        this.#lossesSaid ||= losses.length > 0;
        return { t: 'saved', path, moved: false, losses, notes: [] };
      } catch (error) {
        return { t: 'failed', problem: failure(path, error) };
      }
    });
  }

  /**
   * «Сохранить как». `confirm` получает список потерь до записи. `keep` — разовая
   * выгрузка: текущий файл остаётся прежним. `own` — это файл самого сеанса:
   * если в нём чужая версия, она сначала копируется (MSG-068).
   */
  saveAs(
    path: string,
    format: FileFormat,
    variant: Variant,
    confirm: (losses: Problem[]) => Promise<boolean>,
    { keep = false, own = false }: { keep?: boolean; own?: boolean } = {},
  ): Promise<Saved> {
    return this.#next(async () => {
      try {
        const current = await readBytes(path);
        const plan = this.#plan(variant, format, path, 'exact', current);
        if (plan.losses.length > 0 && !(await confirm(plan.losses))) return { t: 'cancelled' };
        const data = Buffer.from(plan.text, 'utf8');
        const to = plan.newJson ? await this.#fresh(beside(path), data) : path;
        const copy = plan.backup || (own && !same(current, this.#known));
        if (!plan.newJson && !same(current, data) && !(await this.#put(path, data, current, copy))) {
          // Замену разрешили другому содержимому
          return { t: 'external' };
        }
        if (!keep) {
          this.#become(to, plan.format, data, true);
          this.#lossesSaid = true;
        } else if (own) {
          this.#known = data;
          this.#written = true;
          this.#mine.add(digestOf(data));
        }
        return { t: 'saved', path: to, moved: plan.newJson, losses: [], notes: plan.notes };
      } catch (error) {
        return { t: 'failed', problem: failure(path, error) };
      }
    });
  }

  /**
   * Поверх версии, которую окно записало, легла чужая: своей больше нет нигде,
   * кроме окна. Файл удалён или не читается — не она. Если окно файл только
   * прочитало, терять ему нечего и спрашивать не о чем.
   */
  replaced(): Promise<boolean> {
    return this.#next(async () => {
      if (this.#path === null || !this.#written) return false;
      const current = await readBytes(this.#path).catch(() => null);
      return current !== null && !same(current, this.#known);
    });
  }

  /** Один ли это вариант: сравнивается то, что хранит файл. */
  alike(a: Variant, b: Variant): boolean {
    const text = (variant: Variant) => this.#plan(variant, 'v3', 'x.json', 'exact', null).text;
    return a === b || text(a) === text(b);
  }

  #plan(variant: Variant, format: FileFormat, path: string, rule: SaveRule, current: Uint8Array | null) {
    const answer = this.#core.ask(
      { kind: 'writeVariant', variant: dataOf(variant), format, name: basename(path), rule },
      [],
      current ? [current] : [],
    );
    // Отказ здесь — ошибка программы: вариант остаётся в памяти, файл — прежним
    if (!answer.ok) throw new Refused(answer.problem);
    return answer.reply;
  }

  /** Заменить `current` на `data`. `false` — тем временем файл изменился. */
  async #put(path: string, data: Uint8Array, current: Uint8Array | null, copy: boolean): Promise<boolean> {
    if (current === null) return this.#create(path, data);
    // Файл «только для чтения» — отказ сразу, до копии
    await writable(path);
    // Файл больше предела прочитан не весь: сверять и копировать нужно целиком
    const large = current.length > MAX_FILE;
    const seen = large ? await digest(path) : digestOf(current);
    if ((copy || large) && current.length > 0 && !this.#copies.has(`${path}|${seen}`)) {
      // Файл пропал, пока до него дошли: решать заново
      if (seen === null) return false;
      let made: string | null;
      try {
        made = await backup(path, seen, this.#hooks);
      } catch (error) {
        const { reason, args } = diskProblem(error);
        throw new Refused(problem('MSG-060', 'backup_failed', { args: { code: args.code ?? reason } }));
      }
      if (made === null) return false;
      this.#copies.add(`${path}|${seen}`);
    }
    return writeAtomic(path, data, {
      unchanged: async () => (await digest(path)) === seen,
      ...(this.#hooks && { hooks: this.#hooks }),
    });
  }

  /** Первая запись: имя занимает пустой файл, затем обычная замена. */
  async #create(path: string, data: Uint8Array): Promise<boolean> {
    await mkdir(dirname(path), { recursive: true });
    if (!(await createNew(path, EMPTY, this.#hooks))) return false;
    try {
      const unchanged = async () => same(await readBytes(path), EMPTY);
      return await writeAtomic(path, data, { unchanged, ...(this.#hooks && { hooks: this.#hooks }) });
    } catch (error) {
      // Пустышка пользователю не нужна; чужое содержимое не трогаем
      if (same(await readBytes(path).catch(() => null), EMPTY)) await unlink(path).catch(() => undefined);
      throw error;
    }
  }

  /**
   * Своя версия — в новый файл `<имя> — <метка>.json`, а файл сеанса остаётся
   * прежним: так «Перечитать» её не теряет. `like` — рядом с каким файлом.
   */
  keepOwn(variant: Variant, label: string, like = this.#path ?? ''): Promise<{ path: string } | { problem: Problem }> {
    return this.#next(async () => {
      const path = like;
      try {
        const { text } = this.#plan(variant, 'v3', 'x.json', 'exact', null);
        const stem = join(dirname(path), `${basename(path, extname(path))} — ${label}.json`);
        return { path: await this.#fresh(beside(stem), Buffer.from(text, 'utf8')) };
      } catch (error) {
        return { problem: failure(path, error) };
      }
    });
  }

  /** Первое свободное имя из списка: чужой файл не затирается. */
  async #fresh(names: Iterable<string>, data: Uint8Array): Promise<string> {
    for (const name of names) {
      if (await this.#hold(name, () => this.#create(name, data))) return name;
    }
    throw new DiskError('file_busy');
  }

  /** Записать v3 в новый файл рядом: он становится текущим, прежний цел. */
  async #aside(variant: Variant, names: Iterable<string>): Promise<Saved> {
    const first = this.#path ?? '';
    const { text, losses, notes } = this.#plan(variant, 'v3', `${first}.json`, 'exact', null);
    const data = Buffer.from(text, 'utf8');
    const path = await this.#fresh(names, data);
    const moved = !this.#numbered;
    this.#become(path, 'v3', data, true);
    return { t: 'saved', path, moved, losses, notes };
  }
}

/** Файла нет вместе с папкой: у нового варианта это обычное дело. */
const absent = (error: unknown): null => {
  if ((error as NodeJS.ErrnoException).code === 'ENOENT') return null;
  throw error;
};

/** Готовое сообщение вместо системной ошибки. */
class Refused extends Error {
  readonly problem: Problem;
  constructor(reason: Problem) {
    super(reason.reason);
    this.problem = reason;
  }
}

function failure(path: string, error: unknown): Problem {
  if (!(error instanceof Refused)) return fileProblem('MSG-060', path, error);
  const { reason, args } = error.problem;
  return problem('MSG-060', reason ?? 'badRequest', { args: { ...args, name: basename(path) } });
}

const LIMIT = 10_000;

/** `<имя>.json`, `<имя> (2).json`… */
export function* beside(path: string): Generator<string> {
  const stem = join(dirname(path), basename(path, extname(path)));
  yield `${stem}.json`;
  for (let n = 2; n < LIMIT; n += 1) yield `${stem} (${n}).json`;
}

const NUMBERED = /^(.*?)(\d+)\.json$/;

/** Следующие номера: «Вариант 3.json», «Вариант 4.json»… */
export function* numbered(path: string): Generator<string> {
  const [, stem = 'Вариант ', from = '1'] = NUMBERED.exec(basename(path)) ?? [];
  for (let n = Number(from); n < LIMIT; n += 1) yield join(dirname(path), `${stem}${n}.json`);
}
