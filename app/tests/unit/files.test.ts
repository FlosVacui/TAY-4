// Файл пользователя не теряется: настоящий диск, своя временная папка, окон нет
// (variant-v3, раздел 6; FR-FIL-004…006, 009, 010).
import { appendFileSync, chmodSync, existsSync, mkdirSync, mkdtempSync, readFileSync, readdirSync, realpathSync, rmSync, utimesSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { basename, join } from 'node:path';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { FileFormat, Problem } from '../../contract';
import type { Key } from '../../i18n';
import { Dictionary } from '../../i18n';
import type { FileCommand, Session, Variant } from '../../session';
import { AUTOSAVE, SessionHost, selected } from '../../session';
import type { Notice } from '../../shell/bridge';
import type { Hooks } from '../../shell/disk';
import { MAX_FILE, backup, digestOf, diskProblem, readBytes, removeStale, writeAtomic } from '../../shell/disk';
import { Documents, formatOf } from '../../shell/documents';
import { sameEntry } from '../../shell/names';
import { canMind, linkTo, mindCase, minds, networkPath, shortPath } from './paths';
import { BAD_FILES, EXAMPLES } from './schemas';
import { FakeClock } from './tools';
import { loadWasm } from './wasm';

// Здесь настоящий диск: на занятой машине десятки файлов пишутся дольше обычных 5 с
vi.setConfig({ testTimeout: 30_000 });

const core = loadWasm();
let folder: string;

beforeEach(() => {
  // Кириллица и пробел в пути — у каждого студента
  folder = join(mkdtempSync(join(tmpdir(), 'tay4-files-')), 'Мои варианты ТАУ');
  mkdirSync(folder);
});
afterEach(() => {
  const root = join(folder, '..');
  for (const name of readdirSync(folder)) chmodSync(join(folder, name), 0o666);
  rmSync(root, { recursive: true, force: true });
});

const at = (name: string) => join(folder, name);
const text = (name: string) => readFileSync(at(name), 'utf8');
const names = () => readdirSync(folder).sort();
const example = (name: string) => Buffer.from(EXAMPLES.get(name) ?? []).toString('utf8');
const failing = (code: string, partial = false): Hooks['write'] => async (file, data) => {
  if (partial) await file.write(data.subarray(0, 100));
  throw Object.assign(new Error('путь C:\\Users\\ivanov'), { code });
};
const okRename: Hooks['rename'] = async (from, to) => (await import('node:fs/promises')).rename(from, to);
const okWrite: Hooks['write'] = (file, data) => file.writeFile(data);

/** Вариант в старом формате: пишет его само ядро. */
function as(format: FileFormat, bytes = example('uc-05.json')): string {
  const read = core.ask({ kind: 'parseVariant', name: 'x.json' }, [], [Buffer.from(bytes)]);
  if (!read.ok) throw new Error('пример не прочитан');
  const { variant } = read.reply;
  const made = core.ask({ kind: 'writeVariant', variant, format, name: 'x.json', rule: 'exact' });
  if (!made.ok) throw new Error('не записано');
  return made.reply.text;
}

function program(hooks?: Hooks) {
  const clock = new FakeClock();
  const host = new SessionHost(core);
  const asked: Problem[] = [];
  /** Чего ждёт ответ: пользователь думает. */
  const during: { answer?: Promise<void> } = {};
  const answers: (Key | null)[] = [];
  const picks: (string | null)[] = [];
  const notices: Notice[] = [];
  const opened: number[] = [];
  const activated: number[] = [];
  const log: string[] = [];
  const faults: unknown[] = [];
  const documents = new Documents(
    host,
    core,
    clock,
    {
      pickOpen: () => Promise.resolve(picks.shift() ?? null),
      pickSave: () => Promise.resolve(picks.shift() ?? null),
      ask: (_, reason) => {
        asked.push(reason);
        return (during.answer ?? Promise.resolve()).then(() => answers.shift() ?? null);
      },
      notify: (_, notice) => void notices.push(notice),
      open: (id) => void opened.push(id),
      activate: (id) => void activated.push(id),
      words: () => new Dictionary('ru'),
      caught: (error) => void faults.push(error),
      log: (action, code) => void log.push(`${action} ${code}`),
    },
    folder,
    hooks,
  );
  const session = host.open() as Session;
  documents.attach(session.id);
  const { id } = session;
  const run = (command: FileCommand) => documents.run(id, command);
  const open = async (path: string) => {
    picks.push(path);
    await run({ t: 'file.open', window: 'same' });
  };
  /** Правка варианта: значение буквы A. */
  const edit = (a: string) => session.run({ t: 'letters.set', letter: 'A', text: a });
  /** Диск настоящий: дождаться записи и того, что за ней следует. */
  const settle = async () => {
    for (let i = 0; i < 5; i += 1) {
      await documents.idle(id);
      await new Promise<void>((done) => void setTimeout(done, 2));
    }
  };
  /** Прожить столько по часам программы и дождаться диска. */
  const live = async (ms: number = AUTOSAVE.edit) => {
    clock.tick(ms);
    await settle();
  };
  const file = () => session.snapshot.file;
  const letter = () => session.snapshot.variant.letters.A;
  return { host, documents, session, id, run, open, edit, live, file, letter, asked, during, answers, picks, notices, opened, activated, log, faults };
}

describe('открыть и сохранить', () => {
  it('открыл, исправил — через секунду в файле новое, формат и порядок записей те же', async () => {
    writeFileSync(at('ЛР 4.json'), example('uc-05.json'));
    const p = program();
    await p.open(at('ЛР 4.json'));
    expect(p.file()).toMatchObject({ name: 'ЛР 4.json', dirty: false });
    expect(selected(p.session.snapshot.variant, 'W').type).toBe(5);
    p.edit('2.5462');
    expect(p.file().dirty).toBe(true);
    await p.live(AUTOSAVE.edit - 1);
    expect(text('ЛР 4.json')).toBe(example('uc-05.json'));
    await p.live(1);
    expect(p.file()).toMatchObject({ dirty: false });
    expect(text('ЛР 4.json')).toMatch(/"A": "2.5462"/);
    // Копии не нужно: формат тот же, прочитано всё; временных файлов нет
    expect(names()).toEqual(['ЛР 4.json']);
    const again = program();
    await again.open(at('ЛР 4.json'));
    expect(again.letter()).toBe('2.5462');
    expect(p.log).toEqual(['read ok', 'read ok', 'write ok']);
  });

  it('каждый пример открывается, а без правки файл не трогается', async () => {
    const p = program();
    for (const [name, bytes] of EXAMPLES) {
      writeFileSync(at(name), bytes);
      utimesSync(at(name), 1000, 1000);
      await p.open(at(name));
      expect(p.file().name).toBe(name);
      await p.run({ t: 'file.save' });
      // Порядок блоков программа пишет всегда: у примеров без него добавится строка
      if (text(name) === Buffer.from(bytes).toString('utf8')) {
        expect((await import('node:fs')).statSync(at(name)).mtimeMs, name).toBe(1_000_000);
      } else expect(text(name).replace('  "order": "R",\n', '')).toBe(Buffer.from(bytes).toString('utf8'));
    }
    expect(p.asked).toEqual([]);
    expect(names().filter((n) => !EXAMPLES.has(n))).toEqual([]);
  });

  it('незнакомые поля файла возвращаются дословно, повтор пары «позиция, тип» не путает правку', async () => {
    const twice = example('default.json')
      .replace('"version": 3,', '"version": 3,\n  "note": {"x": 1.50E+400},')
      .replace('"elements": [', '"elements": [\n    {"position": "W", "type": 1, "selected": false, "params": ["7"], "mine": [1]},');
    writeFileSync(at('a.json'), twice);
    const p = program();
    await p.open(at('a.json'));
    expect(p.notices.map((n) => n.problem.reason)).toEqual(['repeated_type', 'unknown_kept']);
    p.session.run({ t: 'edit.param', position: 'W', type: 1, index: 0, text: '3' });
    await p.live();
    expect(p.file().problem).toBeUndefined();
    const now = text('a.json');
    expect(now).toContain('"note": {"x": 1.50E+400}');
    expect(now).toContain('"mine": [1]');
    expect(now).toMatch(/"selected": false,\s+"params": \[\s+"7"/);
    expect(now).toMatch(/"selected": true,\s+"params": \[\s+"3"/);
  });

  it('испорченный файл: код и место, прежний вариант и файл остаются', async () => {
    writeFileSync(at('good.json'), example('uc-05.json'));
    const bad = example('uc-05.json').replace('"0.73"', '"0,73"');
    writeFileSync(at('bad.json'), bad);
    const p = program();
    await p.open(at('good.json'));
    await p.open(at('bad.json'));
    expect(p.asked).toHaveLength(1);
    expect(p.asked[0]).toMatchObject({
      msg: 'MSG-027',
      reason: 'record_param_not_number',
      args: { name: 'bad.json', record: 1, param: 3, russian: 'none' },
      at: { path: '/elements/0/params/2' },
    });
    const said = new Dictionary('ru').message(p.asked[0] as Problem);
    expect(said.text).toMatch(/Запись 1: параметр 3 не число\. Строка \d+, знак \d+, поле \/elements\/0\/params\/2\.$/);
    expect(p.file().name).toBe('good.json');
    p.edit('3');
    await p.live();
    expect(text('good.json')).toContain('"A": "3"');
    expect(text('bad.json')).toBe(bad);
  });

  it('файл новой версии: своё сообщение, поверх не пишется', async () => {
    const newer = example('uc-05.json').replace('"version": 3', '"version": 4');
    writeFileSync(at('v4.json'), newer);
    const p = program();
    await p.open(at('v4.json'));
    expect(p.asked[0]).toMatchObject({ msg: 'MSG-061', reason: 'version_newer', args: { version: '4' } });
    p.edit('3');
    await p.live(60_000);
    expect(text('v4.json')).toBe(newer);
    // «Сохранить как» поверх него — с копией
    p.picks.push(at('v4.json'));
    await p.run({ t: 'file.saveAs' });
    expect(names()).toEqual(['v4.json', 'v4.json.bak']);
    expect(text('v4.json.bak')).toBe(newer);
    expect(text('v4.json')).toContain('"version": 3');
  });

  it('нет файла, папка вместо файла, слишком большой — отказ без падения', async () => {
    const p = program();
    mkdirSync(at('папка.json'));
    writeFileSync(at('big.json'), Buffer.alloc(MAX_FILE + 1, 32));
    for (const name of ['нет.json', 'папка.json', 'big.json', 'нет/такой.json']) await p.open(at(name));
    const reasons = p.asked.map((q) => q.reason);
    expect(reasons[0]).toBe('file_not_found');
    expect(['file_not_regular', 'file_no_access']).toContain(reasons[1]);
    expect(reasons.slice(2)).toEqual(['too_large', 'file_not_found']);
    expect((await readBytes(at('big.json'), 10))?.length).toBe(11);
  });
});

describe('записать не удалось', () => {
  it('только для чтения: автозапись — в строке состояния, команда — окном; файл и копии не тронуты', async () => {
    const before = as('control2');
    writeFileSync(at('a.json'), before);
    const p = program();
    await p.open(at('a.json'));
    chmodSync(at('a.json'), 0o444);
    p.edit('3');
    await p.live();
    expect(p.file()).toMatchObject({ dirty: true, problem: { msg: 'MSG-060', reason: 'file_read_only' } });
    expect(p.asked).toEqual([]);
    await p.run({ t: 'file.save' });
    expect(p.asked).toHaveLength(1);
    // Отказ — до копии: иначе каждая попытка плодила бы .bak
    expect(names()).toEqual(['a.json']);
    expect(text('a.json')).toBe(before);
    chmodSync(at('a.json'), 0o666);
    await p.live(AUTOSAVE.retry);
    expect(p.file().problem).toBeUndefined();
    expect(p.file().dirty).toBe(false);
    expect(names()).toEqual(['a.json', 'a.json.bak']);
    expect(text('a.json.bak')).toBe(before);
  });

  it('нет места: прежний файл цел, временного не остаётся, повтор — через 30 с', async () => {
    writeFileSync(at('a.json'), example('uc-05.json'));
    const hooks = { write: failing('ENOSPC', true), rename: okRename };
    const p = program(hooks);
    await p.open(at('a.json'));
    p.edit('3');
    await p.live();
    expect(p.file()).toMatchObject({ dirty: true, problem: { reason: 'file_no_space' } });
    expect(text('a.json')).toBe(example('uc-05.json'));
    expect(names()).toEqual(['a.json']);
    hooks.write = okWrite;
    p.edit('4');
    await p.live(AUTOSAVE.retry - 1);
    expect(text('a.json')).toBe(example('uc-05.json'));
    await p.live(1);
    expect(text('a.json')).toContain('"A": "4"');
    expect(p.file().problem).toBeUndefined();
  });

  it('нет места для копии — запись не идёт', async () => {
    const old = as('control2');
    writeFileSync(at('a.json'), old);
    const p = program({ write: failing('ENOSPC', true), rename: okRename });
    await p.open(at('a.json'));
    p.edit('3');
    await p.live();
    expect(p.file().problem).toMatchObject({ reason: 'backup_failed' });
    expect(names()).toEqual(['a.json']);
    expect(text('a.json')).toBe(old);
  });

  it('копия есть, а запись сорвалась: повтор второй копии не делает', async () => {
    const old = as('control2');
    writeFileSync(at('a.json'), old);
    const hooks: Hooks = {
      write: okWrite,
      rename: (from, to) =>
        to.endsWith('.bak') ? okRename(from, to) : Promise.reject(Object.assign(new Error(), { code: 'EIO' })),
    };
    const p = program(hooks);
    await p.open(at('a.json'));
    p.edit('3');
    await p.live();
    expect(p.file().problem).toMatchObject({ reason: 'io_error', args: { code: 'EIO' } });
    expect([names(), text('a.json')]).toEqual([['a.json', 'a.json.bak'], old]);
    hooks.rename = okRename;
    await p.live(AUTOSAVE.retry);
    expect(names()).toEqual(['a.json', 'a.json.bak']);
    expect(text('a.json')).toContain('"A": "3"');
  });

  it('первая запись нового варианта сорвалась: пустышки не остаётся', async () => {
    const full: Hooks['write'] = (file, data) => (data.length > 0 ? failing('ENOSPC')(file, data) : okWrite(file, data));
    const p = program({ write: full, rename: okRename });
    await p.run({ t: 'file.new' });
    p.edit('3');
    await p.live();
    expect(p.file().problem).toMatchObject({ reason: 'file_no_space' });
    expect(names()).toEqual([]);
  });

  it('правка во время записи не теряется: пишется следом', async () => {
    writeFileSync(at('a.json'), example('uc-05.json'));
    const hooks: Hooks = { write: okWrite, rename: okRename };
    const p = program(hooks);
    await p.open(at('a.json'));
    hooks.write = async (file, data) => {
      hooks.write = okWrite;
      p.edit('4');
      await file.writeFile(data);
    };
    p.edit('3');
    await p.live();
    expect(text('a.json')).toContain('"A": "3"');
    expect(p.file().dirty).toBe(true);
    await p.live();
    expect(text('a.json')).toContain('"A": "4"');
    expect(p.file().dirty).toBe(false);
  });

  it('замена сорвалась: прежний файл цел, временного нет', async () => {
    writeFileSync(at('a.json'), 'старое');
    const rename = () => Promise.reject(Object.assign(new Error(), { code: 'EIO' }));
    await expect(writeAtomic(at('a.json'), Buffer.from('новое'), { hooks: { write: okWrite, rename } })).rejects.toThrow();
    expect([names(), text('a.json')]).toEqual([['a.json'], 'старое']);
  });

  it('на Windows файл на миг занял антивирус: замена повторяется', async () => {
    writeFileSync(at('a.json'), 'старое');
    let left = 3;
    const rename: Hooks['rename'] = (from, to) =>
      (left -= 1) >= 0 ? Promise.reject(Object.assign(new Error(), { code: 'EPERM' })) : okRename(from, to);
    const write = writeAtomic(at('a.json'), Buffer.from('новое'), { hooks: { write: okWrite, rename } });
    if (process.platform === 'win32') {
      expect(await write).toBe(true);
      expect(text('a.json')).toBe('новое');
    } else await expect(write).rejects.toThrow();
    expect(names()).toEqual(['a.json']);
  });

  it.runIf(process.platform === 'win32')('файл занят той программой, что его пишет: повтор её версию не затирает', async () => {
    const path = at('a.json');
    writeFileSync(path, example('uc-05.json'));
    const foreign = example('uc-05.json').replace(/"A": "[^"]*"/, '"A": "9.5"');
    let first = true;
    const p = program({
      write: okWrite,
      rename: async (from, to) => {
        if (!first) return okRename(from, to);
        first = false;
        // Держала файл — и отпустила уже со своей версией
        writeFileSync(path, foreign);
        throw Object.assign(new Error(), { code: 'EPERM' });
      },
    });
    await p.open(path);
    p.edit('3');
    await p.live();
    expect(text('a.json')).toBe(foreign);
    expect(p.asked.map((q) => q.msg)).toEqual(['MSG-068']);
    expect(names()).toEqual(['a.json']);
  });

  it('папка пропала (флешку вынули): отказ, а не новый файл в пустоте', async () => {
    mkdirSync(at('флешка'));
    writeFileSync(join(at('флешка'), 'a.json'), example('uc-05.json'));
    const p = program();
    await p.open(join(at('флешка'), 'a.json'));
    rmSync(at('флешка'), { recursive: true });
    p.edit('3');
    await p.live();
    expect(p.file()).toMatchObject({ dirty: true, problem: { reason: 'file_not_found' } });
    expect(existsSync(at('флешка'))).toBe(false);
    // Работа не потеряна: вариант сохраняется в другое место
    p.answers.push('dlg.saveAs');
    p.picks.push(at('b.json'));
    await p.run({ t: 'file.save' });
    expect(text('b.json')).toContain('"A": "3"');
    expect(p.file()).toMatchObject({ name: 'b.json', dirty: false });
  });

  it('в причинах нет пути и имени пользователя', () => {
    const error = Object.assign(new Error("EACCES: 'C:\\Users\\ivanov\\a.json'"), { code: 'EACCES' });
    expect(JSON.stringify([diskProblem(error), diskProblem(new Error('ivanov'))])).not.toContain('ivanov');
  });
});

describe('файл изменила другая программа (MSG-068)', () => {
  async function changed() {
    writeFileSync(at('a.json'), example('uc-05.json'));
    const p = program();
    await p.open(at('a.json'));
    const foreign = example('uc-05.json').replace(/"A": "[^"]*"/, '"A": "99"');
    writeFileSync(at('a.json'), foreign);
    p.edit('3');
    return { ...p, foreign };
  }

  it('без ответа чужое не затирается, автозапись стоит', async () => {
    const p = await changed();
    await p.live();
    expect(p.asked.map((q) => q.msg)).toEqual(['MSG-068']);
    expect(p.file().problem?.msg).toBe('MSG-068');
    p.edit('4');
    await p.live(120_000);
    expect(text('a.json')).toBe(p.foreign);
    expect(p.letter()).toBe('4');
    // И спрашивает один раз, а не при каждом повторе
    expect(p.asked).toHaveLength(1);
  });

  it('«Перечитать» — в окне то, что в файле, а своя правка — в копии рядом', async () => {
    const p = await changed();
    p.answers.push('dlg.reread');
    await p.live();
    expect(names()).toEqual(['a — моя правка.json', 'a.json']);
    expect(text('a — моя правка.json')).toContain('"A": "3"');
    expect(p.notices.at(-1)?.problem).toMatchObject({
      reason: 'own_edit_kept',
      args: { name: 'a — моя правка.json' },
    });
    expect(text('a.json')).toBe(p.foreign);
    expect(p.letter()).toBe('99');
    expect(p.file()).toMatchObject({ dirty: false });
    expect(p.file().problem).toBeUndefined();
    p.edit('5');
    await p.live();
    expect(text('a.json')).toContain('"A": "5"');
  });

  it('«Заменить» — чужая версия остаётся в .bak', async () => {
    const p = await changed();
    p.answers.push('dlg.replace');
    await p.live();
    expect(text('a.json')).toContain('"A": "3"');
    expect(text('a.json.bak')).toBe(p.foreign);
    p.edit('4');
    await p.live();
    expect(names()).toEqual(['a.json', 'a.json.bak']);
    expect(text('a.json')).toContain('"A": "4"');
  });

  it('«Сохранить как» — обе версии целы', async () => {
    const p = await changed();
    p.answers.push('dlg.saveAs');
    p.picks.push(at('b.json'));
    await p.live();
    expect(text('a.json')).toBe(p.foreign);
    expect(text('b.json')).toContain('"A": "3"');
    p.edit('6');
    await p.live();
    expect(text('b.json')).toContain('"A": "6"');
  });

  it('«Сохранить как» под тем же именем: чужая версия остаётся в .bak', async () => {
    const p = await changed();
    p.answers.push('dlg.saveAs');
    p.picks.push(at('a.json'));
    await p.live();
    expect(text('a.json')).toContain('"A": "3"');
    expect(text('a.json.bak')).toBe(p.foreign);
    expect(p.file()).toMatchObject({ name: 'a.json', dirty: false });
  });

  it('«Перечитать», когда своя версия уже записана, а чужая легла поверх: своя — рядом', async () => {
    writeFileSync(at('a.json'), example('uc-05.json'));
    const p = program();
    await p.open(at('a.json'));
    p.edit('3.777');
    await p.live();
    expect(p.file().dirty).toBe(false);
    writeFileSync(at('a.json'), example('uc-01.json'));
    p.answers.push('dlg.reread');
    await p.run({ t: 'file.save' });
    expect(names()).toEqual(['a — моя правка.json', 'a.json']);
    expect(text('a — моя правка.json')).toContain('"A": "3.777"');
    expect(text('a.json')).toBe(example('uc-01.json'));
  });

  it('своя версия, прочитанная заново, — всё ещё своя: чужую поверх неё не пропускаем', async () => {
    for (const between of [false, true]) {
      writeFileSync(at('a.json'), example('uc-05.json'));
      writeFileSync(at('b.json'), example('uc-01.json'));
      const p = program();
      await p.open(at('a.json'));
      p.edit('3.31');
      if (between) await p.open(at('b.json'));
      await p.open(at('a.json'));
      expect([p.letter(), p.asked]).toEqual(['3.31', []]);
      // Версия 3.31 осталась только в окне
      writeFileSync(at('a.json'), example('uc-04.json'));
      p.answers.push('dlg.reread');
      await p.open(at('b.json'));
      expect(p.asked.map((q) => q.msg)).toEqual(['MSG-068']);
      expect(text('a — моя правка.json')).toContain('"A": "3.31"');
      rmSync(at('a — моя правка.json'));
    }
  });

  it('записанное через «Сохранить как» и прочитанное снова — тоже своё', async () => {
    writeFileSync(at('b.json'), example('uc-01.json'));
    const p = program();
    p.edit('3.31');
    p.picks.push(at('a.json'));
    await p.run({ t: 'file.saveAs' });
    await p.open(at('b.json'));
    await p.open(at('a.json'));
    writeFileSync(at('a.json'), example('uc-04.json'));
    p.answers.push('dlg.reread');
    await p.open(at('b.json'));
    expect(p.asked.map((q) => q.msg)).toEqual(['MSG-068']);
    expect(text('a — моя правка.json')).toContain('"A": "3.31"');
  });

  it('«Перечитать», когда в файле тот же вариант другими байтами: копия не нужна', async () => {
    writeFileSync(at('a.json'), example('uc-05.json'));
    const p = program();
    await p.open(at('a.json'));
    writeFileSync(at('a.json'), JSON.stringify(JSON.parse(example('uc-05.json'))));
    p.answers.push('dlg.reread');
    await p.run({ t: 'file.save' });
    expect(p.asked.map((q) => q.msg)).toEqual(['MSG-068']);
    expect([names(), p.file().dirty]).toEqual([['a.json'], false]);
  });

  it('правка, пока пишется копия при «Перечитать», — тоже в копии', async () => {
    const hooks: Hooks = { write: okWrite, rename: okRename };
    writeFileSync(at('a.json'), example('uc-05.json'));
    const p = program(hooks);
    await p.open(at('a.json'));
    writeFileSync(at('a.json'), example('uc-01.json'));
    hooks.write = async (file, data) => {
      if (data.length > 0) {
        hooks.write = okWrite;
        p.edit('4');
      }
      await file.writeFile(data);
    };
    p.answers.push('dlg.reread');
    p.edit('3');
    await p.live();
    expect(names()).toEqual(['a — моя правка (2).json', 'a — моя правка.json', 'a.json']);
    expect(text('a — моя правка.json')).toContain('"A": "3"');
    expect(text('a — моя правка (2).json')).toContain('"A": "4"');
  });

  it('закрытие, когда чужая версия легла поверх своей записанной: MSG-068, потом MSG-062', async () => {
    writeFileSync(at('a.json'), example('uc-05.json'));
    const p = program();
    await p.open(at('a.json'));
    p.edit('3');
    await p.live();
    writeFileSync(at('a.json'), example('uc-01.json'));
    p.answers.push(null, 'dlg.cancel');
    expect(await p.documents.leave(p.id)).toBeNull();
    expect(p.asked.map((q) => q.msg)).toEqual(['MSG-068', 'MSG-062']);
    p.answers.push('dlg.saveAs');
    p.picks.push(at('b.json'));
    expect(await p.documents.leave(p.id)).not.toBeNull();
    expect(text('b.json')).toContain('"A": "3"');
    expect(text('a.json')).toBe(example('uc-01.json'));
  });

  it('«Новый вариант» взял следующее имя, поверх легла чужая версия: при закрытии спрошено', async () => {
    const p = program();
    await p.documents.run(p.id, { t: 'file.new' });
    const first = p.session.snapshot.file.path ?? '';
    // Имя заняли до первой записи: вариант уходит в следующий номер
    writeFileSync(first, example('uc-01.json'));
    p.edit('3');
    await p.live();
    const path = p.session.snapshot.file.path ?? '';
    expect(path).not.toBe(first);
    writeFileSync(path, example('uc-01.json'));
    p.answers.push('dlg.reread');
    expect(await p.documents.leave(p.id)).not.toBeNull();
    expect(p.asked.map((q) => q.msg)).toEqual(['MSG-068']);
    expect(names().some((name) => name.includes('моя правка'))).toBe(true);
  });

  it('закрытие окна, где файл только читали: вопросов нет, чужая версия не тронута', async () => {
    writeFileSync(at('a.json'), example('uc-05.json'));
    const p = program();
    await p.open(at('a.json'));
    writeFileSync(at('a.json'), example('uc-01.json'));
    expect(await p.documents.leave(p.id)).not.toBeNull();
    expect(p.asked).toEqual([]);
    expect(names()).toEqual(['a.json']);
    expect(text('a.json')).toBe(example('uc-01.json'));
  });

  it('своя правка не сохранилась — файл не перечитывается, работа остаётся в окне', async () => {
    writeFileSync(at('a.json'), example('uc-05.json'));
    const p = program({ write: failing('ENOSPC'), rename: okRename });
    await p.open(at('a.json'));
    writeFileSync(at('a.json'), example('uc-01.json'));
    p.answers.push('dlg.reread');
    p.edit('3');
    await p.live();
    expect(p.asked.map((q) => q.msg)).toEqual(['MSG-068', 'MSG-060']);
    expect([p.letter(), p.file().dirty]).toEqual(['3', true]);
  });

  it('пока файл заменяли, его изменили ещё раз: вопрос повторяется, все версии целы', async () => {
    const hooks: Hooks = { write: okWrite, rename: okRename };
    writeFileSync(at('a.json'), example('uc-05.json'));
    const p = program(hooks);
    await p.open(at('a.json'));
    const alien = (n: number) => example('uc-05.json').replace(/"A": "[^"]*"/, `"A": "9${n}"`);
    writeFileSync(at('a.json'), alien(1));
    let writes = 0;
    hooks.write = async (file, data) => {
      // Копия, затем временный файл: в этот миг соседняя программа пишет ещё раз
      if ((writes += 1) === 2) writeFileSync(at('a.json'), alien(2));
      await file.writeFile(data);
    };
    p.answers.push('dlg.replace', 'dlg.replace');
    p.edit('3');
    await p.live();
    expect(p.asked.map((q) => q.msg)).toEqual(['MSG-068', 'MSG-068']);
    expect(text('a.json')).toContain('"A": "3"');
    expect([text('a.json.bak'), text('a.json.bak2')]).toEqual([alien(1), alien(2)]);
  });

  it('автозапись сверяет файл и перед самой заменой', async () => {
    const hooks: Hooks = { write: okWrite, rename: okRename };
    writeFileSync(at('a.json'), example('uc-05.json'));
    const p = program(hooks);
    await p.open(at('a.json'));
    hooks.write = async (file, data) => {
      await file.writeFile(data);
      writeFileSync(at('a.json'), 'чужое');
    };
    p.edit('3');
    await p.live();
    expect(text('a.json')).toBe('чужое');
    expect(p.asked.map((q) => q.msg)).toEqual(['MSG-068']);
  });

  it('изменила за миг до замены — тоже видно', async () => {
    writeFileSync(at('a.json'), 'своё');
    const unchanged = () => {
      writeFileSync(at('a.json'), 'чужое');
      return Promise.resolve(readFileSync(at('a.json'), 'utf8') === 'своё');
    };
    expect(await writeAtomic(at('a.json'), Buffer.from('новое'), { unchanged })).toBe(false);
    expect([names(), text('a.json')]).toEqual([['a.json'], 'чужое']);
  });

  it('файл удалён — создаётся заново', async () => {
    writeFileSync(at('a.json'), example('uc-05.json'));
    const p = program();
    await p.open(at('a.json'));
    rmSync(at('a.json'));
    p.edit('3');
    await p.live();
    expect(p.asked).toEqual([]);
    expect(text('a.json')).toContain('"A": "3"');
  });
});

describe('старые форматы (variant-v3, раздел 6, «Имя и формат»)', () => {
  it('JSON CONTROL 2: v3 в тот же файл, прежний — в .bak, одна копия за сеанс', async () => {
    const old = as('control2');
    writeFileSync(at('a.json'), old);
    writeFileSync(at('a.json.bak'), 'чужая копия');
    const p = program();
    await p.open(at('a.json'));
    for (const a of ['3', '4']) {
      p.edit(a);
      await p.live();
    }
    expect(names()).toEqual(['a.json', 'a.json.bak', 'a.json.bak2']);
    expect([text('a.json.bak'), text('a.json.bak2')]).toEqual(['чужая копия', old]);
    expect(text('a.json')).toContain('TAU-4 CONTROL variant');
  });

  it('.vrt остаётся .vrt; о потере значений букв сказано один раз', async () => {
    writeFileSync(at('ЛР.vrt'), as('vrt'));
    const p = program();
    await p.open(at('ЛР.vrt'));
    p.session.run({ t: 'edit.param', position: 'R', type: 10, index: 0, text: '1.2' });
    await p.live();
    expect(p.notices).toEqual([]);
    for (const a of ['3', '4']) {
      p.edit(a);
      await p.live();
    }
    expect(names()).toEqual(['ЛР.vrt']);
    expect(text('ЛР.vrt').split('\r\n')[1]).toMatch(/^\*R101\.2 {5}/);
    expect(p.notices.map((n) => [n.problem.msg, n.actions])).toEqual([['MSG-059', ['file.saveAs']]]);
    expect(p.notices[0]?.problem.args.items).toBe('значения букв: A = 3');
  });

  it('.vrt, который вариант перерос: новый .json рядом, чужой .json цел', async () => {
    const old = as('vrt');
    writeFileSync(at('ЛР.vrt'), old);
    writeFileSync(at('ЛР.json'), 'чужой вариант');
    const p = program();
    await p.open(at('ЛР.vrt'));
    p.session.run({ t: 'edit.param', position: 'R', type: 10, index: 0, text: '1.23456789' });
    await p.live();
    expect(names()).toEqual(['ЛР (2).json', 'ЛР.json', 'ЛР.vrt']);
    expect([text('ЛР.vrt'), text('ЛР.json')]).toEqual([old, 'чужой вариант']);
    expect(p.file()).toMatchObject({ name: 'ЛР (2).json', dirty: false });
    expect(p.notices[0]?.problem.msg).toBe('MSG-029');
    // Дальше пишется уже он
    p.edit('5');
    await p.live();
    expect(text('ЛР (2).json')).toContain('"A": "5"');
    expect(await p.documents.ownerOf(at('ЛР.vrt'))).toBeNull();
  });

  it('имя рядом занято другим окном, хотя файла ещё нет', async () => {
    writeFileSync(at('ЛР.vrt'), as('vrt'));
    const p = program();
    await p.open(at('ЛР.vrt'));
    p.host.open({ variant: p.session.snapshot.variant, file: { name: 'ЛР.json', path: at('ЛР.json') } });
    p.session.run({ t: 'edit.param', position: 'R', type: 10, index: 0, text: '1.23456789' });
    await p.live();
    expect(names()).toEqual(['ЛР (2).json', 'ЛР.vrt']);
  });

  it('оборванный .vrt: предупреждение, перед записью — копия', async () => {
    const cut = as('vrt').trimEnd();
    writeFileSync(at('a.vrt'), cut);
    const p = program();
    await p.open(at('a.vrt'));
    expect(p.notices.map((n) => n.problem.reason)).toEqual(['truncated']);
    p.session.run({ t: 'edit.param', position: 'R', type: 10, index: 0, text: '2' });
    await p.live();
    expect(text('a.vrt.bak')).toBe(cut);
  });

  it('предупреждений много — показаны четыре и число остальных', async () => {
    const lines = as('vrt').split('\r\n').slice(0, 9).map((line) => `${line}хвост`);
    writeFileSync(at('a.vrt'), Buffer.from(`${lines.join('\r\n')}\r\n`, 'latin1'));
    const p = program();
    await p.open(at('a.vrt'));
    expect(p.notices).toHaveLength(5);
    expect(p.notices[4]?.problem).toMatchObject({ reason: 'more_warnings', args: { count: 5 } });
  });
});

describe('сохранить как и новый вариант', () => {
  it('копия — весь файл, какого бы размера он ни был', async () => {
    // Больше предела чтения: в копию обязан попасть и хвост
    const big = Buffer.concat([Buffer.alloc(6 * 1024 * 1024, 'x'), Buffer.from('хвост')]);
    writeFileSync(at('диплом.json'), big);
    const p = program();
    p.edit('3');
    p.picks.push(at('диплом.json'));
    await p.run({ t: 'file.saveAs' });
    expect(readFileSync(at('диплом.json.bak')).equals(big)).toBe(true);
    expect(text('диплом.json')).toContain('"A": "3"');
    // То же — у «Заменить», если чужая программа дописала файл до такого размера
    writeFileSync(at('диплом.json'), big);
    p.answers.push('dlg.replace');
    p.edit('4');
    await p.live();
    expect(readFileSync(at('диплом.json.bak')).equals(big)).toBe(true);
    expect(names()).toEqual(['диплом.json', 'диплом.json.bak']);
    expect(text('диплом.json')).toContain('"A": "4"');
  });

  it('большой файл не скопировался целиком — запись не идёт', async () => {
    const big = Buffer.alloc(6 * 1024 * 1024, 'x');
    writeFileSync(at('диплом.json'), big);
    let parts = 0;
    const p = program({
      write: (file, data) => ((parts += 1) > 5 ? failing('ENOSPC')(file, data) : okWrite(file, data)),
      rename: okRename,
    });
    p.edit('3');
    p.picks.push(at('диплом.json'));
    await p.run({ t: 'file.saveAs' });
    expect(p.asked[0]).toMatchObject({ msg: 'MSG-060', reason: 'backup_failed' });
    expect(names()).toEqual(['диплом.json']);
    expect(readFileSync(at('диплом.json')).equals(big)).toBe(true);
    expect(p.file().dirty).toBe(true);
  });

  it('большой файл изменился в хвосте, пока шла запись: замены нет', async () => {
    writeFileSync(at('диплом.json'), Buffer.alloc(5 * 1024 * 1024, 'x'));
    const p = program({
      write: async (file, data) => {
        await file.writeFile(data);
        // Начало прежнее, длина другая
        if (data.length < 100_000) appendFileSync(at('диплом.json'), 'ещё');
      },
      rename: okRename,
    });
    p.edit('3');
    p.picks.push(at('диплом.json'));
    await p.run({ t: 'file.saveAs' });
    expect(text('диплом.json').endsWith('ещё')).toBe(true);
    expect(p.file().dirty).toBe(true);
  });

  it('файл изменился, пока копировался: негодной копии не остаётся', async () => {
    const old = as('control2');
    writeFileSync(at('a.json'), old);
    const hooks: Hooks = { write: okWrite, rename: okRename };
    const p = program(hooks);
    await p.open(at('a.json'));
    hooks.write = async (file, data) => {
      hooks.write = okWrite;
      await file.writeFile(data);
      writeFileSync(at('a.json'), example('uc-01.json'));
    };
    p.edit('3');
    await p.live();
    expect(names()).toEqual(['a.json']);
    expect(text('a.json')).toBe(example('uc-01.json'));
    expect(p.asked.map((q) => q.msg)).toEqual(['MSG-068']);
    // Диск записал не то, что читали: копии нет, записи тоже
    hooks.write = async (file, data) => {
      hooks.write = okWrite;
      await file.writeFile(data.subarray(0, 100));
    };
    p.answers.push('dlg.replace');
    await p.run({ t: 'file.save' });
    expect(p.file().problem).toMatchObject({ reason: 'backup_failed' });
    expect(names()).toEqual(['a.json']);
  });

  it('под своим именем копия появляется только целой', async () => {
    writeFileSync(at('a.json'), as('control2'));
    const seen: string[][] = [];
    const p = program({
      write: async (file, data) => {
        seen.push(names());
        await file.writeFile(data);
      },
      rename: okRename,
    });
    await p.open(at('a.json'));
    p.edit('3');
    await p.live();
    expect(seen[0]?.filter((name) => name.endsWith('.bak'))).toEqual([]);
    expect(names()).toEqual(['a.json', 'a.json.bak']);
  });

  it('.vrt с потерями: спросить до записи; «Отмена» ничего не пишет', async () => {
    writeFileSync(at('a.json'), example('uc-05.json'));
    const p = program();
    await p.open(at('a.json'));
    p.edit('3');
    p.picks.push(at('b.vrt'));
    p.answers.push('dlg.cancel');
    await p.run({ t: 'file.saveAs' });
    expect(p.asked[0]?.msg).toBe('MSG-059');
    expect(names()).not.toContain('b.vrt');
    expect(p.file().name).toBe('a.json');
    p.picks.push(at('b.vrt'));
    p.answers.push('dlg.save');
    await p.run({ t: 'file.saveAs' });
    expect(p.file().name).toBe('b.vrt');
    expect(text('b.vrt')).toMatch(/^\*W 5A {7}/);
  });

  it('дописанное расширение попало на чужой файл: диалог — ещё раз, файл цел', async () => {
    writeFileSync(at('b.json'), 'чужой');
    const p = program();
    p.edit('3');
    p.picks.push(at('b'), at('c'));
    await p.run({ t: 'file.saveAs' });
    expect(text('b.json')).toBe('чужой');
    expect(p.file().name).toBe('c.json');
  });

  it('выгрузка для CONTROL 2 текущий файл не меняет', async () => {
    writeFileSync(at('a.json'), example('default.json'));
    const p = program();
    await p.open(at('a.json'));
    p.picks.push(at('к2'));
    p.answers.push('dlg.save');
    await p.run({ t: 'file.saveControl2' });
    expect(text('к2.json')).toContain('CONTROL 2 variant');
    expect(p.file().name).toBe('a.json');
    // Дальше правки идут в прежний файл, а выгрузка стоит
    const exported = text('к2.json');
    p.edit('5');
    await p.live();
    expect(text('a.json')).toContain('"A": "5"');
    expect(text('к2.json')).toBe(exported);
    expect(await p.documents.ownerOf(at('к2.json'))).toBeNull();
  });

  it('файл открыт в другом окне: открыть — перейти, сохранить поверх — отказ', async () => {
    writeFileSync(at('a.json'), example('uc-05.json'));
    writeFileSync(at('b.json'), example('uc-01.json'));
    const p = program();
    await p.open(at('a.json'));
    p.picks.push(at('b.json'));
    await p.run({ t: 'file.open', window: 'new' });
    const other = p.opened[0] ?? 0;
    expect(p.host.get(other)?.snapshot.file.name).toBe('b.json');
    // Тот же ли это файл, решает папка, а не ОС
    await p.open(at('B.JSON'));
    if (minds(folder)) {
      expect(p.activated).toEqual([]);
      expect(p.asked.at(-1)).toMatchObject({ msg: 'MSG-027', reason: 'file_not_found' });
    } else expect(p.activated).toEqual([other]);
    p.picks.push(at('b.json'));
    p.answers.push('dlg.cancel');
    await p.run({ t: 'file.saveAs' });
    expect(p.asked.at(-1)?.msg).toBe('MSG-071');
    expect(text('b.json')).toBe(example('uc-01.json'));
  });

  /** Второе окно той же программы. */
  const beside = (p: ReturnType<typeof program>) => {
    const other = p.host.open() as Session;
    p.documents.attach(other.id);
    return other;
  };

  /** Папка, записанная иначе. */
  const spellings = (): [string, string | null][] => [
    ['короткое имя', shortPath(folder)],
    ['ссылка', linkTo(folder, join(folder, '..', 'ссылка'))],
    ['сетевой путь', networkPath(folder)],
  ];

  it('файл открыт в другом окне, а папка записана иначе: это тот же файл', async () => {
    writeFileSync(at('b.json'), example('uc-01.json'));
    const p = program();
    await p.open(at('b.json'));
    const other = beside(p);
    for (const [kind, like] of spellings()) {
      if (like === null) continue;
      p.picks.push(join(like, 'b.json'));
      await p.documents.run(other.id, { t: 'file.open', window: 'same' });
      expect(p.activated.splice(0), kind).toEqual([p.id]);
      p.picks.push(join(like, 'b.json'));
      p.answers.push('dlg.goTo');
      await p.documents.run(other.id, { t: 'file.saveAs' });
      expect(p.asked.splice(0).map((q) => q.msg), kind).toEqual(['MSG-071']);
      expect(p.activated.splice(0), kind).toEqual([p.id]);
      // Своему окну другой путь не мешает
      await p.open(join(like, 'b.json'));
      expect([p.activated, p.asked, p.file().name], kind).toEqual([[], [], 'b.json']);
    }
    expect(text('b.json')).toBe(example('uc-01.json'));
  });

  it('имя занято, но файла ещё нет: ни другой путь, ни другой регистр его не отдаёт', async () => {
    const p = program();
    await p.run({ t: 'file.new' });
    expect([p.file().name, names()]).toEqual(['Вариант 1.json', []]);
    const other = beside(p);
    other.run({ t: 'letters.set', letter: 'A', text: '4' });
    const paths = spellings().flatMap(([, like]) => (like === null ? [] : [join(like, 'Вариант 1.json')]));
    for (const path of [...paths, at('ВАРИАНТ 1.json')]) {
      p.picks.push(path);
      p.answers.push('dlg.cancel');
      await p.documents.run(other.id, { t: 'file.saveAs' });
      expect(p.asked.splice(0).map((q) => q.msg), path).toEqual(['MSG-071']);
    }
    expect(names()).toEqual([]);
  });

  it('два окна сохраняют один файл разными путями сразу: имя достаётся одному', async () => {
    for (const [kind, like] of spellings()) {
      if (like === null) continue;
      const p = program();
      const other = beside(p);
      p.edit('3');
      other.run({ t: 'letters.set', letter: 'A', text: '4' });
      p.picks.push(at(`${kind}.json`), join(like, `${kind}.json`));
      p.answers.push('dlg.cancel');
      await Promise.all([p.run({ t: 'file.saveAs' }), p.documents.run(other.id, { t: 'file.saveAs' })]);
      expect(p.asked.map((q) => q.msg), kind).toEqual(['MSG-071']);
      // Кто успел первым, тот и записан; у второго правка осталась в окне
      const dirty = [p.file().dirty, other.snapshot.file.dirty];
      expect(dirty.filter(Boolean), kind).toHaveLength(1);
      expect(text(`${kind}.json`)).toContain(dirty[0] ? '"A": "4"' : '"A": "3"');
    }
  });

  it.runIf(canMind)('папка различает регистр: a.json и A.json — два файла в двух окнах', async () => {
    const own = join(folder, 'регистр');
    mkdirSync(own);
    expect(mindCase(own)).toBe(true);
    writeFileSync(join(own, 'a.json'), example('uc-05.json'));
    writeFileSync(join(own, 'A.json'), example('uc-01.json'));
    const p = program();
    await p.open(join(own, 'a.json'));
    const other = beside(p);
    p.picks.push(join(own, 'A.json'));
    await p.documents.run(other.id, { t: 'file.open', window: 'same' });
    expect([p.activated, p.asked]).toEqual([[], []]);
    p.edit('3');
    other.run({ t: 'letters.set', letter: 'A', text: '4' });
    await p.live();
    await p.documents.idle(other.id);
    expect(readFileSync(join(own, 'a.json'), 'utf8')).toContain('"A": "3"');
    expect(readFileSync(join(own, 'A.json'), 'utf8')).toContain('"A": "4"');
    expect(readdirSync(own).sort()).toEqual(['A.json', 'a.json']);
    rmSync(own, { recursive: true });
  });

  it('файл заменили новым между двумя вопросами диску: спросить ещё раз', async () => {
    const ids = (...answers: (string | null)[]) => () => Promise.resolve(answers.shift() ?? null);
    expect(await sameEntry('a', 'A', ids('1', '2', '2', '2'))).toBe(true);
    expect(await sameEntry('a', 'A', ids(null, '2', '2', '2'))).toBe(true);
    expect(await sameEntry('a', 'A', ids('1', '2', '1', '2', '1', '2'))).toBe(false);
    expect(await sameEntry('a', 'A', ids('1', null, '1', null, '1', null))).toBe(false);
  });

  it('рядом пишется новый .json, а другое окно сохраняет под тем же именем: файлы у каждого свои', async () => {
    writeFileSync(at('ЛР.vrt'), as('vrt'));
    let during: () => Promise<void> = () => Promise.resolve();
    const p = program({
      // Имя уже занято пустым файлом, а содержимое ещё пишется
      write: async (file, data) => {
        if (data.length > 0) await during();
        await okWrite(file, data);
      },
      rename: okRename,
    });
    await p.open(at('ЛР.vrt'));
    const other = beside(p);
    other.run({ t: 'letters.set', letter: 'A', text: '4.25' });
    during = async () => {
      during = () => Promise.resolve();
      p.picks.push(at('ЛР.json'));
      p.answers.push('dlg.cancel');
      await p.documents.run(other.id, { t: 'file.saveAs' });
    };
    p.session.run({ t: 'edit.param', position: 'R', type: 10, index: 0, text: '1.23456789' });
    await p.run({ t: 'file.save' });
    expect(p.asked.map((q) => q.msg)).toEqual(['MSG-071']);
    expect(p.file()).toMatchObject({ name: 'ЛР.json', dirty: false });
    expect(text('ЛР.json')).toContain('1.23456789');
    expect(other.snapshot.file).toMatchObject({ name: null, dirty: true });
  });

  it('имя всё же досталось другому окну: в его файл больше не пишем, вариант остаётся в окне', async () => {
    writeFileSync(at('ЛР.vrt'), as('vrt'));
    let steal = (): void => undefined;
    const p = program({
      write: async (file, data) => {
        await okWrite(file, data);
        if (data.length > 0) steal();
      },
      rename: okRename,
    });
    await p.open(at('ЛР.vrt'));
    const { variant } = p.session.snapshot;
    steal = () => {
      steal = () => undefined;
      const path = join(realpathSync.native(folder), 'ЛР.json');
      p.host.open({ variant, file: { name: 'ЛР.json', path } });
    };
    p.session.run({ t: 'edit.param', position: 'R', type: 10, index: 0, text: '1.23456789' });
    await p.live();
    expect(p.file()).toMatchObject({ name: null, dirty: true, problem: { msg: 'MSG-071' } });
    const written = text('ЛР.json');
    p.edit('5');
    await p.live();
    expect(text('ЛР.json')).toBe(written);
  });

  it('два окна сохраняют под одним именем сразу: имя достаётся одному', async () => {
    let free: () => void = () => undefined;
    const gate = new Promise<void>((done) => (free = done));
    const p = program({
      write: async (file, data) => {
        if (data.length > 0) await gate;
        await file.writeFile(data);
      },
      rename: okRename,
    });
    const other = p.host.open() as Session;
    p.documents.attach(other.id);
    p.edit('3');
    other.run({ t: 'letters.set', letter: 'A', text: '4' });
    p.picks.push(at('a.json'), at('a.json'));
    const first = p.run({ t: 'file.saveAs' });
    await new Promise((done) => void setTimeout(done, 30));
    await p.documents.run(other.id, { t: 'file.saveAs' });
    expect(p.asked.map((q) => q.msg)).toEqual(['MSG-071']);
    free();
    await first;
    expect(text('a.json')).toContain('"A": "3"');
    expect(other.snapshot.file.dirty).toBe(true);
  });

  it('два экземпляра программы: у второго — следующий номер', async () => {
    for (let i = 0; i < 10; i += 1) {
      const [p, q] = [program(), program()];
      await p.run({ t: 'file.new' });
      await q.run({ t: 'file.new' });
      p.edit('3');
      q.edit('4');
      await Promise.all([p.live(), q.live()]);
      await Promise.all([p.live(0), q.live(0)]);
      expect([...p.asked, ...q.asked]).toEqual([]);
      expect(p.file().name).not.toBe(q.file().name);
      expect(text(p.file().name ?? '')).toContain('"A": "3"');
      expect(text(q.file().name ?? '')).toContain('"A": "4"');
    }
  });

  it('новый вариант: свободный номер занят сразу, файл — при первой правке', async () => {
    writeFileSync(at('Вариант 1.json'), 'чужой');
    const p = program();
    await p.run({ t: 'file.new' });
    expect(p.file()).toMatchObject({ name: 'Вариант 2.json', dirty: false });
    expect(names()).toEqual(['Вариант 1.json']);
    // Имя тем временем заняли: берётся следующее, чужой файл цел
    writeFileSync(at('Вариант 2.json'), 'тоже чужой');
    p.edit('3');
    await p.live();
    expect(p.file()).toMatchObject({ name: 'Вариант 3.json', dirty: false });
    expect([text('Вариант 1.json'), text('Вариант 2.json')]).toEqual(['чужой', 'тоже чужой']);
    expect(text('Вариант 3.json')).toContain('"A": "3"');
    expect(await p.documents.ownerOf(at('Вариант 3.json'))).toBe(p.id);
  });

  it('«без имени»: автозаписи нет, уход спрашивает (MSG-062)', async () => {
    writeFileSync(at('a.json'), example('uc-05.json'));
    const p = program();
    expect(await p.documents.leave(p.id)).not.toBeNull();
    p.edit('3');
    await p.live(60_000);
    expect(names()).toEqual(['a.json']);
    // «Отмена» — остаёмся, вариант на месте
    p.answers.push('dlg.cancel');
    await p.open(at('a.json'));
    expect([p.asked[0]?.msg, p.letter()]).toEqual(['MSG-062', '3']);
    // «Сохранить как», а в диалоге файла передумали — вопрос снова
    p.answers.push('dlg.saveAs', 'dlg.saveAs');
    p.picks.push(null, at('мой.json'));
    expect(await p.documents.leave(p.id)).not.toBeNull();
    expect(text('мой.json')).toContain('"A": "3"');
  });

  it('«Не сохранять» открывает другой вариант, прежнего файла не трогает', async () => {
    writeFileSync(at('a.json'), example('uc-05.json'));
    const p = program();
    p.edit('3');
    p.answers.push('dlg.dontSave');
    await p.open(at('a.json'));
    expect(p.file().name).toBe('a.json');
    await p.live(60_000);
    expect(text('a.json')).toBe(example('uc-05.json'));
  });

  it('уход дописывает отложенное', async () => {
    writeFileSync(at('a.json'), example('uc-05.json'));
    const p = program();
    await p.open(at('a.json'));
    p.edit('3');
    expect(await p.documents.leave(p.id)).toBe(p.session.snapshot.variant);
    expect(p.asked).toEqual([]);
    expect(text('a.json')).toContain('"A": "3"');
  });

  it('формат — по расширению, без расширения — .json', () => {
    const of = (path: string, export2 = false) => {
      const { path: to, format } = formatOf(path, export2);
      return [basename(to), format];
    };
    expect(of('/x/a')).toEqual(['a.json', 'v3']);
    expect(of('/x/a.VRT')).toEqual(['a.VRT', 'vrt']);
    expect(of('/x/a.txt')).toEqual(['a.txt.json', 'v3']);
    expect(of('/x/a.vrt', true)).toEqual(['a.vrt.json', 'control2']);
  });
});

describe('расставание с вариантом', () => {
  it('без окна: вопрос повторяется, пока не сохранено', async () => {
    writeFileSync(at('занят.json'), example('uc-05.json'));
    chmodSync(at('занят.json'), 0o444);
    const p = program();
    p.edit('3');
    p.answers.push(
      'dlg.saveAs', // файл только для чтения
      'dlg.ok',
      'dlg.saveAs', // диалог закрыли
      null, // вопрос закрыли без ответа
      'dlg.saveAs', // .vrt с потерями: передумали
      'dlg.cancel',
      'dlg.saveAs',
    );
    p.picks.push(at('занят.json'), null, at('старый.vrt'), at('мой.json'));
    await p.documents.rescue(p.id);
    expect(p.asked.map((q) => q.msg)).toEqual([
      'MSG-062', 'MSG-060', 'MSG-062', 'MSG-062', 'MSG-062', 'MSG-059', 'MSG-062',
    ]);
    expect(text('мой.json')).toContain('"A": "3"');
    expect(p.file().dirty).toBe(false);
  });

  it('без окна: конец — и по явному «Не сохранять»', async () => {
    const p = program();
    p.edit('3');
    p.answers.push(null, null, 'dlg.dontSave');
    await p.documents.rescue(p.id);
    expect(p.asked).toHaveLength(3);
    expect(names()).toEqual([]);
  });

  it('без окна и сбой за сбоем: вариант — новым файлом в папке данных', async () => {
    writeFileSync(at('Вариант — спасено.json'), 'чужой');
    const p = program();
    p.edit('3');
    p.during.answer = Promise.reject(new Error('диалог сломан'));
    p.during.answer.catch(() => undefined);
    const path = (await p.documents.rescue(p.id)) as string;
    expect(p.faults).toHaveLength(3);
    expect(basename(path)).toBe('Вариант — спасено (2).json');
    expect(readFileSync(path, 'utf8')).toContain('"A": "3"');
    expect(text('Вариант — спасено.json')).toBe('чужой');
  });

  it('сбои не подряд спасения не прекращают', async () => {
    const p = program();
    p.edit('3');
    const broken = () => {
      const failed = Promise.reject(new Error('сбой'));
      failed.catch(() => undefined);
      return failed;
    };
    let n = 0;
    Object.defineProperty(p.during, 'answer', { get: () => ((n += 1) % 3 === 0 ? undefined : broken()) });
    p.answers.push(null, null, 'dlg.saveAs');
    p.picks.push(at('мой.json'));
    expect(await p.documents.rescue(p.id)).toBeNull();
    expect(p.faults).toHaveLength(6);
    expect(text('мой.json')).toContain('"A": "3"');
  });

  it('«Новый вариант», а прежний ещё правят: вопрос задаётся снова', async () => {
    const p = program();
    p.edit('3');
    p.answers.push('dlg.dontSave', 'dlg.saveAs');
    p.picks.push(at('мой.json'));
    const making = p.run({ t: 'file.new' });
    // Ответ уже дан, программа ищет свободное имя
    while (p.answers.length > 1) await Promise.resolve();
    p.edit('7');
    await making;
    expect(p.asked.map((q) => q.msg)).toEqual(['MSG-062', 'MSG-062']);
    expect(text('мой.json')).toContain('"A": "7"');
    expect(p.file().name).toBe('Вариант 1.json');
  });

  it('согласие расстаться относится к тому варианту, о котором спросили', async () => {
    const p = program();
    p.edit('3');
    p.answers.push('dlg.dontSave');
    const left = (await p.documents.leave(p.id)) as Variant;
    expect(p.documents.settled(p.id, left)).toBe(true);
    p.edit('4');
    expect(p.documents.settled(p.id, left)).toBe(false);
  });

  it('правка во время последней записи дописывается без вопроса', async () => {
    writeFileSync(at('a.json'), example('uc-05.json'));
    const hooks: Hooks = { write: okWrite, rename: okRename };
    const p = program(hooks);
    await p.open(at('a.json'));
    hooks.write = async (file, data) => {
      hooks.write = okWrite;
      p.edit('4');
      await file.writeFile(data);
    };
    p.edit('3');
    expect(await p.documents.leave(p.id)).not.toBeNull();
    expect(p.asked).toEqual([]);
    expect(text('a.json')).toContain('"A": "4"');
  });

  it('открывают другой вариант, а прежний ещё правят: вопрос задаётся снова', async () => {
    writeFileSync(at('a.json'), example('uc-05.json'));
    const p = program();
    p.edit('3');
    p.answers.push('dlg.dontSave', 'dlg.saveAs');
    p.picks.push(at('a.json'), at('мой.json'));
    const opening = p.run({ t: 'file.open', window: 'same' });
    // Ответ уже дан, файл ещё читается
    while (p.answers.length > 1) await new Promise((done) => void setImmediate(done));
    p.edit('7');
    await opening;
    expect(p.asked.map((q) => q.msg)).toEqual(['MSG-062', 'MSG-062']);
    expect(text('мой.json')).toContain('"A": "7"');
    expect(p.file().name).toBe('a.json');
  });

  it('уход, когда файл не записался: MSG-062, отказ расстаться оставляет работу', async () => {
    writeFileSync(at('a.json'), example('uc-05.json'));
    const p = program({ write: failing('ENOSPC'), rename: okRename });
    await p.open(at('a.json'));
    p.edit('3');
    p.answers.push('dlg.cancel');
    expect(await p.documents.leave(p.id)).toBeNull();
    expect(p.asked.map((q) => q.msg)).toEqual(['MSG-062']);
    expect([p.letter(), p.file().dirty]).toEqual(['3', true]);
    expect(text('a.json')).toBe(example('uc-05.json'));
  });

  it('уход, когда файл изменён снаружи: сначала MSG-068, и второго вопроса нет', async () => {
    writeFileSync(at('a.json'), example('uc-05.json'));
    const p = program();
    await p.open(at('a.json'));
    writeFileSync(at('a.json'), example('uc-01.json'));
    p.edit('3');
    p.answers.push('dlg.replace');
    // Пользователь отвечает не сразу
    p.during.answer = new Promise((done) => void setTimeout(done, 50));
    expect(await p.documents.leave(p.id)).not.toBeNull();
    expect(p.asked.map((q) => q.msg)).toEqual(['MSG-068']);
    expect(text('a.json')).toContain('"A": "3"');
    expect(text('a.json.bak')).toBe(example('uc-01.json'));
  });
});

describe('диск', () => {
  it('брошенные временные файлы: только свои и только старше суток', async () => {
    const own = `a.json.${'0f'.repeat(8)}.tmp`;
    const rest = [`a.json.${'1f'.repeat(8)}.tmp`, 'a.json.xyz.tmp', `b.json.${'0f'.repeat(8)}.tmp`, 'a.json'];
    for (const name of [own, ...rest]) writeFileSync(at(name), 'x');
    const day = Date.now() / 1000 - 25 * 3600;
    for (const name of [own, 'a.json.xyz.tmp', `b.json.${'0f'.repeat(8)}.tmp`]) utimesSync(at(name), day, day);
    expect(await removeStale(at('a.json'))).toEqual([own]);
    expect(names()).toEqual(rest.sort());
  });

  it.runIf(process.platform !== 'linux')('длинное имя записывается, а слишком длинное для копии — отказ с причиной', async () => {
    for (const length of [200, 230, 240, 250, 255]) {
      const name = `${'в'.repeat(length - 5)}.json`;
      writeFileSync(at(name), example('uc-05.json'));
      const p = program();
      await p.open(at(name));
      p.edit('3');
      await p.live();
      expect(p.file(), String(length)).toMatchObject({ dirty: false });
      expect(text(name)).toContain('"A": "3"');
      rmSync(at(name));
    }
    expect(names()).toEqual([]);
    const old = `${'в'.repeat(247)}.json`;
    writeFileSync(at(old), as('control2'));
    const p = program();
    await p.open(at(old));
    p.edit('3');
    await p.live();
    expect(p.file().problem).toMatchObject({ reason: 'backup_failed', args: { code: 'file_name_too_long' } });
    expect([names(), text(old)]).toEqual([[old], as('control2')]);
    p.answers.push('dlg.saveAs', 'dlg.ok');
    p.picks.push(at(`${'в'.repeat(260)}.json`));
    await p.run({ t: 'file.save' });
    expect(p.asked.at(-1)).toMatchObject({ msg: 'MSG-060', reason: 'file_name_too_long' });
    // Брошенный временный файл длинного имени убирается так же
    const long = `${'в'.repeat(220)}.json`;
    await writeAtomic(at(long), Buffer.from('x'), {
      hooks: { write: okWrite, rename: () => Promise.resolve() },
    });
    const left = names().find((name) => name.endsWith('.tmp')) as string;
    utimesSync(at(left), 1000, 1000);
    expect(await removeStale(at(long))).toEqual([left]);
  });

  it('копия не затирает прежних', async () => {
    for (const n of ['1', '2', '3']) {
      writeFileSync(at('a'), n);
      await backup(at('a'), digestOf(Buffer.from(n)));
    }
    expect(names()).toEqual(['a', 'a.bak', 'a.bak2', 'a.bak3']);
    expect(text('a.bak3')).toBe('3');
  });

  // Настоящий сетевой путь: административный ресурс этой же машины
  const share = (path: string) => `\\\\localhost\\${path.replace(':', '$')}`;
  it.runIf(process.platform === 'win32' && existsSync(share(tmpdir())))('сетевой путь \\\\сервер\\папка', async () => {
    const network = share(folder);
    writeFileSync(at('сеть.json'), as('control2'));
    const p = program();
    await p.open(join(network, 'сеть.json'));
    p.edit('3');
    await p.live(AUTOSAVE.edit);
    expect(p.file()).toMatchObject({ dirty: false });
    expect(text('сеть.json')).toContain('"A": "3"');
    expect(names()).toEqual(['сеть.json', 'сеть.json.bak']);
  });

  it.runIf(process.platform === 'win32' && existsSync(share(tmpdir())))('сеть пропала: работа остаётся в окне и пишется, когда вернулась', async () => {
    writeFileSync(at('сеть.json'), example('uc-05.json'));
    let online = true;
    const gone = () => Object.assign(new Error(), { code: 'UNKNOWN', syscall: 'open' });
    const p = program({
      write: (file, data) => (online ? okWrite(file, data) : Promise.reject(gone())),
      rename: okRename,
    });
    await p.open(join(share(folder), 'сеть.json'));
    online = false;
    p.edit('3');
    await p.live();
    expect(p.file()).toMatchObject({ dirty: true, problem: { reason: 'folder_unavailable' } });
    expect(text('сеть.json')).toBe(example('uc-05.json'));
    online = true;
    await p.live(AUTOSAVE.retry);
    expect(p.file()).toMatchObject({ dirty: false });
    expect(text('сеть.json')).toContain('"A": "3"');
  });

  it.runIf(process.platform === 'win32')('сетевой папки нет: отказ с причиной', async () => {
    const p = program();
    await p.open('\\\\localhost\\нет-такой-папки\\a.json');
    expect(p.asked[0]).toMatchObject({ msg: 'MSG-027', reason: 'folder_unavailable' });
  }, 60_000);
});

describe('тексты причин', () => {
  it('русские — слово в слово таблица variant-v3, у английских нет русских букв', () => {
    const [ru, en] = [new Dictionary('ru'), new Dictionary('en')];
    const plain = (t: string) => t.toLowerCase().replace(/\.$/, '');
    for (const { file: name, bytes, reason, code } of BAD_FILES) {
      const answer = core.ask({ kind: 'parseVariant', name }, [], [bytes]);
      if (answer.ok) throw new Error(`${name} прочитан`);
      const problem: Problem = { ...answer.problem, at: {} };
      expect(problem.reason).toBe(code);
      expect(plain(ru.message(problem).title)).toBe(plain(reason));
      const args = Object.values(problem.args).join('');
      if (!/[а-яё]/i.test(args)) expect(en.message(problem).title).not.toMatch(/[а-яё]/i);
    }
  });
});
