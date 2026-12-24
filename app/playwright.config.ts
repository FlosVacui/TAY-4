// Витрина и страница стенда в безоконном Chromium. Окна не открываются.
import { defineConfig } from '@playwright/test';

// Свой браузер вместо `npx playwright install`: путь к chrome-headless-shell.
// Для снимков не годится: их эталоны сняты закреплённой версией.
const executablePath = process.env.TAY4_CHROMIUM;

export default defineConfig({
  testDir: 'tests',
  testMatch: ['e2e/**/*.spec.ts', 'visual/**/*.spec.ts'],
  outputDir: 'test-results',
  // Снимки зависят от шрифтов ОС: эталоны у каждой свои
  snapshotPathTemplate: '{testDir}/visual/shots/{platform}/{arg}{ext}',
  workers: 4,
  fullyParallel: true,
  forbidOnly: !!process.env.CI,
  reporter: process.env.CI ? [['list'], ['github']] : 'list',
  use: {
    baseURL: 'http://localhost:5175',
    browserName: 'chromium',
    headless: true,
    viewport: { width: 1280, height: 640 },
    trace: 'retain-on-failure',
    launchOptions: executablePath ? { executablePath } : {},
  },
  webServer: {
    command: 'npm run preview:dev',
    url: 'http://localhost:5175/ui.html',
    reuseExistingServer: false,
    timeout: 60_000,
  },
});
