// Черновики (ADR-0005, разделы 3 и 5; variant-v3, раздел 6): работа, которой нет ни в
// одном файле. Папка — рядом с настройками, файл — обычный v3: его откроет и сама
// программа командой «Открыть». Имя файла: `<имя исходного>.<16 знаков hex>.json`, у
// варианта «без имени» — одни знаки.
import { randomBytes } from 'node:crypto';
import { mkdir, readdir, rename, stat, unlink } from 'node:fs/promises';
import { join } from 'node:path';
import type { Clock } from '../contract';
import type { DraftFile } from '../session';
import type { Hooks, Task } from './disk';
import { DiskError, MAX_FILE, ask, readBytes, removeStale, writeAtomic, writeNow } from './disk';
import { patient } from './pulse';

const NAME = /^(?:(.+)\.)?([0-9a-f]{16})\.json$/s;
const STALE = /^(.+)\.[0-9a-f]{16}\.tmp$/s;
/** Имя исходного файла длиннее обрезается: с добавками оно не поместилось бы. */
const LONGEST = 160;

function shorten(name: string): string {
  if (Buffer.byteLength(name) <= LONGEST) return name;
  let short = '';
  for (const sign of name) {
    if (Buffer.byteLength(short + sign) > LONGEST) break;
    short += sign;
  }
  return `${short}…`;
}

const missing = (error: unknown): boolean => (error as NodeJS.ErrnoException).code === 'ENOENT';

const fresh = (name: string | null): string =>
  `${name === null ? '' : `${shorten(name)}.`}${randomBytes(8).toString('hex')}.json`;

/** Черновик одного сеанса. Записи и удаление идут по одному. */
export class Draft {
  readonly #folder: string;
  readonly #clock: Clock;
  readonly #hooks: Hooks | undefined;
  #file: string | null;
  #queue: Promise<unknown> = Promise.resolve();
  /** Запись, которая ещё идёт. */
  #writing = false;
  /** Растёт, когда ждущие записи устарели: черновик убран или записан без очереди. */
  #round = 0;

  /** `file` — черновик, который сеанс продолжает. */
  constructor(folder: string, clock: Clock, hooks?: Hooks, file: string | null = null) {
    this.#folder = folder;
    this.#clock = clock;
    this.#hooks = hooks;
    this.#file = file;
  }

  /**
   * `name` — исходный файл: он называет новый черновик. `false` — пока писали, черновик
   * стал не нужен. Диск молчит — отказ.
   */
  async write(name: string | null, data: Uint8Array): Promise<boolean> {
    const round = this.#round;
    const current = () => round === this.#round;
    await this.#next(async () => {
      if (!current()) return;
      this.#writing = true;
      try {
        await patient(this.#clock, async (task) => {
          await ask(task, this.#folder, () => mkdir(this.#folder, { recursive: true }));
          if (!current()) return;
          this.#file ??= fresh(name);
          await writeAtomic(join(this.#folder, this.#file), data, { task, ...(this.#hooks && { hooks: this.#hooks }) });
        });
      } finally {
        this.#writing = false;
      }
    });
    return current();
  }

