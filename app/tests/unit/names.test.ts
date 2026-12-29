// Один ли файл за двумя путями, когда диск молчит, отвечает поздно или не знает
// номеров. Часы подставные, умерший диск — вызовы, которые не кончаются.
import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { Key } from '../../i18n';
import { Dictionary } from '../../i18n';
import type { FileCommand, Session } from '../../session';
import { SessionHost } from '../../session';
import { Documents } from '../../shell/documents';
import type { Place } from '../../shell/names';
import { LIMIT, Names, locate, samePlace } from '../../shell/names';
import { EXAMPLES } from './schemas';
import { FakeClock } from './tools';
import { loadWasm } from './wasm';

/** Папка «СЕТЬ»: умерла ли, свой ли у неё том, есть ли номера файлов. */
const net = vi.hoisted(() => ({ dead: false, ownVolume: false, numbers: true, calls: 0 }));
vi.mock('node:fs/promises', async (load) => {
  const fs = await load<typeof import('node:fs/promises')>();
  const guard = <A extends unknown[], R>(work: (...args: A) => Promise<R>) =>
    (...args: A): Promise<R> => {
      if (!net.dead || !String(args[0]).includes('СЕТЬ')) return work(...args);
      net.calls += 1;
      return new Promise(() => undefined);
    };
  const stat = async (path: string, options?: { bigint: true }) => {
    const found = await fs.stat(path, options as { bigint: true });
    if (options && String(path).includes('СЕТЬ')) {
      if (net.ownVolume) found.dev += 1n;
      if (!net.numbers) found.ino = 0n;
    }
    return found;
  };
  return { ...fs, stat: guard(stat), realpath: guard(fs.realpath), open: guard(fs.open), access: guard(fs.access) };
});

const core = loadWasm();
const example = (name: string) => Buffer.from(EXAMPLES.get(name) ?? []).toString('utf8');
let root: string;
const at = (...names: string[]) => join(root, ...names);
beforeEach(() => {
  Object.assign(net, { dead: false, ownVolume: false, numbers: true, calls: 0 });
  root = mkdtempSync(join(tmpdir(), 'tay4-names-'));
  for (const name of ['СЕТЬ', 'свой']) mkdirSync(at(name));
});
afterEach(() => {
  net.dead = false;
  rmSync(root, { recursive: true, force: true });
});

const place = (path: string, folder: string | null = '1:1', volume: bigint | null = 1n): Place => ({ path, volume, folder });
/** Дать отработать всему, что уже готово. */
const breathe = async () => {
  for (let i = 0; i < 5; i += 1) await new Promise((done) => setImmediate(done));
};

describe('место файла', () => {
  it('диск не сообщает номеров (ino = 0): папка не опознана, сравниваются пути', async () => {
    net.numbers = false;
    const [a, b] = [await locate(at('СЕТЬ', 'a.json')), await locate(at('СЕТЬ', 'b.json'))];
    expect([a.folder, b.folder]).toEqual([null, null]);
    expect(a.volume).not.toBeNull();
    expect(await samePlace(a, b)).toBe(false);
    expect(await samePlace(a, { ...a, path: a.path.toUpperCase() })).toBe(true);
    // Другая папка того же диска: нулевой номер у обеих, а файлы разные
    mkdirSync(at('СЕТЬ', 'ещё'));
    expect(await samePlace(a, await locate(at('СЕТЬ', 'ещё', 'a.json')))).toBe(false);
  });

  it('папка недоступна: пути, разные только регистром или записью букв, — один файл', async () => {
    const gone = await locate(at('нет такой', 'Ёлка.json'));
    expect([gone.volume, gone.folder]).toEqual([null, null]);
    expect(await samePlace(gone, place(at('НЕТ ТАКОЙ', 'ёлка.json'.normalize('NFD'))))).toBe(true);
    expect(await samePlace(gone, place(at('свой', 'Ёлка.json')))).toBe(false);
  });

  it('буквы записаны по-разному (NFC и NFD): решает номер файла, а без файлов — имя', async () => {
    const [NFC, NFD] = ['Ёлка.json'.normalize('NFC'), 'Ёлка.json'.normalize('NFD')];
    const [a, b] = [place(`/п/${NFC}`), place(`/п/${NFD}`)];
    expect(a.path).not.toBe(b.path);
    expect(await samePlace(a, b, () => Promise.resolve(null))).toBe(true);
    expect(await samePlace(a, b, () => Promise.resolve('1:7'))).toBe(true);
    expect(await samePlace(a, b, (path) => Promise.resolve(path.endsWith(NFC) ? '1:7' : '1:8'))).toBe(false);
    // Диск замолчал посреди вопроса: лишний отказ безопасен
    expect(await samePlace(a, b, (path) => Promise.resolve(path.endsWith(NFC) ? '1:7' : undefined))).toBe(true);
    // Другие имена и другие папки диск не спрашивают
    const never = () => Promise.reject(new Error('спрашивать незачем'));
    expect(await samePlace(a, place('/п/Ель.json'), never)).toBe(false);
    expect(await samePlace(a, { ...b, folder: '1:2' }, never)).toBe(false);
  });
});

