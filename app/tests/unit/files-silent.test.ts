// Диск, на котором лежит файл самого окна, замолчал: правка остаётся в окне, окно
// об этом говорит, а всё остальное его не ждёт. Поздний ответ ничего не портит.
import { existsSync, mkdirSync, mkdtempSync, readFileSync, readdirSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { FileFormat, Problem } from '../../contract';
import type { Key } from '../../i18n';
import { Dictionary } from '../../i18n';
import type { FileCommand, Session } from '../../session';
import { AUTOSAVE, SessionHost } from '../../session';
import type { Notice } from '../../shell/bridge';
import type { Hooks } from '../../shell/disk';
import { backup, digestOf, diskProblem, unanswered, writeAtomic } from '../../shell/disk';
import { Documents } from '../../shell/documents';
import { Journal } from '../../shell/journal';
import { LIMIT, Names } from '../../shell/names';
import { SILENCE, patient } from '../../shell/pulse';
import { EXAMPLES } from './schemas';
import { disk } from './silent-disk';
import { FakeClock } from './tools';
import { loadWasm } from './wasm';

vi.mock('node:fs/promises', async (load) => (await import('./silent-disk')).wrap(await load()));

const core = loadWasm();
const NET = 'СЕТЬ';
const example = (name: string) => Buffer.from(EXAMPLES.get(name) ?? []).toString('utf8');
let root: string;
const at = (...names: string[]) => join(root, ...names);
const text = (...names: string[]) => readFileSync(at(...names), 'utf8');
const names = (folder: string) => readdirSync(at(folder)).sort();
beforeEach(() => {
  // Обычный случай: файл на сетевом диске, у него свой том
  disk.volume(NET);
  root = mkdtempSync(join(tmpdir(), 'tay4-silent-'));
  for (const name of [NET, 'свой']) mkdirSync(at(name));
  writeFileSync(at(NET, 'a.json'), example('uc-05.json'));
  writeFileSync(at('свой', 'b.json'), example('uc-01.json'));
});
afterEach(async () => {
  await disk.revive(NET);
  disk.clear();
  rmSync(root, { recursive: true, force: true });
});

/** Вариант в старом формате: пишет его само ядро. */
function as(format: FileFormat): string {
  const read = core.ask({ kind: 'parseVariant', name: 'x.json' }, [], [Buffer.from(example('uc-05.json'))]);
  if (!read.ok) throw new Error('пример не прочитан');
  const { variant } = read.reply;
  const made = core.ask({ kind: 'writeVariant', variant, format, name: 'x.json', rule: 'exact' });
  if (!made.ok) throw new Error('не записано');
  return made.reply.text;
}

/** Дать живому диску ответить на всё; без ответа останутся только повисшие вызовы. */
const breathe = async () => {
  for (let calm = 0; calm < 20; ) {
    await new Promise((done) => setImmediate(done));
    calm = disk.busy('') > 0 ? 0 : calm + 1;
  }
};

function program(folder = 'свой', hooks?: Hooks) {
  const clock = new FakeClock();
  const host = new SessionHost(core);
  const picks: (string | null)[] = [];
  const suggested: string[] = [];
  const answers: (Key | null | Promise<Key | null>)[] = [];
  const asked: Problem[] = [];
  const notices: Notice[] = [];
  const faults: unknown[] = [];
  const activated: number[] = [];
  const log: string[] = [];
  const pick = (_: number, path: string) => {
    suggested.push(path);
    return Promise.resolve(picks.shift() ?? null);
  };
  const screen = {
    pickOpen: pick,
    pickSave: pick,
    ask: (_: number, reason: Problem) => {
      asked.push(reason);
      return Promise.resolve(answers.shift() ?? null);
    },
    notify: (_: number, notice: Notice) => void notices.push(notice),
    open: () => undefined,
    activate: (id: number) => void activated.push(id),
    words: () => new Dictionary('ru'),
    caught: (error: unknown) => void faults.push(error),
    log: (action: string, code: string) => void log.push(`${action} ${code}`),
  };
  const documents = new Documents(host, core, clock, screen as never, at(folder), hooks);
  const window = () => {
    const session = host.open() as Session;
    documents.attach(session.id);
    return session;
  };
  const session = window();
  const run = (command: FileCommand, who = session) => documents.run(who.id, command);
  const open = (path: string, who = session) => {
    picks.push(path);
    return run({ t: 'file.open', window: 'same' }, who);
  };
  const saveAs = (path: string, who = session) => {
    picks.push(path);
    return run({ t: 'file.saveAs' }, who);
  };
  const edit = (a: string, who = session) => host.run(who.id, { t: 'letters.set', letter: 'A', text: a });
  /** Дело обязано кончиться без единого сдвига часов. */
  const now = async <T>(work: Promise<T>): Promise<T> => {
    const late = new Promise<never>((_, fail) => setTimeout(() => fail(new Error('дело зависло')), 3000));
    return Promise.race([work, late]);
  };
  /** Дело ждёт молчащий диск ровно один срок. */
  const waits = async <T>(work: Promise<T>): Promise<T> => {
    let done = false;
    void work.finally(() => (done = true));
    await breathe();
    clock.tick(SILENCE - 1);
    await breathe();
    expect(done, 'не дождались срока').toBe(false);
    clock.tick(1);
    return now(work);
  };
  /** Поправить и дождаться, пока автозапись повиснет и окно скажет об этом. */
  const stall = async (value = '3.5') => {
    edit(value);
    clock.tick(AUTOSAVE.edit);
    await breathe();
    clock.tick(SILENCE);
    await breathe();
  };
  /** Прожить столько по часам программы и дождаться живого диска. */
  const live = async (ms: number = AUTOSAVE.edit) => {
    await breathe();
    clock.tick(ms);
    await now(documents.idle(session.id));
    await breathe();
  };
  const letter = (who = session) => who.snapshot.variant.letters.A;
  const file = (who = session) => who.snapshot.file;
  return { clock, host, documents, window, session, run, open, saveAs, edit, now, waits, stall, live, letter, file, picks, suggested, answers, asked, notices, faults, activated, log };
}

/** На скольких вызовах диска держится запись: проверяется молчание на каждом. */
async function stepsOf(name: string): Promise<string[]> {
  const p = program();
  await p.open(at(NET, name));
  p.edit('3.5');
  disk.hang(NET, 1000);
  p.clock.tick(AUTOSAVE.edit);
  await p.now(p.documents.idle(p.session.id));
  const steps = [...disk.asked(NET)];
  disk.clear();
  return steps;
}

/** Временных файлов и пустых копий после себя не осталось. */
function clean(folder = NET): void {
  expect(names(folder).filter((name) => name.endsWith('.tmp'))).toEqual([]);
  for (const name of names(folder)) expect(readFileSync(at(folder, name)).length, name).toBeGreaterThan(0);
}

describe('окно говорит, что диск молчит', () => {
  it('срок вышел — причина в строке состояния и уведомление; диск ответил — всё само', async () => {
    const p = program();
    await p.open(at(NET, 'a.json'));
    disk.hang(NET);
    p.edit('3.5');
    p.clock.tick(AUTOSAVE.edit);
    await breathe();
    p.clock.tick(SILENCE - 1);
    expect(p.file().problem).toBeUndefined();
    p.clock.tick(1);
    expect(p.file()).toMatchObject({ dirty: true, name: 'a.json', problem: { msg: 'MSG-073' } });
    expect(p.notices).toMatchObject([{ problem: { msg: 'MSG-073', args: { name: 'a.json' } }, actions: ['file.saveAs'] }]);
    expect([p.letter(), p.asked]).toEqual(['3.5', []]);
    // Правки идут, второй записи в молчащий диск нет, второго уведомления тоже
    p.edit('3.6');
    p.clock.tick(5 * SILENCE);
    await breathe();
    expect([disk.stuck(NET).length, p.notices.length]).toEqual([1, 1]);
    await disk.revive(NET);
    await breathe();
    await p.live();
    expect(p.file()).toMatchObject({ dirty: false });
    expect(p.file().problem).toBeUndefined();
    expect(text(NET, 'a.json')).toContain('"A": "3.6"');
    // Дальше — обычная работа
    p.edit('3.7');
    await p.live();
    expect(text(NET, 'a.json')).toContain('"A": "3.7"');
    clean();
  });

  it('Ctrl+S: ответ окном, а не вечное ожидание; «Сохранить как…» предлагает живую папку', async () => {
    const p = program();
    await p.open(at(NET, 'a.json'));
    disk.hang(NET);
    p.edit('3.5');
    p.answers.push('dlg.saveAs');
    p.picks.push(at('свой', 'мой.json'));
    await p.waits(p.run({ t: 'file.save' }));
    expect(p.asked.map((q) => q.msg)).toEqual(['MSG-073']);
    expect(p.suggested.at(-1)).toBe(at('свой', 'a.json'));
    expect(p.file()).toMatchObject({ name: 'мой.json', dirty: false });
    expect(p.file().problem).toBeUndefined();
    expect(text('свой', 'мой.json')).toContain('"A": "3.5"');
  });

  it('медленный, но живой диск и большой файл: ни одного сообщения', async () => {
    // Старый формат: сначала копия .bak, потом замена
    writeFileSync(at(NET, 'a.json'), as('control2'));
    const p = program();
    await p.open(at(NET, 'a.json'));
    p.edit('3.5');
    let [answers, waiting] = [0, 0];
    // Каждый ответ — девять секунд
    disk.slow(async () => {
      [answers, waiting] = [answers + 1, waiting + 1];
      await new Promise<void>((done) => void p.clock.setTimeout(done, 0.9 * SILENCE));
      waiting -= 1;
    });
    p.clock.tick(AUTOSAVE.edit);
    for (const until = performance.now() + 4000; p.file().dirty && performance.now() < until; ) {
      await new Promise((done) => setImmediate(done));
      if (waiting > 0) p.clock.tick(0.9 * SILENCE);
    }
    disk.slow(null);
    expect(answers).toBeGreaterThan(20);
    expect([p.file().dirty, p.notices, p.asked]).toEqual([false, [], []]);
    expect(text(NET, 'a.json.bak')).toBe(as('control2'));
  });

  it('компьютер спал посреди записи: это не молчание диска', async () => {
    const p = program();
    await p.open(at(NET, 'a.json'));
    disk.hang(NET);
    p.edit('3.5');
    p.clock.tick(AUTOSAVE.edit);
    await breathe();
    p.clock.sleep(3_600_000);
    expect(p.notices).toEqual([]);
    // А если диск не проснулся и потом — сказать
    p.clock.tick(SILENCE);
    expect(p.notices).toHaveLength(1);
  });
});

describe.each([
  ['обычная замена', 'a.json', () => undefined],
  ['с копией .bak', 'c2.json', () => writeFileSync(at(NET, 'c2.json'), as('control2'))],
])('молчание на любом шаге записи: %s', (_, name, prepare) => {
  beforeEach(prepare);
  /** Прогнать `check` с молчанием на каждом шаге. */
  const every = async (check: (step: string, before: string) => Promise<void>, hang: (after: number) => void) => {
    const steps = await stepsOf(name);
    expect(steps).toContain('rename');
    for (const [after, step] of steps.entries()) {
      // Обычный прогон — главные шаги и каждый четвёртый из прочих; все — TAY4_STEPS=all
      const main = /^(rename|sync|unlink|chmod|writeFile)$/.test(step);
      // Последнее чтение перед самой заменой: здесь дело ещё можно остановить
      const last = steps.slice(after + 1, after + 3).includes('rename');
      if (!main && !last && after % 4 !== 0 && process.env.TAY4_STEPS !== 'all') continue;
      for (const old of names(NET)) rmSync(at(NET, old));
      for (const old of names('свой')) if (old !== 'b.json') rmSync(at('свой', old));
      writeFileSync(at(NET, 'a.json'), example('uc-05.json'));
      writeFileSync(at('свой', 'b.json'), example('uc-01.json'));
      prepare();
      hang(after);
      await check(`${after} ${step}`, text(NET, name));
      disk.clear();
    }
  };
  let after = 0;
  const remember = (n: number) => void (after = n);

  it('«Сохранить как» на живой диск не ждёт; поздний ответ окна не касается', async () => {
    await every(async (step, before) => {
      const p = program();
      await p.open(at(NET, name));
      disk.hang(NET, after);
      await p.stall();
      expect(p.file().problem?.msg, step).toBe('MSG-073');
      await p.now(p.saveAs(at('свой', 'спас.json')));
      expect(p.file(), step).toMatchObject({ name: 'спас.json', dirty: false });
      expect([p.file().problem, p.asked], step).toEqual([undefined, []]);
      // Правка после ухода — в новый файл, и до позднего ответа, и после
      p.edit('4.5');
      await p.live();
      expect(text('свой', 'спас.json'), step).toContain('"A": "4.5"');
      await disk.revive(NET);
      await breathe();
      expect(p.file(), step).toMatchObject({ name: 'спас.json', dirty: false });
      expect(p.file().problem, step).toBeUndefined();
      p.edit('5.5');
      await p.live();
      expect(text('свой', 'спас.json'), step).toContain('"A": "5.5"');
      // Прежний файл цел: либо каким был, либо с правкой, если молчала сама замена
      const left = text(NET, name);
      if (left !== before) expect(left, step).toContain('"A": "3.5"');
      if (!step.endsWith('rename')) expect(left, step).toBe(before);
      clean();
      expect([p.notices.length, p.faults, p.asked], step).toEqual([1, [], []]);
    }, remember);
  }, 30_000);

  it('закрытие без сохранения: вопрос с причиной, а запись потом файла не трогает', async () => {
    await every(async (step, before) => {
      const p = program();
      await p.open(at(NET, name));
      disk.hang(NET, after);
      await p.stall();
      p.answers.push('dlg.dontSave');
      expect(await p.now(p.documents.leave(p.session.id)), step).toBe(p.session.snapshot.variant);
      expect(p.asked, step).toMatchObject([{ msg: 'MSG-062', reason: 'disk_silent' }]);
      p.documents.detach(p.session.id);
      p.host.close(p.session.id);
      await disk.revive(NET);
      await breathe();
      if (!step.endsWith('rename')) expect(text(NET, name), step).toBe(before);
      clean();
      expect(p.faults, step).toEqual([]);
    }, remember);
  }, 30_000);

  it('открыли другой вариант: прежний в его файл не попадёт', async () => {
    await every(async (step) => {
      const p = program();
      await p.open(at(NET, name));
      disk.hang(NET, after);
      await p.stall();
      p.edit('3.9');
      // Ctrl+S встал в очередь за повисшей записью: в новый файл он попасть не должен
      p.answers.push('dlg.ok', 'dlg.dontSave');
      await p.now(p.run({ t: 'file.save' }));
      await p.now(p.open(at('свой', 'b.json')));
      expect(p.file(), step).toMatchObject({ name: 'b.json', dirty: false });
      expect(p.file().problem, step).toBeUndefined();
      p.clock.tick(5 * SILENCE);
      await breathe();
      await disk.revive(NET);
      await p.live(AUTOSAVE.retry);
      expect(text('свой', 'b.json'), step).toBe(example('uc-01.json'));
      expect(p.letter(), step).not.toBe('3.9');
    }, remember);
  }, 30_000);

  it('другое окно берёт брошенный файл: сначала отказ, потом — уже после поздней записи', async () => {
    await every(async (step) => {
      const p = program();
      await p.open(at(NET, name));
      disk.hang(NET, after);
      await p.stall();
      await p.now(p.saveAs(at('свой', 'спас.json')));
      const other = p.window();
      const opening = p.open(at(NET, name), other);
      await breathe();
      p.clock.tick(2 * SILENCE);
      await p.now(opening);
      expect(p.asked, step).toMatchObject([{ msg: 'MSG-027', reason: 'disk_silent' }]);
      expect(p.file(other).name, step).toBeNull();
      await disk.revive(NET);
      await breathe();
      await p.now(p.open(at(NET, name), other));
      expect(p.file(other).name, step).toBe(name);
      p.edit('7.5', other);
      await p.now(p.run({ t: 'file.save' }, other));
      await breathe();
      // Поздняя запись не легла поверх новой
      expect(text(NET, name), step).toContain('"A": "7.5"');
      expect(p.asked.length, step).toBe(1);
      clean();
    }, remember);
  }, 30_000);
});

// Ответ на один вызов ещё в пути, а на остальные диск уже отвечает
describe('диск ожил, а прежняя запись ещё нет', () => {
  it('её файл не берёт ни другое окно, ни своё: она легла бы поверх нового', async () => {
    const p = program();
    await p.open(at(NET, 'a.json'));
    disk.hold(NET, 'rename');
    await p.stall();
    await p.now(p.saveAs(at('свой', 'спас.json')));
    const other = p.window();
    p.answers.push('dlg.ok', 'dlg.ok');
    await p.now(p.open(at(NET, 'a.json'), other));
    await p.now(p.saveAs(at(NET, 'a.json')));
    expect(p.asked).toMatchObject([
      { msg: 'MSG-027', reason: 'disk_silent' },
      { msg: 'MSG-060', reason: 'disk_silent' },
    ]);
    expect([p.file().name, p.file(other).name]).toEqual(['спас.json', null]);
    await disk.revive(NET);
    await breathe();
    await p.now(p.open(at(NET, 'a.json'), other));
    p.edit('7.5', other);
    await p.now(p.run({ t: 'file.save' }, other));
    expect(text(NET, 'a.json')).toContain('"A": "7.5"');
    clean();
  });

  it('запись ещё не молчит, а медлит: другое окно дождётся её и откроет файл', async () => {
    const p = program();
    await p.open(at(NET, 'a.json'));
    disk.hold(NET, 'rename');
    p.edit('3.5');
    p.clock.tick(AUTOSAVE.edit);
    await breathe();
    // Окно закрыли системой, вопросов не задавая
    p.documents.detach(p.session.id);
    p.host.close(p.session.id);
    const other = p.window();
    const opening = p.open(at(NET, 'a.json'), other);
    await breathe();
    expect(p.file(other).name).toBeNull();
    await disk.revive(NET);
    await p.now(opening);
    expect([p.file(other).name, p.letter(other), p.asked]).toEqual(['a.json', '3.5', []]);
  });

  it('под своим же именем: отказ, а не вторая запись рядом с первой', async () => {
    const p = program();
    await p.open(at(NET, 'a.json'));
    disk.hold(NET, 'rename');
    await p.stall();
    p.edit('3.6');
    p.answers.push('dlg.ok');
    await p.now(p.saveAs(at(NET, 'a.json')));
    expect(p.asked).toMatchObject([{ msg: 'MSG-060', reason: 'disk_silent' }]);
    expect(names(NET).filter((name) => name.endsWith('.tmp'))).toHaveLength(1);
    await disk.revive(NET);
    await p.live();
    expect(text(NET, 'a.json')).toContain('"A": "3.6"');
    expect(p.file()).toMatchObject({ name: 'a.json', dirty: false });
  });

  it('«Сохранить как» под своим именем не дождалось диска: автозапись идёт после него, а не рядом', async () => {
    const p = program();
    await p.open(at(NET, 'a.json'));
    p.edit('3.5');
    disk.hold(NET, 'rename');
    p.answers.push('dlg.ok');
    await p.waits(p.saveAs(at(NET, 'a.json')));
    expect(p.asked).toMatchObject([{ msg: 'MSG-060', reason: 'disk_silent' }]);
    p.edit('3.6');
    p.clock.tick(AUTOSAVE.edit);
    await breathe();
    expect(names(NET).filter((name) => name.endsWith('.tmp'))).toHaveLength(1);
    p.clock.tick(SILENCE);
    expect(p.file().problem?.msg).toBe('MSG-073');
    await disk.revive(NET);
    await breathe();
    await p.live(AUTOSAVE.retry);
    expect(text(NET, 'a.json')).toContain('"A": "3.6"');
    expect(p.file()).toMatchObject({ name: 'a.json', dirty: false });
    expect(p.file().problem).toBeUndefined();
    clean();
  });

  it('«Сохранить как» не дождалось нового диска, а он всё же записал: окно при прежнем файле', async () => {
    const p = program();
    await p.open(at('свой', 'b.json'));
    p.edit('3.5');
    await p.live();
    disk.hold(NET, 'rename');
    p.answers.push('dlg.ok');
    await p.waits(p.saveAs(at(NET, 'новый.json')));
    p.edit('4.5');
    await disk.revive(NET);
    await breathe();
    expect(p.file()).toMatchObject({ name: 'b.json', dirty: true });
    await p.live();
    expect(text('свой', 'b.json')).toContain('"A": "4.5"');
    expect(text(NET, 'новый.json')).toContain('"A": "3.5"');
  });

  it('диск ответил, но запись ещё идёт: сообщение уходит сразу', async () => {
    const p = program();
    await p.open(at(NET, 'a.json'));
    disk.hold(NET, 'sync');
    await p.stall();
    expect(p.file().problem?.msg).toBe('MSG-073');
    const answered = disk.revive(NET);
    disk.hold(NET, 'rename');
    await answered;
    await breathe();
    expect(disk.stuck(NET)).toEqual(['rename']);
    expect(p.file()).toMatchObject({ dirty: true });
    expect(p.file().problem).toBeUndefined();
  });

  it('диск молчал посреди последней сверки, а файл тем временем изменили: сверка повторяется', async () => {
    const steps = await stepsOf('a.json');
    // Последний вызов перед заменой: содержимое уже прочитано
    const last = steps.indexOf('rename') - 1;
    expect(steps[last]).toBe('close');
    const p = program();
    await p.open(at(NET, 'a.json'));
    disk.hang(NET, last);
    await p.stall('3.8');
    writeFileSync(at(NET, 'a.json'), example('uc-04.json'));
    await disk.revive(NET);
    await breathe();
    expect(p.asked.map((q) => q.msg)).toEqual(['MSG-068']);
    expect(text(NET, 'a.json')).toBe(example('uc-04.json'));
    expect(p.letter()).toBe('3.8');
  });

  it('правка, пока «Сохранить как» пишет: дописывается в новый файл сама', async () => {
    const p = program();
    await p.open(at('свой', 'b.json'));
    p.edit('3.5');
    disk.hold(NET, 'sync');
    const saving = p.saveAs(at(NET, 'новый.json'));
    await breathe();
    p.edit('3.6');
    p.clock.tick(AUTOSAVE.edit);
    await breathe();
    await disk.revive(NET);
    await p.now(saving);
    await breathe();
    expect(p.file()).toMatchObject({ name: 'новый.json', dirty: false });
    expect(text(NET, 'новый.json')).toContain('"A": "3.6"');
    expect(p.asked).toEqual([]);
  });
});

describe('всё остальное, пока диск молчит', () => {
  it('правка в разгар ожидания: в новый файл уходит последняя', async () => {
    const p = program();
    await p.open(at(NET, 'a.json'));
    disk.hang(NET, 3);
    await p.stall('3.5');
    p.edit('3.6');
    await p.now(p.saveAs(at('свой', 'спас.json')));
    p.edit('3.7');
    await p.live();
    expect(text('свой', 'спас.json')).toContain('"A": "3.7"');
    await disk.revive(NET);
    await breathe();
    expect([p.letter(), p.file().dirty]).toEqual(['3.7', false]);
  });

  it('закрытие сразу после правки: ждём один срок, и «Отмена» оставляет окно', async () => {
    const p = program();
    await p.open(at(NET, 'a.json'));
    disk.hang(NET);
    p.edit('3.5');
    p.answers.push('dlg.cancel');
    expect(await p.waits(p.documents.leave(p.session.id))).toBeNull();
    expect(p.asked).toMatchObject([{ msg: 'MSG-062', reason: 'disk_silent' }]);
    await disk.revive(NET);
    await p.live();
    expect(text(NET, 'a.json')).toContain('"A": "3.5"');
    expect(await p.now(p.documents.leave(p.session.id))).not.toBeNull();
    expect(p.asked).toHaveLength(1);
  });

  it('закрытие без правок: своё записано, а сверить нельзя — вопросов нет', async () => {
    const p = program();
    await p.open(at(NET, 'a.json'));
    p.edit('3.5');
    await p.live();
    disk.hang(NET);
    expect(await p.waits(p.documents.leave(p.session.id))).toBe(p.session.snapshot.variant);
    expect(p.asked).toEqual([]);
  });

  it('спасение: «Сохранить как» и последнее средство не ждут', async () => {
    const p = program();
    await p.open(at(NET, 'a.json'));
    disk.hang(NET, 2);
    await p.stall();
    p.answers.push('dlg.saveAs');
    p.picks.push(at('свой', 'спас.json'));
    expect(await p.now(p.documents.rescue(p.session.id))).toBeNull();
    expect(text('свой', 'спас.json')).toContain('"A": "3.5"');
  });

  it('спросить не удаётся: вариант — в папке данных', async () => {
    const p = program();
    await p.open(at(NET, 'a.json'));
    disk.hang(NET, 2);
    await p.stall();
    // Спросить нельзя: сбой за сбоем
    p.answers.push(...Array<Key>(3).fill('dlg.saveAs'));
    p.picks.shift = () => {
      throw new Error('диалога нет');
    };
    const saved = await p.now(p.documents.rescue(p.session.id));
    expect(saved).toBe(at('свой', 'a — спасено.json'));
    expect(text('свой', 'a — спасено.json')).toContain('"A": "3.5"');
  });

  it('«Сохранить как» под тем же именем: двух записей в один файл не бывает', async () => {
    const p = program();
    await p.open(at(NET, 'a.json'));
    disk.hang(NET, 4);
    await p.stall();
    const stuck = disk.stuck(NET).length;
    p.answers.push('dlg.ok');
    const again = p.saveAs(at(NET, 'a.json'));
    await breathe();
    p.clock.tick(SILENCE);
    await p.now(again);
    expect(p.asked).toMatchObject([{ msg: 'MSG-060', reason: 'disk_silent' }]);
    // Разрешался только сам путь
    expect(disk.stuck(NET).length).toBeLessThanOrEqual(stuck + 1);
    await disk.revive(NET);
    await p.live();
    expect(p.file()).toMatchObject({ name: 'a.json', dirty: false });
    expect(text(NET, 'a.json')).toContain('"A": "3.5"');
  });

  it('молчит новый диск, а не прежний: окно остаётся при своём файле', async () => {
    const p = program();
    await p.open(at('свой', 'b.json'));
    p.edit('3.5');
    await p.live();
    const steps = 14;
    for (let after = 0; after < steps; after += 1) {
      const name = `${after}.json`;
      disk.hang(NET, after);
      p.answers.push('dlg.ok');
      const saving = p.saveAs(at(NET, name));
      // Сначала срок вопроса «чей это файл», потом — самой записи
      for (let i = 0; i < 2; i += 1) {
        await breathe();
        p.clock.tick(SILENCE);
      }
      await p.now(saving);
      expect(p.asked.splice(0), name).toMatchObject([{ msg: 'MSG-060', reason: 'disk_silent' }]);
      // Прежняя работа идёт дальше, не дожидаясь
      p.edit(`4.${after + 1}1`);
      await p.live();
      expect(text('свой', 'b.json'), name).toContain(`"A": "4.${after + 1}1"`);
      await disk.revive(NET);
      await breathe();
      expect(p.file(), name).toMatchObject({ name: 'b.json', dirty: false });
      expect(p.file().problem, name).toBeUndefined();
      // Брошенная запись за собой убрала
      if (existsSync(at(NET, name))) expect(text(NET, name), name).not.toBe('');
      clean();
    }
  });

  it('открыть с молчащего диска: отказ с причиной, окно свободно, повтор потоков не занимает', async () => {
    const p = program();
    disk.hang(NET);
    await p.waits(p.open(at(NET, 'a.json')));
    const calls = unanswered();
    // О том же файле уже спросили и не дождались: второго срока нет
    await p.now(p.open(at(NET, 'a.json')));
    expect(p.asked).toMatchObject([
      { msg: 'MSG-027', reason: 'disk_silent' },
      { msg: 'MSG-027', reason: 'disk_silent' },
    ]);
    expect(unanswered()).toBe(calls);
    await p.now(p.open(at('свой', 'b.json')));
    expect(p.file().name).toBe('b.json');
    await disk.revive(NET);
    await breathe();
    expect([p.file().name, unanswered()]).toEqual(['b.json', 0]);
  });

  it('молчит папка данных: «Новый вариант» — без имени', async () => {
    const p = program(NET);
    disk.hang(NET);
    await p.waits(p.run({ t: 'file.new' }));
    expect(p.file()).toMatchObject({ name: null, dirty: false });
  });

  it('вопрос о потерях ждёт пользователя сколько угодно: диск тут ни при чём', async () => {
    const p = program();
    await p.open(at('свой', 'b.json'));
    p.edit('3.5');
    let answer: (key: Key) => void = () => undefined;
    p.answers.shift = () => new Promise<Key>((done) => (answer = done)) as never;
    const saving = p.saveAs(at('свой', 'b.vrt'));
    await breathe();
    p.clock.tick(100 * SILENCE);
    await breathe();
    answer('dlg.save');
    await p.now(saving);
    expect([p.file().name, p.asked.map((q) => q.msg)]).toEqual(['b.vrt', ['MSG-059']]);
  });
});

const letterIn = (...names: string[]) => /"A": "([^"]*)"/.exec(text(...names))?.[1];

