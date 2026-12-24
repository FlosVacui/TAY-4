// Другие записи пути к той же папке: короткое имя Windows, ссылка, сетевой путь.
import { spawnSync } from 'node:child_process';
import { existsSync, mkdtempSync, rmdirSync, symlinkSync, unlinkSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';

const windows = process.platform === 'win32';

/** Короткое имя (RUNNER~1); `null` — у этого тома их нет. */
export function shortPath(folder: string): string | null {
  if (!windows) return null;
  const line = `for %I in ("${folder}") do @echo %~sI`;
  const { stdout } = spawnSync('cmd.exe', ['/d', '/s', '/c', line], {
    windowsVerbatimArguments: true,
    encoding: 'latin1',
  });
  const short = stdout.trim();
  return short !== folder && existsSync(short) ? short : null;
}

/** Ссылка на папку; на Windows — стык, ему прав не нужно. */
export function linkTo(folder: string, link: string): string {
  symlinkSync(folder, link, 'junction');
  return link;
}

/** Сетевой путь к своему же диску; `null` — скрытой папки диска нет. */
export function networkPath(folder: string): string | null {
  const path = `\\\\localhost\\${folder.replace(':', '$')}`;
  return windows && existsSync(path) ? path : null;
}

/** Различает ли папка регистр — спрашиваем её саму. */
export function minds(folder: string): boolean {
  const name = join(folder, 'проба.tmp');
  writeFileSync(name, '');
  try {
    return !existsSync(join(folder, 'ПРОБА.TMP'));
  } finally {
    unlinkSync(name);
  }
}

/** Включить различие регистра в пустой папке. На Windows так можно; `false` — не вышло. */
export function mindCase(folder: string): boolean {
  if (windows) spawnSync('fsutil.exe', ['file', 'setCaseSensitiveInfo', folder, 'enable']);
  return minds(folder);
}

/** Может ли эта машина сделать папку, которая различает регистр. */
export const canMind = ((): boolean => {
  const folder = mkdtempSync(join(tmpdir(), 'tay4-case-'));
  try {
    return mindCase(folder);
  } finally {
    rmdirSync(folder);
  }
})();
