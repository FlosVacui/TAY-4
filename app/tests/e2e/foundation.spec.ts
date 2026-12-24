import { expect, test } from '@playwright/test';
import { area, input, part } from './tools';

const series = {
  'uc-04': ['0', '0,1755', '0,3510', '0,5265', '0,7020'],
  'uc-05': ['1,0185', '1,5277', '2,0370', '2,5462', '3,0555', '3,5647', '4,0740'],
  'знаки и нули': ['-1', '2', '4,0740', '1', '1.25', '3'],
};

for (const [name, values] of Object.entries(series)) {
  test(`R-ui1-1. Ввод A без повторного выделения, ${name}`, async ({ page }) => {
    const scenario = name === 'uc-04' ? name : 'uc-05';
    await page.goto(`/ui.html?scenario=${scenario}&tab=freq`);
    await expect(part(page, 'tab')).toHaveAttribute('data-status', 'ready');
    const a = input(page, 'letter.A');
    await a.selectText();
    for (const draft of values) {
      await page.keyboard.type(draft);
      await expect(a).toHaveValue(draft);
      await page.keyboard.press('Enter');
      await expect(a).toBeFocused();
      const accepted = draft.replace('-', '−').replace('.', ',').replace(/(,\d+)0$/, '$1');
      await expect(a).toHaveValue(accepted);
      await expect(a).toHaveAttribute('data-draft', 'false');
      expect(await a.evaluate((e: HTMLInputElement) => [e.selectionStart, e.selectionEnd]))
        .toEqual([0, accepted.length]);
    }
  });
}

test('R-ui1-2. В регуляторе Enter после K выделяет T', async ({ page }) => {
  await page.goto('/ui.html?scenario=uc-04&tab=freq');
  await area(page, 'scheme').getByRole('button').first().focus();
  await page.keyboard.press('KeyR');
  const k = input(page, 'R.3.0');
  const time = input(page, 'R.3.1');
  await k.selectText();
  await page.keyboard.type('4,0740');
  await page.keyboard.press('Enter');
  await expect(time).toBeFocused();
  await page.keyboard.type('2');
  await page.keyboard.press('Enter');
  await expect(time).toHaveValue('2');
  await expect(k).toHaveValue('4,074');
});

test('R-ui1-10. Команды переносят фокус на выбранную вкладку и вид', async ({ page }) => {
  await page.goto('/ui.html?scenario=uc-05&tab=freq');
  const tabs = area(page, 'tabs');
  const selected = tabs.getByRole('tab', { selected: true });
  await selected.focus();
  for (const [key, id] of [['Control+Digit2', 'roots'], ['Control+Tab', 'routh']] as const) {
    await page.keyboard.press(key);
    await expect(selected).toHaveAttribute('data-tab', id);
    await expect(selected).toBeFocused();
  }
  await page.keyboard.press('ArrowRight');
  await expect(tabs.locator('[data-tab="freq"]')).toBeFocused();
  await page.keyboard.press('Enter');
  await page.keyboard.press('Tab');
  const views = part(page, 'tab').getByRole('tab');
  await expect(views.first()).toBeFocused();
  await page.keyboard.press('Control+PageDown');
  await expect(views.nth(1)).toBeFocused();
  await expect(views.nth(1)).toHaveAttribute('aria-selected', 'true');
  await page.keyboard.press('ArrowRight');
  await expect(views.nth(2)).toBeFocused();
  await expect(views.nth(2)).toHaveAttribute('aria-selected', 'true');
});

test('R-ui1-15. Стрелки переносят фокус, Enter и пробел открывают вкладку', async ({ page }) => {
  await page.goto('/ui.html?scenario=uc-05&tab=freq');
  const tabs = area(page, 'tabs');
  const freq = tabs.locator('[data-tab="freq"]');
  const process = tabs.locator('[data-tab="process"]');
  await freq.focus();
  await page.keyboard.press('ArrowRight');
  await expect(process).toBeFocused();
  await expect(freq).toHaveAttribute('aria-selected', 'true');
  await page.keyboard.press('Space');
  await expect(process).toHaveAttribute('aria-selected', 'true');
  await page.keyboard.press('ArrowLeft');
  await expect(freq).toBeFocused();
  await expect(process).toHaveAttribute('aria-selected', 'true');
  await page.keyboard.press('Enter');
  await expect(freq).toHaveAttribute('aria-selected', 'true');
});
