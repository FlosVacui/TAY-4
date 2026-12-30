// Витрина и страница стенда в безоконном Chromium. Окна не открываются.
import { defineConfig } from '@playwright/test';

// Свой браузер вместо `npx playwright install`: путь к chrome-headless-shell.
// Для снимков не годится: их эталоны сняты закреплённой версией.
const executablePath = process.env.TAY4_CHROMIUM;
// Тот же порт берёт сервер стенда: vite.dev.ts
const stand = `http://localhost:${process.env.TAY4_PORT ?? 5175}`;

export default defineConfig({
  testDir: 'tests',
  outputDir: 'test-results',
  // Снимки зависят от шрифтов ОС: эталоны у каждой свои
  snapshotPathTemplate: '{testDir}/visual/shots/{platform}/{arg}{ext}',
  // Аудит сам открывает четыре страницы: рядом с остальными на четырёх ядрах им не хватает времени.
  // Поэтому он идёт после них. Только он: `npm run test:e2e -- --project audit --no-deps`
  projects: [
    { name: 'e2e', testMatch: 'e2e/**/*.spec.ts', testIgnore: '**/audit.spec.ts' },
    { name: 'audit', testMatch: 'e2e/audit.spec.ts', dependencies: ['e2e'] },
    { name: 'visual', testMatch: 'visual/**/*.spec.ts' },
  ],
  workers: 4,
  fullyParallel: true,
  forbidOnly: !!process.env.CI,
  reporter: process.env.CI ? [['list'], ['github']] : 'list',
  use: {
    baseURL: stand,
    browserName: 'chromium',
    headless: true,
    viewport: { width: 1280, height: 640 },
    trace: 'retain-on-failure',
    launchOptions: executablePath ? { executablePath } : {},
  },
  webServer: {
    command: 'npm run preview:dev',
    url: `${stand}/ui.html`,
    reuseExistingServer: false,
    timeout: 60_000,
  },
});
