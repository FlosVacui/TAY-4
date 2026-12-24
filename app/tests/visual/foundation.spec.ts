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
  await expect(tabs.locator('[data-tab="process"]')).toHaveAttribute('aria-selected', 'false');
  await page.keyboard.press('Enter');
  await expect(tabs.locator('[data-tab="process"]')).toHaveAttribute('aria-selected', 'true');
});

test('R-ui1-5, 7, 14. Уведомления ждут чтения, возвращают фокус и оставляют живую область', async ({ page }) => {
  await page.clock.install();
  await openState(page, 'special-notices');
  const region = page.getByRole('log');
  const status = region.getByRole('status');
  const error = region.getByRole('alert');
  await expect(error).toHaveCount(1);
  await expect(status).toHaveCount(3);
  expect(await region.evaluate((node) => node.contains(document.activeElement))).toBe(false);
  const origin = input(page, 'letter.A');
  await origin.focus();
  await status.first().getByRole('button').focus();
  await page.clock.fastForward(8001);
  await expect(status).toHaveCount(2);
  await expect(status.first()).toContainText('Рисунок записан');
  await expect(status.first().getByRole('button')).toBeFocused();
  await page.keyboard.press('Escape');
  await expect(status).toHaveCount(1);
  await expect(status).toContainText('Настройки не сохранены');
  await expect(status.getByRole('button')).toBeFocused();
  await page.keyboard.press('Enter');
  await expect(error.getByRole('button')).toBeFocused();
  await page.keyboard.press('Escape');
  await expect(origin).toBeFocused();
  await expect(region).toBeEmpty();
  await expect(region).toHaveAttribute('aria-live', 'polite');
});

test('R-ui1-5. Время в диалоге не входит в восемь секунд', async ({ page }) => {
  await page.clock.install();
  await openState(page, 'special-notices');
  const region = part(page, 'notices');
  await area(page, 'plot').focus();
  await page.clock.fastForward(3000);
  await page.keyboard.press('F2');
  await expect(page.getByRole('dialog')).toBeVisible();
  await page.clock.fastForward(12000);
  await page.keyboard.press('Escape');
  await expect(page.getByRole('dialog')).toHaveCount(0);
  await page.clock.fastForward(2000);
  await expect(region.getByRole('status')).toHaveCount(3);
  await page.clock.fastForward(3100);
  await expect(region.getByRole('status')).toHaveCount(1);
  await expect(region.getByRole('status')).toContainText('Настройки не сохранены');
  await expect(region.getByRole('alert')).toHaveCount(1);
});

for (const colorScheme of ['light', 'dark'] as const) {
  test(`R-ui1-4, 6. Системные цвета, знаки и фокус, ${colorScheme}`, async ({ page }) => {
    await page.emulateMedia({ forcedColors: 'active', colorScheme });
    await openState(page, 'special-notices');
    await page.keyboard.press('Tab');
    const main = page.getByRole('toolbar').getByRole('button', { name: /Пересчитать/ });
    const tab = area(page, 'tabs').getByRole('tab', { selected: true });
    const view = part(page, 'tab').getByRole('tab', { selected: true });
    for (const [name, control] of [['main', main], ['tab', tab], ['view', view]] as const) {
      await control.focus();
      await expect(control).toBeFocused();
      await expect(control).toHaveCSS('outline-style', 'solid');
      const file = `forced-${colorScheme}-${name}.png`;
      if (control === main) await expect(page).toHaveScreenshot(file);
      else await expect(control).toHaveScreenshot(file);
    }
  });
}

test('R-ui1-3. При 1280×640 видна вся причина ошибки в A', async ({ page }) => {
  await openState(page, 'view-uc-04-nyquist');
  const a = input(page, 'letter.A');
  await a.fill('1x');
  await a.press('Enter');
  const reason = area(page, 'values').getByRole('alert');
  await expect(reason).toBeInViewport({ ratio: 1 });
  await expect(area(page, 'properties')).toHaveCSS('overflow-y', 'auto');
  await expect(page).toHaveScreenshot('values-error.png');
});

test('R-ui1-8, 9. У всех перенесённых видов есть рамки, у единственного — заголовок', async ({ page }) => {
  await openState(page, 'analysis-ready');
  const tab = part(page, 'tab');
  const views = tab.getByRole('tab');
  await expect(views).toHaveCount(12);
  await expect.poll(() => views.evaluateAll((items) => items.every((e) => {
    const css = getComputedStyle(e);
    return [css.borderLeftWidth, css.borderRightWidth, css.borderTopWidth, css.borderBottomWidth]
      .every((width) => parseFloat(width) > 0);
  }))).toBe(true);
  await expect(tab.getByRole('tablist')).toHaveScreenshot('analysis-views.png');
  for (const id of ['system', 'process']) {
    await page.locator(`[data-tab="${id}"]`).click();
    await expect(tab.getByRole('heading')).toBeVisible();
    await expect(views).toHaveCount(0);
  }
});

