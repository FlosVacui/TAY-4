import type { Page } from '@playwright/test';
import { expect } from '@playwright/test';

/** Страница, которая не прощает ошибок: консоль, исключения, нарушения CSP. */
export async function watch(page: Page): Promise<string[]> {
  const errors: string[] = [];
  page.on('console', (m) => {
    if (m.type() === 'error' || m.type() === 'warning') errors.push(`${m.type()}: ${m.text()}`);
  });
  page.on('pageerror', (e) => errors.push(`исключение: ${e.message}`));
  await page.addInitScript(() => {
    document.addEventListener('securitypolicyviolation', (e) => {
      console.error(`CSP: ${e.violatedDirective} ${e.blockedURI} ${e.sourceFile}:${e.lineNumber}`);
    });
  });
  return errors;
}

export async function openState(page: Page, id: string, lang = 'ru', theme = 'light') {
  await page.goto(`/states.html?bare&id=${id}&lang=${lang}&theme=${theme}`);
  await expect(page.locator(`[data-state="${id}"][data-ready="true"]`)).toBeVisible();
}

// Тесты держатся за роли, подписи и data-*, а не за классы и теги: вид меняет
// Astra 6.3 (docs/architecture/ui-boundary.md, раздел 2.6).

/** Часть окна: `tab`, `cursor`, `notices`, `status`, `center`, `window`. */
export const part = (page: Page, name: string) => page.locator(`[data-part="${name}"]`);
/** Область клавиш: `plot`, `scheme`, `values`… */
export const area = (page: Page, name: string) => page.locator(`[data-area="${name}"]`);
/** Поле ввода по имени: `W.5.2` — третий параметр типа 5 у W, `letter.A`. */
export const input = (page: Page, id: string) =>
  page.locator(`[data-field="${id}"]`).getByRole('textbox');
/** Клетка показателя: `phaseMargin`. */
export const indicator = (page: Page, id: string) => page.locator(`[data-indicator="${id}"]`);
