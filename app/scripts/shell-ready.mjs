// Собрана ли программа. Electron без входного файла показывает своё окно ошибки
// на экране пользователя, даже в проверках без окон, — поэтому проверка идёт до
// его запуска: в start-electron.mjs, globalSetup и перед каждым запуском теста.
import { existsSync, mkdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

export const APP = dirname(dirname(fileURLToPath(import.meta.url)));

const NEEDED = [
  'package.json',
  'dist/shell/main.js',
  'dist/shell/program.js',
  'dist/shell/core-process.js',
  'dist/shell/preload.cjs',
  'dist/shell/tay4.wasm',
  'dist/renderer/index.html',
];

/** Чего не хватает для запуска. */
export const missing = (folder = APP, needed = NEEDED) =>
  needed.filter((name) => !existsSync(join(folder, name)));

/** Бросает, если запускать нечего. */
export function requireShell(folder = APP, needed = NEEDED) {
  const absent = missing(folder, needed);
  if (absent.length > 0) {
    throw new Error(`Electron не запущен: программа не собрана (npm run build). Нет: ${absent.join(', ')}`);
  }
}

// ---------------------------------------------- тесты и сборка — по очереди

const lockFile = (folder) => join(folder, 'test-results', 'electron.lock');

/** Номер живого процесса тестов Electron или `null`. */
export function testsRunning(folder = APP) {
  try {
    const pid = Number(readFileSync(lockFile(folder), 'utf8'));
    process.kill(pid, 0);
    return pid;
  } catch (error) {
    // EPERM: процесс есть, но чужой
    return error.code === 'EPERM' ? -1 : null;
  }
}

/** Занять dist на время тестов. Возвращает снятие замка. */
export function lockShell(folder = APP) {
  if (testsRunning(folder) !== null) throw new Error('Тесты Electron уже идут: второй прогон не нужен');
  mkdirSync(dirname(lockFile(folder)), { recursive: true });
  writeFileSync(lockFile(folder), String(process.pid));
  return () => rmSync(lockFile(folder), { force: true });
}
