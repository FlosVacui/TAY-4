// Файлы на диске: чтение с пределом, атомарная замена, копия `.bak`, уборка
// (variant-v3, раздел 6). О вариантах модуль не знает: им же пишутся настройки,
// рисунки и таблицы. Диск трогает только главный процесс.
import { createHash, randomBytes } from 'node:crypto';
import type { FileHandle } from 'node:fs/promises';
import { access, chmod, constants, open, readdir, realpath, rename, rm, stat, unlink } from 'node:fs/promises';
import { basename, dirname, join } from 'node:path';
import { setTimeout as pause } from 'node:timers/promises';
import type { Problem, ReasonCode } from '../contract';

/** Предел файла варианта: читается на байт больше, чтобы отказать (variant-v3, раздел 11). */
export const MAX_FILE = 4 * 1024 * 1024;
/** Брошенный временный файл старше этого убирается, мс. */
const STALE = 24 * 3600 * 1000;
/** Антивирус и индексатор держат файл доли секунды: замена повторяется. */
const RETRIES = [20, 50, 100, 200, 400];

/** Больше за раз не пишется и не читается: ответы диска видны и на медленной сети. */
const PART = 256 * 1024;
/** Сбрасывать на диск каждые столько байт: сброс большого файла разом длился бы минуты. */
const SYNC = 16 * 1024 * 1024;

/** Дело, ради которого трогают диск. */
export interface Task {
  /** Диск ответил. */
  beat(): void;
  /** Результат ещё нужен. Нет — дело прекращается, за собой убирает. */
  readonly needed: boolean;
  /** Сколько раз диск молчал. */
  readonly silences: number;
}
const ANY: Task = { beat: () => undefined, needed: true, silences: 0 };

/** Дело бросили, не дождавшись диска. */
class Dropped extends Error {}
const check = (task: Task): void => {
  if (!task.needed) throw new Dropped();
};

let calls = 0;
/** Сколько вызовов диска ещё без ответа. Каждый занимает поток, и выйти обычным путём с ними нельзя. */
export const unanswered = (): number => calls;

/** Вызов диска: на счету, пока не ответит. */
export async function ask<T>(task: Task, call: Promise<T>): Promise<T> {
  calls += 1;
  try {
    return await call;
  } finally {
    calls -= 1;
    task.beat();
  }
}

/** Операции, которые проверка подменяет: переполненный диск на машине не сделать. */
export interface Hooks {
  write(file: FileHandle, data: Uint8Array): Promise<void>;
  rename(from: string, to: string): Promise<void>;
}
const HOOKS: Hooks = { write: (file, data) => file.writeFile(data), rename };

const codeOf = (error: unknown): string =>
  typeof (error as NodeJS.ErrnoException | null)?.code === 'string'
    ? ((error as NodeJS.ErrnoException).code as string)
    : 'UNKNOWN';

/** Отказ со своей причиной: её не вывести из кода системы. */
export class DiskError extends Error {
  readonly reason: ReasonCode;
  constructor(reason: ReasonCode) {
    super(reason);
    this.reason = reason;
  }
}

const REASONS: Record<string, ReasonCode> = {
  EACCES: 'file_no_access',
  EPERM: 'file_no_access',
  EROFS: 'file_no_access',
  ENOSPC: 'file_no_space',
  EDQUOT: 'file_no_space',
  EBUSY: 'file_busy',
  ETXTBSY: 'file_busy',
  ENOENT: 'file_not_found',
  ENOTDIR: 'file_not_found',
  EISDIR: 'file_not_regular',
  ENAMETOOLONG: 'file_name_too_long',
  ENETDOWN: 'folder_unavailable',
  ENETUNREACH: 'folder_unavailable',
  EHOSTDOWN: 'folder_unavailable',
  EHOSTUNREACH: 'folder_unavailable',
  ENODEV: 'folder_unavailable',
  ENXIO: 'folder_unavailable',
  ETIMEDOUT: 'folder_unavailable',
};

/** Причина без пути: текст системной ошибки — чужой язык и личные данные. */
export function diskProblem(error: unknown): Pick<Problem, 'args'> & { reason: ReasonCode } {
  if (error instanceof DiskError) return { reason: error.reason, args: {} };
  const code = codeOf(error);
  // Так Windows отвечает о сетевой папке, до которой не достучаться
  const lost = code === 'UNKNOWN' && (error as NodeJS.ErrnoException).syscall !== undefined;
  const reason = lost ? 'folder_unavailable' : REASONS[code];
  return reason ? { reason, args: {} } : { reason: 'io_error', args: { code } };
}

const missing = (error: unknown): boolean => codeOf(error) === 'ENOENT';

/** Настоящий путь: ссылка остаётся ссылкой, меняется её файл. Файла нет — сам путь. */
export async function realPath(path: string, task = ANY): Promise<string> {
  try {
    return await ask(task, realpath(path));
  } catch (error) {
    if (!missing(error)) {
      // На виртуальных дисках имя не разрешается, а файл читается
      await ask(task, stat(path));
      return path;
    }
    // Папка настоящая и у нового файла: одно имя — один сеанс
    const folder = await ask(task, realpath(dirname(path))).catch(() => dirname(path));
    return join(folder, basename(path));
  }
}

