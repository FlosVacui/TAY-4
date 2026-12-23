// Лицензии того, что входит в программу. Список пакетов даёт сама сборка:
// в package.json Svelte и Electron — инструменты, а в программу они попадают.
import { existsSync, readFileSync, writeFileSync } from 'node:fs';
import { dirname, join, resolve } from 'node:path';

/** Разрешительные: годятся для поставки. */
export const SHIPPED = ['MIT', 'Apache-2.0', 'BSD-2-Clause', 'BSD-3-Clause', 'ISC', '0BSD'];

/** Папка пакета по файлу модуля: имя после последнего `node_modules`. */
export function packageFolder(id) {
  const file = id.replace(/^\0+/, '').replace(/[?#].*$/, '').replaceAll('\\', '/');
  const at = file.lastIndexOf('/node_modules/');
  if (at < 0) return null;
  const parts = file.slice(at + '/node_modules/'.length).split('/');
  const name = parts.slice(0, parts[0]?.startsWith('@') ? 2 : 1).join('/');
  return `${file.slice(0, at)}/node_modules/${name}`;
}

/** Пакеты модулей: имя, версия, лицензия. */
export function packagesOf(ids) {
  const folders = [...new Set(ids.map(packageFolder).filter((f) => f !== null))];
  return folders
    .map((folder) => {
      const { name, version, license } = JSON.parse(readFileSync(join(folder, 'package.json'), 'utf8'));
      return { name, version, license: license ?? 'нет' };
    })
    .sort((a, b) => (a.name < b.name ? -1 : 1));
}

/** Пакеты, лицензия которых для поставки не годится. */
export const forbidden = (packages) => packages.filter((p) => !SHIPPED.includes(p.license));

/**
 * Дописать вшитые пакеты в `dist/licenses.json` и остановить сборку на чужой
 * лицензии. Сборок три — окно, процессы, мост, — список у них общий.
 */
export function bundledLicenses(file, extra = []) {
  let root = '';
  // В замыкании: `this` у двух хуков разный
  let found = [];
  return {
    name: 'tay4-licenses',
    configResolved(config) {
      root = config.root;
    },
    generateBundle(_, bundle) {
      const ids = Object.values(bundle).flatMap((chunk) =>
        chunk.type === 'chunk' ? chunk.moduleIds : (chunk.originalFileNames ?? []).map((name) => resolve(root, name)),
      );
      found = [...packagesOf([...ids, ...this.getModuleIds()]), ...packagesOf(extra)];
      const bad = forbidden(found);
      if (bad.length > 0) this.error(`лицензия не для поставки: ${bad.map((p) => `${p.name} (${p.license})`).join(', ')}`);
    },
    closeBundle() {
      if (!existsSync(dirname(file))) return;
      const before = existsSync(file) ? JSON.parse(readFileSync(file, 'utf8')) : [];
      const all = new Map([...before, ...found].map((p) => [`${p.name}@${p.version}`, p]));
      const list = [...all.values()].sort((a, b) => (a.name < b.name ? -1 : 1));
      writeFileSync(file, `${JSON.stringify(list, null, 2)}\n`);
    },
  };
}
