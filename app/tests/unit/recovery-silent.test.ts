// Черновики и последние варианты, когда диск молчит (BUG-006): ни запуск, ни окно, ни
// закрытие его не ждут, а работа за это время уже лежит на живом диске.
import { mkdirSync, mkdtempSync, readFileSync, readdirSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import type { Problem } from '../../contract';
import type { Key } from '../../i18n';
import { Dictionary } from '../../i18n';
import type { Session } from '../../session';
import { AUTOSAVE, SessionHost } from '../../session';
import { Documents } from '../../shell/documents';
import { Drafts } from '../../shell/drafts';
import { ANSWER_WAIT, accept, begin, handed } from '../../shell/instance';
import { SILENCE } from '../../shell/pulse';
import { Recent } from '../../shell/recent';
import { EXAMPLES } from './schemas';
import { disk } from './silent-disk';
import { FakeClock } from './tools';
import { loadWasm } from './wasm';

vi.mock('node:fs/promises', async (load) => (await import('./silent-disk')).wrap(await load()));

const core = loadWasm();
const NET = 'СЕТЬ';
const OWN = 'профиль';
let root: string;
beforeEach(() => {
  root = mkdtempSync(join(tmpdir(), 'tay4-recovery-silent-'));
  for (const name of [NET, OWN]) mkdirSync(join(root, name));
});
afterEach(async () => {
  for (const mark of [NET, OWN]) await disk.revive(mark);
  disk.clear();
  await breathe();
  rmSync(root, { recursive: true, force: true, maxRetries: 5 });
});

const at = (...names: string[]) => join(root, ...names);
const drafts = () => readdirSync(at(OWN)).filter((name) => name.endsWith('.json'));
const breathe = async () => {
  for (let calm = 0; calm < 20; ) {
    await new Promise((done) => setImmediate(done));
    calm = disk.busy('') > 0 ? 0 : calm + 1;
  }
};

function program() {
  const clock = new FakeClock();
  const host = new SessionHost(core);
  const answers: Key[] = [];
  const asked: Problem[] = [];
  const picks: string[] = [];
  const left = new Drafts(at(OWN), clock);
  const recent = new Recent(clock, () => undefined);
  const screen = {
    pickOpen: () => Promise.resolve(picks.shift() ?? null),
    ask: (_: number, reason: Problem) => {
      asked.push(reason);
      return Promise.resolve(answers.shift() ?? null);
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
  const documents = new Documents(host, core, clock, screen as never, at(OWN), undefined, { drafts: left, recent });
  const session = host.open() as Session;
  documents.attach(session.id);
  const edit = (a: string) => session.run({ t: 'letters.set', letter: 'A', text: a });
  const live = async (ms: number) => {
    clock.tick(ms);
    await breathe();
  };
  /** Дело кончается без единого сдвига часов. */
  const now = <T>(work: Promise<T>): Promise<T> =>
    Promise.race([work, new Promise<never>((_, fail) => setTimeout(() => fail(new Error('дело зависло')), 3000))]);
  return { clock, documents, session, answers, asked, picks, left, recent, edit, live, now };
}

it('файл на молчащем диске: работа в черновике за две секунды, а не за десять; диск ожил — черновик ушёл', async () => {
  writeFileSync(at(NET, 'a.json'), EXAMPLES.get('uc-05.json') ?? '');
  const p = program();
  p.picks.push(at(NET, 'a.json'));
  await p.documents.run(p.session.id, { t: 'file.open', window: 'same' });
  disk.hang(NET);
  p.edit('3.5');
  await p.live(AUTOSAVE.edit);
  expect(disk.stuck(NET)).toHaveLength(1);
  await p.live(AUTOSAVE.edit);
  expect(p.session.snapshot.file.problem).toBeUndefined();
  expect(drafts()).toEqual([expect.stringMatching(/^a\.json\./)]);
  expect(readFileSync(at(OWN, drafts()[0] ?? ''), 'utf8')).toContain('"A": "3.5"');
  // Правки, пока диск молчит, — тоже там
  await p.live(SILENCE);
  p.edit('3.6');
  await p.live(AUTOSAVE.edit);
  expect(readFileSync(at(OWN, drafts()[0] ?? ''), 'utf8')).toContain('"A": "3.6"');
  await disk.revive(NET);
  await breathe();
  // Дописалась прежняя правка, а новая пока только в черновике: он остаётся
  expect(readFileSync(at(NET, 'a.json'), 'utf8')).toContain('"A": "3.5"');
  expect(drafts()).toHaveLength(1);
  await p.live(AUTOSAVE.edit);
  await breathe();
  expect(readFileSync(at(NET, 'a.json'), 'utf8')).toContain('"A": "3.6"');
  expect(drafts()).toEqual([]);
});

it('молчит папка черновиков: окно работает, вопрос и закрытие её не ждут', async () => {
  disk.hang(OWN);
  const p = program();
  p.edit('3.5');
  await p.live(AUTOSAVE.edit);
  expect(disk.stuck(OWN)).toHaveLength(1);
  p.answers.push('dlg.dontSave');
  expect(await p.now(p.documents.leave(p.session.id))).not.toBeNull();
  p.documents.detach(p.session.id);
  // Диск ожил после закрытия: ненужный черновик на нём не появится
  await disk.revive(OWN);
  await breathe();
  expect(readdirSync(at(OWN))).toEqual([]);
});

it('черновики прошлых запусков не прочитать: отказ через срок, работе это не мешает', async () => {
  disk.hang(OWN);
  const p = program();
  const found = p.left.find().then(
    () => 'нашли',
    (error: unknown) => (error as { reason?: string }).reason,
  );
  await breathe();
  p.edit('1');
  expect(p.session.snapshot.variant.letters.A).toBe('1');
  await p.live(SILENCE);
  expect(await p.now(found)).toBe('disk_silent');
});

it('последние варианты на молчащем диске: занят один поток, причина — в списке, остальное открывается', async () => {
  const p = program();
  writeFileSync(at(OWN, 'b.json'), EXAMPLES.get('uc-05.json') ?? '');
  p.recent.load([1, 2, 3].map((n) => at(NET, `${n}.json`)));
  disk.hang(NET);
  void p.recent.checkAll();
  await breathe();
  expect(disk.stuck(NET)).toHaveLength(1);
  p.picks.push(at(OWN, 'b.json'));
  await p.now(p.documents.run(p.session.id, { t: 'file.open', window: 'same' }));
  expect(p.session.snapshot.file.name).toBe('b.json');
  await p.live(SILENCE);
  expect(p.recent.list.map(({ name, problem }) => [name, problem?.reason])).toEqual([
    ['b.json', undefined], ['1.json', 'disk_silent'], ['2.json', undefined], ['3.json', undefined],
  ]);
});

it('присмотр за черновиком: диск молчит — это не «черновика нет», второй записи не будет', async () => {
  const p = program();
  p.edit('3.5');
  await p.live(AUTOSAVE.edit);
  expect(drafts()).toHaveLength(1);
  disk.hang(OWN);
  await p.live(30_000);
  await p.live(SILENCE);
  await p.live(AUTOSAVE.edit);
  expect(disk.stuck(OWN)).toEqual(['stat']);
});

const ID = '0123456789abcdef';

it('служебная папка молчит: второй запуск ждёт обычный срок и открывается сам, первый её не ждёт (R-6.1-11)', async () => {
  const clock = new FakeClock();
  disk.hang(NET);
  const waiting = handed(at(NET), ID, clock);
  const told = begin(at(NET), clock);
  await breathe();
  clock.tick(SILENCE);
  expect(await waiting).toBe(false);
  await told;
});

it('закрытие отклика повисло: вторая его видит и заканчивается, а первая открывает файл (R-6.1-12)', async () => {
  const clock = new FakeClock();
  disk.hold(NET, 'close');
  const first = accept(at(NET), ID, clock);
  await breathe();
  expect(disk.stuck(NET)).toEqual(['close']);
  const second = handed(at(NET), ID, new FakeClock());
  expect(await second).toBe(true);
  clock.tick(SILENCE);
  await breathe();
  expect(await first).toBe(true);
});

it('создать отклик не дал диск, а вторая уже отказалась ждать: файл открывает одна она', async () => {
  const clock = new FakeClock();
  disk.hold(NET, 'open');
  const first = accept(at(NET), ID, clock);
  await breathe();
  let now = 0;
  expect(await handed(at(NET), ID, new FakeClock(), () => (now += ANSWER_WAIT))).toBe(false);
  clock.tick(SILENCE);
  expect(await first).toBe(false);
});
