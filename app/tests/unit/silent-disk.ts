// Диск, который замолкает по команде. Подключать в самой проверке:
//   vi.mock('node:fs/promises', async (load) => (await import('./silent-disk')).wrap(await load()));
// Вызов к молчащей папке не выполняется и не кончается, пока её не оживят: тогда
// он выполняется, и ответ приходит поздно — как у настоящей сетевой папки.
import type { FileHandle } from 'node:fs/promises';

interface Folder {
  /** Сколько вызовов ещё пройдёт до молчания. */
  left: number;
  /** Молчат только такие вызовы; `null` — все. */
  only: string | null;
  waiting: { name: string; go: () => Promise<void> }[];
  /** Что спрашивали, по порядку. */
  asked: string[];
}
const folders = new Map<string, Folder>();
/** Пути вызовов, на которые настоящий диск ещё отвечает. */
const flying = new Set<{ name: string; path: string }>();
/** Папки «на другом диске»: том у них свой. */
const volumes = new Set<string>();
/** Задержка каждого ответа: проверки медленного диска. */
let delay: ((name: string) => Promise<void>) | null = null;

export const disk = {
  /** Папка, в чьём пути есть `mark`, замолчит через `after` вызовов. */
  hang(mark: string, after = 0): void {
    folders.set(mark, { left: after, only: null, waiting: [], asked: [] });
  },
  /** Повиснет первый же вызов `name`, а остальные отвечают: диск уже ожил, а этот ответ ещё в пути. */
  hold(mark: string, name: string): void {
    folders.set(mark, { left: 0, only: name, waiting: [], asked: [] });
  },
  /** Диск ожил: всё, что ждало, выполняется по порядку. */
  async revive(mark: string): Promise<void> {
    const { waiting } = folders.get(mark) ?? { waiting: [] };
    folders.delete(mark);
    for (const { go } of waiting) await go();
  },
  /** На чём повисли. */
  stuck: (mark: string): string[] => (folders.get(mark)?.waiting ?? []).map(({ name }) => name),
  /** Папка молчит или вот-вот замолчит. */
  mute: (mark: string): boolean => folders.has(mark),
  /** Что в этих папках настоящий диск выполняет прямо сейчас; повисшие не в счёт. */
  running: (...marks: string[]): string[] =>
    [...flying].filter(({ path }) => marks.some((mark) => path.includes(mark))).map(({ name }) => name),
  busy: (...marks: string[]): number => disk.running(...marks).length,
  asked: (mark: string): string[] => folders.get(mark)?.asked ?? [],
  slow(answer: ((name: string) => Promise<void>) | null): void {
    delay = answer;
  },
  /** Папка лежит на своём томе, как сетевой диск. */
  volume(mark: string): void {
    volumes.add(mark);
  },
  clear(): void {
    folders.clear();
    delay = null;
  },
};

function guard<T>(name: string, path: string, work: () => Promise<T>): Promise<T> {
  const call = async () => {
    const one = { name, path };
    flying.add(one);
    try {
      return await work();
    } finally {
      flying.delete(one);
    }
  };
  const found = [...folders].find(([mark]) => path.includes(mark))?.[1];
  if (!found) return delay ? delay(name).then(call) : call();
  found.asked.push(name);
  if (found.only !== null && (found.only !== name || found.waiting.length > 0)) return call();
  if (found.left > 0) {
    found.left -= 1;
    return call();
  }
  return new Promise((resolve, reject) => {
    found.waiting.push({ name, go: () => call().then(resolve, reject) });
  });
}

const METHODS = ['stat', 'read', 'writeFile', 'sync', 'close'] as const;

function handle(file: FileHandle, path: string): FileHandle {
  for (const name of METHODS) {
    const own = (file[name] as (...args: unknown[]) => Promise<unknown>).bind(file);
    Object.defineProperty(file, name, { value: (...args: unknown[]) => guard(name, path, () => own(...args)) });
  }
  return file;
}

type Fs = typeof import('node:fs/promises');

export function wrap(fs: Fs): Fs {
  const pass =
    (name: 'access' | 'appendFile' | 'chmod' | 'mkdir' | 'readdir' | 'realpath' | 'rename' | 'rm' | 'stat' | 'unlink') =>
    (...args: unknown[]) =>
      guard(name, String(args[0]), () => (fs[name] as (...args: unknown[]) => Promise<unknown>)(...args));
  const stat = async (path: string, options?: { bigint: true }) => {
    const found = await fs.stat(path, options as { bigint: true });
    if (options && [...volumes].some((mark) => path.includes(mark))) found.dev += 1n;
    return found;
  };
  return {
    ...fs,
    ...Object.fromEntries(
      (['access', 'appendFile', 'chmod', 'mkdir', 'readdir', 'realpath', 'rename', 'rm', 'stat', 'unlink'] as const).map((name) => [name, pass(name)]),
    ),
    // Молчит папка, куда пишут
    copyFile: (from: string, to: string) => guard('copyFile', to, () => fs.copyFile(from, to)),
    stat: (path: string, options?: { bigint: true }) => guard('stat', String(path), () => stat(String(path), options)),
    open: (path: string, flags?: string) =>
      guard('open', String(path), async () => handle(await fs.open(path, flags), String(path))),
  } as Fs;
}
