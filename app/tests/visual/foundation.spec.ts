import { expect, test } from '@playwright/test';
import { area, input, openState, part, watch } from '../e2e/tools';

for (const scale of [1, 1.5, 2]) {
  test.describe(`Фокус при ${scale * 100} %`, () => {
    test.use({ deviceScaleFactor: scale });
    for (const theme of ['light', 'dark', 'hc']) {
      test(theme, async ({ page }) => {
        await openState(page, 'view-uc-04-nyquist', 'ru', theme);
        const field = input(page, 'W.5.2');
        await field.focus();
        await expect(field).toHaveCSS('outline-width', '2px');
        await expect(field).toHaveCSS('outline-offset', '-2px');
        await expect(field).toHaveCSS('box-shadow', /4px inset|inset .*4px/);
        await expect(field).toHaveCSS('border-top-width', '1px');
        await expect(field).toHaveScreenshot(`field-${theme}-${scale * 100}.png`, { scale: 'device' });

        const root = part(page, 'window');
        const controls = root.getByRole('button').or(root.getByRole('textbox'))
          .or(root.getByRole('combobox')).or(root.getByRole('switch'))
          .or(root.getByRole('menuitem')).or(root.getByRole('tab'));
        const small = await controls.evaluateAll(
          (elements) => elements.filter((e) => {
            const box = e.getBoundingClientRect();
            return box.width < 24 || box.height < 24 || parseFloat(getComputedStyle(e).fontSize) < 12;
          }).map((e) => e.outerHTML.slice(0, 100)),
        );
        expect(small).toEqual([]);
      });
    }
  });
}

test('Вкладки и виды имеют по одному входу с клавиатуры', async ({ page }) => {
  await openState(page, 'view-uc-04-nyquist');
  const tabs = area(page, 'tabs');
  const views = part(page, 'tab').getByRole('tablist');
  for (const list of [tabs, views]) {
    const current = list.getByRole('tab', { selected: true });
    await expect(current).toHaveCount(1);
    await expect(current).toHaveAttribute('tabindex', '0');
    const others = list.getByRole('tab', { selected: false });
    expect(await others.evaluateAll((items) => items.every((e) => e.getAttribute('tabindex') === '-1'))).toBe(true);
  }
  await tabs.getByRole('tab', { selected: true }).focus();
  await page.keyboard.press('Tab');
  await expect(views.getByRole('tab').first()).toBeFocused();
  await page.keyboard.press('ArrowRight');
  await expect(views.getByRole('tab').nth(1)).toBeFocused();
  await expect(views.getByRole('tab').nth(1)).toHaveAttribute('aria-selected', 'true');
  await page.keyboard.press('Shift+Tab');
  await page.keyboard.press('ArrowRight');
  await expect(tabs.locator('[data-tab="process"]')).toBeFocused();
  await expect(tabs.locator('[data-tab="process"]')).toHaveAttribute('aria-selected', 'true');
});

test('Уведомления не забирают фокус, исчезают через 8 с и ждут при чтении', async ({ page }) => {
  await page.clock.install();
  await openState(page, 'special-notices');
  const region = part(page, 'notices');
  await expect(region.getByRole('alert')).toHaveCount(1);
  await expect(region.getByRole('status')).toHaveCount(3);
  expect(await region.evaluate((node) => node.contains(document.activeElement))).toBe(false);
  const close = region.getByRole('alert').getByRole('button');
  await close.focus();
  await page.clock.fastForward(8001);
  await expect(region.getByRole('status')).toHaveCount(0);
  await expect(close).toBeFocused();
  await page.keyboard.press('Escape');
  await expect(region).toBeEmpty();
});

test('Оба семейства загружаются локально, в том числе курсив и полужирный', async ({ page }) => {
  const errors = await watch(page);
  await openState(page, 'view-uc-04-nyquist');
  const loaded = await page.evaluate(async () => {
    const faces = [...document.fonts].filter((f) => /Noto Sans/.test(f.family));
    await Promise.all(faces.map((f) => f.load()));
    return faces.map((f) => [f.family.replaceAll('"', ''), f.style, f.weight, f.status]);
  });
  expect(loaded).toEqual(expect.arrayContaining([
    ['Noto Sans', 'normal', 'normal', 'loaded'],
    ['Noto Sans', 'normal', '700', 'loaded'],
    ['Noto Sans', 'italic', 'normal', 'loaded'],
    ['Noto Sans Math', 'normal', 'normal', 'loaded'],
  ]));
  expect(errors).toEqual([]);
});