/**
 * Байты файла, но не больше предела и ещё одного. `null` — файла нет, а папка
 * есть: пропавшая папка или флешка — это отказ, а не «файл удалён».
 */
export async function readBytes(path: string, limit = MAX_FILE, task = ANY): Promise<Uint8Array | null> {
  let file: FileHandle;
  try {
    file = await ask(task, open(path, 'r'));
  } catch (error) {
    if (!missing(error)) throw error;
    await ask(task, stat(dirname(path)));
    return null;
  }
  try {
    // Канал или устройство читались бы без конца
    if (!(await ask(task, file.stat())).isFile()) throw new DiskError('file_not_regular');
    const data = Buffer.alloc(limit + 1);
    let length = 0;
    while (length < data.length) {
      check(task);
      const size = Math.min(PART, data.length - length);
      const { bytesRead } = await ask(task, file.read(data, length, size, null));
      if (bytesRead === 0) break;
      length += bytesRead;
    }
    // Копия: большой буфер не живёт вместе с маленьким файлом
    return new Uint8Array(data.subarray(0, length));
  } finally {
    await ask(task, file.close());
  }
}

/** Прочитать файл до конца кусками. */
async function drain(file: FileHandle, task: Task, take: (part: Uint8Array) => Promise<void> | void): Promise<void> {
  if (!(await ask(task, file.stat())).isFile()) throw new DiskError('file_not_regular');
  const part = Buffer.alloc(PART);
  for (;;) {
    check(task);
    const { bytesRead } = await ask(task, file.read(part, 0, part.length, null));
    if (bytesRead === 0) return;
    await take(part.subarray(0, bytesRead));
  }
}

export const digestOf = (data: Uint8Array): string => createHash('sha256').update(data).digest('hex');

/** SHA-256 всего файла, какого бы размера он ни был. `null` — файла нет. */
export async function digest(path: string, task = ANY): Promise<string | null> {
  let file: FileHandle;
  try {
    file = await ask(task, open(path, 'r'));
  } catch (error) {
    if (missing(error)) return null;
    throw error;
  }
  try {
    const hash = createHash('sha256');
    await drain(file, task, (part) => void hash.update(part));
    return hash.digest('hex');
  } finally {
    await ask(task, file.close());
  }
}

/** Наибольшая длина имени: 255 единиц UTF-16 у Windows и macOS, 255 байт у Linux. */
const longest = (name: string) => (process.platform === 'linux' ? Buffer.byteLength(name) : name.length);

/** Имя длиннее, чем разрешает система. Windows отвечает на такое «файла нет». */
function fits(path: string): void {
  if (longest(basename(path)) > 255) throw new DiskError('file_name_too_long');
}

/** Начало имени временного файла: длинное имя с добавкой не поместилось бы. */
const stem = (name: string): string =>
  Buffer.byteLength(name) <= 200 ? name : digestOf(Buffer.from(name)).slice(0, 16);
const temporaryFor = (path: string): string =>
  join(dirname(path), `${stem(basename(path))}.${randomBytes(8).toString('hex')}.tmp`);

/** Права прежнего файла; `null` — его нет. «Только для чтения» — отказ до любых действий. */
export async function writable(path: string, task = ANY): Promise<number | null> {
  let mode: number;
  try {
    ({ mode } = await ask(task, stat(path)));
  } catch (error) {
    if (missing(error)) return null;
    throw error;
  }
  if ((mode & 0o200) === 0) throw new DiskError('file_read_only');
  await ask(task, access(path, constants.W_OK));
  return mode;
}

/** Новый файл целиком на диске; при сбое его не остаётся. */
async function create(path: string, task: Task, fill: (file: FileHandle) => Promise<void>): Promise<void> {
  fits(path);
  check(task);
  // wx: чужой файл с таким именем не затирается
  const file = await ask(task, open(path, 'wx'));
  try {
    try {
      check(task);
      await fill(file);
      await ask(task, file.sync());
    } finally {
      await ask(task, file.close());
    }
  } catch (error) {
    await ask(task, unlink(path)).catch(() => undefined);
    throw error;
  }
}

/** Записать данные кусками; пустые — одним пустым. */
async function pour(file: FileHandle, data: Uint8Array, hooks: Hooks, task: Task): Promise<void> {
  for (let from = 0; from === 0 || from < data.length; from += PART) {
    check(task);
    await ask(task, hooks.write(file, data.subarray(from, from + PART)));
  }
}

async function replace(from: string, to: string, hooks: Hooks, task: Task): Promise<void> {
  for (const ms of RETRIES) {
    // Последний безопасный шаг: замену уже не отозвать
    check(task);
    try {
      return await ask(task, hooks.rename(from, to));
    } catch (error) {
      if (process.platform !== 'win32' || !['EPERM', 'EACCES', 'EBUSY'].includes(codeOf(error))) throw error;
      await pause(ms);
    }
  }
  check(task);
  try {
    await ask(task, hooks.rename(from, to));
  } catch (error) {
    // Права проверены раньше: на Windows это значит, что файл держит другая программа
    throw ['EPERM', 'EACCES'].includes(codeOf(error)) ? new DiskError('file_busy') : error;
  }
}

