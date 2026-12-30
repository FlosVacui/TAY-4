// Стенд: страница программы и витрина состояний на подставном ядре. Сервер один
// на обе: второй в той же папке Vite не запускает. В поставку не входит.
import { svelte } from '@sveltejs/vite-plugin-svelte';
import { fileURLToPath } from 'node:url';
import type { Plugin } from 'vite';
import { defineConfig } from 'vite';
import { CSP } from './shell/csp.ts';

const path = (name: string) => fileURLToPath(new URL(name, import.meta.url));

/** Собранный стенд отдаётся с той же политикой, что окно программы. */
const csp: Plugin = {
  name: 'tay4-csp',
  configurePreviewServer(server) {
    server.middlewares.use((_, response, next) => {
      response.setHeader('Content-Security-Policy', CSP);
      next();
    });
  },
};

export default defineConfig({
  root: path('dev'),
  base: './',
  plugins: [svelte({ configFile: false }), csp],
  // Токены лежат в docs/design/tokens
  server: { port: 5174, strictPort: true, fs: { allow: [path('..')] } },
  // Свой порт — TAY4_PORT: рядом может идти чужой прогон
  preview: { port: Number(process.env.TAY4_PORT ?? 5175), strictPort: true },
  build: {
    outDir: path('dist/dev'),
    emptyOutDir: true,
    target: 'es2023',
    assetsInlineLimit: 0,
    chunkSizeWarningLimit: 4000,
    rolldownOptions: { input: [path('dev/index.html'), path('dev/ui.html'), path('dev/states.html')] },
  },
  clearScreen: false,
});
