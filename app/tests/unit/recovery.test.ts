// Снимки в файле, черновики, последние варианты и отметка запуска: настоящий диск, своя
// временная папка (ADR-0005, разделы 3 и 5; variant-v3, разделы 3.1 и 6; IMP-008).
import { chmodSync, existsSync, mkdirSync, mkdtempSync, readFileSync, readdirSync, realpathSync, rmSync, symlinkSync, unlinkSync, utimesSync, writeFileSync } from 'node:fs';
import { rename } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { Problem } from '../../contract';
import type { Key } from '../../i18n';
import { Dictionary } from '../../i18n';
import type { ExampleId, FileCommand, Session } from '../../session';
import { AUTOSAVE, DEFAULT_PARAMS, EXAMPLE_IDS, SessionHost, parseCommand } from '../../session';
import type { Notice } from '../../shell/bridge';
import type { Hooks } from '../../shell/disk';
import { Documents } from '../../shell/documents';
import { Drafts } from '../../shell/drafts';
import { EXAMPLE_FILES } from '../../shell/examples';
import { ANSWER_WAIT, START_WAIT, accept, begin, begun, filesFrom, handed, isPrivate, lockFree, parseVisit, settle } from '../../shell/instance';
import { Mark } from '../../shell/mark';
import { RECENT_LIMIT, Recent } from '../../shell/recent';
import { decimalOf } from '../../shell/region';
import { EXAMPLES } from './schemas';
import { FakeClock } from './tools';
import { loadWasm } from './wasm';

vi.setConfig({ testTimeout: 30_000 });

const core = loadWasm();
let root: string;
beforeEach(() => {
  // На GitHub TEMP в Windows записан коротким именем (RUNNER~1), а программа отдаёт полное
  root = join(realpathSync.native(mkdtempSync(join(tmpdir(), 'tay4-recovery-'))), 'Студент ТАУ');
  mkdirSync(join(root, 'файлы'), { recursive: true });
});
afterEach(() => {
  for (const name of readdirSync(join(root, 'файлы'))) chmodSync(join(root, 'файлы', name), 0o666);
  rmSync(join(root, '..'), { recursive: true, force: true, maxRetries: 5 });
});

const at = (name: string) => join(root, 'файлы', name);
const text = (name: string) => readFileSync(at(name), 'utf8');
const example = (name: string) => Buffer.from(EXAMPLES.get(name) ?? []);
const folder = () => join(root, 'drafts');
const files = () => (existsSync(folder()) ? readdirSync(folder()).sort() : []);
const real = () => new Promise<void>((done) => void setTimeout(done, 2));

/** Один запуск программы. Брошенный без `quit` — это авария. */
async function start(hooks?: Hooks & { killed?: Promise<void> }, trash?: (path: string) => Promise<void>, lang: 'ru' | 'en' = 'ru') {
  const clock = new FakeClock();
  const host = new SessionHost(core);
  const [asked, notices]: [Problem[], Notice[]] = [[], []];
  const [answers, picks]: [(Key | null)[], (string | null)[]] = [[], []];
  const suggested: string[] = [];
  const opened: number[] = [];
  const shown: [number, ExampleId][] = [];
  const drafts = new Drafts(folder(), clock, hooks);
  await drafts.find();
  let stored: string[] | null = null;
  const recent = new Recent(clock, (store) => {
    if (store) stored = recent.paths;
  });
  recent.load([]);
  const documents = new Documents(
    host,
    core,
    clock,
    {
      pickOpen: () => Promise.resolve(picks.shift() ?? null),
      pickSave: (_, path) => {
        suggested.push(path);
        return Promise.resolve(picks.shift() ?? null);
      },
      ask: (_, reason) => {
        asked.push(reason);
        return Promise.resolve(answers.shift() ?? null);
      },
      notify: (_, notice) => void notices.push(notice),
      open: (id) => void opened.push(id),
      activate: () => undefined,
      words: () => new Dictionary(lang),
      caught: (error) => {
        throw error;
      },
      log: () => undefined,
    },
    join(root, 'файлы'),
    hooks,
    { drafts, recent, ...(trash && { trash }), shown: (id, example) => void shown.push([id, example]) },
  );
  const session = host.open() as Session;
  documents.attach(session.id);
  const { id } = session;
  const idle = async () => {
    for (let i = 0; i < 6; i += 1) {
      for (const own of host.ids) await Promise.race([documents.idle(own), hooks?.killed ?? new Promise(() => undefined)]);
      await real();
    }
  };
  const live = async (ms: number = AUTOSAVE.edit) => {
    clock.tick(ms);
    await idle();
  };
  const run = async (command: FileCommand, own = id) => {
    const reply = await documents.run(own, command);
    await idle();
    return reply;
  };
  const open = async (name: string) => {
    picks.push(at(name));
    await run({ t: 'file.open', window: 'same' });
  };
  const edit = (a: string, own = session) => own.run({ t: 'letters.set', letter: 'A', text: a });
  const letter = (own = session) => own.snapshot.variant.letters.A;
  const close = async (own = id) => {
    const left = await documents.leave(own);
    if (left) {
      documents.detach(own);
      host.close(own);
    }
    await idle();
    return left !== null;
  };
  return { clock, host, documents, drafts, recent, session, id, asked, notices, answers, picks, suggested, opened, shown, live, run, open, edit, letter, close, idle, stored: () => stored };
}
type Program = Awaited<ReturnType<typeof start>>;
/** Открыть первый оставшийся черновик. */
const restore = async (p: Program) => p.run({ t: 'file.draft', id: p.drafts.list[0]?.id ?? '', action: 'open' });