/**
 * Заменить файл целиком: временный файл рядом, сброс на диск, замена. При любом
 * сбое прежний файл цел, а временный удалён. `unchanged` спрашивают перед самой
 * заменой: файл могла изменить другая программа, пока писался временный.
 */
export async function writeAtomic(
  path: string,
  data: Uint8Array,
  {
    unchanged = () => Promise.resolve(true),
    hooks = HOOKS,
    task = ANY,
  }: { unchanged?: () => Promise<boolean>; hooks?: Hooks; task?: Task } = {},
): Promise<boolean> {
  const mode = await writable(path, task);
  const temporary = temporaryFor(path);
  await create(temporary, task, (file) => pour(file, data, hooks, task));
  try {
    // «Только для чтения» не переносится никогда: такой файл Windows не удалит
    if (mode !== null) await ask(task, chmod(temporary, (mode & 0o777) | 0o200));
    if (!(await unchanged())) {
      await ask(task, unlink(temporary));
      return false;
    }
    await replace(temporary, path, hooks, task);
    return true;
  } catch (error) {
    await ask(task, rm(temporary, { force: true })).catch(() => undefined);
    throw error;
  }
}

/**
 * Верно ли `look`: ответ, посреди которого диск замолчал, мог устареть, и файл
 * спрашивают снова.
 */
export async function fresh(task: Task, look: () => Promise<boolean>): Promise<boolean> {
  for (;;) {
    const { silences } = task;
    if (!(await look())) return false;
    if (task.silences === silences) return true;
  }
}

/** Создать файл только как новый. `false` — имя уже занято. */
export async function createNew(path: string, data: Uint8Array, hooks: Hooks = HOOKS, task = ANY): Promise<boolean> {
  try {
    await create(path, task, (file) => pour(file, data, hooks, task));
    return true;
  } catch (error) {
    if (codeOf(error) === 'EEXIST') return false;
    throw error;
  }
}

/**
 * Полная копия файла, какого бы размера он ни был, в первое свободное имя:
 * `.bak`, `.bak2`, `.bak3`… Копируется сам файл, а не прочитанный кусок. Под
 * своим именем копия появляется уже целой: сначала пишется временный файл, и он
 * сверяется с файлом до и после копирования. `seen` — SHA-256 того, что
 * копируют. `null` — файл тем временем изменился, копии нет.
 */
export async function backup(path: string, seen: string, hooks: Hooks = HOOKS, task = ANY): Promise<string | null> {
  const temporary = temporaryFor(path);
  const source = await ask(task, open(path, 'r'));
  try {
    let left = SYNC;
    await create(temporary, task, (file) =>
      drain(source, task, async (part) => {
        await ask(task, hooks.write(file, part));
        left -= part.length;
        if (left > 0) return;
        left = SYNC;
        await ask(task, file.sync());
      }),
    );
  } finally {
    await ask(task, source.close());
  }
  try {
    // Смесь старого начала с новым хвостом копией не станет
    if ((await digest(path, task)) !== seen) {
      await ask(task, unlink(temporary));
      return null;
    }
    // Файл прежний, а копия другая — подвёл диск
    if ((await digest(temporary, task)) !== seen) throw new DiskError('io_error');
    for (let n = 1; ; n += 1) {
      const copy = `${path}.bak${n > 1 ? n : ''}`;
      // Имя занимает пустой файл: чужая копия не затирается
      if (!(await createNew(copy, new Uint8Array(), hooks, task))) continue;
      try {
        await replace(temporary, copy, hooks, task);
      } catch (error) {
        await ask(task, unlink(copy)).catch(() => undefined);
        throw error;
      }
      return copy;
    }
  } catch (error) {
    await ask(task, rm(temporary, { force: true })).catch(() => undefined);
    throw error;
  }
}

/**
 * Временные файлы варианта, брошенные при снятии процесса: только точное имя
 * `<файл>.<16 hex>.tmp` (у длинного имени — `<16 hex от имени>.<16 hex>.tmp`), обычный файл, старше суток. Сбой уборки не мешает.
 */
export async function removeStale(path: string, now = Date.now()): Promise<string[]> {
  const [folder, name] = [dirname(path), stem(basename(path))];
  const own = (entry: string) =>
    entry.startsWith(`${name}.`) && /^[0-9a-f]{16}\.tmp$/.test(entry.slice(name.length + 1));
  const removed: string[] = [];
  try {
    for (const entry of await ask(ANY, readdir(folder, { withFileTypes: true }))) {
      if (!entry.isFile() || !own(entry.name)) continue;
      const full = join(folder, entry.name);
      if (now - (await ask(ANY, stat(full))).mtimeMs <= STALE) continue;
      await ask(ANY, unlink(full));
      removed.push(entry.name);
    }
  } catch {
    // Папку не прочесть: временные файлы подождут следующего раза
  }
  return removed;
}
