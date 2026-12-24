import { expect, test } from '@playwright/test';
import { area, indicator, input, part, watch } from './tools';

test.beforeEach(async ({ page }) => {
  await page.goto('/ui.html?scenario=uc-05&tab=freq');
  await expect(part(page, 'tab')).toHaveAttribute('data-status', 'ready');
});

test('UC-05: значения A подряд с клавиатуры, показатели обновляются', async ({ page }) => {
  const errors = await watch(page);
  const a = input(page, 'letter.A');
  const margin = indicator(page, 'phaseMargin');
  const before = await margin.textContent();
  await a.focus();
  await page.keyboard.press('ControlOrMeta+A');
  await page.keyboard.type('4,07396');
  await page.keyboard.press('Enter');
  await expect(a).toBeFocused();
  await expect(a).toHaveValue('4,07396');
  await expect(margin).not.toHaveText(before ?? '');
  // UC-05, K = 0,4·Kкр: γ = 34,7°
  await expect(margin).toHaveText('34,7°');
  await page.keyboard.press('Control+Digit5');
  await expect(indicator(page, 'overshoot')).toHaveText('46,5\u00a0%');
  expect(errors).toEqual([]);
});

test('ошибка в поле: знак выделен, первый Esc возвращает значение', async ({ page }) => {
  const k = input(page, 'W.5.2');
  await k.focus();
  await page.keyboard.press('ControlOrMeta+A');
  await page.keyboard.type('12ABC');
  await expect(k).toHaveAttribute('aria-invalid', 'true');
  await page.keyboard.press('Enter');
  const chosen = await k.evaluate((e: HTMLInputElement) => [e.selectionStart, e.selectionEnd]);
  expect(chosen).toEqual([2, 3]);
  await page.keyboard.press('Escape');
  await expect(k).toHaveValue('0,73');
  await expect(k).toBeFocused();
});

test('Ctrl+Z отменяет правку варианта, в черновике — правку текста', async ({ page }) => {
  const k = input(page, 'W.5.2');
  await k.fill('0,9');
  await page.keyboard.press('Enter');
  await expect(k).toHaveValue('0,9');
  await area(page, 'plot').focus();
  await page.keyboard.press('Control+Z');
  await expect(k).toHaveValue('0,73');
});

test('буква в фокусе схемы выбирает позицию, F2 открывает клавиши, Esc закрывает', async ({ page }) => {
  await area(page, 'scheme').getByRole('button').first().focus();
  await page.keyboard.press('KeyR');
  await expect(area(page, 'properties').getByRole('heading').first()).toContainText('R — регулятор');
  await page.keyboard.press('F2');
  await expect(page.getByRole('dialog')).toContainText('F9');
  await page.keyboard.press('Escape');
  await expect(page.getByRole('dialog')).toHaveCount(0);
});

test('диаграмма: колесо, курсор стрелками, Backspace', async ({ page }) => {
  const plot = area(page, 'plot');
  await plot.focus();
  await page.keyboard.press('ArrowRight');
  await expect(part(page, 'cursor')).toContainText('ω = ');
  await page.keyboard.press('Escape');
  await expect(part(page, 'cursor')).toBeEmpty();
  await page.keyboard.press('KeyC');
  await expect(part(page, 'cursor')).toContainText('Re = ');
  const shot = () => plot.locator('canvas').evaluate((c: HTMLCanvasElement) => c.toDataURL());
  await page.keyboard.press('Escape');
  const before = await shot();
  await plot.hover();
  await page.mouse.wheel(0, -200);
  await expect.poll(shot).not.toBe(before);
  await page.keyboard.press('Backspace');
  await expect.poll(shot).toBe(before);
});

test('ядро упало: сообщение на вкладке, F9 считает снова', async ({ page }) => {
  await page.getByLabel('Счёт').selectOption('slow');
  await area(page, 'plot').focus();
  await page.keyboard.press('F9');
  await expect(part(page, 'tab')).toHaveAttribute('data-status', 'computing');
  await page.getByRole('button', { name: 'Уронить ядро' }).click();
  await expect(part(page, 'tab')).toContainText('Расчёт остановился');
  await page.getByLabel('Счёт').selectOption('normal');
  await area(page, 'plot').focus();
  await page.keyboard.press('F9');
  await expect(part(page, 'tab')).toHaveAttribute('data-status', 'ready');
});

test('язык меняется без перезапуска', async ({ page }) => {
  await page.getByRole('menuitem', { name: 'Вид' }).click();
  await page.getByRole('menuitemcheckbox', { name: 'English' }).click();
  await expect(page.locator('[data-tab="freq"]')).toHaveText('Frequency');
  await expect(page.locator('html')).toHaveAttribute('lang', 'en');
});
