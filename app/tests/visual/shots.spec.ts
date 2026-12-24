import { expect, test } from '@playwright/test';
import { openState } from '../e2e/tools';

// Размер окна задаём в логических точках, эталон сохраняем в физических.
// При 100 % оставляем прежние имена. У каждой ОС свой каталог в конфигурации.
const sizes = [
  { width: 1100, height: 640 },
  { width: 1280, height: 640 },
  { width: 1920, height: 1080 },
];

for (const scale of [1, 1.5, 2]) {
  test.describe(`Масштаб ${scale * 100} %`, () => {
    test.use({ deviceScaleFactor: scale });
    const suffix = scale === 1 ? '' : `-x${scale}`;

    for (const viewport of sizes) {
      for (const lang of ['ru', 'en']) {
        for (const theme of ['light', 'dark', 'hc']) {
          const states = ['view-uc-04-nyquist', 'special-held'];
          if (scale === 1 && lang === 'ru' && viewport.width !== 1100) {
            states.push('special-notices');
          }
          for (const id of states) {
            const name = `${id}-${viewport.width}-${lang}-${theme}${suffix}`;
            test(name, async ({ page }) => {
              await page.setViewportSize(viewport);
              await openState(page, id, lang, theme);
              await expect(page).toHaveScreenshot(`${name}.png`, { scale: 'device' });
            });
          }
        }
      }
    }
  });
}