describe('снимки в файле (IMP-008)', () => {
  const hold = (p: Program) => p.session.run({ t: 'pins.hold', resume: { from: '0', to: '10', shifts: 1, nodes: 1001 } });

  it('закрепили — через секунду в файле; открыли снова — на месте, с режимом, Паде и окном', async () => {
    writeFileSync(at('a.json'), example('uc-04.json'));
    const p = await start();
    await p.open('a.json');
    p.session.run({ t: 'params.set', patch: { pade: 2, mode: 'compat11', openBode: 'x' } });
    hold(p);
    p.session.run({ t: 'pins.family', texts: ['1', '2', '3'], range: { from: '1', to: '3', step: '1' } });
    expect(p.session.snapshot.file.dirty).toBe(true);
    await p.live();
    expect(p.session.snapshot.file).toMatchObject({ dirty: false });
    const again = await start();
    await again.open('a.json');
    const [hand, first, second] = again.session.snapshot.pins;
    expect(hand).toMatchObject({ slot: 1, group: null, resume: { shifts: 1, nodes: 1001 }, params: { pade: 2, mode: 'compat11', openBode: 'x' } });
    expect(hand?.variant.letters.A).toBe('0.1755');
    expect([first?.group?.id, first?.group?.last]).toEqual([second?.group?.id, '3']);
    expect([first?.variant.letters.A, second?.variant.letters.A, again.letter()]).toEqual(['1', '2', '3']);
    // Рабочие параметры — свои: их файл не меняет
    expect(again.session.snapshot.params.pade).toBe(4);
    expect(again.session.snapshot.file.dirty).toBe(false);
    // Без правки файл не трогается: содержимое то же
    const before = text('a.json');
    await again.run({ t: 'file.save' });
    expect(text('a.json')).toBe(before);
  });

  it('один снимок и его отмена — тоже правка файла; незнакомое поле файла в снимок не попадает', async () => {
    writeFileSync(at('a.json'), example('uc-05.json').toString('utf8').replace('"version": 3,', '"version": 3,\n  "note": 1.50E+400,'));
    const p = await start();
    await p.open('a.json');
    hold(p);
    expect(p.session.snapshot.file.dirty).toBe(true);
    await p.live();
    expect(text('a.json')).toContain('"snapshots"');
    expect(text('a.json').match(/"note": 1\.50E\+400/g)).toHaveLength(1);
    p.session.run({ t: 'history.undo' });
    await p.live();
    expect(text('a.json')).not.toContain('"snapshots"');
  });

  it('имена снимков за сеанс не повторяются, другой вариант приносит свои', async () => {
    writeFileSync(at('s.json'), example('snapshots.json'));
    writeFileSync(at('b.json'), example('uc-05.json'));
    const p = await start();
    await p.open('s.json');
    const old = p.session.snapshot.pins.map((pin) => pin.id);
    await p.open('b.json');
    expect(p.session.snapshot.pins).toEqual([]);
    await p.open('s.json');
    const now = p.session.snapshot.pins.map((pin) => pin.id);
    expect(now).toHaveLength(3);
    expect(old.filter((id) => now.includes(id))).toEqual([]);
    // Название и незнакомые поля варианта в снимок не попадают
    hold(p);
    await p.live();
    expect(text('s.json').match(/"title"/g)).toHaveLength(1);
  });

  /** Вариант в `.vrt`: пользователь согласился на потери, снимков ещё нет. */
  const old = async () => {
    const p = await start();
    writeFileSync(at('a.json'), example('uc-05.json'));
    await p.open('a.json');
    p.answers.push('dlg.save');
    p.picks.push(at('a.vrt'));
    await p.run({ t: 'file.saveAs' });
    await p.open('a.vrt');
    return p;
  };
  const said = (p: Program) => p.notices.filter(({ problem }) => problem.msg === 'MSG-059').map(({ problem }) => problem.args.items);
  const letter = (p: Program, a: string) => p.session.run({ t: 'letters.set', letter: 'A', text: a });

  it('`.vrt`: о каждом новом снимке сказано, даже если о буквах уже говорили (R-6.1-1)', async () => {
    const p = await old();
    letter(p, '1');
    await p.live();
    expect(said(p)).toEqual([expect.stringMatching(/значения букв/)]);
    hold(p);
    await p.live();
    letter(p, '2');
    await p.live();
    expect(said(p).slice(1)).toEqual(['снимки: 1']);
    hold(p);
    await p.live();
    expect(said(p).slice(1)).toEqual(['снимки: 1', 'снимки: 2']);
    expect(p.notices.at(-1)?.actions).toEqual(['file.saveAs']);
  });

  it('`.vrt` со снимками записан не целиком: вопрос при закрытии, снимки — в черновике; новый формат их хранит', async () => {
    const p = await old();
    hold(p);
    await p.live();
    expect(p.session.snapshot.file).toMatchObject({ dirty: false, partial: { reason: 'snapshots_not_kept', args: { count: 1 } } });
    expect(files()).toEqual([expect.stringMatching(/^a\.vrt\./)]);
    // Окно не отпустят и при выходе, пока не решено
    expect(p.documents.settled(p.id)).toBe(false);
    p.answers.push('dlg.cancel');
    expect(await p.close()).toBe(false);
    expect(p.asked.at(-1)).toMatchObject({ msg: 'MSG-062', reason: 'snapshots_not_kept', args: { name: 'a.vrt', count: 1 } });
    // Авария: снимок цел
    const again = await start();
    await restore(again);
    expect(again.session.snapshot.pins).toHaveLength(1);
    // «Сохранить как…» предлагает новый формат рядом, и больше спрашивать не о чем
    const q = await old();
    hold(q);
    await q.live();
    q.answers.push('dlg.saveAs');
    q.picks.push(at('b.json'));
    expect(await q.close()).toBe(true);
    expect(q.suggested.at(-1)).toBe(at('a.json'));
    expect(text('b.json')).toContain('"snapshots"');
  });

  it('`.vrt` без снимков лишних вопросов не задаёт; сняли снимок — тоже; согласились на потерю — тоже', async () => {
    const plain = await old();
    letter(plain, '3');
    expect(await plain.close()).toBe(true);
    const p = await old();
    hold(p);
    await p.live();
    p.session.run({ t: 'pins.clear' });
    await p.live();
    expect([p.session.snapshot.file.partial, files()]).toEqual([undefined, []]);
    hold(p);
    p.answers.push('dlg.save');
    p.picks.push(at('c.vrt'));
    await p.run({ t: 'file.saveAs' });
    letter(p, '4');
    await p.live();
    const before = p.asked.length;
    expect(await p.close()).toBe(true);
    expect([plain.asked.slice(1), p.asked.length]).toEqual([[], before]);
  });

  it('предел 256 КиБ: о каждом новом непоместившемся сказано, при закрытии — вопрос', async () => {
    const big = JSON.parse(example('uc-05.json').toString('utf8')) as { elements: object[] };
    const spare = { position: 'W', type: 12, selected: false, params: Array(20).fill('-1.2345678901234') };
    big.elements.push(...Array(200).fill(spare) as object[]);
    writeFileSync(at('a.json'), JSON.stringify(big));
    const p = await start();
    await p.open('a.json');
    for (const a of ['1', '2', '3']) {
      letter(p, a);
      hold(p);
      await p.live();
    }
    expect(said(p)).toEqual(['снимки, которым не хватило места: 1', 'снимки, которым не хватило места: 2']);
    p.answers.push('dlg.cancel');
    expect(await p.close()).toBe(false);
    expect(p.asked.at(-1)).toMatchObject({ msg: 'MSG-062', reason: 'snapshots_not_fit', args: { count: 2 } });
  });

  it('негодный снимок открыть файл не мешает: назван номер и место, перед записью — `.bak` (R-6.1-2)', async () => {
    const bad = example('snapshots.json').toString('utf8').replace('"pade": 2', '"pade": 12');
    writeFileSync(at('a.json'), bad);
    const p = await start();
    await p.open('a.json');
    expect([p.asked, p.letter(), p.session.snapshot.pins.length]).toEqual([[], '3', 2]);
    expect(p.notices[0]?.problem).toMatchObject({ reason: 'bad_snapshot', args: { snapshot: 1 }, at: { path: '/snapshots/0/params/pade' } });
    p.edit('5');
    await p.live();
    expect(text('a.json.bak')).toBe(bad);
    expect(text('a.json').match(/"slot"/g)).toHaveLength(2);
    // Копия одна: дальше файл читается целиком
    p.edit('6');
    await p.live();
    expect(readdirSync(at('')).filter((name) => name.includes('.bak'))).toEqual(['a.json.bak']);
  });

  it('в файле было больше предела: перед записью — `.bak`, и только раз (R-6.1-10)', async () => {
    const whole = JSON.parse(example('snapshots.json').toString('utf8')) as Record<string, unknown>;
    const before = JSON.stringify({ ...whole, note: 'y'.repeat(256 * 1024 - 100) });
    writeFileSync(at('a.json'), before);
    const p = await start();
    await p.open('a.json');
    expect(p.session.snapshot.pins).toHaveLength(3);
    p.edit('5');
    await p.live();
    p.edit('6');
    await p.live();
    expect(text('a.json')).not.toContain('"slot"');
    expect(readdirSync(at('')).filter((name) => name.includes('.bak'))).toEqual(['a.json.bak']);
    expect(text('a.json.bak')).toBe(before);
  });

  it('диапазон семейства и окно процесса проверяет сеанс: негодное не хранится и записи не мешает (R-6.1-4)', async () => {
    const p = await start();
    writeFileSync(at('a.json'), example('uc-05.json'));
    await p.open('a.json');
    const range = { from: '1', to: '2', step: '1' };
    for (const bad of [{ from: '1\u00012' }, { to: 'x' }, { step: '0' }, { step: '-1' }, { to: '' }, { step: '0.001' }]) {
      expect(p.session.run({ t: 'pins.family', texts: ['1', '2'], range: { ...range, ...bad } }), JSON.stringify(bad)).toMatchObject({ ok: false });
    }
    expect(p.session.run({ t: 'pins.hold', resume: { from: '0\t', to: '1', shifts: 0, nodes: 1 } })).toMatchObject({ ok: false });
    expect(p.session.snapshot.pins).toEqual([]);
    p.session.run({ t: 'pins.family', texts: ['0.5', '1'], range: { from: '0,5\t', to: '1', step: '0.50' } });
    expect(p.session.snapshot.pins[0]?.group?.range).toEqual({ from: '0.5', to: '1', step: '0.5' });
    // Негодное всё же попало в сеанс: система пишется без этого снимка
    const [pin] = p.session.snapshot.pins;
    p.session.load({ ...p.session.content, pins: [{ ...pin, params: { ...pin?.params, step: '0' } } as never], file: { name: 'a.json', path: at('a.json') } });
    p.edit('9');
    await p.live();
    expect(p.session.snapshot.file).toMatchObject({ dirty: false, partial: { reason: 'snapshots_not_fit' } });
    expect(text('a.json')).toContain('"A": "9"');
  });
});

