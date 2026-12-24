// Замок папки dist: тесты Electron и сборка — строго по очереди. Лежит рядом с
// dist, а не в test-results: ту папку чистит любой прогон Playwright.
import { existsSync, readFileSync, renameSync, rmSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { APP } from './shell-ready.mjs';

export const lockFile = (folder = APP) => join(folder, 'dist.lock');

const alive = (pid) => {
  try {
    process.kill(pid, 0);
    return true;
  } catch (error) {
    // EPERM: процесс есть, но чужой
    return error.code === 'EPERM';
  }
};

/** Кто держит замок: `{ pid, who }`. Замок умершего процесса не считается. */
export function holder(folder = APP) {
  try {
    const { pid, who, key } = JSON.parse(readFileSync(lockFile(folder), 'utf8'));
    return alive(pid) ? { pid, who, key } : null;
  } catch {
    return null;
  }
}

/** Взять замок. Занят — ошибка с именем того, кто держит. */
export function takeLock(who, folder = APP) {
  const key = `${process.pid}-${Math.random()}`;
  const file = lockFile(folder);
  const busy = () => {
    const other = holder(folder);
    return new Error(`dist занят: ${other?.who ?? 'другой процесс'}. Повторите, когда закончит`);
  };
  if (holder(folder)) throw busy();
  rmSync(file, { force: true });
  try {
    // wx: двое разом файл не создадут
    writeFileSync(file, JSON.stringify({ pid: process.pid, who, key }), { flag: 'wx' });
  } catch {
    throw busy();
  }
  const mine = () => holder(folder)?.key === key;
  return { mine, free: () => void (mine() && rmSync(file, { force: true })) };
}

/**
 * Собрать рядом, в dist.new, и подменить dist. Замок — на всё время: тесты,
 * начатые посреди сборки, откажутся. Перед подменой он проверяется ещё раз.
 */
export function buildUnderLock(make, folder = APP) {
  const lock = takeLock('идёт сборка', folder);
  const [now, next, old] = ['dist', 'dist.new', 'dist.old'].map((name) => join(folder, name));
  const clean = (path) => rmSync(path, { recursive: true, force: true, maxRetries: 5, retryDelay: 200 });
  try {
    clean(next);
    clean(old);
    make(next);
    if (!lock.mine()) throw new Error('dist занят: замок сборки пропал, dist не тронут');
    // Витрина собирается отдельно, в dist/dev: она переезжает
    if (existsSync(join(now, 'dev'))) renameSync(join(now, 'dev'), join(next, 'dev'));
    if (existsSync(now)) renameSync(now, old);
    try {
      renameSync(next, now);
    } catch (error) {
      if (existsSync(old)) renameSync(old, now);
      throw error;
    }
    clean(old);
  } finally {
    clean(next);
    lock.free();
  }
}