describe('диск не отвечает', () => {
  /** Диск, которым управляет проверка: ответы — вручную. */
  function disk() {
    const clock = new FakeClock();
    const places = new Map<string, Place>();
    const silent = new Set<string>();
    const waiting = new Map<string, (place: Place) => void>();
    const asked: string[] = [];
    const names = new Names(clock, (path) => {
      asked.push(path);
      if (silent.has(path)) return new Promise((done) => waiting.set(path, done));
      return Promise.resolve(places.get(path) ?? place(path));
    });
    /** Ответ и сколько срока он стоил, мс. */
    const owners = async (path: string, ...held: string[]) => {
      const from = clock.now();
      let answer: number[] | undefined;
      void names.owners(path, held.map((name, i) => [name, i + 1] as const)).then((ids) => (answer = ids));
      await breathe();
      while (answer === undefined && clock.now() - from < 10 * LIMIT) {
        clock.tick(LIMIT / 2);
        await breathe();
      }
      return { answer, ms: clock.now() - from };
    };
    return { clock, places, silent, waiting, asked, owners };
  }

  it('ждут не дольше срока, а повисший вопрос не повторяют и второй раз не ждут', async () => {
    const d = disk();
    for (const path of ['/с/a.json', '/с/b.json', '/с/c.json']) d.silent.add(path);
    // Три молчащих пути — один срок
    expect(await d.owners('/д/x.json', '/с/a.json', '/с/b.json', '/с/c.json')).toEqual({ answer: [], ms: LIMIT });
    expect(await d.owners('/д/y.json', '/с/a.json', '/с/b.json', '/с/c.json')).toEqual({ answer: [], ms: 0 });
    expect(d.asked.filter((path) => path.startsWith('/с/'))).toEqual(['/с/a.json', '/с/b.json', '/с/c.json']);
    expect(d.clock.pending).toBe(0);
  });

  it('место запомнено, пока диск отвечал: один файл не станет двумя, а два — одним', async () => {
    const d = disk();
    d.places.set('Z:/лаб/a.json', place('Z:/лаб/a.json', '1:5'));
    await d.owners('Z:/лаб/a.json');
    d.silent.add('Z:/лаб/a.json');
    // Другой путь к той же папке
    d.places.set('/сеть/лаб/a.json', place('/сеть/лаб/a.json', '1:5'));
    expect((await d.owners('/сеть/лаб/a.json', 'Z:/лаб/a.json')).answer).toEqual([1]);
    // То же имя в другой папке
    d.places.set('/д/a.json', place('/д/a.json', '1:6'));
    expect((await d.owners('/д/a.json', 'Z:/лаб/a.json')).answer).toEqual([]);
  });

  it('места не узнали ни разу: одинаковые имена — один файл, разные — нет', async () => {
    const d = disk();
    d.silent.add('Z:/лаб/a.json');
    expect((await d.owners('/д/A.json', 'Z:/лаб/a.json')).answer).toEqual([1]);
    expect((await d.owners('/д/b.json', 'Z:/лаб/a.json')).answer).toEqual([]);
    // Молчит диск самого файла
    d.silent.add('/м/b.json');
    expect((await d.owners('/м/b.json', '/д/b.json', '/д/c.json')).answer).toEqual([1]);
  });

  it('ответ пришёл после срока: решённое прежнее, а дальше диск спрашивают снова', async () => {
    const d = disk();
    d.silent.add('Z:/лаб/a.json');
    d.places.set('/сеть/лаб/б.json', place('/сеть/лаб/a.json', '1:5'));
    expect((await d.owners('/сеть/лаб/б.json', 'Z:/лаб/a.json')).answer).toEqual([]);
    d.waiting.get('Z:/лаб/a.json')?.(place('Z:/лаб/a.json', '1:5'));
    await breathe();
    // Снова замолчал, но место уже известно
    expect((await d.owners('/сеть/лаб/б.json', 'Z:/лаб/a.json')).answer).toEqual([1]);
    expect(d.asked.filter((path) => path.startsWith('Z:'))).toHaveLength(2);
    d.silent.clear();
    d.places.set('Z:/лаб/a.json', place('Z:/лаб/a.json', '1:5'));
    d.waiting.get('Z:/лаб/a.json')?.(place('Z:/лаб/a.json', '1:5'));
    await breathe();
    expect(await d.owners('/сеть/лаб/б.json', 'Z:/лаб/a.json')).toEqual({ answer: [1], ms: 0 });
  });

  it('папка пропала (отключили букву диска): файл узнаётся под другим путём', async () => {
    const d = disk();
    d.places.set('Z:/a.json', place('Z:/a.json', '1:5'));
    await d.owners('Z:/a.json');
    d.places.set('Z:/a.json', place('Z:/a.json', null, null));
    d.places.set('/с/a.json', place('/с/a.json', '1:5'));
    expect(await d.owners('/с/a.json', 'Z:/a.json')).toEqual({ answer: [1], ms: 0 });
    d.silent.add('Z:/a.json');
    expect((await d.owners('/с/a.json', 'Z:/a.json')).answer).toEqual([1]);
  });

  it('другой том не спрашивают вовсе, даже живой', async () => {
    const d = disk();
    d.places.set('Z:/a.json', place('Z:/a.json', '2:5', 2n));
    await d.owners('Z:/a.json');
    expect(await d.owners('/д/a.json', 'Z:/a.json')).toEqual({ answer: [], ms: 0 });
    expect(d.asked).toEqual(['Z:/a.json', '/д/a.json']);
  });
});