describe('черновики', () => {
  it('«без имени»: через секунду работа на диске; после аварии открывается, и файл один', async () => {
    const p = await start();
    p.edit('7');
    await p.live(AUTOSAVE.edit - 1);
    expect(files()).toEqual([]);
    await p.live(1);
    expect(files()).toHaveLength(1);
    p.edit('8');
    await p.live();
    const again = await start();
    expect(again.drafts.list).toMatchObject([{ name: null }]);
    await restore(again);
    expect([again.letter(), again.session.snapshot.file, again.opened]).toEqual(['8', { name: null, dirty: true }, []]);
    // Взятый из списка ушёл, но на диске он есть всё время, и правки идут в него
    expect([again.drafts.list, files().length]).toEqual([[], 1]);
    again.edit('9');
    await again.live();
    expect(files()).toHaveLength(1);
    const third = await start();
    await restore(third);
    expect(third.letter()).toBe('9');
    // Записан под именем — черновика нет
    third.picks.push(at('мой.json'));
    await third.run({ t: 'file.saveAs' });
    expect([text('мой.json').includes('"A": "9"'), files()]).toEqual([true, []]);
  });

  it('оставшиеся открываются в своих окнах, если в этом уже работают', async () => {
    const p = await start();
    p.edit('7');
    await p.live();
    const again = await start();
    again.edit('1');
    await restore(again);
    expect(again.letter()).toBe('1');
    const other = again.host.get(again.opened[0] ?? 0) as Session;
    expect([again.letter(other), other.snapshot.file.dirty]).toEqual(['7', true]);
    // Закрыть его — вопрос; отказ черновик убирает, а «Отмена» — нет
    again.answers.push('dlg.cancel');
    expect(await again.close(other.id)).toBe(false);
    expect(files()).toHaveLength(1);
    again.answers.push('dlg.dontSave');
    expect(await again.close(other.id)).toBe(true);
    expect(files()).toEqual([]);
  });

  it('окно закрылось без согласия расстаться — черновик остаётся', async () => {
    const p = await start();
    p.edit('7');
    await p.live();
    p.documents.detach(p.id);
    await p.idle();
    expect(files()).toHaveLength(1);
  });

  it('черновик ещё живой программы взяли: она пишет новый, а не поверх взятого', async () => {
    const p = await start();
    p.edit('7');
    await p.live();
    const other = await start();
    await restore(other);
    p.edit('8');
    await p.live();
    expect(files()).toHaveLength(2);
    other.edit('9');
    await other.live();
    const found = files().map((name) => /"A": "(\d)"/.exec(readFileSync(join(folder(), name), 'utf8'))?.[1]);
    expect(found.sort()).toEqual(['8', '9']);
  });

  it('файл не принимает правку: она в черновике с именем файла, пока не запишется', async () => {
    writeFileSync(at('ЛР.json'), example('uc-05.json'));
    const p = await start();
    await p.open('ЛР.json');
    p.edit('2');
    await p.live();
    expect(files()).toEqual([]);
    chmodSync(at('ЛР.json'), 0o444);
    p.edit('3');
    await p.live();
    expect(files()).toEqual([expect.stringMatching(/^ЛР\.json\.[0-9a-f]{16}\.json$/)]);
    const mine = () => readFileSync(join(folder(), files()[0] ?? ''), 'utf8');
    expect(mine()).toContain('"A": "3"');
    // До повтора записи в файл — 30 с, а черновик ждёт секунду
    p.edit('4');
    await p.live();
    expect(mine()).toContain('"A": "4"');
    expect((await start()).drafts.list).toMatchObject([{ name: 'ЛР.json' }]);
    chmodSync(at('ЛР.json'), 0o666);
    await p.live(AUTOSAVE.retry);
    expect([text('ЛР.json').includes('"A": "4"'), files()]).toEqual([true, []]);
  });

  it('файл изменила другая программа: своё — в черновике, чужое цело', async () => {
    writeFileSync(at('a.json'), example('uc-05.json'));
    const p = await start();
    await p.open('a.json');
    p.edit('2');
    await p.live();
    writeFileSync(at('a.json'), example('uc-06.json'));
    p.edit('3');
    await p.live();
    p.edit('4');
    await p.live();
    expect(text('a.json')).toBe(example('uc-06.json').toString('utf8'));
    const again = await start();
    await restore(again);
    expect(again.letter()).toBe('4');
  });

  it('черновик не пишется: сказано один раз, работа в окне; снова пишется — пишется', async () => {
    writeFileSync(folder(), 'не папка');
    const p = await start().catch(() => null);
    expect(p).toBeNull();
    unlinkSync(folder());
    const live = await start();
    writeFileSync(folder(), 'не папка');
    live.edit('7');
    await live.live();
    live.edit('8');
    await live.live(AUTOSAVE.retry);
    expect(live.notices.map(({ problem }) => problem.reason)).toEqual(['draft_not_kept']);
    unlinkSync(folder());
    await live.live(AUTOSAVE.retry);
    expect(files()).toHaveLength(1);
  });

  it('негодный черновик остаётся в папке и в списке; «Удалить» убирает; чужие файлы не трогаются', async () => {
    mkdirSync(folder());
    writeFileSync(join(folder(), 'a.vrt.0123456789abcdef.json'), '{"format":');
    writeFileSync(join(folder(), 'заметки.txt'), 'x');
    writeFileSync(join(folder(), 'b.json'), 'x');
    const stale = join(folder(), '0123456789abcdef.json.00000000000000aa.tmp');
    writeFileSync(stale, 'x');
    utimesSync(stale, 1000, 1000);
    const p = await start();
    expect(existsSync(stale)).toBe(false);
    expect(p.drafts.list).toMatchObject([{ id: '0123456789abcdef', name: 'a.vrt' }]);
    await restore(p);
    expect(p.asked[0]).toMatchObject({ msg: 'MSG-027', reason: 'not_json', args: { name: 'a.vrt' } });
    expect(p.drafts.list).toHaveLength(1);
    // Имя из окна — не путь
    await p.run({ t: 'file.draft', id: '../файлы/a', action: 'remove' });
    p.answers.push('start.removeDraft');
    await p.run({ t: 'file.draft', id: '0123456789abcdef', action: 'remove' });
    expect([p.drafts.list, files()]).toEqual([[], ['b.json', 'заметки.txt']]);
  });

  it('«Удалить» — в корзину; корзины нет — вопрос, и без согласия черновик цел (R-6.1-3)', async () => {
    const make = async () => {
      const p = await start();
      p.edit('7');
      await p.live();
    };
    await make();
    const bin: string[] = [];
    const p = await start(undefined, async (path) => {
      bin.push(path);
      await rename(path, at('из корзины.json'));
    });
    const remove = (q: Program) => q.run({ t: 'file.draft', id: q.drafts.list[0]?.id ?? '', action: 'remove' });
    await remove(p);
    expect([bin.length, p.asked, p.drafts.list, files()]).toEqual([1, [], [], []]);
    expect(text('из корзины.json')).toContain('"A": "7"');
    await make();
    const q = await start(undefined, () => Promise.reject(new Error('Failed to move item to trash')));
    q.answers.push('dlg.cancel');
    await remove(q);
    expect([q.asked.map(({ msg }) => msg), q.drafts.list.length, files().length]).toEqual([['MSG-074'], 1, 1]);
    q.answers.push('start.removeDraft');
    await remove(q);
    expect([q.drafts.list, files()]).toEqual([[], []]);
    // Файла уже нет: спрашивать не о чем
    await make();
    const r = await start(undefined, () => Promise.reject(new Error('Failed to move item to trash')));
    unlinkSync(join(folder(), files()[0] ?? ''));
    await remove(r);
    expect([r.asked, r.drafts.list]).toEqual([[], []]);
  });

  it('живой черновик убрали извне: через полминуты он снова на диске (R-6.1-6)', async () => {
    const p = await start();
    p.edit('7');
    await p.live();
    // Проверка — не одна: полминуты он был на месте
    await p.live(30_000);
    await p.live(0);
    unlinkSync(join(folder(), files()[0] ?? ''));
    await p.live(30_000);
    await p.live(0);
    expect(files()).toHaveLength(1);
    // И у взятого — тоже, пока его не сохранят
    const q = await start();
    await restore(q);
    unlinkSync(join(folder(), files()[0] ?? ''));
    await q.live(30_000);
    await q.live(0);
    expect(files()).toHaveLength(1);
    q.picks.push(at('b.json'));
    await q.run({ t: 'file.saveAs' });
    await q.live(60_000);
    expect(files()).toEqual([]);
  });

  it('черновик, открытый в своём окне, тоже под присмотром', async () => {
    const p = await start();
    p.edit('7');
    await p.live();
    const q = await start();
    q.edit('1');
    await restore(q);
    expect(q.opened).toHaveLength(1);
    await q.live();
    const lost = files().find((name) => readFileSync(join(folder(), name), 'utf8').includes('"A": "7"'));
    unlinkSync(join(folder(), lost ?? ''));
    await q.live(30_000);
    await q.live(0);
    expect(files().map((name) => /"A": "(\d)"/.exec(readFileSync(join(folder(), name), 'utf8'))?.[1]).sort()).toEqual(['1', '7']);
  });

  it('имя исходного файла длинное — черновик всё равно пишется', async () => {
    // В Linux имя — не длиннее 255 байт, в Windows и macOS — 255 знаков
    const name = `${'Ж'.repeat(process.platform === 'linux' ? 124 : 200)}.json`;
    writeFileSync(at(name), example('uc-05.json'));
    const p = await start();
    await p.open(name);
    chmodSync(at(name), 0o444);
    p.edit('3');
    await p.live();
    expect(files()).toHaveLength(1);
    expect((await start()).drafts.list[0]?.name).toMatch(/^Ж{50,}…$/);
  });
});

