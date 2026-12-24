// Случайные цепочки вокруг одного файла. Каждая своя правка и каждая чужая
// версия, которую заменила программа, — либо в файле, либо рядом, либо
// пользователь сам от неё отказался. Файл, который окно только прочитало, своей
// правкой не считается: его сменила чужая программа, окну терять нечего.
import { existsSync, mkdirSync, mkdtempSync, readFileSync, readdirSync, rmSync, statSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { basename, dirname, join } from 'node:path';
import { expect, it, vi } from 'vitest';
import type { Key } from '../../i18n';
import { Dictionary, entry } from '../../i18n';
import type { Session } from '../../session';
import { AUTOSAVE, SessionHost } from '../../session';
import { Documents } from '../../shell/documents';
import { SILENCE } from '../../shell/pulse';
import { linkTo, minds, shortPath } from './paths';
import { EXAMPLES } from './schemas';
import { disk } from './silent-disk';
import { FakeClock } from './tools';
import { loadWasm } from './wasm';

vi.mock('node:fs/promises', async (load) => (await import('./silent-disk')).wrap(await load()));

const core = loadWasm();
/** Долгий прогон: TAY4_CHAINS=20000. */
const CHAINS = Number(process.env.TAY4_CHAINS ?? 600);
/** Молчащий диск — в каждой цепочке: TAY4_SILENT=1. */
const SILENT = process.env.TAY4_SILENT === '1';
const STEPS = 10;
const base = Buffer.from(EXAMPLES.get('uc-05.json') ?? []).toString('utf8');

/** mulberry32: цепочку повторяет её номер. */
function random(seed: number): (n: number) => number {
  let a = seed * 0x9e3779b1;
  return (n) => {
    a = (a + 0x6d2b79f5) | 0;
    let t = Math.imul(a ^ (a >>> 15), 1 | a);
    t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
    return Math.floor((((t ^ (t >>> 14)) >>> 0) / 4294967296) * n);
  };
}

/** Правка сделана в этом окне: значения правок начинаются с тройки. */
const edited = (value: string | null): value is string => value !== null && value.startsWith('3.');

/**
 * Записи одного пути: короткое имя папки, ссылка на неё и — если папка регистра не
 * различает — имя другими буквами. Программа обязана узнать файл в любой.
 */
function speller(root: string): (rnd: (n: number) => number, seed: number, name: string) => string {
  const link = linkTo(root, `${root}-ссылка`);
  const roots = [root, link, shortPath(root) ?? root];
  const exact = minds(root);
  return (rnd, seed, name) => {
    const spelled = !exact && rnd(3) === 0 ? name.toUpperCase() : name;
    return join(roots[rnd(roots.length)] ?? root, folderOf(seed), spelled);
  };
}
type Spell = ReturnType<typeof speller>;
/** Папка цепочки. По этой части пути диск и замолкает: у каждой цепочки свой. */
const folderOf = (seed: number) => `ц${seed}ц`;

/** Прогнать цепочку. Возвращает, что потеряно; `null` — ничего. */
async function chain(
  seed: number,
  folder: string,
  spell: Spell,
  seen: Map<string, number>,
  mute: boolean,
): Promise<string | null> {
  const rnd = random(mute ? seed + 2_000_000 : seed);
  const mark = folderOf(seed);
  /** Папка на другом диске: он отвечает всегда. */
  const alive = join(folder, '..', `ж${seed}ж`);
  mkdirSync(alive, { recursive: true });
  const hung = () => disk.stuck(mark).length > 0;
  const at = (name: string) => join(folder, name);
  /** Тот же файл, записанный как попало: так его называет диалог. */
  const any = (path: string) => spell(rnd, seed, basename(path));
  const files = () =>
    [folder, alive].flatMap((where) => readdirSync(where).map((name) => read(join(where, name))));
  /** Брошенная запись убирает за собой и между списком папки и чтением. */
  const read = (path: string) => (existsSync(path) ? readFileSync(path, 'utf8') : '');
  const story: string[] = [];
  const note = (what: string) => {
    story.push(what);
    const kind = what.replace(/[\d.]+/g, '').trim();
    seen.set(kind, (seen.get(kind) ?? 0) + 1);
  };

  const clock = new FakeClock();
  const host = new SessionHost(core);
  const session = host.open() as Session;
  const { id } = session;
  let count = 0;
  let current = at('a.json');
  /** Чужая версия в нынешнем файле, которую окно ещё не взяло. */
  let foreign: string | null = null;
  /** Версия, которую показывает окно: своя правка или прочитанный файл. */
  let own: string | null = null;
  /** Версии, с которыми окно рассталось: им место в файлах. */
  const kept = new Set<string>();

  const letter = () => session.snapshot.variant.letters.A;
  const alien = () => {
    // Замену, которая уже ушла в систему, не отозвать: известное ограничение (variant-v3, раздел 6)
    if (disk.stuck(mark).includes('rename')) return;
    // Чужая запись может стереть и отложенную раньше копию: это не вина программы
    current = session.snapshot.file.path ?? current;
    // У «Нового варианта» файла может ещё не быть
    const lies = existsSync(current) ? readFileSync(current, 'utf8') : '';
    for (const value of kept) if (lies.includes(`"${value}"`)) kept.delete(value);
    count += 1;
    foreign = base.replace(/"A": "[^"]*"/, `"A": "9${count}.5"`);
    writeFileSync(current, foreign);
    note(`чужая 9${count}.5`);
  };
  const screen = {
    pickOpen: () => Promise.resolve(rnd(4) === 0 ? null : any(rnd(2) === 0 ? 'b.json' : 'a.json')),
    pickSave: () => {
      const place = mute && rnd(2) === 0 ? alive : folder;
      const picked = [null, current, join(place, `н${(count += 1)}.json`)][rnd(3)] ?? null;
      // Окно «без имени» пишет поверх файла, который не его: заменить разрешил пользователь
      if (picked === current && session.snapshot.file.path === undefined) foreign = null;
      note(picked === null ? 'диалог закрыт' : picked === current ? 'под тем же именем' : 'под новым именем');
      return Promise.resolve(picked && (picked.startsWith(alive) ? picked : any(picked)));
    },
    ask: (_: number, reason: { msg?: keyof typeof import('../../i18n/catalog.json') }) => {
      const code = reason.msg ?? 'MSG-067';
      // Пока пользователь думает, соседняя программа может записать ещё раз
      if (rnd(8) === 0) alien();
      const { buttons } = entry(code);
      const answer: Key | null = [...buttons, null][rnd(buttons.length + 1)] ?? null;
      note(`${code.replace(/\d+/, (n) => ['ноль', ...'абвгдежзиклмнопрстуфхцчшщэюя'][Number(n) % 28] ?? n)} ${answer}`);
      // Отказался сам: этой версии больше не ищем
      if (answer === 'dlg.dontSave' && letter() === own) own = null;
      return Promise.resolve(answer);
    },
    notify: () => undefined,
    open: () => undefined,
    activate: () => undefined,
    words: () => new Dictionary('ru'),
    caught: (error: unknown) => {
      throw error;
    },
    log: () => undefined,
  };
  const documents = new Documents(host, core, clock, screen as never, folder);
  documents.attach(id);
  writeFileSync(at('a.json'), base);
  writeFileSync(at('b.json'), base.replace(/"A": "[^"]*"/, '"A": "0.125"'));
  await documents.openPath(id, any('a.json'), 'same');
  own = letter() ?? null;

  /** Дождаться дела. Диск молчит — двигать часы: дольше нескольких сроков ждать нельзя. */
  const drive = async <T>(work: Promise<T>): Promise<T> => {
    let [done, terms] = [false, 0];
    void work.finally(() => (done = true)).catch(() => undefined);
    for (let since = performance.now(); !done; ) {
      await new Promise((go) => setImmediate(go));
      if (performance.now() - since < (hung() ? 30 : 5000)) continue;
      if (!hung() || terms > 8) throw new Error(`цепочка ${seed}: дело зависло: ${story.join(' → ')}`);
      clock.tick(SILENCE);
      [terms, since] = [terms + 1, performance.now()];
    }
    return work;
  };
  /** Дать диску закончить всё, что он может: повисшая запись ждёт, пока он не оживёт. */
  const calm = async () => {
    let done = false;
    void documents.idle(id).then(() => (done = true));
    for (let since = performance.now(); !done && performance.now() - since < 30; ) {
      await new Promise((go) => setImmediate(go));
      if (!hung()) since = performance.now();
    }
  };

  const lost = (): string | null => {
    current = session.snapshot.file.path ?? current;
    const all = files();
    const inFile = (value: string) => all.some((text) => text.includes(`"A": "${value}"`));
    if (edited(own) && letter() !== own) kept.add(own);
    own = letter() ?? null;
    if (own !== null) kept.delete(own);
    for (const value of kept) if (!inFile(value)) return `версия ${value}`;
    if (foreign !== null) {
      const taken = JSON.stringify(foreign).includes(`\\"A\\": \\"${letter()}\\"`);
      if (!all.includes(foreign)) return 'чужая';
      if (taken) foreign = null;
    }
    return null;
  };
  const check = (): string | null => {
    const what = lost();
    return what === null ? null : `цепочка ${seed}, ${what}: ${story.join(' → ')}`;
  };

  /** Окна нет. Диск ожил, поздние записи кончились — файлы те же, и мусора нет. */
  const finish = async (): Promise<string | null> => {
    const before = check();
    if (before !== null || !mute) return before;
    documents.detach(id);
    host.close(id);
    await disk.revive(mark);
    const litter = () => readdirSync(folder).filter((name) => name.endsWith('.tmp'));
    const from = performance.now();
    const passed = () => performance.now() - from;
    while (passed() < 60 || (litter().length > 0 && passed() < 3000)) await new Promise((go) => setImmediate(go));
    own = null;
    const all = files();
    for (const value of kept) {
      if (!all.some((text) => text.includes(`"A": "${value}"`))) return `цепочка ${seed}, поздно ${value}: ${story.join(' → ')}`;
    }
    const left = litter();
    return left.length === 0 ? null : `цепочка ${seed}, мусор ${left}: ${story.join(' → ')}`;
  };

  for (let step = 0; step < STEPS; step += 1) {
    const act = rnd(mute ? 11 : 9);
    if (act >= 9) {
      if (disk.mute(mark)) {
        note('диск ожил');
        // Молчал не меньше срока: короткая заминка между сверкой и заменой — известное ограничение
        if (hung()) clock.tick(SILENCE);
        await disk.revive(mark);
      } else {
        const after = rnd(45);
        note(`диск замолчит через ${after}`);
        disk.hang(mark, after);
      }
    } else if (act <= 2) {
      count += 1;
      own = `3.${count}1`;
      note(`правка ${own}`);
      session.run({ t: 'letters.set', letter: 'A', text: own });
    } else if (act === 3) alien();
    else if (act <= 5) {
      note('секунда');
      clock.tick(rnd(4) === 0 ? AUTOSAVE.retry : AUTOSAVE.edit);
      await calm();
    } else if (act === 6) {
      note('Ctrl+S');
      await drive(documents.run(id, { t: 'file.save' }));
    } else if (act === 7) {
      const t = (['file.saveAs', 'file.new', 'file.open'] as const)[rnd(3)] ?? 'file.saveAs';
      note(t);
      await drive(documents.run(id, t === 'file.open' ? { t, window: 'same' } : { t }));
    } else {
      note('закрытие');
      const left = await drive(documents.leave(id));
      if (left !== null) {
        // Окна больше нет: своя версия обязана быть в файлах
        if (edited(own)) kept.add(own);
        own = null;
        return finish();
      }
    }
    await calm();
    const what = check();
    if (what !== null) return what;
  }
  // Любая цепочка кончается закрытием
  for (let i = 0; i < 50; i += 1) {
    if ((await drive(documents.leave(id))) === null) continue;
    if (edited(own)) kept.add(own);
    own = null;
    break;
  }
  return finish();
}

/** Два окна одной программы: один файл не достаётся обоим, как его ни назови. */
async function pair(seed: number, folder: string, spell: Spell): Promise<string | null> {
  const rnd = random(seed + 1_000_000);
  const any = (name: string) => spell(rnd, seed, name);
  const story: string[] = [];
  const pick = () => {
    const path = any(['a.json', 'b.json', 'в.json', 'Вариант 1.json', 'Вариант 2.json'][rnd(5)] ?? 'a.json');
    story.push(path.slice(-40));
    return Promise.resolve(path);
  };
  const host = new SessionHost(core);
  const screen = {
    pickOpen: pick,
    pickSave: pick,
    ask: (_: number, reason: { msg?: string }) =>
      Promise.resolve(reason.msg === 'MSG-062' ? 'dlg.dontSave' : reason.msg === 'MSG-068' ? 'dlg.replace' : null),
    notify: () => undefined,
    open: () => undefined,
    activate: () => undefined,
    words: () => new Dictionary('ru'),
    caught: (error: unknown) => {
      throw error;
    },
    log: () => undefined,
  };
  const documents = new Documents(host, core, new FakeClock(), screen as never, dirname(any('x')));
  const windows = [host.open(), host.open()] as Session[];
  for (const { id } of windows) documents.attach(id);
  for (const name of ['a.json', 'b.json']) writeFileSync(join(folder, name), base);
  const act = async ({ id }: Session) => {
    const t = (['file.open', 'file.saveAs', 'file.new', 'file.save'] as const)[rnd(4)] ?? 'file.save';
    story.push(`окно ${id} ${t}`);
    host.run(id, { t: 'letters.set', letter: 'A', text: `3.${story.length}` });
    await documents.run(id, t === 'file.open' ? { t, window: 'same' } : { t });
  };
  for (let step = 0; step < STEPS; step += 1) {
    // Оба сразу: пока одно окно спрашивает диск, другое не ждёт
    await Promise.all(windows.map(act));
    const [a, b] = windows.map((w) => w.snapshot.file.path);
    if (a === undefined || b === undefined) continue;
    const id = (path: string) => (existsSync(path) ? statSync(path, { bigint: true }).ino : null);
    const twins = a === b || (id(a) === null ? await documents.ownerOf(a, 1) : id(a) === id(b) ? 2 : 1) !== 1;
    if (twins) return `пара ${seed}: ${a} и ${b}: ${story.join(' → ')}`;
  }
  return null;
}

it(`${CHAINS} случайных цепочек: ни одна версия не теряется, файл не достаётся двум окнам`, async () => {
  const root = mkdtempSync(join(tmpdir(), 'tay4-chains-'));
  const spell = speller(root);
  const seen = new Map<string, number>();
  const failed: string[] = [];
  let next = 1;
  const worker = async () => {
    while (next <= CHAINS) {
      const seed = next++;
      const folder = join(root, folderOf(seed));
      mkdirSync(folder);
      const what = await chain(seed, folder, spell, seen, false);
      if (what !== null) failed.push(what);
      // Те же цепочки, но диск замолкает и оживает. Они медленнее, поэтому каждая десятая
      if (seed % 10 === 1 || SILENT) {
        rmSync(folder, { recursive: true, force: true });
        mkdirSync(folder);
        const silent = await chain(seed, folder, spell, seen, true).catch((error: unknown) => String(error));
        if (silent !== null) failed.push(silent);
      }
      // Пара окон медленнее, а случаев у неё меньше: хватает каждой третьей
      if (seed % 3 === 0) {
        rmSync(folder, { recursive: true, force: true });
        mkdirSync(folder);
        const both = await pair(seed, folder, spell);
        if (both !== null) failed.push(both);
      }
      rmSync(folder, { recursive: true, force: true });
      rmSync(join(root, `ж${seed}ж`), { recursive: true, force: true });
    }
  };
  try {
    await Promise.all(Array.from({ length: 12 }, worker));
  } finally {
    rmSync(`${root}-ссылка`, { recursive: true, force: true });
    rmSync(root, { recursive: true, force: true });
  }
  if (process.env.TAY4_CHAINS) console.log(seen);
  expect(failed.slice(0, 3)).toEqual([]);
  expect(seen.get('правка') ?? 0).toBeGreaterThan(CHAINS);
}, (SILENT ? 2000 : 200) * CHAINS + 60_000);