  /**
   * Компьютер выключают: записать, не дожидаясь очереди. Обычная запись ещё идёт — в
   * новый файл: иначе она закончилась бы позже и положила сверху старое.
   */
  now(name: string | null, data: Uint8Array): void {
    this.#round += 1;
    const old = this.#file;
    if (this.#writing || old === null) this.#file = fresh(name);
    if (old !== null && old !== this.#file) void this.#next(() => this.#unlink(old));
    writeNow(join(this.#folder, this.#file as string), data);
  }

  /** Работа теперь в файле варианта, или от неё отказались. */
  async remove(): Promise<void> {
    this.#round += 1;
    const file = this.#file;
    this.#file = null;
    if (file !== null) await this.#next(() => this.#unlink(file));
  }

  /** На месте ли файл. Диск молчит — считается, что да. */
  async present(): Promise<boolean> {
    if (this.#file === null) return false;
    const path = join(this.#folder, this.#file);
    return patient(this.#clock, (task) => ask(task, path, () => stat(path))).then(
      () => true,
      (error: unknown) => !missing(error),
    );
  }

  async idle(): Promise<void> {
    await this.#queue;
  }

  #next(work: () => Promise<void>): Promise<void> {
    const mine = this.#queue.then(work);
    this.#queue = mine.catch(() => undefined);
    return mine;
  }

  /** Не вышло — черновик покажет следующий запуск: лишний лучше пропавшего. */
  #unlink(file: string): Promise<void> {
    const path = join(this.#folder, file);
    return patient(this.#clock, (task) => ask(task, path, () => unlink(path))).catch(() => undefined);
  }
}

/** Папка черновиков: свои и оставшиеся от прошлых запусков. */
export class Drafts {
  readonly #folder: string;
  readonly #clock: Clock;
  readonly #hooks: Hooks | undefined;
  /** Оставшиеся: имя для окна — случайные знаки имени файла. */
  #left = new Map<string, DraftFile & { file: string }>();

  constructor(folder: string, clock: Clock, hooks?: Hooks) {
    this.#folder = folder;
    this.#clock = clock;
    this.#hooks = hooks;
  }

  get list(): DraftFile[] {
    return [...this.#left.values()].map(({ id, name, at }) => ({ id, name, at })).sort((a, b) => b.at - a.at);
  }

  /** Что осталось от прошлых запусков. Звать до первой своей записи. */
  async find(): Promise<void> {
    await patient(this.#clock, async (task) => {
      const files = await ask(task, this.#folder, () => readdir(this.#folder)).catch((error: unknown) => {
        if (missing(error)) return [];
        throw error;
      });
      for (const file of files) {
        const [, name = null, id] = NAME.exec(file) ?? [];
        if (id !== undefined) await this.#add(file, id, name, task);
        const [, of] = STALE.exec(file) ?? [];
        if (of !== undefined) await removeStale(join(this.#folder, of), Date.now(), task);
      }
    });
  }

  async #add(file: string, id: string, name: string | null, task: Task): Promise<void> {
    const path = join(this.#folder, file);
    const found = await ask(task, path, () => stat(path)).catch(() => null);
    if (found?.isFile()) this.#left.set(id, { id, file, name, at: found.mtimeMs });
  }

  /** Новый черновик сеанса. */
  create(): Draft {
    return new Draft(this.#folder, this.#clock, this.#hooks);
  }

  has(id: string): boolean {
    return this.#left.has(id);
  }

  nameOf(id: string): string | null {
    return this.#left.get(id)?.name ?? null;
  }

  /** Содержимое оставшегося; `null` — его уже нет. */
  async read(id: string): Promise<Uint8Array | null> {
    const own = this.#left.get(id);
    if (!own) return null;
    return patient(this.#clock, (task) => readBytes(join(this.#folder, own.file), MAX_FILE, task));
  }

  /**
   * Взять оставшийся себе. Файл переименовывается: другая запущенная программа, чей он
   * на деле, своего не увидит и запишет новый, а не поверх этого.
   */
  async take(id: string): Promise<Draft | null> {
    const own = this.#left.get(id);
    if (!own) return null;
    this.#left.delete(id);
    const file = fresh(own.name);
    try {
      await patient(this.#clock, (task) => {
        const [from, to] = [join(this.#folder, own.file), join(this.#folder, file)];
        return ask(task, from, () => rename(from, to));
      });
    } catch (error) {
      this.#left.set(id, own);
      throw error;
    }
    return new Draft(this.#folder, this.#clock, this.#hooks, file);
  }

  /** «Удалить»: в корзину `trash`. `false` — её нет, файл на месте. */
  async discard(id: string, trash?: (path: string) => Promise<void>): Promise<boolean> {
    const own = this.#left.get(id);
    if (!own) return true;
    const path = join(this.#folder, own.file);
    try {
      if (!trash) return false;
      await patient(this.#clock, (task) => ask(task, path, () => trash(path)));
    } catch (error) {
      if (error instanceof DiskError) throw error;
      // Корзина не говорит, почему отказала: файла могло уже и не быть
      const gone = await patient(this.#clock, (task) => ask(task, path, () => stat(path))).then(() => false, missing);
      if (!gone) return false;
    }
    this.#left.delete(id);
    return true;
  }

  /** Удалить насовсем: только по прямому согласию. */
  async drop(id: string): Promise<void> {
    const own = this.#left.get(id);
    if (!own) return;
    const path = join(this.#folder, own.file);
    await patient(this.#clock, (task) => ask(task, path, () => unlink(path))).catch((error: unknown) => {
      if (!missing(error)) throw error;
    });
    this.#left.delete(id);
  }
}