describe('компьютер выключают', () => {
  it('всё незаписанное — сразу: «без имени» и правка моложе секунды; файл догоняет, и черновик уходит', async () => {
    writeFileSync(at('a.json'), example('uc-05.json'));
    const p = await start();
    p.edit('7');
    const file = p.host.open() as Session;
    p.documents.attach(file.id);
    p.picks.push(at('a.json'));
    await p.run({ t: 'file.open', window: 'same' }, file.id);
    p.edit('8', file);
    p.documents.saveNow();
    // Ни одного ожидания: процесс могли снять уже здесь
    const now = files().map((name) => [name.startsWith('a.json.'), readFileSync(join(folder(), name), 'utf8').match(/"A": "(\d)"/)?.[1]]);
    expect(now.sort()).toEqual([[false, '7'], [true, '8']]);
    expect(p.asked).toEqual([]);
    // Передумали выключать: правка — в своём файле, лишнего черновика нет
    await p.idle();
    expect([text('a.json').includes('"A": "8"'), files().length]).toEqual([true, 1]);
    // Второе событие без правок ничего не пишет
    const before = files();
    p.documents.saveNow();
    expect(files()).toEqual(before);
  });

  it('`.vrt` со снимками записан, а черновик ещё нет: снимки — тоже сразу', async () => {
    const hooks: Hooks = {
      write: (file, data) => file.writeFile(data),
      rename: async (from, to) => {
        if (to.includes('drafts')) await new Promise(() => undefined);
        await rename(from, to);
      },
    };
    writeFileSync(at('a.json'), example('uc-05.json'));
    const p = await start({ ...hooks, killed: Promise.resolve() });
    await p.open('a.json');
    p.answers.push('dlg.save');
    p.picks.push(at('a.vrt'));
    await p.run({ t: 'file.saveAs' });
    p.session.run({ t: 'pins.hold', resume: null });
    await p.live();
    await expect.poll(() => p.session.snapshot.file.partial?.reason).toBe('snapshots_not_kept');
    expect([p.session.snapshot.file.dirty, files().filter((name) => name.endsWith('.json'))]).toEqual([false, []]);
    p.documents.saveNow();
    const [saved] = files().filter((name) => name.endsWith('.json'));
    expect(readFileSync(join(folder(), saved ?? ''), 'utf8')).toContain('"slot"');
  });

  it('чужую версию не затирает', async () => {
    writeFileSync(at('a.json'), example('uc-05.json'));
    const p = await start();
    await p.open('a.json');
    writeFileSync(at('a.json'), example('uc-06.json'));
    p.edit('8');
    p.documents.saveNow();
    await p.idle();
    expect(text('a.json')).toBe(example('uc-06.json').toString('utf8'));
    expect(files()).toHaveLength(1);
  });

  it('обычная запись черновика ещё идёт: позже она старое поверх нового не положит', async () => {
    let let_go: () => void = () => undefined;
    let stuck = false;
    const hooks: Hooks = {
      write: (file, data) => file.writeFile(data),
      rename: async (from, to) => {
        if (stuck) await new Promise<void>((done) => (let_go = done));
        await rename(from, to);
      },
    };
    const p = await start(hooks);
    p.edit('1');
    await p.live();
    stuck = true;
    p.edit('2');
    p.clock.tick(AUTOSAVE.edit);
    while (!files().some((name) => name.endsWith('.tmp'))) await real();
    await real();
    p.edit('3');
    p.documents.saveNow();
    stuck = false;
    let_go();
    await p.idle();
    const again = await start();
    expect(again.drafts.list).toHaveLength(1);
    await restore(again);
    expect(again.letter()).toBe('3');
  });
});