/** Программа с двумя окнами: первое открыло файл в папке «СЕТЬ». */
async function windows() {
  const clock = new FakeClock();
  const host = new SessionHost(core);
  const picks: string[] = [];
  const answers: Key[] = [];
  const asked: string[] = [];
  const activated: number[] = [];
  const screen = {
    pickOpen: () => Promise.resolve(picks.shift() ?? null),
    pickSave: () => Promise.resolve(picks.shift() ?? null),
    ask: (_: number, reason: { msg?: string }) => {
      asked.push(reason.msg ?? '');
      return Promise.resolve(answers.shift() ?? 'dlg.dontSave');
    },
    notify: () => undefined,
    open: () => undefined,
    activate: (id: number) => void activated.push(id),
    words: () => new Dictionary('ru'),
    caught: (error: unknown) => {
      throw error;
    },
    log: () => undefined,
  };
  const documents = new Documents(host, core, clock, screen as never, at('свой'));
  const [first, second] = [host.open(), host.open()] as [Session, Session];
  for (const { id } of [first, second]) documents.attach(id);
  writeFileSync(at('СЕТЬ', 'a.json'), example('uc-05.json'));
  writeFileSync(at('свой', 'b.json'), example('uc-01.json'));
  picks.push(at('СЕТЬ', 'a.json'));
  await documents.run(first.id, { t: 'file.open', window: 'same' });
  const edit = ({ id }: Session, text: string) => host.run(id, { t: 'letters.set', letter: 'A', text });
  /**
   * Довести дело до конца и сказать, сколько срока оно стоило. Часы сдвигаются один
   * раз и только если диск молчит: второго ожидания быть не должно.
   */
  const finish = async (start: () => Promise<unknown>) => {
    const before = net.calls;
    const work = start();
    let [done, waited] = [false, 0];
    void work.finally(() => (done = true));
    const until = performance.now() + 4000;
    while (!done && performance.now() < until) {
      await breathe();
      if (net.calls === before || waited > 0) continue;
      clock.tick(LIMIT);
      waited = LIMIT;
    }
    if (!done) throw new Error('дело зависло');
    await work;
    return waited;
  };
  const run = ({ id }: Session, command: FileCommand) => finish(() => documents.run(id, command));
  return { documents, first, second, picks, answers, asked, activated, edit, finish, run };
}

