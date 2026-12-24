// Случайные цепочки вокруг одного файла. Каждая своя правка и каждая чужая
// версия, которую заменила программа, — либо в файле, либо рядом, либо
// пользователь сам от неё отказался. Файл, который окно только прочитало, своей
// правкой не считается: его сменила чужая программа, окну терять нечего.
import { existsSync, mkdirSync, mkdtempSync, readFileSync, readdirSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { expect, it } from 'vitest';
import type { Key } from '../../i18n';
import { Dictionary, entry } from '../../i18n';
import type { Session } from '../../session';
import { AUTOSAVE, SessionHost } from '../../session';
import { Documents } from '../../shell/documents';
import { EXAMPLES } from './schemas';
import { FakeClock } from './tools';
import { loadWasm } from './wasm';

const core = loadWasm();
/** Долгий прогон: TAY4_CHAINS=20000. */
const CHAINS = Number(process.env.TAY4_CHAINS ?? 600);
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

/** Прогнать цепочку. Возвращает, что потеряно; `null` — ничего. */
async function chain(seed: number, folder: string, seen: Map<string, number>): Promise<string | null> {
  const rnd = random(seed);
  const at = (name: string) => join(folder, name);
  const files = () => readdirSync(folder).map((name) => readFileSync(at(name), 'utf8'));
  const story: string[] = [];
  const note = (what: string) => {
    story.push(what);
    const kind = what.replace(/[\d.]+/g, '').trim();
    seen.set(kind, (seen.get(kind) ?? 0) + 1);
  };

  const clock = new FakeClock();
  const host = new SessionHost(core, (path) => path.toLowerCase());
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
    pickOpen: () => Promise.resolve(rnd(4) === 0 ? null : at(rnd(2) === 0 ? 'b.json' : 'a.json')),
    pickSave: () => {
      const picked = [null, current, at(`н${(count += 1)}.json`)][rnd(3)] ?? null;
      note(picked === null ? 'диалог закрыт' : picked === current ? 'под тем же именем' : 'под новым именем');
      return Promise.resolve(picked);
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
  await documents.openPath(id, at('a.json'), 'same');
  own = letter() ?? null;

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

  for (let step = 0; step < STEPS; step += 1) {
    const act = rnd(9);
    if (act <= 2) {
      count += 1;
      own = `3.${count}1`;
      note(`правка ${own}`);
      session.run({ t: 'letters.set', letter: 'A', text: own });
    } else if (act === 3) alien();
    else if (act <= 5) {
      note('секунда');
      clock.tick(rnd(4) === 0 ? AUTOSAVE.retry : AUTOSAVE.edit);
      await documents.idle(id);
    } else if (act === 6) {
      note('Ctrl+S');
      await documents.run(id, { t: 'file.save' });
    } else if (act === 7) {
      const t = (['file.saveAs', 'file.new', 'file.open'] as const)[rnd(3)] ?? 'file.saveAs';
      note(t);
      await documents.run(id, t === 'file.open' ? { t, window: 'same' } : { t });
    } else {
      note('закрытие');
      const left = await documents.leave(id);
      if (left !== null) {
        // Окна больше нет: своя версия обязана быть в файлах
        if (edited(own)) kept.add(own);
        own = null;
        return check();
      }
    }
    await documents.idle(id);
    const what = check();
    if (what !== null) return what;
  }
  // Любая цепочка кончается закрытием
  for (let i = 0; i < 50; i += 1) {
    if ((await documents.leave(id)) === null) continue;
    if (edited(own)) kept.add(own);
    own = null;
    break;
  }
  return check();
}

it(`${CHAINS} случайных цепочек: ни одна версия не теряется`, async () => {
  const root = mkdtempSync(join(tmpdir(), 'tay4-chains-'));
  const seen = new Map<string, number>();
  const failed: string[] = [];
  let next = 1;
  const worker = async () => {
    while (next <= CHAINS) {
      const seed = next++;
      const folder = join(root, String(seed));
      mkdirSync(folder);
      const what = await chain(seed, folder, seen);
      if (what !== null) failed.push(what);
      rmSync(folder, { recursive: true, force: true });
    }
  };
  try {
    await Promise.all(Array.from({ length: 12 }, worker));
  } finally {
    rmSync(root, { recursive: true, force: true });
  }
  if (process.env.TAY4_CHAINS) console.log(seen);
  expect(failed.slice(0, 3)).toEqual([]);
  expect(seen.get('правка') ?? 0).toBeGreaterThan(CHAINS);
}, 100 * CHAINS + 60_000);