describe('авария в любой миг: случайные цепочки', () => {
  /** Файлы замерших записей: у снятого процесса их закрыла бы система. */
  const held: { close(): Promise<void> }[] = [];
  afterEach(async () => {
    for (const file of held.splice(0)) await file.close();
  });

  /** Диск, который после `left` шагов замирает навсегда: процесс сняли. */
  function killed(left: number): Hooks & { dead: () => boolean; killed: Promise<void> } {
    let steps = left;
    let kill: () => void = () => undefined;
    const gone = new Promise<void>((done) => (kill = done));
    const step = async () => {
      steps -= 1;
      if (steps >= 0) return;
      kill();
      await new Promise(() => undefined);
    };
    return {
      write: async (file, data) => {
        held.push(file);
        await step();
        held.pop();
        await file.writeFile(data);
      },
      rename: async (from, to) => {
        await step();
        await rename(from, to);
      },
      dead: () => steps < 0,
      killed: gone,
    };
  }

  it('принятая правка старше срока автозаписи — в файле или в черновике', async () => {
    let state = 20261229;
    const dice = (n: number) => {
      state = (Math.imul(state, 1103515245) + 12345) >>> 0;
      return (state >>> 8) % n;
    };
    let checked = 0;
    for (let round = 0; round < 40; round += 1) {
      rmSync(folder(), { recursive: true, force: true });
      const [name, before] = [`${round}.json`, example('uc-05.json')];
      writeFileSync(at(name), before);
      const hooks = killed(1 + dice(14));
      const p = await start(hooks);
      const named = dice(2) === 0;
      if (named) await p.open(name);
      let [last, safe]: [string, string | null] = [named ? '2.037' : '', null];
      const story: string[] = [];
      for (let i = 0; i < 12 && !hooks.dead(); i += 1) {
        const act = dice(6);
        if (act < 3) {
          last = String(100 * round + i + 1);
          p.edit(last);
          story.push(`правка ${last}`);
        } else if (act === 3) {
          chmodSync(at(name), dice(2) ? 0o444 : 0o666);
          story.push('права');
        } else {
          await p.live();
          // Записи хватило шагов — правка уже принята диском
          if (!hooks.dead()) safe = last;
          story.push(`прошла секунда${hooks.dead() ? ', сняли' : ''}`);
        }
      }
      for (const file of held.splice(0)) await file.close();
      if (!safe) continue;
      checked += 1;
      // Правка новее последней принятой тоже годится: потерять нельзя только старшую
      const again = await start();
      const found = named ? [/"A": "([\d.]+)"/.exec(text(name))?.[1] ?? ''] : [];
      for (const { id } of again.drafts.list) {
        const own = JSON.parse(Buffer.from((await again.drafts.read(id)) ?? []).toString('utf8')) as { letters?: { A?: string } };
        found.push(own.letters?.A ?? '');
      }
      expect(Math.max(...found.map(Number)), `круг ${round}, ${named ? 'с файлом' : 'без имени'}: ${story.join(', ')}; найдено ${found.join(' ')}`).toBeGreaterThanOrEqual(Number(safe));
    }
    expect(checked).toBeGreaterThan(20);
  });
});

