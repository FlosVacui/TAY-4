// Без сборки Electron не запускается: у него в этом случае своё окно ошибки.
import { spawnSync } from 'node:child_process';
import { cpSync, existsSync, mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { afterEach, beforeEach, expect, it } from 'vitest';
import { lockShell, missing, requireShell, testsRunning } from '../../scripts/shell-ready.mjs';

const app = fileURLToPath(new URL('../..', import.meta.url));
let copy: string;
let mark: string;

/** Папка программы без dist. Вместо Electron — Node, который оставляет след. */
beforeEach(() => {
  copy = mkdtempSync(join(tmpdir(), 'tay4-start-'));
  mark = join(copy, 'started');
  cpSync(join(app, 'scripts'), join(copy, 'scripts'), { recursive: true });
  // Запустится этот файл — значит, запустили бы и Electron
  writeFileSync(join(copy, 'package.json'), '{"type":"commonjs","main":"index.js"}');
  writeFileSync(join(copy, 'index.js'), `require('node:fs').writeFileSync(${JSON.stringify(mark)}, '')`);
});
afterEach(() => rmSync(copy, { recursive: true, force: true }));

const start = () =>
  spawnSync(process.execPath, [join(copy, 'scripts/start-electron.mjs')], {
    env: { ...process.env, TAY4_ELECTRON: process.execPath },
    encoding: 'utf8',
  });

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

it('пока идут тесты Electron, сборка и второй прогон отказываются', () => {
  const unlock = lockShell(copy);
  expect(testsRunning(copy)).toBe(process.pid);
  expect(() => lockShell(copy)).toThrow('уже идут');
  const build = spawnSync(process.execPath, [join(copy, 'scripts/build-shell.mjs')], { encoding: 'utf8' });
  expect([build.status, build.stderr.trim()]).toEqual([1, 'Сборка отложена: идут тесты Electron, dist занят']);
  unlock();
  expect(testsRunning(copy)).toBeNull();
});

it('прямой playwright с этой настройкой проходит через ту же проверку', async () => {
  const { default: config } = await import('../../playwright.electron.config');
  expect(config.globalSetup).toBe('./tests/electron/setup.ts');
});
