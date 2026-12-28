// Файл настроек на настоящем диске и задержка сеанса на стенде.
import { existsSync, mkdirSync, mkdtempSync, readFileSync, readdirSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { afterEach, beforeEach, describe, expect, it } from 'vitest';
import type { Problem } from '../../contract';
import { LATENCY, createStand, latencyOf } from '../../dev/stand';
import { DEFAULT_SETTINGS } from '../../session';
import { folders } from '../../shell/folders';
import { Preferences } from '../../shell/preferences';
import { core } from './real';
import { FakeClock } from './tools';

describe('файл настроек (FR-UI-003, ADR-0005)', () => {
  let folder: string;
  let path: string;
  let failures: Problem[];
  const open = (at = path) => new Preferences(at, (reason) => failures.push(reason));
  const saved = () => JSON.parse(readFileSync(path, 'utf8')) as Record<string, unknown>;
  beforeEach(() => {
    folder = mkdtempSync(join(tmpdir(), 'tay4-settings-'));
    path = join(folder, 'own', 'settings.json');
    failures = [];
  });
  afterEach(() => rmSync(folder, { recursive: true, force: true }));

  it('нет файла — умолчания; записанное читает следующий запуск', async () => {
    const first = open();
    expect(first.read(DEFAULT_SETTINGS)).toEqual(DEFAULT_SETTINGS);
    expect(first.writing).toBeNull();
    const own = { ...DEFAULT_SETTINGS, leftColumn: 'icons', rightWidth: 400 } as const;
    first.write({ ...own, rightWidth: 350 });
    first.write({ ...own, rightWidth: 390 });
    first.write(own);
    await first.writing;
    expect(saved()).toEqual({ version: 1, ...own });
    expect(open().read(DEFAULT_SETTINGS)).toEqual(own);
    expect(failures).toEqual([]);
    // Временных файлов не осталось
    expect(readdirSync(join(folder, 'own'))).toEqual(['settings.json']);
  });

  it('битый файл — умолчания, сам он отложен в .bad', () => {
    mkdirSync(join(folder, 'own'));
    for (const text of ['{ "theme": ', '[]', 'null', '7', '']) {
      writeFileSync(path, text);
      expect(open().read(DEFAULT_SETTINGS), text).toEqual(DEFAULT_SETTINGS);
      expect([existsSync(path), readFileSync(`${path}.bad`, 'utf8')], text).toEqual([false, text]);
    }
  });

  it('старый и будущий файл: своё прочитано, незнакомое возвращается как было', async () => {
    mkdirSync(join(folder, 'own'));
    writeFileSync(path, JSON.stringify({ version: 3, theme: 'dark', rightWidth: 'широко', recent: ['a.json'] }));
    const own = open();
    const settings = own.read(DEFAULT_SETTINGS);
    expect(settings).toEqual({ ...DEFAULT_SETTINGS, theme: 'dark' });
    own.write({ ...settings, grid: false });
    await own.writing;
    expect(saved()).toEqual({ version: 3, recent: ['a.json'], ...DEFAULT_SETTINGS, theme: 'dark', grid: false });
  });

  it('записать нельзя: MSG-066 один раз, программа работает', async () => {
    // На месте папки — файл
    writeFileSync(join(folder, 'own'), '');
    const own = open();
    expect(own.read(DEFAULT_SETTINGS)).toEqual(DEFAULT_SETTINGS);
    for (let i = 0; i < 2; i += 1) {
      own.write(DEFAULT_SETTINGS);
      await own.writing;
    }
    expect(failures).toMatchObject([{ msg: 'MSG-066', severity: 'warning' }]);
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
