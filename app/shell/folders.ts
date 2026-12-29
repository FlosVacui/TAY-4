import { createHash } from 'node:crypto';
import { existsSync } from 'node:fs';
import { dirname, join } from 'node:path';

export interface Folders {
  /** Рядом с программой лежит вариант: всё своё — рядом (FR-FIL-008). */
  portable: boolean;
  journal: string;
  settings: string;
  /** Работа, которой нет в файлах вариантов. */
  drafts: string;
  /** Отметка запуска. */
  mark: string;
  /** Варианты, рисунки, таблицы (FR-FIL-008). */
  variants: string;
  /** Служебные данные Chromium: во временной папке, имя — хеш папки настроек. */
  chromium: string;
}

/** Папка программы: у AppImage — самого файла, у macOS — где лежит `.app`. */
export function programFolder(exe: string, env: NodeJS.ProcessEnv, platform: string): string {
  if (platform === 'linux' && env.APPIMAGE) return dirname(env.APPIMAGE);
  if (platform === 'darwin') return dirname(exe.replace(/\/[^/]+\.app\/.*$/, '/x'));
  return dirname(exe);
}

/** Папки ADR-0005, раздел 4. */
export function folders(
  program: string,
  profile: string,
  temp: string,
  documents: string,
  exists: (path: string) => boolean = existsSync,
): Folders {
  const portable = ['CONTROL.vrt', 'CONTROL.json'].some((name) => exists(join(program, name)));
  const own = portable ? program : join(profile, 'TAY-4');
  const name = createHash('sha256').update(own.toLowerCase()).digest('hex').slice(0, 16);
  return {
    portable,
    variants: portable ? program : join(documents, 'TAY-4'),
    settings: join(own, portable ? 'CONTROL.settings.json' : 'settings.json'),
    drafts: join(own, portable ? 'CONTROL.drafts' : 'drafts'),
    mark: join(own, portable ? 'CONTROL.running' : 'running'),
    journal: portable ? join(own, 'CONTROL.log') : join(own, 'logs', 'control.log'),
    chromium: join(temp, `tay4-${name}`),
  };
}
