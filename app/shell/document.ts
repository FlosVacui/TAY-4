// Файл одного сеанса: что в нём было, в каком он формате и как его заменить
// (variant-v3, раздел 6). Байты делает ядро, диск — `disk.ts`. Окон и Electron
// здесь нет: вопросы пользователю задаёт `documents.ts`.
import { mkdir, unlink } from 'node:fs/promises';
import { basename, dirname, extname, join } from 'node:path';
import type { Clock, FileFormat, Problem, SaveRule, SyncCore } from '../contract';
import { problem } from '../contract';
import type { Content } from '../session';
import { contentOf, dataOf } from '../session';
import type { Hooks, Task } from './disk';
import {
  DiskError,
  MAX_FILE,
  ask,
  backup,
  createNew,
  digest,
  digestOf,
  diskProblem,
  fresh,
  readBytes,
  writable,
  writeAtomic,
} from './disk';
import { Pulse } from './pulse';

/** Прочитанный файл. */
export interface ReadFile {
  path: string;
  format: FileFormat;
  /** Содержимое, как на диске. */
  data: Uint8Array;
  content: Content;
  warnings: Problem[];
}

/** Чем кончилась запись. */
export type Saved =
  /** Записано (или то же самое там уже лежит). `losses` — о чём ещё не сказано. */
  | {
      t: 'saved';
      path: string;
      moved: boolean;
      losses: Problem[];
      notes: Problem[];
      /** Снимков, которые есть в окне, в файле нет, и пользователь на это не соглашался. */
      partial: Problem | null;
      /** Такого файла до этого не было. */
      fresh: boolean;
    }
  /** Файла у варианта нет. */
  | { t: 'unnamed' }
  /** Файл изменила другая программа, или имя тем временем занято (MSG-068). */
  | { t: 'external' }
  /** Пользователь отказался, узнав о потерях (MSG-059). */
  | { t: 'cancelled' }
  /** Документ ушёл к другому файлу: этот итог к нему уже не относится. */
  | { t: 'gone' }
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
export async function readVariant(
  core: SyncCore,
  path: string,
  read: (path: string) => Promise<Uint8Array | null> = readBytes,
): Promise<ReadFile | { problem: Problem }> {
  let data: Uint8Array | null;
  try {
    data = await read(path);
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
  return { path, format, data, content: contentOf(variant), warnings };
}

type Hold = (path: string, work: () => Promise<boolean>) => Promise<boolean>;

/** Что документ знает о своём файле. Ушёл к другому файлу — заводится новая запись. */
interface State {
  readonly path: string | null;
  format: FileFormat;
  /** Последнее известное содержимое; `null` — файл ещё не создан. */
  known: Uint8Array | null;
  /** Это содержимое записало окно, а не только прочитало. */
  written: boolean;
  /** Имя выбрала программа: занятое меняется на следующее. */
  readonly numbered: boolean;
  /** О каких потерях этого файла сказано: их причины и имена снимков. */
  readonly told: Set<string>;
  /** Снимки, с потерей которых пользователь согласился, выбрав формат. */
  readonly agreed: ReadonlySet<string>;
  /** SHA-256 того, что писала сюда брошенная запись: окажется в файле — это не чужое. */
  tried: string | null;
}

/** Дело, начатое документом. Итог меняет только ту запись, с которой оно начато. */
interface Job {
  readonly state: State;
  readonly pulse: Pulse;
  /** Когда начато, мс. */
  readonly at: number;
  /** Файлы, которые дело пишет или вот-вот начнёт. */
  readonly paths: Set<string>;
  /** Больше не ждать: документ ушёл или, если есть причина, диск молчит. */
  leave(why?: Error): void;
}
type How = 'wait' | 'beside' | 'once';

/** Запись, которую бросили, а диск её ещё не закончил. */
export interface Late {
  /** Файлы, которые она ещё может изменить. */
  readonly paths: ReadonlySet<string>;
  readonly pulse: Pulse;
  readonly done: Promise<unknown>;
}

/** Что документу нужно от окон и часов. */
export interface Office {
  readonly clock: Clock;
  /** Сделать работу, пока имя занято этим окном. `false` — его держит другое. */
  readonly hold: Hold;
  /** Диск замолчал посреди записи (`true`) или снова ответил. */
  silent(silent: boolean): void;
  /** Запись брошена: пока она не кончится, её файл трогать нельзя. */
  late(late: Late): void;
  /** Дождаться, пока брошенные записи в этот файл кончатся. */
  landed(path: string): Promise<void>;
}

const GONE = Symbol('gone');
const nameless: State = {
  path: null,
  format: 'v3',
  known: null,
  written: false,
  numbered: false,
  told: new Set(),
  agreed: new Set(),
  tried: null,
};

/**
 * Файл сеанса. Действия идут по одному. Исключение — диск, который замолчал:
 * запись на другой диск его не ждёт, а итог брошенной записи состояние не меняет.
 */
export class Document {
  readonly #core: SyncCore;
  readonly #hooks: Hooks | undefined;
  readonly #office: Office;
  #state: State = { ...nameless, told: new Set() };
  /** SHA-256 всего, что окно записало: прочитав такое снова, оно узнаёт свою работу. */
  readonly #mine = new Set<string>();
  /** Содержимое, у которого копия `.bak` уже есть. */
  readonly #copies = new Set<string>();
  #queue: Promise<unknown> = Promise.resolve();
  #closed = false;
  /** Растёт, когда всё начатое и ждущее очереди бросают: см. `alone`. */
  #round = 0;
  /** Начатые дела: одно, а рядом с молчащим — ещё одно. */
  readonly #jobs = new Set<Job>();
  readonly #waiting = new Set<() => void>();

  constructor(core: SyncCore, office: Office, hooks?: Hooks) {
    this.#core = core;
    this.#office = office;
    this.#hooks = hooks;
  }

  get path(): string | null {
    return this.#state.path;
  }

  /** Файл прочитан: он становится текущим. */
  opened({ path, format, data }: ReadFile): void {
    this.#become({ path, format, known: data, written: this.#mine.has(digestOf(data)) });
  }

  /** «Новый вариант»: имя выбрано, файла ещё нет. `null` — «без имени». */
  assign(path: string | null): void {
    this.#become({ path, numbered: path !== null });
  }

  /** Окна больше нет: незаконченное бросить. */
  close(): void {
    this.#closed = true;
    this.#become({});
  }

  /** Уйти к другому файлу. Дела прежнего бросаются: их итог уже никому не нужен. */
  #become(next: Partial<State>, own?: Job): void {
    this.#state = { ...nameless, told: new Set(), ...next };
    if (next.written && next.known) this.#mine.add(digestOf(next.known));
    for (const job of this.#jobs) if (job !== own) job.leave();
  }

  /**
   * Сделать `work`, когда ничего своего в файл уже не пишется: начатые записи
   * бросаются, новые ждут. Нужно, чтобы взять файл с диска: иначе запись, от
   * которой отказались, легла бы поверх прочитанного. `use` получает прочитанное
   * сразу, пока ни одна запись не началась. Диск молчит — отказ.
   */
  async alone<T, R>(read: (task: Task) => Promise<T>, use: (found: T) => R): Promise<R> {
    this.#round += 1;
    for (const job of this.#jobs) job.leave();
    let used: { result: R } | null = null as { result: R } | null;
    await this.#run('once', null, async ({ pulse }) => {
      const found = await read(pulse);
      // Окно закрыли, пока диск отвечал
      if (pulse.needed) used = { result: use(found) };
    });
    if (used === null) throw new DiskError('disk_silent');
    return used.result;
  }

  /** Дождаться всех дел. */
  async idle(): Promise<void> {
    await this.#queue;
  }

  /** Диск молчит посреди дела. */
  get silent(): boolean {
    return [...this.#jobs].some(({ pulse }) => pulse.silent);
  }

  /** Сколько уже идёт запись, мс; ноль — не идёт. */
  get writing(): number {
    const now = this.#office.clock.now();
    return Math.max(0, ...[...this.#jobs].filter(({ paths }) => paths.size > 0).map(({ at }) => now - at));
  }

  /** Дождаться `work`, но не дольше, чем диск отвечает. `false` — диск замолчал. */
  async patiently(work: Promise<unknown>): Promise<boolean> {
    let stop: () => void = () => undefined;
    const silence = new Promise<false>((done) => {
      stop = () => done(false);
      if (this.silent) stop();
      else this.#waiting.add(stop);
    });
    try {
      return await Promise.race([work.then(() => true), silence]);
    } finally {
      this.#waiting.delete(stop);
    }
  }

  /**
   * Дело в очередь. `how`: `wait` — ждать прежние, сколько придётся; `beside` —
   * прежнее молчит, значит, идти рядом с ним; `once` — диск молчит, значит, отказ.
   * `path` — какой файл оно пишет.
   */
  #run<T>(how: How, path: string | null, work: (job: Job) => Promise<T>): Promise<T | typeof GONE> {
    const [state, round] = [this.#state, this.#round];
    const before = this.#queue;
    const ready = how === 'wait' ? before.then(() => true) : this.patiently(before);
    const mine = ready.then((free) => {
      // Две записи рядом — только в разные файлы
      const twice = path !== null && [...this.#jobs].some(({ paths }) => paths.has(path));
      if (!free && (how === 'once' || twice)) throw new DiskError('disk_silent');
      // Пока ждали, документ ушёл к другому файлу: прежний вариант в него не пишут
      return this.#state === state && this.#round === round ? this.#start(how, path, work) : GONE;
    });
    // Прошли мимо молчащего — следующие ждут и его: он ещё может закончить
    this.#queue = mine.catch(() => undefined).then(() => before);
    return mine;
  }

  #start<T>(how: How, path: string | null, work: (job: Job) => Promise<T>): Promise<T | typeof GONE> {
    return new Promise((resolve, reject) => {
      const pulse = new Pulse(this.#office.clock, (silent) => {
        if (!this.#jobs.has(job)) return;
        // Сначала причина в снимке, потом — те, кто ждёт: они её уже увидят
        if (how === 'wait' && path !== null) this.#office.silent(silent);
        if (!silent) return;
        for (const done of this.#waiting) done();
        // Пользователь ждёт ответа на команду — ответ будет
        if (how !== 'wait') job.leave(new DiskError('disk_silent'));
      });
      const job: Job = {
        state: this.#state,
        pulse,
        at: this.#office.clock.now(),
        paths: new Set(path === null ? [] : [path]),
        leave: (why) => {
          if (!this.#jobs.delete(job)) return;
          pulse.drop();
          if (job.paths.size > 0) this.#office.late({ paths: job.paths, pulse, done });
          if (why) reject(why);
          else resolve(GONE);
        },
      };
      this.#jobs.add(job);
      const done = pulse
        .run(() => work(job))
        .then(resolve, reject)
        .finally(() => this.#jobs.delete(job));
    });
  }

  /**
   * Автозапись и «Сохранить». `replace` — пользователь решил заменить то, что
   * записала другая программа: её содержимое сначала копируется.
   */
  async save(content: Content, replace = false): Promise<Saved> {
    const { path } = this.#state;
    if (path === null) return { t: 'unnamed' };
    const saved = await this.#run('wait', path, async (job): Promise<Saved> => {
      const { state, pulse } = job;
      try {
        // Своё «Сохранить как» под этим же именем могли бросить: двух записей в файл не бывает
        await this.#office.landed(path);
        const current = await (state.known === null
          ? readBytes(path, MAX_FILE, pulse).catch(absent)
          : readBytes(path, MAX_FILE, pulse));
        if (current && state.tried !== null && digestOf(current) === state.tried) this.#wrote(state, current);
        state.tried = null;
        if (current !== null && !replace && !same(current, state.known)) {
          if (state.known !== null || !state.numbered) return { t: 'external' };
          return await this.#aside(content, numbered(path), job);
        }
        const plan = this.#plan(content, state.format, path, 'keep', current);
        if (plan.newJson) return await this.#aside(content, beside(path), job);
        const data = Buffer.from(plan.text, 'utf8');
        const fresh = current === null && state.known === null;
        if (!same(current, data)) {
          const copy = replace || plan.backup;
          if (!(await this.#put(path, data, current, copy, pulse))) {
            // Имя нового варианта заняли между чтением и созданием
            if (current === null && state.known === null && state.numbered) {
              return await this.#aside(content, numbered(path), job);
            }
            return { t: 'external' };
          }
        }
        state.format = plan.format;
        this.#wrote(state, data);
        return { t: 'saved', path, moved: false, ...lost(state, content, plan.losses), notes: [], fresh };
      } catch (error) {
        return { t: 'failed', problem: failure(path, error) };
      }
    });
    return saved === GONE ? { t: 'gone' } : saved;
  }

  #wrote(state: State, data: Uint8Array): void {
    state.known = data;
    state.written = true;
    this.#mine.add(digestOf(data));
  }

  /**
   * «Сохранить как». `confirm` получает список потерь до записи. `keep` — разовая
   * выгрузка: текущий файл остаётся прежним. `own` — это файл самого сеанса:
   * если в нём чужая версия, она сначала копируется (MSG-068). `chosenOwn` — своим он
   * был, когда его выбирали: копия нужна, даже если вариант уже ушёл в другой файл. Повисшей записи в
   * прежний файл не ждёт; а свой файл сразу двумя записями не трогают.
   */
  async saveAs(
    path: string,
    format: FileFormat,
    content: Content,
    confirm: (losses: Problem[]) => Promise<boolean>,
    { keep = false, own = false, chosenOwn = own }: { keep?: boolean; own?: boolean; chosenOwn?: boolean } = {},
  ): Promise<Saved> {
    try {
      const saved = await this.#run(own ? 'once' : 'beside', path, async (job): Promise<Saved> => {
        const { state, pulse } = job;
        const current = await readBytes(path, MAX_FILE, pulse);
        const plan = this.#plan(content, format, path, 'exact', current);
        if (plan.losses.length > 0 && !(await pulse.pause(() => confirm(plan.losses)))) return { t: 'cancelled' };
        const data = Buffer.from(plan.text, 'utf8');
        const to = plan.newJson ? await this.#fresh(beside(path), data, job) : path;
        const copy = plan.backup || (chosenOwn && !same(current, state.known));
        if (own) state.tried = digestOf(data);
        if (!plan.newJson && !same(current, data) && !(await this.#put(path, data, current, copy, pulse))) {
          // Замену разрешили другому содержимому
          return { t: 'external' };
        }
        if (!pulse.needed) return { t: 'gone' };
        if (!keep) {
          const ids = plan.losses.length > 0 ? content.pins.map(({ id }) => id) : [];
          const told = new Set([...plan.losses.map(({ reason }) => reason ?? ''), ...ids]);
          this.#become({ path: to, format: plan.format, known: data, written: true, told, agreed: new Set(ids) }, job);
        } else if (own) this.#wrote(state, data);
        return { t: 'saved', path: to, moved: plan.newJson, losses: [], notes: plan.notes, partial: null, fresh: false };
      });
      return saved === GONE ? { t: 'gone' } : saved;
    } catch (error) {
      return { t: 'failed', problem: failure(path, error) };
    }
  }

  /**
   * Поверх версии, которую окно записало, легла чужая: своей больше нет нигде,
   * кроме окна. Файл удалён или не читается — не она. Если окно файл только
   * прочитало, терять ему нечего и спрашивать не о чем.
   */
  async replaced(): Promise<boolean> {
    const { path, written } = this.#state;
    if (path === null || !written) return false;
    const found = await this.#run('once', null, async ({ state, pulse }) => {
      const current = await readBytes(path, MAX_FILE, pulse);
      return current !== null && !same(current, state.known);
    }).catch(() => false);
    return found === true;
  }

  /** Один ли это вариант: сравнивается то, что хранит файл. */
  alike(a: Content, b: Content): boolean {
    return a === b || Buffer.compare(this.bytes(a), this.bytes(b)) === 0;
  }

  /** Содержимое файла v3: для сравнения и для черновика. */
  bytes(content: Content): Uint8Array {
    return Buffer.from(this.#plan(content, 'v3', 'x.json', 'exact', null).text, 'utf8');
  }

  #plan(content: Content, format: FileFormat, path: string, rule: SaveRule, current: Uint8Array | null) {
    const answer = this.#core.ask(
      { kind: 'writeVariant', variant: dataOf(content), format, name: basename(path), rule },
      [],
      current ? [current] : [],
    );
    // Отказ здесь — ошибка программы: вариант остаётся в памяти, файл — прежним
    if (!answer.ok) throw new Refused(answer.problem);
    return answer.reply;
  }

  /** Заменить `current` на `data`. `false` — тем временем файл изменился. */
  async #put(
    path: string,
    data: Uint8Array,
    current: Uint8Array | null,
    copy: boolean,
    task: Task,
  ): Promise<boolean> {
    if (current === null) return this.#create(path, data, task);
    // Файл «только для чтения» — отказ сразу, до копии
    await writable(path, task);
    // Файл больше предела прочитан не весь: сверять и копировать нужно целиком
    const large = current.length > MAX_FILE;
    const seen = large ? await digest(path, task) : digestOf(current);
    if ((copy || large) && current.length > 0 && !this.#copies.has(`${path}|${seen}`)) {
      // Файл пропал, пока до него дошли: решать заново
      if (seen === null) return false;
      let made: string | null;
      try {
        made = await backup(path, seen, this.#hooks, task);
      } catch (error) {
        const { reason, args } = diskProblem(error);
        throw new Refused(problem('MSG-060', 'backup_failed', { args: { code: args.code ?? reason } }));
      }
      if (made === null) return false;
      this.#copies.add(`${path}|${seen}`);
    }
    return writeAtomic(path, data, {
      task,
      unchanged: () => fresh(task, async () => (await digest(path, task)) === seen),
      ...(this.#hooks && { hooks: this.#hooks }),
    });
  }

  /** Первая запись: имя занимает пустой файл, затем обычная замена. */
  async #create(path: string, data: Uint8Array, task: Task): Promise<boolean> {
    await ask(task, dirname(path), () => mkdir(dirname(path), { recursive: true }));
    if (!(await createNew(path, EMPTY, this.#hooks, task))) return false;
    try {
      const unchanged = () => fresh(task, async () => same(await readBytes(path, MAX_FILE, task), EMPTY));
      return await writeAtomic(path, data, { task, unchanged, ...(this.#hooks && { hooks: this.#hooks }) });
    } catch (error) {
      // Пустышка пользователю не нужна; чужое содержимое не трогаем
      const rest: Task = { beat: () => task.beat(), needed: true, silent: false, silences: 0, now: () => task.now() };
      const left = await readBytes(path, MAX_FILE, rest).catch(() => null);
      if (same(left, EMPTY)) await ask(rest, path, () => unlink(path)).catch(() => undefined);
      throw error;
    }
  }

  /**
   * Своя версия — в новый файл `<имя> — <метка>.json`, а файл сеанса остаётся
   * прежним: так «Перечитать» её не теряет. `like` — рядом с каким файлом.
   */
  async keepOwn(
    content: Content,
    label: string,
    like = this.#state.path ?? '',
  ): Promise<{ path: string } | { problem: Problem }> {
    try {
      const data = this.bytes(content);
      const stem = join(dirname(like), `${basename(like, extname(like))} — ${label}.json`);
      for (;;) {
        const path = await this.#run('beside', null, (job) => this.#fresh(beside(stem), data, job));
        if (path !== GONE) return { path };
        // Документ перешёл к другому файлу, а эту версию просили сохранить всё равно
        if (this.#closed) throw new DiskError('disk_silent');
      }
    } catch (error) {
      return { problem: failure(like, error) };
    }
  }

  /** Первое свободное имя из списка: чужой файл не затирается. */
  async #fresh(names: Iterable<string>, data: Uint8Array, { pulse, paths }: Job): Promise<string> {
    for (const name of names) {
      const create = () => {
        paths.add(name);
        return this.#create(name, data, pulse);
      };
      if (await this.#office.hold(name, create)) return name;
      paths.delete(name);
    }
    throw new DiskError('file_busy');
  }

  /** Записать v3 в новый файл рядом: он становится текущим, прежний цел. */
  async #aside(content: Content, names: Iterable<string>, job: Job): Promise<Saved> {
    const { state, pulse } = job;
    const { text, losses, notes } = this.#plan(content, 'v3', `${state.path ?? ''}.json`, 'exact', null);
    const data = Buffer.from(text, 'utf8');
    const path = await this.#fresh(names, data, job);
    if (!pulse.needed) return { t: 'gone' };
    this.#become({ path, known: data, written: true }, job);
    return { t: 'saved', path, moved: !state.numbered, ...lost(this.#state, content, losses), notes, fresh: true };
  }
}

const SNAPSHOTS = ['loss_snapshots', 'loss_snapshots_large', 'loss_snapshots_bad'];

/**
 * Что сказать о потерях этой записи. О виде потери говорят один раз на файл, а о
 * снимках — каждый раз, когда среди них появился новый (RV-6.1-1, R-6.1-1).
 */
function lost(state: State, { pins }: Content, losses: Problem[]): { losses: Problem[]; partial: Problem | null } {
  const about = losses.filter(({ reason }) => SNAPSHOTS.includes(reason ?? ''));
  const news = pins.some(({ id }) => !state.told.has(id));
  const said = losses.filter((loss) => (about.includes(loss) ? news : !state.told.has(loss.reason ?? '')));
  for (const { reason } of losses) state.told.add(reason ?? '');
  if (about.length > 0) for (const { id } of pins) state.told.add(id);
  const [first] = about;
  if (!first || pins.every(({ id }) => state.agreed.has(id))) return { losses: said, partial: null };
  const count = about.reduce((n, { args }) => n + Number(args.count), 0);
  const reason = first.reason === 'loss_snapshots' ? 'snapshots_not_kept' : 'snapshots_not_fit';
  return { losses: said, partial: { reason, args: { count }, severity: 'warning' } };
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
