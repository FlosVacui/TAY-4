// Настоящий Electron: песочница, порты, служебный процесс, перезапуск ядра.
// Окна создаются невидимыми (TAY4_HIDDEN). На Linux нужен xvfb.
import { defineConfig } from '@playwright/test';

export default defineConfig({
  testDir: 'tests/electron',
  // Сборка есть, и её никто не пересобирает: иначе Electron показал бы окно ошибки
  globalSetup: './tests/electron/setup.ts',
  outputDir: 'test-results/electron',
  // По одному: каждая проверка поднимает три процесса
  workers: 1,
  timeout: 30_000,
  forbidOnly: !!process.env.CI,
  reporter: process.env.CI ? [['list'], ['github']] : 'list',
});