describe('последние варианты (FR-FIL-011)', () => {
  it('до восьми, новый — первым, повтор выносит наверх; список переживает запуск', async () => {
    for (let i = 1; i <= 10; i += 1) writeFileSync(at(`${i}.json`), example('uc-05.json'));
    const p = await start();
    for (let i = 1; i <= 10; i += 1) await p.open(`${i}.json`);
    await p.open('5.json');
    expect(p.recent.list.map(({ name }) => name)).toEqual(['5', '10', '9', '8', '7', '6', '4', '3'].map((n) => `${n}.json`));
    expect(p.recent.list).toHaveLength(RECENT_LIMIT);
    expect(p.stored()).toEqual(p.recent.paths);
    // Автозапись порядка не меняет, а первая запись нового файла — попадает в список
    p.edit('3');
    await p.live();
    await p.run({ t: 'file.new' });
    p.edit('4');
    await p.live();
    expect(p.recent.list.slice(0, 3).map(({ name }) => name)).toEqual(['Вариант 1.json', '5.json', '10.json']);
  });

  it('убранный из списка автозапись не возвращает; причину у вернувшегося файла снимает (R-6.1-7)', async () => {
    writeFileSync(at('a.json'), example('uc-05.json'));
    const p = await start();
    await p.open('a.json');
    unlinkSync(at('a.json'));
    await p.recent.checkAll();
    expect(p.recent.list[0]?.problem?.reason).toBe('file_not_found');
    p.edit('3');
    await p.live();
    expect(p.recent.list[0]?.problem).toBeUndefined();
    await p.run({ t: 'file.forget', id: p.recent.list[0]?.id ?? 0 });
    p.edit('4');
    await p.live();
    expect([text('a.json').includes('"A": "4"'), p.recent.list]).toEqual([true, []]);
  });

  it('пропавший файл — не ошибка: причина в списке; вернулся — открывается', async () => {
    writeFileSync(at('a.json'), example('uc-05.json'));
    writeFileSync(at('b.json'), example('uc-06.json'));
    const p = await start();
    await p.open('a.json');
    await p.open('b.json');
    unlinkSync(at('a.json'));
    await p.recent.checkAll();
    const [b, a] = p.recent.list;
    expect([b?.problem, a?.problem?.reason]).toEqual([undefined, 'file_not_found']);
    await p.run({ t: 'file.recent', id: a?.id ?? 0 });
    expect(p.asked).toEqual([]);
    expect(p.notices.at(-1)?.problem).toMatchObject({ msg: 'MSG-028', reason: 'file_not_found', args: { name: 'a.json' } });
    expect(p.session.snapshot.file.name).toBe('b.json');
    writeFileSync(at('a.json'), example('uc-05.json'));
    await p.run({ t: 'file.recent', id: a?.id ?? 0 });
    expect(p.session.snapshot.file.name).toBe('a.json');
    expect(p.recent.list.map(({ name, problem }) => [name, problem])).toEqual([['a.json', undefined], ['b.json', undefined]]);
    // Убрать запись: сам файл цел
    await p.run({ t: 'file.forget', id: p.recent.list[1]?.id ?? 0 });
    expect([p.recent.list.length, existsSync(at('b.json')), p.stored()?.length]).toEqual([1, true, 1]);
  });

  it('настройки ответили поздно: открытое до этого — первым, прежний список цел и записан', () => {
    const stored: string[][] = [];
    const recent: Recent = new Recent(new FakeClock(), (store) => store && stored.push(recent.paths));
    recent.add(at('новый.json'));
    // До чтения писать нельзя: прежний список пропал бы
    expect(stored).toEqual([]);
    recent.load([at('старый.json'), 5, '', at('новый.json'), at('старый.json')]);
    expect(stored).toEqual([[at('новый.json'), at('старый.json')]]);
    recent.load('порча');
    expect(recent.list).toHaveLength(2);
  });
});