test('R-ui1-11, 12. Частота видна, ошибка не сдвигает диаграмму', async ({ page }) => {
  await openState(page, 'view-uc-04-nyquist');
  const field = input(page, 'marks.from');
  const reason = area(page, 'settings').getByRole('alert');
  const plot = area(page, 'plot');
  const bounds = await plot.boundingBox();
  await expect(field).toHaveCSS('width', '72px');
  await field.fill('0,2785658');
  expect(await field.evaluate((e) => e.scrollWidth <= e.clientWidth)).toBe(true);
  await field.fill('0,278565812345');
  await expect(field).toHaveAttribute('title', /0,278565812345/);
  for (const key of ['Enter', 'Tab']) {
    await field.fill('0,3e');
    await expect(reason).toHaveCount(0);
    await field.press(key);
    if (key === 'Tab') {
      await expect(reason).toBeHidden();
      await expect(field).toHaveAttribute('aria-invalid', 'true');
      await field.hover();
    }
    await expect(reason).toContainText('Запись не закончена');
    await expect(reason).toBeInViewport({ ratio: 1 });
    expect(await plot.boundingBox()).toEqual(bounds);
  }
  await page.mouse.move(0, 0);
  await field.fill('12x');
  await expect(reason).toBeVisible();
  expect(await plot.boundingBox()).toEqual(bounds);
  await expect(page).toHaveScreenshot('settings-error.png');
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

for (const delay of [1, 5, 20]) {
  test(`R-ui1-17, 19. Повторный ввод при задержке сеанса ${delay} мс`, async ({ page }) => {
    await page.goto('/ui.html?scenario=uc-05&tab=freq');
    const a = input(page, 'letter.A');
    await a.selectText();
    await page.evaluate((ms) => {
      const session = (window as unknown as { stand: {
        session: { run(command: unknown): unknown; snapshot: { version: number } };
      } }).stand.session;
      const run = session.run.bind(session);
      session.run = (command) => {
        setTimeout(() => run(command), ms);
        return { ok: true, version: session.snapshot.version };
      };
    }, delay);
    for (const [draft, accepted] of [
      ['-1', '−1'], ['2', '2'], ['4,0740', '4,074'], ['1', '1'],
      ['4,07', '4,07'], ['5x', '4,07'], ['1', '1'],
      ['1,0185', '1,0185'], ['1,5277', '1,5277'], ['2,0370', '2,037'], ['2,5462', '2,5462'],
    ] as const) {
      await page.keyboard.type(draft);
      await expect(a).toHaveValue(draft);
      await page.keyboard.press(draft === '5x' ? 'Escape' : 'Enter');
      await expect(a).toHaveValue(accepted);
      // Проверяем выделение после очереди отложенных команд.
      await page.evaluate((ms) => new Promise((resolve) => setTimeout(resolve, ms)), delay);
      expect(await a.evaluate((e: HTMLInputElement) => [e.value, e.selectionStart, e.selectionEnd]))
        .toEqual([accepted, 0, accepted.length]);
    }
  });
}

test('R-ui1-17. Старые ответы не затирают последнюю запись и черновик', async ({ page }) => {
  await page.goto('/ui.html?scenario=uc-05&tab=freq');
  const a = input(page, 'letter.A');
  await a.selectText();
  await page.evaluate(() => {
    const session = (window as unknown as { stand: {
      session: { run(command: unknown): unknown; snapshot: { version: number } };
    } }).stand.session;
    const run = session.run.bind(session);
    const queue: unknown[] = [];
    session.run = (command) => {
      queue.push(command);
      return { ok: true, version: session.snapshot.version };
    };
    Object.assign(window, { deliver: () => run(queue.shift()) });
  });
  const reply = () => page.evaluate(() => (window as unknown as { deliver(): void }).deliver());
  for (const draft of ['-1', '2', '4,0740']) {
    await page.keyboard.type(draft);
    await expect(a).toHaveValue(draft);
    await page.keyboard.press('Enter');
  }
  await reply();
  await expect(a).toHaveValue('4,074');
  await page.keyboard.type('0,35');
  await reply();
  await reply();
  await expect(a).toHaveValue('0,35');
  await page.keyboard.press('Escape');
  await expect(a).toHaveValue('4,074');
  await page.keyboard.type('1');
  await expect(a).toHaveValue('1');
});
