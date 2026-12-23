// Сборка программы: окно, затем главный процесс, служебный процесс и мост.
// Запускает scripts/build-shell.mjs: он собирает рядом и подменяет dist в конце.
import { copyFileSync } from 'node:fs';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { svelte } from '@sveltejs/vite-plugin-svelte';
import { defineConfig } from 'vite';
import { bundledLicenses } from './scripts/licenses.mjs';

const path = (name: string) => fileURLToPath(new URL(name, import.meta.url));
const dist = (name: string) => join(process.env.TAY4_DIST ?? path('dist'), name);
const wasm = {
  name: 'tay4-wasm',
  closeBundle: () => copyFileSync(path('contract/tay4.wasm'), dist('shell/tay4.wasm')),
};

const licenses = bundledLicenses(dist('licenses.json'), [path('node_modules/electron/package.json')]);

export default defineConfig(({ mode }) => {
  if (mode === 'main' || mode === 'preload') {
    const preload = mode === 'preload';
    const input: Record<string, string> = preload
      ? { preload: path('shell/preload.ts') }
      : { main: path('shell/main.ts'), program: path('shell/program.ts'), 'core-process': path('shell/core-process.ts') };
    // Мост песочницы — только CommonJS
    return {
      plugins: preload ? [licenses] : [wasm, licenses],
      build: {
        ssr: true,
        outDir: dist('shell'),
        emptyOutDir: !preload,
        target: 'node24',
        rolldownOptions: {
          input,
          external: ['electron', /^node:/],
          output: preload
            ? { format: 'cjs' as const, entryFileNames: '[name].cjs' }
            : { format: 'es' as const, entryFileNames: '[name].js' },
        },
      },
      // Зависимости вшиваются: node_modules в поставку не идёт
      ssr: { noExternal: true },
    };
  }
  return {
    root: path('shell/renderer'),
    base: './',
    plugins: [svelte({ configFile: false }), licenses],
    build: {
      outDir: dist('renderer'),
      emptyOutDir: true,
      target: 'chrome140',
      assetsInlineLimit: 0,
      modulePreload: { polyfill: false },
    },
  };
});