describe('примеры моделей (FR-HLP-006)', () => {
  it('открывается «без имени» со снимками; пока не правили, вопросов и черновика нет', async () => {
    const p = await start();
    for (const id of EXAMPLE_IDS) {
      await p.run({ t: 'file.example', id });
      const { file, variant, pins } = p.session.snapshot;
      expect(file).toEqual({ name: null, dirty: false });
      const own = JSON.parse(EXAMPLE_FILES[id]) as { title: string; snapshots?: unknown[] };
      expect([variant.title, pins.length]).toEqual([own.title, own.snapshots?.length ?? 0]);
    }
    await p.live();
    expect(p.shown).toEqual(EXAMPLE_IDS.map((id) => [p.id, id]));
    expect([await p.close(), p.asked, files(), p.recent.list, p.opened]).toEqual([true, [], [], [], []]);
  });

  it('правка — в черновике; «Сохранить как» пишет свой файл, пример прежний', async () => {
    const p = await start();
    await p.run({ t: 'file.example', id: 'pi-oscillatory' });
    p.edit('3.5');
    await p.live();
    expect(files()).toHaveLength(1);
    expect(readdirSync(join(root, 'файлы'))).toEqual([]);
    // Авария: работа на месте, со снимками
    const q = await start();
    await restore(q);
    expect([q.letter(), q.session.snapshot.pins.length]).toEqual(['3.5', 2]);
    q.picks.push(at('мой.json'));
    await q.run({ t: 'file.save' });
    expect(q.suggested).toEqual([join(root, 'файлы', 'ПИ-регулятор и колебательный объект.json')]);
    expect(JSON.parse(text('мой.json'))).toMatchObject({ letters: { A: '3.5' }, snapshots: [{ slot: 1 }, { slot: 2 }] });
    expect([q.session.snapshot.file.name, files()]).toEqual(['мой.json', []]);
    // Дальше автозапись идёт в этот файл, а пример открывается прежним
    q.edit('4');
    await q.live();
    expect(text('мой.json')).toContain('"A": "4"');
    await q.run({ t: 'file.example', id: 'pi-oscillatory' });
    expect(q.letter()).toBe('2');
    q.edit('5');
    await q.live();
    expect(text('мой.json')).toContain('"A": "4"');
  });

  it('несохранённый вариант пример не вытесняет: вопрос, «Отмена» — всё на месте', async () => {
    const p = await start();
    p.edit('7');
    p.answers.push('dlg.cancel');
    await p.run({ t: 'file.example', id: 'servo-load' });
    expect([p.asked.map(({ msg }) => msg), p.letter(), p.shown]).toEqual([['MSG-062'], '7', []]);
    p.answers.push('dlg.dontSave');
    await p.run({ t: 'file.example', id: 'servo-load' });
    expect(p.letter()).toBe('1');
  });

  it('незаписанная правка прежнего файла дописана в него, правки примера туда не идут, файл свободен', async () => {
    writeFileSync(at('a.json'), example('uc-04.json'));
    const p = await start();
    await p.open('a.json');
    p.edit('0.9');
    await p.run({ t: 'file.example', id: 'pi-oscillatory' });
    expect(p.asked).toEqual([]);
    expect(text('a.json')).toContain('"A": "0.9"');
    const bytes = text('a.json');
    p.edit('5');
    await p.live();
    await p.live(30_000);
    expect(text('a.json')).toBe(bytes);
    expect([readdirSync(at('')), files().length]).toEqual([['a.json'], 1]);
    // Файл берёт другое окно, а не показывает это
    const other = p.host.open() as Session;
    p.documents.attach(other.id);
    p.picks.push(at('a.json'));
    await p.run({ t: 'file.open', window: 'same' }, other.id);
    expect([other.snapshot.file.name, other.snapshot.variant.letters.A]).toEqual(['a.json', '0.9']);
  });

  it('закрепили в примере — это правка: черновик и вопрос; следующий пример черновик прежнего убирает', async () => {
    const p = await start();
    await p.run({ t: 'file.example', id: 'pi-oscillatory' });
    p.session.run({ t: 'pins.hold', resume: { from: '0', to: '10', shifts: 1, nodes: 1001 } });
    await p.live();
    expect([p.session.snapshot.file.dirty, files().length]).toEqual([true, 1]);
    p.answers.push('dlg.cancel');
    expect([await p.close(), p.asked[0]?.msg]).toEqual([false, 'MSG-062']);
    expect(p.asked[0]?.args).toMatchObject({ name: 'ПИ-регулятор и колебательный объект (без имени)' });
    p.answers.push('dlg.dontSave');
    await p.run({ t: 'file.example', id: 'pi-saturation' });
    await p.live();
    expect([p.session.snapshot.pins.length, files(), p.session.snapshot.file.dirty]).toEqual([1, [], false]);
  });

  it('пока шёл вопрос, прежний вариант поправили — спросит снова', async () => {
    const p = await start();
    p.edit('7');
    let asked = 0;
    p.answers.shift = () => {
      asked += 1;
      if (asked === 1) p.edit('9');
      return asked < 3 ? 'dlg.dontSave' : null;
    };
    await p.run({ t: 'file.example', id: 'servo-load' });
    expect([asked, p.letter()]).toEqual([2, '1']);
  });

  it('параметры исследования — исходные, настройки программы — прежние; обычный файл параметров не трогает', async () => {
    const p = await start();
    p.session.run({ t: 'params.set', patch: { timeTo: '2', mode: 'compat11', locked: true, minimumB: { from: '1', to: '2', step: '1' } } });
    p.host.adopt({ ...p.host.settings, csvSign: 'dot' });
    const { settings } = p.session.snapshot;
    await p.run({ t: 'file.example', id: 'servo-load' });
    expect(p.session.snapshot.params).toEqual(DEFAULT_PARAMS);
    expect(p.session.snapshot.settings).toEqual(settings);
    p.session.run({ t: 'params.set', patch: { timeTo: '3' } });
    writeFileSync(at('a.json'), example('uc-04.json'));
    await p.open('a.json');
    expect(p.session.snapshot.params.timeTo).toBe('3');
  });

  it('название — на языке окна; имя — только из списка', async () => {
    const p = await start(undefined, undefined, 'en');
    await p.run({ t: 'file.example', id: 'relay-delay' });
    expect(p.session.snapshot.variant.title).toBe('On-off temperature controller');
    expect(parseCommand({ t: 'file.example', id: 'relay-delay' })).not.toBeNull();
    for (const id of ['', 'uc-05', '../secret', 'relay-delay.json', 'constructor', 1]) expect(parseCommand({ t: 'file.example', id })).toBeNull();
  });
});

describe('отметка запуска', () => {
  it('осталась — прошлый запуск кончился аварией; обычный выход и выключение её снимают', async () => {
    const mark = () => new Mark(join(root, 'running'), new FakeClock());
    const first = mark();
    expect(await first.raise()).toBe(false);
    expect(await mark().raise()).toBe(true);
    await first.lower();
    const second = mark();
    expect(await second.raise()).toBe(false);
    second.lowerNow();
    second.lowerNow();
    expect(await mark().raise()).toBe(false);
  });
});

