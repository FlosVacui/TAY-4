// Кого пускать к диску. Вызов к диску, который не отвечает, занимает поток, пока не
// ответит система, а потоков шестнадцать (`main.ts`): повисшие остановили бы и живой
// диск. Какие папки лежат на одном диске, система скажет, только если спросить сам
// диск, поэтому судят по повисшим вызовам.
import path from 'node:path';

/**
 * Сколько диск может молчать на один вопрос, мс. Уснувший диск раскручивается до
 * десяти секунд, и это ещё не отказ. Долгое дело (большой файл, медленная сеть)
 * сроком не ограничено: каждый ответ отсчёт начинает снова.
 */
export const SILENCE = 10_000;
/** Столько повисших вызовов папке прощается: диск мог ожить, а старые ответы ещё в пути. */
const CHANCES = 4;
/** Пробные вызовы идут, пока без ответа меньше стольких: остальные потоки — живым дискам. */
export const ROOM = 12;

/** Правила путей системы. */
type Rules = Pick<typeof path, 'resolve' | 'sep'>;

/** Кто спрашивает диск. */
export interface Asker {
  /** Диск молчит: ответа на последний вопрос нет дольше срока. */
  readonly silent: boolean;
  now(): number;
}

/** Вызов, на который ещё нет ответа. */
export interface Call {
  readonly asker: Asker;
  /** Путь по частям: `/сеть/a.json` — «», «сеть», «a.json». */
  readonly parts: readonly string[];
  /** Когда начат, мс. */
  readonly at: number;
  /** Пропущен в закрытую папку: проверить, не ожила ли она. */
  readonly probe: boolean;
  /** Столько первых частей общие с путём, который ответил позже: там диск жив. */
  alive: number;
}

function common(a: readonly string[], b: readonly string[]): number {
  let n = 0;
  while (n < a.length && n < b.length && a[n] === b[n]) n += 1;
  return n;
}

export class Gate {
  readonly #api: Rules;
  readonly #calls = new Set<Call>();

  /** `api` — чьи пути: проверка смотрит правила обеих систем на любой. */
  constructor(api: Rules = path) {
    this.#api = api;
  }

  /** Сколько вызовов ещё без ответа. */
  get size(): number {
    return this.#calls.size;
  }

  /** Начать вызов; `null` — папка молчит. `must` — уборка за собой: её пускают всегда. */
  enter(asker: Asker, file: string, must = false): Call | null {
    const parts = this.#partsOf(file);
    const since = must ? null : this.#closed(parts);
    if (since !== null && !this.#mayProbe(parts, asker.now() - since)) return null;
    const call: Call = { asker, parts, at: asker.now(), probe: since !== null, alive: 0 };
    this.#calls.add(call);
    return call;
  }

  /** Ответ пришёл. `alive` — ответил сам диск, а не система за него. */
  leave(call: Call, alive: boolean): void {
    this.#calls.delete(call);
    if (!alive) return;
    for (const other of this.#calls) other.alive = Math.max(other.alive, common(other.parts, call.parts));
  }

  #partsOf(file: string): string[] {
    const parts = this.#api.resolve(file).split(this.#api.sep);
    // Корень кончается разделителем
    if (parts.length > 1 && parts.at(-1) === '') parts.pop();
    return parts;
  }

  /**
   * С какой глубины папки судят. Выше лежат разные диски: у «/» — всё подряд, у `\\` —
   * серверы, а у сервера — общие папки, и живут они порознь.
   */
  #top(parts: readonly string[]): number {
    if (this.#api.sep === '/') return 2;
    if (parts[0] !== '' || parts[1] !== '') return 1;
    // Длинная запись: `\\?\C:\…` и `\\?\UNC\сервер\папка\…`
    const long = parts[2] === '?' || parts[2] === '.';
    return long && parts[3]?.toUpperCase() === 'UNC' ? 6 : 4;
  }

  /**
   * Молчит папка, внутри которой повисло четыре вызова и с тех пор никто не ответил.
   * Возвращает, когда начат последний из них; `null` — путь открыт.
   */
  #closed(parts: readonly string[]): number | null {
    const hung = [...this.#calls].filter(({ asker, probe }) => asker.silent && !probe);
    if (hung.length < CHANCES) return null;
    for (let depth = parts.length; depth >= this.#top(parts); depth -= 1) {
      const inside = hung.filter((call) => call.alive < depth && common(call.parts, parts) >= depth);
      if (inside.length < CHANCES) continue;
      // Все повисли в одной вложенной папке — молчит она, а про соседние неизвестно
      const branches = new Set(inside.map((call) => call.parts[depth]));
      if (depth === parts.length || branches.size > 1 || branches.has(undefined)) {
        return Math.max(...inside.map(({ at }) => at));
      }
    }
    return null;
  }

  /**
   * Пробный вызов: через срок после того, как папку закрыли, один на папку файла.
   * Ответил — папка снова в деле. Повис — следующего в неё не будет, но в соседнюю,
   * может быть живую, свой пойдёт. Все вместе они не занимают больше `ROOM` потоков.
   */
  #mayProbe(parts: readonly string[], age: number): boolean {
    // Вызов считается повисшим, прождав срок; ещё срок — до первой пробы
    if (age < 2 * SILENCE) return false;
    const folder = Math.max(parts.length - 1, this.#top(parts));
    const busy = [...this.#calls].filter(({ asker, probe }) => probe || asker.silent);
    return busy.length < ROOM && !busy.some((call) => call.probe && common(call.parts, parts) >= folder);
  }
}
