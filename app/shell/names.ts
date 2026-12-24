// Один ли файл стоит за двумя путями. Отвечает диск, а не догадка об ОС: учёт
// регистра — свойство папки, а у файла бывает и короткое имя (RUNNER~1), и путь
// через ссылку, и сетевой путь к своему же диску.
import { stat } from 'node:fs/promises';
import { basename, dirname, join } from 'node:path';
import { setTimeout as pause } from 'node:timers/promises';
import { realPath } from './disk';

/** Место файла: по папке его узнают и до первой записи, и после замены новым. */
export interface Place {
  /** Настоящий путь. */
  path: string;
  /** Том папки; `null` — папки нет или она не отвечает. */
  volume: bigint | null;
  /** Том и номер папки; `null` — диск их не сообщает. */
  folder: string | null;
}

export async function locate(path: string): Promise<Place> {
  const real = await realPath(path).catch(() => path);
  try {
    // bigint: номера файлов NTFS и ReFS в обычное число не помещаются
    const { dev, ino } = await stat(dirname(real), { bigint: true });
    return { path: real, volume: dev, folder: ino === 0n ? null : `${dev}:${ino}` };
  } catch {
    return { path: real, volume: null, folder: null };
  }
}

/** Имена, которые какой-нибудь диск может счесть одним: решает потом он сам. */
const loose = (name: string): string => name.normalize('NFC').toUpperCase();

const entry = (path: string): Promise<string | null> =>
  stat(path, { bigint: true }).then(
    ({ dev, ino }) => `${dev}:${ino}`,
    () => null,
  );

/** Имена одной папки отличаются только регистром или записью букв. `ask` — номер файла. */
export async function sameEntry(a: string, b: string, ask = entry): Promise<boolean> {
  for (const ms of [20, 50, 0]) {
    const [x, y] = await Promise.all([ask(a), ask(b)]);
    // Нет обоих — диск не ответит. Лишний отказ безопасен, два окна на файл — нет
    if (x === y) return true;
    // Между двумя вопросами файл могли заменить новым: спросить ещё раз
    if (ms > 0) await pause(ms);
  }
  return false;
}

export async function samePlace(a: Place, b: Place): Promise<boolean> {
  if (a.path === b.path) return true;
  if (a.folder === null || b.folder === null) return loose(a.path) === loose(b.path);
  const [x, y] = [basename(a.path), basename(b.path)];
  if (a.folder !== b.folder || loose(x) !== loose(y)) return false;
  return x === y || sameEntry(join(dirname(a.path), x), join(dirname(a.path), y));
}

/** Поиск среди занятых путей. Помнит их тома: чужой, может быть уже отключённый, диск не спрашивают. */
export class Names {
  readonly #volumes = new Map<string, bigint>();

  /** Кто из `held` держит этот файл. */
  async owners(path: string, held: readonly (readonly [path: string, id: number])[]): Promise<number[]> {
    const names = new Set(held.map(([name]) => name));
    for (const name of this.#volumes.keys()) if (!names.has(name)) this.#volumes.delete(name);
    if (held.length === 0) return [];
    const here = await locate(path);
    const owners: number[] = [];
    for (const [name, id] of held) if (await this.#same(here, name)) owners.push(id);
    return owners;
  }

  async #same(here: Place, name: string): Promise<boolean> {
    if (here.path === name) return true;
    const volume = this.#volumes.get(name);
    if (volume !== undefined && here.volume !== null && volume !== here.volume) return false;
    const there = await locate(name);
    if (there.volume !== null) this.#volumes.set(name, there.volume);
    return samePlace(here, there);
  }
}
