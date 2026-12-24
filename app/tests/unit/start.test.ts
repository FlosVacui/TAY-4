// Без сборки Electron не запускается, а сборка и его тесты идут по очереди: без
// dist/shell/main.js он показывает на экране своё окно ошибки. Самого Electron
// здесь нет.
import { spawnSync } from 'node:child_process';
import { cpSync, existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { afterAll, beforeAll, beforeEach, describe, expect, it, vi } from 'vitest';
import { shouldCompare } from '../../scripts/check-wasm.mjs';
import { buildUnderLock, holder, lockFile, takeLock } from '../../scripts/dist-lock.mjs';
import { missing, requireShell } from '../../scripts/shell-ready.mjs';

// Новые файлы и процессы на Windows ждут антивирус: порядок важен, срок — нет
vi.setConfig({ testTimeout: 60_000, hookTimeout: 60_000 });

const app = fileURLToPath(new URL('../..', import.meta.url));
let copy: string;
let mark: string;

/** Папка программы без dist. Вместо Electron — Node, который оставляет след. */
beforeAll(() => {
  copy = mkdtempSync(join(tmpdir(), 'tay4-start-'));
  mark = join(copy, 'started');
  cpSync(join(app, 'scripts'), join(copy, 'scripts'), { recursive: true });
  // Запустится этот файл — значит, запустили бы и Electron
  writeFileSync(join(copy, 'package.json'), '{"type":"commonjs","main":"index.js"}');
  writeFileSync(join(copy, 'index.js'), `require('node:fs').writeFileSync(${JSON.stringify(mark)}, '')`);
});
afterAll(() => rmSync(copy, { recursive: true, force: true }));
beforeEach(() => {
  for (const name of ['dist', 'dist.new', 'dist.old', 'test-results', 'dist.lock', 'started']) {
    rmSync(join(copy, name), { recursive: true, force: true });
  }
});

const start = () =>
  spawnSync(process.execPath, [join(copy, 'scripts/start-electron.mjs')], {
    env: { ...process.env, TAY4_ELECTRON: process.execPath },
    encoding: 'utf8',
  });

describe('проверка сборки', () => {
  it('npm start без dist: текст, код 1, Electron не запущен', () => {
    const { status, stderr } = start();
    expect(status).toBe(1);
    expect(stderr).toContain('программа не собрана');
    expect(stderr).toContain('dist/shell/main.js');
    expect(existsSync(mark)).toBe(false);
  });

  it('не хватает одного моста — тоже отказ; всё на месте — запуск', () => {
    for (const name of missing(copy)) {
      mkdirSync(join(copy, name, '..'), { recursive: true });
      if (!name.endsWith('preload.cjs')) writeFileSync(join(copy, name), '');
    }
    expect(missing(copy)).toEqual(['dist/shell/preload.cjs']);
    expect(start().status).toBe(1);
    expect(existsSync(mark)).toBe(false);
    writeFileSync(join(copy, 'dist/shell/preload.cjs'), '');
    expect(() => requireShell(copy)).not.toThrow();
    expect(start().status).toBe(0);
    expect(existsSync(mark)).toBe(true);
  });

  it('прямой playwright с этой настройкой проходит через ту же проверку', async () => {
    const { default: config } = await import('../../playwright.electron.config');
    expect(config.globalSetup).toBe('./tests/electron/setup.ts');
  });
});

describe('замок dist', () => {
  const main = () => join(copy, 'dist/shell/main.js');
  const write = (folder: string, text: string) => {
    mkdirSync(join(folder, 'shell'), { recursive: true });
    writeFileSync(join(folder, 'shell/main.js'), text);
  };
  beforeEach(() => write(join(copy, 'dist'), 'прежний'));

  it('тесты начались посреди сборки: отказ, сборка доходит до конца', () => {
    buildUnderLock((next) => {
      write(next, 'новый');
      expect(() => takeLock('идут тесты Electron', copy)).toThrow('dist занят: идёт сборка');
      expect(readFileSync(main(), 'utf8')).toBe('прежний');
    }, copy);
    expect(readFileSync(main(), 'utf8')).toBe('новый');
    expect([holder(copy), existsSync(lockFile(copy))]).toEqual([null, false]);
    for (const name of ['dist.new', 'dist.old']) expect(existsSync(join(copy, name))).toBe(false);
  });

  it('сборка во время тестов: отказ, даже когда test-results вычищена', () => {
    mkdirSync(join(copy, 'test-results'));
    const tests = takeLock('идут тесты Electron', copy);
    // Так делает любой прогон витрины и снимков
    rmSync(join(copy, 'test-results'), { recursive: true });
    const build = spawnSync(process.execPath, [join(copy, 'scripts/build-shell.mjs')], { encoding: 'utf8' });
    expect([build.status, build.stderr.trim()]).toEqual([
      1,
      'dist занят: идут тесты Electron. Повторите, когда закончит',
    ]);
    expect(readFileSync(main(), 'utf8')).toBe('прежний');
    tests.free();
    expect(holder(copy)).toBeNull();
  });

  it('замок сборки пропал, и тесты успели начаться: dist не подменяется', () => {
    const build = () =>
      buildUnderLock((next) => {
        write(next, 'новый');
        rmSync(lockFile(copy));
        takeLock('идут тесты Electron', copy);
      }, copy);
    expect(build).toThrow('dist не тронут');
    expect(readFileSync(main(), 'utf8')).toBe('прежний');
    // Чужой замок сборка не снимает
    expect(holder(copy)?.who).toBe('идут тесты Electron');
  });

  it('сбой сборки прежнюю программу не трогает; замок мёртвого процесса не мешает', () => {
    const { pid } = spawnSync(process.execPath, ['-e', '']);
    writeFileSync(lockFile(copy), JSON.stringify({ pid, who: 'умер', key: 'x' }));
    expect(() =>
      buildUnderLock(() => {
        throw new Error('ошибка сборки');
      }, copy),
    ).toThrow('ошибка сборки');
    expect(readFileSync(main(), 'utf8')).toBe('прежний');
    expect(holder(copy)).toBeNull();
  });
});

it('байты WASM сверяются в main и там, где файл меняли', () => {
  const never = () => {
    throw new Error('спрашивать незачем');
  };
  expect(shouldCompare({ ref: 'refs/heads/main', event: 'push' }, never)).toBe(true);
  expect(shouldCompare({ ref: 'refs/heads/work/5.4', event: 'push' }, never)).toBe(false);
  expect(shouldCompare({ ref: 'refs/pull/7/merge', event: 'pull_request' }, () => false)).toBe(false);
  expect(shouldCompare({ ref: 'refs/pull/7/merge', event: 'pull_request' }, () => true)).toBe(true);
  // Последним: до линтера и тестов дело доходит и при расхождении
  const steps = readFileSync(join(app, '../.github/workflows/app.yml'), 'utf8');
  const at = (text: string) => steps.indexOf(text);
  expect(at('check-wasm.mjs')).toBeGreaterThan(at('npm run test:electron'));
  expect(at('npm run test:electron')).toBeGreaterThan(at('npm run lint'));
});