// Том у сетевого диска обычно свой: тогда его и не спрашивают. Но сетевой путь
// бывает и к своему же диску, тогда ответа ждут до срока
describe.each([
  ['свой том', true],
  ['тот же том', false],
])('диск первого окна умер, %s', (_, ownVolume) => {
  beforeEach(() => {
    net.ownVolume = ownVolume;
  });
  const cheap = (ms: number) => {
    if (ownVolume) expect([ms, net.calls]).toEqual([0, 0]);
    else expect(ms).toBe(LIMIT);
  };

  it('второе окно: «Сохранить как»', async () => {
    const p = await windows();
    p.edit(p.second, '4');
    net.dead = true;
    p.picks.push(at('свой', 'мой.json'));
    cheap(await p.run(p.second, { t: 'file.saveAs' }));
    expect(readFileSync(at('свой', 'мой.json'), 'utf8')).toContain('"A": "4"');
    // Второе сохранение срока уже не ждёт
    p.picks.push(at('свой', 'ещё.json'));
    expect(await p.run(p.second, { t: 'file.saveAs' })).toBe(0);
    expect(p.second.snapshot.file.name).toBe('ещё.json');
  });

  it('второе окно: «Новый вариант»', async () => {
    const p = await windows();
    net.dead = true;
    cheap(await p.run(p.second, { t: 'file.new' }));
    expect(p.second.snapshot.file.name).toBe('Вариант 1.json');
  });

  it('второе окно: «Открыть»', async () => {
    const p = await windows();
    net.dead = true;
    p.picks.push(at('свой', 'b.json'));
    cheap(await p.run(p.second, { t: 'file.open', window: 'same' }));
    expect([p.second.snapshot.file.name, p.activated]).toEqual(['b.json', []]);
  });

  it('само окно: «Сохранить как» на живой диск', async () => {
    const p = await windows();
    net.dead = true;
    p.picks.push(at('свой', 'спас.json'));
    cheap(await p.run(p.first, { t: 'file.saveAs' }));
    expect(p.first.snapshot.file).toMatchObject({ name: 'спас.json', dirty: false });
  });

  it('второе окно закрывается насовсем: вариант спасён', async () => {
    const p = await windows();
    p.edit(p.second, '4');
    net.dead = true;
    p.answers.push('dlg.saveAs');
    p.picks.push(at('свой', 'спас.json'));
    cheap(await p.finish(() => p.documents.rescue(p.second.id)));
    expect(readFileSync(at('свой', 'спас.json'), 'utf8')).toContain('"A": "4"');
  });

  it('файл первого окна второму всё равно не отдают', async () => {
    const p = await windows();
    const own = p.first.snapshot.file.path ?? '';
    net.dead = true;
    expect(await p.documents.ownerOf(own, p.second.id)).toBe(p.first.id);
    // И другим путём: место файла помним
    const alias = own.toUpperCase();
    let owner: number | null = null;
    await p.finish(async () => (owner = await p.documents.ownerOf(alias, p.second.id)));
    expect(owner).toBe(p.first.id);
  });
});
