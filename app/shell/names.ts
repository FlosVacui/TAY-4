// Один ли файл стоит за двумя путями. Отвечает диск, а не догадка об ОС: учёт
// регистра — свойство папки, а у файла бывает и короткое имя (RUNNER~1), и путь
// через ссылку, и сетевой путь к своему же диску.
import { stat } from 'node:fs/promises';
import { basename, dirname, join } from 'node:path';
import { setTimeout as pause } from 'node:timers/promises';
import type { Clock } from '../contract';
import type { Task } from './disk';
import { DiskError, ask, realPath } from './disk';

/** Сколько ждать ответа диска, мс. Диск одного окна не держит остальные. */
export const LIMIT = 1000;

/** За этими вопросами следит свой срок, `LIMIT`: он и отмечает, что диск молчит. */
const quiet = (now = () => performance.now()) => ({ beat: () => undefined, needed: true, silent: false, silences: 0, now });

/** Место файла: по папке его узнают и до первой записи, и после замены новым. */
export interface Place {
  /** Настоящий путь. */
  path: string;
  /** Том папки; `null` — папки нет или она не отвечает. */
  volume: bigint | null;
  /** Том и номер папки; `null` — диск их не сообщает. */
  folder: string | null;
}

export async function locate(path: string, task: Task = quiet()): Promise<Place> {
  const real = await realPath(path, task).catch(() => path);
  try {
    // bigint: номера файлов NTFS и ReFS в обычное число не помещаются
    const { dev, ino } = await ask(task, dirname(real), () => stat(dirname(real), { bigint: true }));
    return { path: real, volume: dev, folder: ino === 0n ? null : `${dev}:${ino}` };
  } catch (error) {
    // Диск не спросили: он молчит. Это не «папки нет»
    if (error instanceof DiskError) throw error;
    return { path: real, volume: null, folder: null };
  }
}

/** Имена, которые какой-нибудь диск может счесть одним: решает потом он сам. */
const loose = (name: string): string => name.normalize('NFC').toUpperCase();

/** Номер файла; `null` — файла нет, `undefined` — диск молчит. */
type Ask = (path: string) => Promise<string | null | undefined>;

const entry = (path: string, task: Task = quiet()): Promise<string | null | undefined> =>
  ask(task, path, () => stat(path, { bigint: true })).then(
    ({ dev, ino }) => `${dev}:${ino}`,
    (error: unknown) => (error instanceof DiskError ? undefined : null),
  );

/** Имена одной папки отличаются только регистром или записью букв. */
export async function sameEntry(a: string, b: string, number: Ask = (path) => entry(path)): Promise<boolean> {
  for (const ms of [20, 50, 0]) {
    const [x, y] = await Promise.all([number(a), number(b)]);
    // Нет обоих или диск молчит. Лишний отказ безопасен, два окна на файл — нет
    if (x === y || x === undefined || y === undefined) return true;
    // Между двумя вопросами файл могли заменить новым: спросить ещё раз
    if (ms > 0) await pause(ms);
  }
  return false;
}

export async function samePlace(a: Place, b: Place, number: Ask = (path) => entry(path)): Promise<boolean> {
  if (a.path === b.path) return true;
  if (a.folder === null || b.folder === null) return loose(a.path) === loose(b.path);
  const [x, y] = [basename(a.path), basename(b.path)];
  if (a.folder !== b.folder || loose(x) !== loose(y)) return false;
  return x === y || sameEntry(join(dirname(a.path), x), join(dirname(a.path), y), number);
}

/** Вопрос диску, на который ещё нет ответа. */
interface Question {
  answer: Promise<Place | undefined>;
  task: { silent: boolean };
  /** Срок вышел: больше не ждём и второй раз не спрашиваем. */
  late: boolean;
}

/**
 * Поиск среди занятых путей. Диск спрашивают со сроком: сетевая папка другого окна
 * может не ответить никогда. Поэтому место каждого пути запоминается, пока диск
 * отвечает: по нему файл узнают и потом. Ответ после срока уже решённого не
 * меняет, но обновляет память.
 */
export class Names {
  readonly #clock: Clock;
  readonly #look: (path: string, task?: Task) => Promise<Place>;
  readonly #known = new Map<string, Place>();
  readonly #asked = new Map<string, Question>();

  constructor(clock: Clock, look = locate) {
    this.#clock = clock;
    this.#look = look;
  }

  /** Кто из `held` держит этот файл. Место `path` запоминается: дальше он сам может быть занят. */
  async owners(path: string, held: readonly (readonly [path: string, id: number])[]): Promise<number[]> {
    // Тот же путь, а не другой к тому же файлу: диск не нужен
    const exact = held.filter(([name]) => name === path);
    if (exact.length > 0) return exact.map(([, id]) => id);
    const seen = await this.#ask(path);
    // Все сразу: несколько молчащих дисков стоят одного срока. А если молчит диск
    // самого файла, второго срока не ждём: хватит памяти
    const same = await Promise.all(held.map(([name]) => this.#same(path, seen, name)));
    return held.filter((_, i) => same[i]).map(([, id]) => id);
  }

  async #same(path: string, seen: Place | undefined, name: string): Promise<boolean> {
    const here = seen ?? this.#known.get(path);
    if (here?.path === name) return true;
    const known = this.#known.get(name);
    // Другой том: его диск, может быть уже отключённый, незачем и спрашивать
    if (here && known && here.volume !== null && known.volume !== null && here.volume !== known.volume) return false;
    const now = seen && (await this.#ask(name));
    // Папка пропала или диск молчит: помним, где она была. Файл мог остаться под другим путём
    const there = now?.folder ? now : (known ?? now);
    // Диск молчит с самого начала, места не узнать: одинаковые имена считаются одним файлом
    if (!here || !there) return loose(basename(path)) === loose(basename(name));
    return samePlace(here, there, (file) => {
      const task = quiet(() => this.#clock.now());
      return this.#within(entry(file, task), task);
    });
  }

  /** Место пути; `undefined` — диск молчит. */
  async #ask(path: string): Promise<Place | undefined> {
    let question = this.#asked.get(path);
    if (!question) {
      const task = quiet(() => this.#clock.now());
      const answer = this.#look(path, task).then(
        (place) => {
          this.#asked.delete(path);
          if (place.volume !== null) this.#known.set(path, place);
          return place;
        },
        () => void this.#asked.delete(path),
      );
      question = { answer, task, late: false };
      this.#asked.set(path, question);
    }
    // Каждый зависший вопрос занимает поток Node для диска
    if (question.late) return undefined;
    const place = await this.#within(question.answer, question.task);
    if (!place) question.late = true;
    return place;
  }

  #within<T>(answer: Promise<T>, task: { silent: boolean }): Promise<T | undefined> {
    return new Promise((resolve, reject) => {
      const timer = this.#clock.setTimeout(() => {
        task.silent = true;
        resolve(undefined);
      }, LIMIT);
      answer.finally(() => this.#clock.clearTimeout(timer)).then(resolve, reject);
    });
  }
}
