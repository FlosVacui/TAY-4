// Файл настроек на настоящем диске и задержка сеанса на стенде.
import { existsSync, mkdirSync, mkdtempSync, readFileSync, readdirSync, rmSync, utimesSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { Problem } from '../../contract';
import { LATENCY, createStand, latencyOf } from '../../dev/stand';
import { DEFAULT_SETTINGS, readSettings } from '../../session';
import { folders } from '../../shell/folders';
import { Preferences } from '../../shell/preferences';
import { SILENCE } from '../../shell/pulse';
import { core } from './real';
import { disk } from './silent-disk';
import { FakeClock } from './tools';

vi.mock('node:fs/promises', async (load) => (await import('./silent-disk')).wrap(await load()));

describe('файл настроек (FR-UI-003, ADR-0005)', () => {
  let folder: string;
  let path: string;
  let clock: FakeClock;
  let failures: Problem[];
  const open = (at = path) => new Preferences(at, clock, (reason) => failures.push(reason));
  const text = () => readFileSync(path, 'utf8');
  const saved = () => JSON.parse(text()) as Record<string, unknown>;
  const put = (content: string) => {
    mkdirSync(join(folder, 'own'), { recursive: true });
    writeFileSync(path, content);
  };
  /** Настоящий диск отвечает не за микрозадачи: дождаться, пока делать станет нечего. */
  const rest = async () => {
    for (let i = 0; i < 5 || disk.busy(folder) > 0; i += 1) await new Promise((done) => setTimeout(done, 5));
  };
  beforeEach(() => {
    folder = mkdtempSync(join(tmpdir(), 'tay4-settings-'));
    path = join(folder, 'own', 'settings.json');
    clock = new FakeClock();
    failures = [];
  });
  afterEach(async () => {
    await disk.revive(folder);
    await rest();
    disk.clear();
    rmSync(folder, { recursive: true, force: true });
  });

  it('папка настроек чужая (запуск без замка): файл читается, но не пишется и не переименовывается; сказано один раз', async () => {
    put('{"theme":"dark"}');
    const foreign = () => new Preferences(path, clock, (reason) => failures.push(reason), true);
    const own = foreign();
    expect(await own.read()).toEqual({ theme: 'dark' });
    own.write({ grid: false });
    own.write({ grid: true });
    await own.finish();
    expect(text()).toBe('{"theme":"dark"}');
    expect(failures).toMatchObject([{ msg: 'MSG-066', reason: 'settings_elsewhere' }]);
    put('{"theme":');
    expect(await foreign().read()).toEqual({});
    expect(readdirSync(join(folder, 'own'))).toEqual(['settings.json']);
  });

  it('нет файла — читать нечего; в новый идёт только сменённое', async () => {
    const own = open();
    expect(await own.read()).toBeNull();
    own.write({ leftColumn: 'icons', rightWidth: 350 });
    own.write({ rightWidth: 390 });
    own.write({ rightWidth: 400 });
    await own.idle();
    expect(saved()).toEqual({ version: 1, leftColumn: 'icons', rightWidth: 400 });
    expect(await open().read()).toEqual(saved());
    expect(failures).toEqual([]);
    // Временных файлов не осталось
    expect(readdirSync(join(folder, 'own'))).toEqual(['settings.json']);
  });

  it('битый файл отложен в .bad, запись идёт в новый', async () => {
    for (const bad of ['{ "theme": ', '[]', 'null', '7', '']) {
      put(bad);
      expect(readSettings(await open().read(), DEFAULT_SETTINGS), bad).toEqual(DEFAULT_SETTINGS);
      expect([existsSync(path), readFileSync(`${path}.bad`, 'utf8')], bad).toEqual([false, bad]);
    }
    put('{');
    const own = open();
    own.write({ grid: false });
    await own.idle();
    expect(saved()).toEqual({ version: 1, grid: false });
  });

  it('метка порядка байт файла не портит (R-6.0c-3)', async () => {
    put('\uFEFF{"theme":"dark"}');
    expect(await open().read()).toEqual({ theme: 'dark' });
    expect(existsSync(`${path}.bad`)).toBe(false);
  });

  it('незнакомое, значения новой версии и смены другой программы остаются (R-6.0c-2)', async () => {
    put(JSON.stringify({ version: 3, theme: 'sepia', rightWidth: 'широко', recent: ['a.json'] }));
    const own = open();
    expect(readSettings(await own.read(), DEFAULT_SETTINGS)).toEqual(DEFAULT_SETTINGS);
    // Тем временем вторая программа сменила язык
    put(JSON.stringify({ ...saved(), lang: 'en' }));
    own.write({ grid: false });
    await own.idle();
    expect(saved()).toEqual({ version: 3, theme: 'sepia', rightWidth: 'широко', recent: ['a.json'], lang: 'en', grid: false });
  });

  it('файл изменили, пока писался временный: пишется поверх новой версии (R-6.0c-2)', async () => {
    put('{"theme":"dark"}');
    disk.slow(async (name) => {
      if (name !== 'chmod') return;
      disk.slow(null);
      writeFileSync(path, '{"theme":"dark","lang":"en"}');
    });
    const own = open();
    own.write({ grid: false });
    await own.idle();
    expect(saved()).toEqual({ version: 1, theme: 'dark', lang: 'en', grid: false });
  });

  it('файл не прочитался: он цел, причина названа раз, смена уходит со следующей (R-6.0c-2)', async () => {
    // Вместо файла — папка: прочитать её нельзя, как и занятый файл
    mkdirSync(path, { recursive: true });
    const own = open();
    expect(await own.read()).toBeNull();
    own.write({ theme: 'dark' });
    await own.idle();
    own.write({ grid: false });
    await own.idle();
    expect(readdirSync(join(folder, 'own'))).toEqual(['settings.json']);
    expect(failures).toMatchObject([{ msg: 'MSG-066', severity: 'warning' }]);
    rmSync(path, { recursive: true });
    put('{"lang":"en"}');
    own.write({ leftWidth: 120 });
    await own.idle();
    expect(saved()).toEqual({ version: 1, lang: 'en', theme: 'dark', grid: false, leftWidth: 120 });
  });

  it('на выходе незаписанное пробуют ещё раз; после удачи новая неудача снова названа (R-6.0c-10)', async () => {
    mkdirSync(path, { recursive: true });
    const own = open();
    own.write({ theme: 'dark' });
    await own.idle();
    expect(failures).toHaveLength(1);
    rmSync(path, { recursive: true });
    await own.finish();
    expect(saved()).toEqual({ version: 1, theme: 'dark' });
    // Писать нечего — диск не трогают
    disk.hang(folder);
    await own.finish();
    expect(disk.asked(folder)).toEqual([]);
    await disk.revive(folder);
    rmSync(path);
    mkdirSync(path);
    own.write({ grid: false });
    await own.idle();
    expect(failures).toHaveLength(2);
    // Не вышло и на выходе: по второму кругу не идут
    await own.finish();
    expect(failures).toHaveLength(2);
  });

  it('битый файл уже заменила другая программа: хороший в .bad не уходит (R-6.0c-13)', async () => {
    put('{ битый');
    let reads = 0;
    disk.slow(async (name) => {
      // Второй взгляд на файл — перед самым переносом
      if (name === 'open' && (reads += 1) === 2) writeFileSync(path, '{"theme":"dark"}');
    });
    expect(await open().read()).toEqual({ theme: 'dark' });
    expect(existsSync(`${path}.bad`)).toBe(false);
    expect(saved()).toEqual({ theme: 'dark' });
  });

  it('старый временный файл убирается при запуске, свежий и чужой — нет (R-6.0c-14)', async () => {
    put('{}');
    const old = `${path}.0123456789abcdef.tmp`;
    const recent = `${path}.fedcba9876543210.tmp`;
    const alien = join(folder, 'own', 'a.json.0123456789abcdef.tmp');
    const long = new Date(Date.now() - 48 * 3600 * 1000);
    for (const file of [old, recent, alien]) writeFileSync(file, '');
    for (const file of [old, alien]) utimesSync(file, long, long);
    await open().read();
    await rest();
    expect([old, recent, alien].map((file) => existsSync(file))).toEqual([false, true, true]);
  });

  it('диск молчит при чтении: через срок — «не прочиталось», файл не тронут (R-6.0c-1)', async () => {
    put('{"theme":"dark"}');
    disk.hang(folder);
    const reading = open().read();
    await rest();
    clock.tick(SILENCE - 1);
    expect(await Promise.race([reading, rest().then(() => 'ждёт')])).toBe('ждёт');
    clock.tick(1);
    expect(await reading).toBeNull();
    expect(failures).toEqual([]);
  });

  it('диск замолчал на любом шаге записи: отказ через срок, а оживший диск снова пишется (R-6.0c-1)', async () => {
    for (let step = 0; step < 14; step += 1) {
      put('{"lang":"en"}');
      failures = [];
      const own = open();
      disk.hang(folder, step);
      own.write({ theme: 'dark' });
      await rest();
      expect(disk.stuck(folder), `шаг ${step}`).toHaveLength(1);
      // Смена, сделанная за это время, второго вызова в молчащий диск не добавляет
      own.write({ rightColumn: 'closed' });
      await rest();
      expect(disk.stuck(folder)).toHaveLength(1);
      expect(text(), `шаг ${step}`).toBe('{"lang":"en"}');
      clock.tick(SILENCE);
      await rest();
      expect(failures, `шаг ${step}`).toMatchObject([{ msg: 'MSG-066', reason: 'disk_silent' }]);
      await disk.revive(folder);
      await rest();
      own.write({ grid: false });
      await own.idle();
      expect(saved(), `шаг ${step}`).toEqual({ version: 1, lang: 'en', theme: 'dark', rightColumn: 'closed', grid: false });
      expect(failures).toHaveLength(1);
    }
  });

  it('синхронных вызовов диска нет: ни один не остановил бы весь процесс (R-6.0c-1)', () => {
    const source = readFileSync(new URL('../../shell/preferences.ts', import.meta.url), 'utf8');
    expect(source).not.toMatch(/Sync\b|'node:fs'/);
  });

  it('место — рядом с программой у переносной, иначе в профиле', () => {
    const at = (portable: boolean) => folders('/usb', '/home/u/.config', '/tmp', '/docs', () => portable).settings;
    expect(at(true)).toBe(join('/usb', 'CONTROL.settings.json'));
    expect(at(false)).toBe(join('/home/u/.config', 'TAY-4', 'settings.json'));
  });
});

describe('задержка сеанса на стенде', () => {
  it('команды окна исполняются по порядку, но не сразу', async () => {
    const clock = new FakeClock();
    const stand = createStand(core, clock, { scenario: 'uc-05' });
    stand.latency = 20;
    const { view, session } = stand;
    const value = () => session.snapshot.variant.letters.A;
    const settle = async () => {
      for (let i = 0; i < 10; i += 1) await Promise.resolve();
    };
    const before = value();
    for (const text of ['2', '3', '4']) view.send({ t: 'letters.set', letter: 'A', text });
    view.run('edit.undo');
    await settle();
    clock.tick(19);
    await settle();
    expect(value()).toBe(before);
    clock.tick(1);
    await settle();
    // Отменить в этот миг было ещё нечего: команда недоступна
    expect(value()).toBe('4');
    view.run('edit.undo');
    clock.tick(20);
    await settle();
    expect(value()).toBe('3');
  });

  it('в адресе страницы — ?latency=, без него 20 мс', () => {
    const of = (query: string) => latencyOf(new URLSearchParams(query));
    expect([of(''), of('latency=0'), of('latency=150'), of('latency=-1'), of('latency=x'), of('latency=1e9')]).toEqual([
      LATENCY, 0, 150, LATENCY, LATENCY, LATENCY,
    ]);
    expect(LATENCY).toBe(20);
  });
});
