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