describe('второй запуск', () => {
  it('замок свободен — первый; ответили — окно открыто там; молчат — без замка', async () => {
    const no = () => Promise.resolve(false);
    expect(await settle(() => true, no)).toBe('first');
    expect(await settle(() => false, () => Promise.resolve(true))).toBe('handed');
    expect(await settle(() => false, no)).toBe('alone');
    // Первая закончилась, пока ждали отклика
    const locks = [false, true];
    expect(await settle(() => locks.shift() ?? false, no)).toBe('first');
  });

  it('macOS: пока первая жива, замок второй раз не трогают (BUG-017)', async () => {
    let asked = 0;
    const lock = () => (asked += 1) > 1;
    const no = () => Promise.resolve(false);
    expect(await settle(lock, no, no)).toBe('alone');
    expect(asked).toBe(1);
    // Ссылки нет — первая закончилась и убрала замок
    expect(await lockFree(root, clock(), () => true)).toBe(true);
    // Не ссылка, папка не читается: лучше без замка, чем без окна
    writeFileSync(join(root, 'SingletonLock'), '');
    expect(await lockFree(root, clock(), () => false)).toBe(false);
  });

  // Ссылку на файл в Windows создаёт только администратор, а замка такого там и нет
  it.skipIf(process.platform === 'win32')('macOS: номер процесса — из ссылки, в имени ПК бывают дефисы', async () => {
    const link = join(root, 'SingletonLock');
    symlinkSync('mac-mini-7.local-4321', link);
    const seen: number[] = [];
    const alive = (yes: boolean) => (pid: number) => (seen.push(pid), yes);
    expect(await lockFree(root, clock(), alive(true))).toBe(false);
    expect(await lockFree(root, clock(), alive(false))).toBe(true);
    expect(seen).toEqual([4321, 4321]);
    unlinkSync(link);
    symlinkSync(`пк-${process.pid}`, link);
    expect(await lockFree(root, clock())).toBe(false);
  });

  const ID = '0123456789abcdef';
  const clock = () => new FakeClock();

  it('приняли — отклик есть и за собой убран; не дождались — опоздавшая файлов не откроет (R-6.1-9)', async () => {
    const waiting = handed(root, ID, clock());
    expect(await accept(root, ID, clock())).toBe(true);
    expect(await waiting).toBe(true);
    let now = 0;
    expect(await handed(root, ID, clock(), () => (now += 1000))).toBe(false);
    expect(now).toBeGreaterThanOrEqual(ANSWER_WAIT);
    expect(await accept(root, ID, clock())).toBe(false);
    expect(readdirSync(root)).toEqual(['файлы']);
  });

  it('отклик на исходе срока: файл открывает ровно одна программа', async () => {
    let wins = 0;
    for (let i = 0; i < 100; i += 1) {
      const id = i.toString(16).padStart(16, '0');
      const [mine, theirs] = await Promise.all([accept(root, id, clock()), handed(root, id, clock(), (() => { let n = 0; return () => (n += ANSWER_WAIT); })())]);
      expect(mine, `круг ${i}`).toBe(theirs);
      wins += Number(mine);
    }
    expect(readdirSync(root)).toEqual(['файлы']);
    expect(wins).toBeGreaterThanOrEqual(0);
  });

  it('первая ещё запускается: вторая ждёт дольше, но не вечно; начало работы это отменяет (R-6.1-5)', async () => {
    const wait = async () => {
      const from = Date.now();
      let now = from;
      const answer = await handed(root, ID, clock(), () => (now += 500));
      await accept(root, ID, clock());
      return [answer, now - from] as const;
    };
    await begin(root, clock());
    const [answer, waited] = await wait();
    expect([answer, waited >= START_WAIT - 1000]).toEqual([false, true]);
    // Отметка из будущего — от часов, которые потом перевели назад: ждать по ней нельзя
    utimesSync(join(root, 'starting'), Date.now() / 1000 + 3600, Date.now() / 1000 + 3600);
    expect((await wait())[1]).toBeLessThan(ANSWER_WAIT + 2000);
    await begun(root, clock());
    expect(existsSync(join(root, 'starting'))).toBe(false);
    expect((await wait())[1]).toBeLessThan(ANSWER_WAIT + 2000);
    // Брошенный отклик прошлых запусков уходит, свежий — нет
    for (const [name, age] of [['answer-00000000000000aa', 2 * 3600], ['answer-00000000000000bb', 0]] as const) {
      writeFileSync(join(root, name), '');
      utimesSync(join(root, name), Date.now() / 1000 - age, Date.now() / 1000 - age);
    }
    await begin(root, clock());
    await expect.poll(() => readdirSync(root).filter((name) => name.startsWith('answer-'))).toEqual(['answer-00000000000000bb']);
  });

  it('просьба чужого процесса проверяется: имя отклика не станет путём', () => {
    const good = { id: ID, files: ['C:/a.json'] };
    expect(parseVisit(good)).toEqual(good);
    for (const bad of [null, 1, {}, { ...good, id: '../../x' }, { ...good, files: 5 }, { ...good, files: [5] }]) {
      expect(parseVisit(bad)).toBeNull();
    }
  });

  it('файлы из аргументов: все и с любым расширением; ключи и папка программы — не они (R-6.1-8)', () => {
    const files_ = (...argv: string[]) => filesFrom(['tay4.exe', ...argv], root, null);
    expect(files_('--no-sandbox', 'ЛР 4.VRT', 'лаб.txt', '')).toEqual([join(root, 'ЛР 4.VRT'), join(root, 'лаб.txt')]);
    expect([files_(), files_('--x=a.json')]).toEqual([[], []]);
    const app = join(root, 'app');
    expect(filesFrom(['electron', '-r', 'x.cjs', app, 'a.json'], root, app)).toEqual([join(root, 'a.json')]);
    expect(filesFrom(['electron', 'x.cjs'], root, app)).toEqual([]);
  });

  it('несколько файлов — каждый в своём окне; один брошенный — в этом, а при открытом диалоге — рядом (R-6.1-8)', async () => {
    const names = ['1.json', '2.json', '3.json'];
    for (const name of names) writeFileSync(at(name), example('uc-05.json'));
    const p = await start();
    const names_ = () => p.host.ids.map((id) => p.host.get(id)?.snapshot.file.name);
    p.edit('1');
    await p.documents.openFiles(p.id, names.map(at), true);
    expect(names_()).toEqual([null, ...names]);
    // Нетронутое окно берёт первый
    const q = await start();
    await q.documents.openFiles(q.id, names.slice(0, 2).map(at));
    expect(q.host.ids.map((id) => q.host.get(id)?.snapshot.file.name)).toEqual(['1.json', '2.json']);
    await q.documents.openFiles(q.id, [at('3.json')], true);
    expect(q.session.snapshot.file.name).toBe('3.json');
    // Идёт диалог «Сохранить как»: просьба не пропадает
    writeFileSync(at('4.json'), example('uc-05.json'));
    let close: (path: null) => void = () => undefined;
    q.picks.push(new Promise((done) => (close = done)) as never);
    const saving = q.run({ t: 'file.saveAs' });
    await real();
    await q.documents.openFiles(q.id, [at('4.json')], true);
    close(null);
    await saving;
    expect(q.host.ids.map((id) => q.host.get(id)?.snapshot.file.name)).toEqual(['3.json', '2.json', '4.json']);
  });

  it('десятичный знак CSV — от региона системы (FR-OUT-020)', () => {
    expect(['ru-RU', 'de-DE', 'en-US', 'en-GB', '??'].map(decimalOf)).toEqual(['comma', 'comma', 'dot', 'dot', 'comma']);
  });

  it('общая временная папка Linux: годится только своя и закрытая', () => {
    const folder_ = (uid: number, mode: number, directory = true) => ({ uid, mode, isDirectory: () => directory });
    expect(isPrivate(folder_(5, 0o40700), 5)).toBe(true);
    expect([folder_(6, 0o40700), folder_(5, 0o40750), folder_(5, 0o40700, false)].map((f) => isPrivate(f, 5))).toEqual([false, false, false]);
  });
});
