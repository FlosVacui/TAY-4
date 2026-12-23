// Правила слоёв (arc42, 5.2): настоящие импорты и то, что линтер ловит нарушения.
import { readFileSync, readdirSync } from 'node:fs';
import { dirname, join, relative, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { ESLint } from 'eslint';
import { describe, expect, it } from 'vitest';
import { badStyles } from '../../scripts/styles.mjs';

const app = fileURLToPath(new URL('../..', import.meta.url));
const SEES: Record<string, string[]> = {
  contract: [],
  'core-host': ['contract'],
  session: ['contract'],
  i18n: ['contract'],
  plot: ['contract', 'i18n'],
  view: ['contract', 'session', 'plot', 'i18n'],
  ui: ['view'],
  shell: ['contract', 'core-host', 'session', 'i18n'],
  'shell/renderer': ['contract', 'session', 'view', 'ui', 'shell'],
  dev: ['contract', 'core-host', 'session', 'i18n', 'view', 'ui'],
};

const files = readdirSync(app, { recursive: true, withFileTypes: true })
  .filter((f) => f.isFile() && /\.(ts|svelte)$/.test(f.name))
  .map((f) => relative(app, join(f.parentPath, f.name)).replaceAll('\\', '/'))
  .filter((f) => !/^(node_modules|dist|tests|test-results)\//.test(f));

/** Слой файла: самая длинная подходящая папка. */
const layerOf = (file: string) =>
  Object.keys(SEES)
    .filter((name) => file.startsWith(`${name}/`))
    .sort((a, b) => b.length - a.length)[0];

describe('слои', () => {
  it('каждый видит только то, что ему положено', () => {
    const wrong: string[] = [];
    for (const file of files) {
      const own = layerOf(file);
      if (!own) continue;
      const source = readFileSync(join(app, file), 'utf8');
      for (const [, path = ''] of source.matchAll(/(?:from|import)\s*\(?['"](\.[^'"]+)['"]/g)) {
        const target = relative(app, resolve(app, dirname(file), path)).replaceAll('\\', '/');
        const layer = layerOf(`${target}/`);
        if (layer && layer !== own && !SEES[own]?.includes(layer)) wrong.push(`${file} → ${target}`);
      }
    }
    expect(wrong).toEqual([]);
  });

  it('линтер ловит нарушения границы', async () => {
    const eslint = new ESLint({ cwd: app });
    const cases: [file: string, code: string][] = [
      ['view/bad.ts', "import { ipcRenderer } from 'electron';\nexport const a = ipcRenderer;"],
      ['session/bad.ts', "import fs from 'node:fs';\nexport const a = fs;"],
      ['core-host/bad.ts', "import { Session } from '../session';\nexport const a = Session;"],
      ['plot/bad.ts', "import { mount } from 'svelte';\nexport const a = mount;"],
      ['ui/bad.ts', "import { Session } from '../session';\nexport const a = Session;"],
      ['ui/bad.ts', "import { Store } from '../view/store';\nexport const a = Store;"],
      ['ui/bad.ts', 'export const a = (n: number) => n.toFixed(2);'],
      ['ui/bad.ts', "export const a = (n: number) => n['toFixed'](2);"],
      ['ui/bad.ts', "export const a = parseFloat('1');"],
      ['ui/bad.ts', "export const a = Number('1');"],
      ['ui/bad.ts', "export const a = Number.parseFloat('1');"],
      ['ui/bad.ts', "export const a = (s: string) => +s;"],
      ['ui/bad.ts', 'export const a = (n: number) => String(Math.round(n * 100) / 100);'],
      ['ui/bad.ts', "export const a = new Intl.NumberFormat('ru').format(1.5);"],
      ['ui/bad.ts', "export const a = () => globalThis.fetch('x');"],
      ['ui/bad.ts', 'export const a = () => self.localStorage;'],
      ['ui/bad.ts', "export const a = () => window['localStorage'];"],
      ['ui/bad.ts', "export const a = () => document.body.setHTMLUnsafe('x');"],
      ['ui/bad.ts', "export const a = () => import('../session');"],
      ['ui/bad.ts', "export const a = () => import('electron');"],
      ['ui/bad.ts', "export const a = import.meta.glob('../session/*.ts');"],
      ['ui/bad.ts', "export type { Problem } from '../contract';"],
      ['ui/bad.ts', "export const a = '#ff0000';"],
      ['ui/plot/bad.ts', "export const a = (c: CanvasRenderingContext2D) => (c.fillStyle = 'rgb(1 2 3)');"],
      ['ui/plot/bad.ts', "export const a = parseFloat('1');"],
      ['view/bad.ts', "export const a = () => import('electron');"],
      ['ui/Bad.svelte', '<p style="color: #ff0000">x</p>'],
      ['ui/Bad.svelte', '<p style:font-size="13px">x</p>'],
      ['ui/Bad.svelte', '<p>x</p>\n<style>\n  p {\n    color: red;\n  }\n</style>'],
      ['ui/Bad.svelte', '<p>x</p>\n<style>\n  p {\n    margin: 0 4px;\n  }\n</style>'],
      ['ui/bad.ts', "export const a = () => fetch('x');"],
      ['ui/bad.ts', "export const a = () => window.open('x');"],
      ['ui/bad.ts', "export const a = (e: Element) => (e.innerHTML = 'x');"],
      ['ui/Bad.svelte', '<script lang="ts">\n  let x = \'<b>\';\n</script>\n{@html x}'],
      ['view/bad.ts', 'export const a = (n: number) => n.toLocaleString();'],
      ['shell/bad.ts', "import { AppView } from '../view';\nexport const a = AppView;"],
      ['shell/renderer/bad.ts', "import { createStand } from '../../dev/stand';\nexport const a = createStand;"],
    ];
    for (const [file, code] of cases) {
      const [result] = await eslint.lintText(code, { filePath: join(app, file) });
      expect(result?.errorCount, `${file}: ${code}`).toBeGreaterThan(0);
    }
    const [good] = await eslint.lintText("import { t } from '../view';\nexport const a = t;", {
      filePath: join(app, 'ui/good.ts'),
    });
    expect(good?.messages).toEqual([]);
  }, 60_000);

  it('стили: цвет и размер — только токеном', () => {
    const bad = (css: string) => badStyles(css).length;
    for (const css of [
      'a { color: #f00 }',
      'a { background: rgb(1 2 3) }',
      'a { border: 1px solid var(--color-border) }',
      'a { box-shadow: 0 0 .5rem var(--color-shadow) }',
      'a { transition: color 100ms }',
      'a { border-color: darkGray; }',
      'a { width: calc(var(--space-1) + 3px) }',
      'a { font-weight: 600 }',
    ])
      expect(bad(css), css).toBe(1);
    for (const css of [
      'a { color: var(--color-red); margin: 0 }',
      'a { width: 100%; padding: 0px; flex: 1; font-size: 0.75em }',
      '/* #fff, 12px */ a { background: none; border-color: transparent }',
      '@media (max-width: 1100px) { a { inset: 0 } }',
      'a:hover:not(.gold) > .p4px { color: inherit }',
      'a { background: url("x-12px.svg"); }',
    ])
      expect(badStyles(css), css).toEqual([]);
  });
});
