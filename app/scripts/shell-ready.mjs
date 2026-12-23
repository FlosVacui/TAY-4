// Собрана ли программа. Electron без входного файла показывает своё окно ошибки
// на экране пользователя, даже в проверках без окон, — поэтому проверка идёт до
// его запуска: в start-electron.mjs, globalSetup и перед каждым запуском теста.
import { existsSync } from 'node:fs';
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
