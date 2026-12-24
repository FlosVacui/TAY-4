// Снимки вида. Эталоны и список состояний ведёт Astra 6.3
// (docs/architecture/ui-boundary.md, раздел 5). Обновить: npm run test:visual --
// --update-snapshots.
import { expect, test } from '@playwright/test';
import { openState } from '../e2e/tools';

const SIZES = [
  { width: 1100, height: 640 },
  { width: 1280, height: 640 },
  { width: 1920, height: 1080 },
];
const STATES = ['view-uc-04-nyquist', 'special-held'];

for (const id of STATES) {
  for (const viewport of SIZES) {
    for (const [lang, theme] of [['ru', 'light'], ['en', 'dark'], ['ru', 'hc']] as const) {
      const name = `${id}-${viewport.width}-${lang}-${theme}`;
      test(name, async ({ page }) => {
        await page.setViewportSize(viewport);
        await openState(page, id, lang, theme);
        await expect(page).toHaveScreenshot(`${name}.png`);
      });
    }
  }
}