it('две записи ждали диск и обе увидели чужую версию, ответ — «Заменить»: правки дальше пишутся, окно закрывается', async () => {
  const p = program();
  await p.open(at(NET, 'a.json'));
  disk.hang(NET);
  await p.stall();
  // Ctrl+S встаёт в очередь за автозаписью
  await p.now(p.run({ t: 'file.save' }));
  writeFileSync(at(NET, 'a.json'), example('uc-05.json').replace(/"A": "[^"]*"/, '"A": "9.5"'));
  p.answers.push('dlg.replace');
  await disk.revive(NET);
  await breathe();
  await p.live();
  expect(p.asked.map((q) => q.msg)).toEqual(['MSG-073', 'MSG-068']);
  expect(letterIn(NET, 'a.json')).toBe('3.5');
  p.edit('3.8');
  await p.live();
  expect(letterIn(NET, 'a.json')).toBe('3.8');
  // Проверять только после записи: без неё закрытие крутилось бы без конца
  p.edit('3.9');
  expect(await p.now(p.documents.leave(p.session.id))).toBe(p.session.snapshot.variant);
  expect(letterIn(NET, 'a.json')).toBe('3.9');
});

describe('файл берут с диска, пока в него идёт запись, от которой отказались', () => {
  it.each(['rename', 'sync', 'open', 'writeFile'])('свой файл открыли заново, повис %s: окно и файл не расходятся', async (step) => {
    const p = program();
    await p.open(at(NET, 'a.json'));
    const was = letterIn(NET, 'a.json');
    disk.hold(NET, step);
    await p.stall();
    p.answers.push('dlg.dontSave');
    await p.now(p.open(at(NET, 'a.json')));
    // Чем кончится запись, неизвестно: файл не берут, правка остаётся в окне
    expect(p.asked).toMatchObject([
      { msg: 'MSG-062', reason: 'disk_silent' },
      { msg: 'MSG-027', reason: 'disk_silent' },
    ]);
    expect([p.letter(), p.file().dirty]).toEqual(['3.5', true]);
    await disk.revive(NET);
    await p.live();
    expect([p.letter(), p.file().dirty, letterIn(NET, 'a.json')]).toEqual(['3.5', false, '3.5']);
    expect(p.file().problem).toBeUndefined();
    // Диск жив: теперь прежняя версия или правка — но одна и та же в окне и в файле
    await p.now(p.open(at(NET, 'a.json')));
    expect(p.letter()).toBe(letterIn(NET, 'a.json'));
    expect(was).not.toBe('3.5');
    clean();
  });

  it('отказ от правки, а «Сохранить» ещё ждёт очереди: в файл она не попадает', async () => {
    const p = program();
    await p.open(at(NET, 'a.json'));
    const was = letterIn(NET, 'a.json');
    disk.hold(NET, 'sync');
    await p.stall();
    p.answers.push('dlg.ok');
    await p.now(p.run({ t: 'file.save' }));
    // Диск оживает, пока пользователь отвечает
    p.answers.push(disk.revive(NET).then(() => 'dlg.dontSave' as const));
    disk.hold(NET, 'sync');
    await p.now(p.open(at(NET, 'a.json')));
    await p.live(AUTOSAVE.retry);
    if (p.letter() !== '3.5') expect([p.letter(), letterIn(NET, 'a.json')]).toEqual([was, was]);
    expect(p.letter()).toBe(letterIn(NET, 'a.json'));
    clean();
  });

  it('чужой файл, а прежний вариант сохранить решили в него же: замена повисла — не открывается', async () => {
    const p = program();
    p.edit('3.5');
    disk.hold(NET, 'rename');
    p.answers.push('dlg.saveAs', null, 'dlg.dontSave');
    p.picks.push(at(NET, 'a.json'), at(NET, 'a.json'));
    const opening = p.run({ t: 'file.open', window: 'same' });
    await breathe();
    p.clock.tick(SILENCE);
    await p.now(opening);
    expect(p.asked.map((q) => `${q.msg} ${q.reason ?? ''}`)).toEqual([
      'MSG-062 ',
      'MSG-060 disk_silent',
      'MSG-062 ',
      'MSG-027 disk_silent',
    ]);
    expect([p.file().name, p.letter(), p.file().dirty]).toEqual([null, '3.5', true]);
    await disk.revive(NET);
    await breathe();
    await p.now(p.open(at(NET, 'a.json')));
    expect(p.asked.at(-1)?.msg).toBe('MSG-062');
    expect([p.file().name, p.letter()]).toEqual([null, '3.5']);
  });
});

it('брошенная запись держит и файл, который только заводила', async () => {
  // Старый формат правку не хранит: автозапись заводит рядом `.json` и виснет на его замене
  writeFileSync(at(NET, 'ЛР.vrt'), as('vrt'));
  const p = program();
  await p.open(at(NET, 'ЛР.vrt'));
  disk.hold(NET, 'rename');
  p.host.run(p.session.id, { t: 'edit.param', position: 'R', type: 10, index: 0, text: '1.23456789' });
  p.clock.tick(AUTOSAVE.edit);
  await breathe();
  p.clock.tick(SILENCE);
  p.answers.push('dlg.dontSave');
  await p.now(p.open(at('свой', 'b.json')));
  p.edit('7.5');
  await p.now(p.saveAs(at(NET, 'ЛР.json')));
  expect(p.asked.at(-1)).toMatchObject({ msg: 'MSG-060', reason: 'disk_silent' });
  await disk.revive(NET);
  await breathe();
  await p.now(p.saveAs(at(NET, 'ЛР.json')));
  expect(p.file()).toMatchObject({ name: 'ЛР.json', dirty: false });
  expect(letterIn(NET, 'ЛР.json')).toBe('7.5');
  clean();
});

it('автозапись виснет, заводя соседний файл, а «Сохранить как» — в него же: второй записи рядом нет', async () => {
  writeFileSync(at(NET, 'ЛР.vrt'), as('vrt'));
  const p = program();
  await p.open(at(NET, 'ЛР.vrt'));
  disk.hold(NET, 'rename');
  p.host.run(p.session.id, { t: 'edit.param', position: 'R', type: 10, index: 0, text: '1.23456789' });
  p.clock.tick(AUTOSAVE.edit);
  await breathe();
  p.clock.tick(SILENCE);
  await p.now(p.saveAs(at(NET, 'ЛР.json')));
  expect(p.asked).toMatchObject([{ msg: 'MSG-060', reason: 'disk_silent' }]);
  await disk.revive(NET);
  await p.live();
  expect(p.file()).toMatchObject({ name: 'ЛР.json', dirty: false });
  expect(text(NET, 'ЛР.json')).toContain('1.23456789');
  clean();
});

it('спасение: прежняя запись ожила и увела вариант в соседний файл, а спасённый всё равно пишется', async () => {
  writeFileSync(at(NET, 'ЛР.vrt'), as('vrt'));
  const p = program();
  await p.open(at(NET, 'ЛР.vrt'));
  disk.hold(NET, 'rename');
  p.host.run(p.session.id, { t: 'edit.param', position: 'R', type: 10, index: 0, text: '1.23456789' });
  p.clock.tick(AUTOSAVE.edit);
  await breathe();
  p.clock.tick(SILENCE);
  p.answers.push(...Array<Key>(3).fill('dlg.saveAs'));
  p.picks.shift = () => {
    throw new Error('диалога нет');
  };
  disk.hold('спасено', 'sync');
  const saving = p.documents.rescue(p.session.id);
  await breathe();
  await disk.revive(NET);
  await breathe();
  await disk.revive('спасено');
  const saved = await p.now(saving);
  expect(saved?.startsWith(at('свой'))).toBe(true);
  expect(readFileSync(saved ?? '', 'utf8')).toContain('1.23456789');
});

it('окно закрылось, пока другое берёт его файл: отказ с причиной, а не тишина', async () => {
  for (let turns = 0; turns < 24; turns += 1) {
    writeFileSync(at(NET, 'a.json'), example('uc-05.json'));
    writeFileSync(at('свой', 'c.json'), example('uc-05.json'));
    const p = program();
    // Уже есть брошенная запись в другой файл: пока о ней спрашивают диск, владелец уходит
    const [third, other] = [p.window(), p.window()];
    await p.open(at('свой', 'c.json'), third);
    await p.open(at(NET, 'a.json'));
    disk.hold('c.json', 'rename');
    disk.hold(NET, 'rename');
    p.edit('3.5', third);
    await p.stall();
    p.documents.detach(third.id);
    p.host.close(third.id);
    p.answers.push('dlg.goTo');
    const before = disk.asked(NET).length;
    const work = turns % 2 ? p.open(at(NET, 'a.json'), other) : p.saveAs(at(NET, 'a.json'), other);
    // Владелец уходит на каждом шаге чужого вопроса по очереди
    let done = false;
    void work.finally(() => (done = true));
    while (!done && disk.asked(NET).length < before + turns / 2) await new Promise((go) => setImmediate(go));
    p.documents.detach(p.session.id);
    p.host.close(p.session.id);
    await p.now(work);
    expect(p.activated, `оборот ${turns}`).not.toContain(0);
    expect(p.asked.length + p.activated.length, `оборот ${turns}`).toBeGreaterThan(0);
    await disk.revive('c.json');
    await disk.revive(NET);
    await breathe();
  }
});

describe('«Сохранить как» создаёт выбранный файл всегда', () => {
  /** Первая запись ждёт `go`: автозапись застигнута посреди дела. */
  const paused = () => {
    let go: () => void = () => undefined;
    const wait = new Promise<void>((done) => (go = done));
    let first = true;
    const hooks: Hooks = {
      write: async (file, data) => {
        if (first) {
          first = false;
          await wait;
        }
        await file.writeFile(data);
      },
      rename: async (from, to) => (await import('node:fs/promises')).rename(from, to),
    };
    return { hooks, go: () => go() };
  };
  /** `.vrt` с правкой, которой старый формат не хранит: автозапись создаёт рядом `.json`. */
  const outgrown = async (p: ReturnType<typeof program>) => {
    writeFileSync(at('свой', 'ЛР.vrt'), as('vrt'));
    await p.open(at('свой', 'ЛР.vrt'));
    p.host.run(p.session.id, { t: 'edit.param', position: 'R', type: 10, index: 0, text: '1.23456789' });
    p.clock.tick(AUTOSAVE.edit);
    await breathe();
  };

  it('пока ждали очереди, автозапись перевела вариант в соседний файл', async () => {
    const { hooks, go } = paused();
    const p = program('свой', hooks);
    writeFileSync(at('свой', 'ЛР.vrt'), as('vrt'));
    await p.open(at('свой', 'ЛР.vrt'));
    p.host.run(p.session.id, { t: 'edit.param', position: 'R', type: 10, index: 0, text: '1.23456789' });
    p.clock.tick(AUTOSAVE.edit);
    await breathe();
    const saving = p.saveAs(at('свой', 'выбранное.json'));
    await breathe();
    go();
    await p.now(saving);
    expect(p.asked).toEqual([]);
    expect(p.file()).toMatchObject({ name: 'выбранное.json', dirty: false });
    expect(names('свой')).toContain('выбранное.json');
    expect(text('свой', 'выбранное.json')).toContain('1.23456789');
  });

  it('выбрали имя своего файла, а он перестал быть своим: чужая версия в нём всё равно копируется', async () => {
    const { hooks, go } = paused();
    const p = program('свой', hooks);
    await p.run({ t: 'file.new' });
    expect(p.file().name).toBe('Вариант 1.json');
    // Имя заняла другая программа: автозапись переходит на следующий номер
    const foreign = example('uc-05.json').replace(/"A": "[^"]*"/, '"A": "9.5"');
    writeFileSync(at('свой', 'Вариант 1.json'), foreign);
    p.edit('3.5');
    p.clock.tick(AUTOSAVE.edit);
    await breathe();
    const saving = p.saveAs(at('свой', 'Вариант 1.json'));
    await breathe();
    go();
    await p.now(saving);
    expect(p.file()).toMatchObject({ name: 'Вариант 1.json', dirty: false });
    expect(letterIn('свой', 'Вариант 1.json')).toBe('3.5');
    expect(text('свой', 'Вариант 1.json.bak')).toBe(foreign);
  });

  it('выбран тот самый соседний файл: одна запись после другой', async () => {
    const { hooks, go } = paused();
    const p = program('свой', hooks);
    writeFileSync(at('свой', 'ЛР.vrt'), as('vrt'));
    await p.open(at('свой', 'ЛР.vrt'));
    p.host.run(p.session.id, { t: 'edit.param', position: 'R', type: 10, index: 0, text: '1.23456789' });
    p.clock.tick(AUTOSAVE.edit);
    await breathe();
    const saving = p.saveAs(at('свой', 'ЛР.json'));
    await breathe();
    go();
    await p.now(saving);
    expect(p.file()).toMatchObject({ name: 'ЛР.json', dirty: false });
    expect(names('свой')).toEqual(['b.json', 'ЛР.json', 'ЛР.vrt']);
    clean('свой');
  });

  it('разовая выгрузка в CONTROL 2 — тоже', async () => {
    const p = program();
    await outgrown(p);
    p.picks.push(at('свой', 'для старой.json'));
    p.answers.push('dlg.save');
    await p.now(p.run({ t: 'file.saveControl2' }));
    expect(names('свой')).toContain('для старой.json');
  });

  it('«Заменить» ждало очереди, а вариант ушёл в новый файл: там чужая версия не затирается без вопроса', async () => {
    const foreign = example('uc-05.json').replace(/"A": "[^"]*"/, '"A": "9.7"');
    const { hooks, go } = paused();
    const { rename } = hooks;
    hooks.rename = async (from, to) => {
      await rename(from, to);
      // Сразу после записи новый файл меняет другая программа
      if (to.endsWith('новый.json')) writeFileSync(to, foreign);
    };
    const p = program('свой', hooks);
    writeFileSync(at('свой', 'a.json'), example('uc-05.json'));
    await p.open(at('свой', 'a.json'));
    writeFileSync(at('свой', 'a.json'), foreign.replace('9.7', '9.5'));
    let answer: (key: Key) => void = () => undefined;
    p.answers.push(new Promise<Key>((done) => (answer = done)));
    p.edit('3.6');
    p.clock.tick(AUTOSAVE.edit);
    await breathe();
    expect(p.asked.map((q) => q.msg)).toEqual(['MSG-068']);
    const saving = p.saveAs(at('свой', 'новый.json'));
    await breathe();
    answer('dlg.replace');
    await breathe();
    go();
    await p.now(saving);
    await breathe();
    expect(text('свой', 'новый.json')).toBe(foreign);
    expect(p.asked.map((q) => q.msg)).toEqual(['MSG-068', 'MSG-068']);
    expect(p.letter()).toBe('3.6');
  });

  it('«Заменить» отвечали о прежнем файле: чужая версия нового не затирается без вопроса', async () => {
    const p = program();
    await p.open(at('свой', 'b.json'));
    p.edit('3.5');
    await p.live();
    const foreign = example('uc-05.json').replace(/"A": "[^"]*"/, '"A": "9.5"');
    writeFileSync(at('свой', 'b.json'), foreign);
    let answer: (key: Key) => void = () => undefined;
    p.answers.push(new Promise<Key>((done) => (answer = done)));
    p.edit('3.6');
    p.clock.tick(AUTOSAVE.edit);
    await breathe();
    expect(p.asked.map((q) => q.msg)).toEqual(['MSG-068']);
    // Вопрос на экране, а вариант ушёл в другой файл — и там тоже чужая версия
    await p.now(p.saveAs(at('свой', 'новый.json')));
    const other = foreign.replace('9.5', '9.7');
    writeFileSync(at('свой', 'новый.json'), other);
    answer('dlg.replace');
    await breathe();
    await p.live();
    expect(p.asked.map((q) => q.msg)).toEqual(['MSG-068', 'MSG-068']);
    expect([text('свой', 'b.json'), text('свой', 'новый.json')]).toEqual([foreign, other]);
  });
});

describe('молчащий диск не занимает все потоки', () => {
  /** Повторить команду много раз и вернуть, сколько вызовов висит. */
  const many = async (p: ReturnType<typeof program>, command: (i: number) => Promise<unknown>) => {
    for (let i = 0; i < 12; i += 1) {
      let done = false;
      const work = command(i).finally(() => (done = true));
      for (let terms = 0; terms < 4 && !done; terms += 1) {
        await breathe();
        if (!done) p.clock.tick(SILENCE);
      }
      await p.now(work);
    }
    return unanswered();
  };
  /** Живой диск при этом работает, а оживший — снова свой. */
  const works = async (p: ReturnType<typeof program>) => {
    await p.now(p.saveAs(at('свой', 'живой.json')));
    expect(p.file()).toMatchObject({ name: 'живой.json', dirty: false });
    await disk.revive(NET);
    await breathe();
    expect(unanswered()).toBe(0);
    await p.now(p.open(at(NET, 'a.json')));
    expect(p.file().name).toBe('a.json');
  };

  it('папка данных: «Сохранить» и «Сохранить как» снова и снова', async () => {
    const p = program(NET);
    p.edit('3.5');
    disk.hang(NET);
    expect(await many(p, (i) => p.run({ t: i % 2 ? 'file.saveAs' : 'file.save' }))).toBeLessThanOrEqual(1);
    await works(p);
  });

  it('имя без расширения', async () => {
    const p = program();
    p.edit('3.5');
    disk.hang(NET);
    expect(await many(p, () => p.saveAs(at(NET, 'мой')))).toBeLessThanOrEqual(1);
    await works(p);
  });

  it('разные файлы одного диска: дальше четырёх — отказ сразу', async () => {
    const p = program();
    p.edit('3.5');
    disk.hang(NET);
    expect(await many(p, (i) => p.open(at(NET, `${i}.json`)))).toBe(4);
    const from = p.clock.now();
    await p.now(p.open(at(NET, 'ещё.json')));
    expect(p.asked.at(-1)).toMatchObject({ msg: 'MSG-027', reason: 'disk_silent' });
    expect(p.clock.now()).toBe(from);
    await works(p);
  });

  it('повисло несколько вызовов, но диск ответил: он снова в деле', async () => {
    const p = program();
    disk.hang(NET);
    await many(p, (i) => p.open(at(NET, `${i}.json`)));
    const { length } = disk.stuck(NET);
    expect(length).toBe(4);
    await disk.revive(NET);
    await breathe();
    disk.hold(NET, 'rename');
    await p.now(p.open(at(NET, 'a.json')));
    await p.stall();
    await p.now(p.open(at('свой', 'b.json')).catch(() => undefined));
    expect(p.asked.at(-1)?.reason).toBe('disk_silent');
  });
});

describe('один живой диск рядом с мёртвыми', () => {
  it('два мёртвых диска, четыре окна с правкой: живая папка под тем же корнем открывается сама', async () => {
    const dead = ['ДИСК1', 'ДИСК2'];
    const p = program();
    const windows: Session[] = [];
    for (const mark of dead) {
      disk.volume(mark);
      mkdirSync(at(mark));
      for (const name of ['1.json', '2.json']) {
        writeFileSync(at(mark, name), example('uc-05.json'));
        const window = p.window();
        await p.open(at(mark, name), window);
        windows.push(window);
      }
    }
    // Уборка после открытия кончилась: дальше никто не ответит
    await breathe();
    for (const mark of dead) disk.hang(mark);
    for (const window of windows) p.edit('3.5', window);
    p.clock.tick(AUTOSAVE.edit);
    await breathe();
    p.clock.tick(SILENCE);
    await breathe();
    // Диски неотличимы: общая у них и у живой папки только вышестоящая
    await p.now(p.saveAs(at('свой', 'сразу.json'), windows[0]));
    expect(p.asked.at(-1)).toMatchObject({ msg: 'MSG-060', reason: 'disk_silent' });
    p.clock.tick(SILENCE);
    await breathe();
    for (const [i, window] of windows.entries()) {
      await p.now(p.saveAs(at('свой', `спас${i}.json`), window));
      expect(p.file(window)).toMatchObject({ name: `спас${i}.json`, dirty: false });
      expect(letterIn('свой', `спас${i}.json`)).toBe('3.5');
    }
    for (const mark of dead) await disk.revive(mark);
    await breathe();
    expect(unanswered()).toBe(0);
  });

  it('сутки молчания, автозапись и команды не прекращаются: повисших не прибавляется', async () => {
    const p = program();
    await p.open(at(NET, 'a.json'));
    p.edit('3.5');
    disk.hang(NET);
    let most = 0;
    for (let i = 0; i < 200; i += 1) {
      p.edit(`3.${i + 10}`);
      const work = p.open(at(NET, `${i}.json`), p.session);
      let done = false;
      void work.finally(() => (done = true));
      for (let terms = 0; terms < 6 && !done; terms += 1) {
        await breathe();
        if (!done) p.clock.tick(SILENCE);
      }
      await p.now(work);
      p.clock.tick(7 * 60_000);
      await breathe();
      most = Math.max(most, unanswered());
    }
    // Запись варианта, четыре файла, пробный вызов — и всё
    expect(most).toBeLessThanOrEqual(6);
    await p.now(p.saveAs(at('свой', 'живой.json')));
    expect(p.file()).toMatchObject({ name: 'живой.json', dirty: false });
  }, 30_000);
});

describe('чей это файл, когда диск молчит', () => {
  it('вопросы на счету и дальше четырёх не идут, а молчание — не «папки нет»', async () => {
    const clock = new FakeClock();
    const names = new Names(clock);
    disk.hang(NET);
    const ask = async (path: string, held: string) => {
      const owners = names.owners(path, [[held, 7]]);
      await breathe();
      clock.tick(LIMIT);
      return owners;
    };
    const mine = at('свой', 'b.json');
    for (const name of ['1', '2', '3', '4']) expect(await ask(at(NET, name, 'x.json'), mine)).toEqual([]);
    expect(unanswered()).toBe(4);
    // Диска не спросили, места не узнать: одно имя — один файл. Два окна на файл хуже лишнего отказа
    expect(await ask(at(NET, '5', 'x.json'), at(NET, '6', 'x.json'))).toEqual([7]);
    expect(unanswered()).toBe(4);
  });
});

it('медленный сброс: чем больше файл, тем дольше, но не один вызов на всё', async () => {
  const p = program();
  let [dirty, waiting, longest] = [0, 0, 0];
  // 256 КБ за 2 секунды: четыре мегабайта разом — 32 секунды
  disk.slow(async (name) => {
    if (name === 'writeFile') dirty += 1;
    if (name !== 'sync') return;
    const ms = dirty * 2000;
    [dirty, waiting, longest] = [0, waiting + 1, Math.max(longest, ms)];
    await new Promise<void>((done) => void p.clock.setTimeout(done, ms));
    waiting -= 1;
  });
  const drive = async <T>(work: Promise<T>): Promise<T> => {
    let done = false;
    void work.finally(() => (done = true)).catch(() => undefined);
    for (const until = performance.now() + 8000; !done && performance.now() < until; ) {
      await new Promise((go) => setImmediate(go));
      if (waiting > 0) p.clock.tick(1000);
    }
    return p.now(work);
  };
  const data = Buffer.alloc(4 * 1024 * 1024, 'я');
  const path = at('свой', 'большой.json');
  expect(await drive(patient(p.clock, (task) => writeAtomic(path, data, { task })))).toBe(true);
  expect(await drive(patient(p.clock, (task) => backup(path, digestOf(data), undefined, task)))).toBe(`${path}.bak`);
  expect(longest).toBeLessThan(SILENCE);
  disk.slow(null);
});

describe('журнал', () => {
  it('его диск молчит: программа не ждёт, висит один вызов, лишнее отбрасывается', async () => {
    const clock = new FakeClock();
    const journal = new Journal(at(NET, 'logs', 'control.log'), clock);
    disk.hang(NET);
    for (let i = 0; i < 1000; i += 1) journal.write({ e: 'quit' });
    await breathe();
    clock.tick(3 * SILENCE);
    await breathe();
    for (let i = 0; i < 1000; i += 1) journal.write({ e: 'quit' });
    expect(unanswered()).toBe(1);
    await disk.revive(NET);
    await journal.idle();
    const lines = text(NET, 'logs', 'control.log').trimEnd().split('\n');
    expect(lines.length).toBeGreaterThan(100);
    expect(lines.length).toBeLessThan(500);
    for (const one of lines) expect(JSON.parse(one)).toMatchObject({ e: 'quit' });
  });

  it('записи идут по порядку, полный файл уходит в «.1», копия — со всеми', async () => {
    const path = at('свой', 'control.log');
    writeFileSync(path, 'x'.repeat(1_000_001));
    const journal = new Journal(path, new FakeClock());
    journal.write({ e: 'job', kind: 'process' as never, ms: 1 });
    journal.write({ e: 'job', kind: 'process' as never, ms: 2 });
    await journal.copyTo(at('свой', 'копия.log'));
    expect([...text('свой', 'копия.log').matchAll(/"ms":(\d)/g)].map(([, ms]) => ms)).toEqual(['1', '2']);
    expect(text('свой', 'control.log.1')).toHaveLength(1_000_001);
  });

  it('«Сохранить журнал…»: молчит диск журнала или копии — отказ через один срок', async () => {
    for (const [from, to] of [[NET, 'свой'], ['свой', NET]] as const) {
      const clock = new FakeClock();
      const journal = new Journal(at(from, 'control.log'), clock);
      if (to === NET) {
        journal.write({ e: 'quit' });
        await journal.idle();
      }
      disk.hang(NET);
      if (from === NET) journal.write({ e: 'quit' });
      const copy = journal.copyTo(at(to, 'копия.log')).then(() => 'есть', diskProblem);
      await breathe();
      clock.tick(SILENCE - 1);
      expect(await Promise.race([copy, breathe().then(() => 'ждёт')])).toBe('ждёт');
      clock.tick(1);
      expect(await copy).toMatchObject({ reason: 'disk_silent' });
      await disk.revive(NET);
      await breathe();
      // От копии уже отказались: журнал дописан, а копия с опозданием не появляется
      if (from === NET) expect(existsSync(at('свой', 'копия.log'))).toBe(false);
    }
  });

  it('папка не для записи: журнала нет, и всё', async () => {
    const journal = new Journal(at('свой', 'b.json', 'control.log'), new FakeClock());
    journal.write({ e: 'quit' });
    await journal.idle();
    expect(names('свой')).toEqual(['b.json']);
  });
});
