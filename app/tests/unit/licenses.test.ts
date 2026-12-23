// Лицензии пакетов npm (NFR-MNT-002). Что вошло в программу, проверяет ещё и сама
// сборка (scripts/licenses.mjs). Полная проверка вместе с Rust — 4.4.
import { mkdtempSync, readFileSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { expect, it } from 'vitest';
import { SHIPPED, bundledLicenses, forbidden, packageFolder, packagesOf } from '../../scripts/licenses.mjs';

interface Locked {
  license?: string;
  dev?: boolean;
  devOptional?: boolean;
}
const lock = JSON.parse(readFileSync(new URL('../../package-lock.json', import.meta.url), 'utf8')) as {
  packages: Record<string, Locked>;
};
const packages = Object.entries(lock.packages).filter(([name]) => name !== '');
const names = (list: [string, Locked][]) => list.map(([name, p]) => `${name}: ${p.license}`);

/** Инструменты сборки: в поставку не входят (отчёт 2.4, раздел 13). */
const TOOLS = [...SHIPPED, 'BlueOak-1.0.0', 'MPL-2.0', 'CC0-1.0', 'Python-2.0', 'CC-BY-4.0', '(MIT OR CC0-1.0)'];

it('в программе — только разрешительные лицензии', () => {
  const shipped = packages.filter(([, p]) => !p.dev && !p.devOptional);
  expect(shipped.length).toBeGreaterThan(1);
  expect(names(shipped.filter(([, p]) => !SHIPPED.includes(p.license ?? '')))).toEqual([]);
});

it('у инструментов — лицензии из списка', () => {
  expect(names(packages.filter(([, p]) => !TOOLS.includes(p.license ?? '')))).toEqual([]);
});

it('сборка узнаёт пакет по модулю и не пропускает чужую лицензию', () => {
  const modules = fileURLToPath(new URL('../../node_modules', import.meta.url)).replaceAll('\\', '/');
  expect(packageFolder(`${modules}/svelte/src/index.js?v=1`)).toBe(`${modules}/svelte`);
  expect(packageFolder(`\0${modules}/@formatjs/x/lib/a.js`)).toBe(`${modules}/@formatjs/x`);
  expect(packageFolder('/work/app/ui/App.svelte')).toBeNull();
  // Обе — в devDependencies, но входят в программу
  const found = packagesOf([`${modules}/svelte/a.js`, `${modules}/svelte/b.js`, `${modules}/electron/package.json`]);
  expect(found.map((p) => [p.name, p.license])).toEqual([['electron', 'MIT'], ['svelte', 'MIT']]);
  expect(forbidden(found)).toEqual([]);
  expect(forbidden([{ name: 'x', version: '1', license: 'GPL-3.0' }])).toHaveLength(1);
});

it('список вошедшего пишется в файл и копится от трёх сборок', () => {
  const app = fileURLToPath(new URL('../..', import.meta.url));
  const folder = mkdtempSync(join(tmpdir(), 'tay4-licenses-'));
  const file = join(folder, 'licenses.json');
  type Hook = (this: unknown, ...args: unknown[]) => void;
  const build = (ids: string[], assets: string[]) => {
    const plugin = bundledLicenses(file, [join(app, 'node_modules/electron/package.json')]);
    const hook = (name: 'configResolved' | 'generateBundle' | 'closeBundle') => plugin[name] as unknown as Hook;
    hook('configResolved').call({}, { root: join(app, 'shell/renderer') });
    const context = { getModuleIds: () => ids, error: (text: string) => { throw new Error(text); } };
    const font = { type: 'asset', originalFileNames: assets };
    hook('generateBundle').call(context, {}, { main: { type: 'chunk', moduleIds: ids }, font });
    // У закрытия сборки контекст свой
    hook('closeBundle').call({});
  };
  try {
    build([join(app, 'node_modules/svelte/src/index.js')], ['../../node_modules/katex/dist/fonts/a.woff2']);
    build([join(app, 'node_modules/intl-messageformat/index.js')], []);
    const names = (JSON.parse(readFileSync(file, 'utf8')) as { name: string }[]).map((p) => p.name);
    expect(names).toEqual(['electron', 'intl-messageformat', 'katex', 'svelte']);
  } finally {
    rmSync(folder, { recursive: true });
  }
});
