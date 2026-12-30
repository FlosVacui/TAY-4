import { test, expect, type Page } from '@playwright/test';
import { area, indicator, input, openState, part, watch } from '../e2e/tools';

const row = (page: Page, id: string) => page.locator(`[data-series="${id}"]`);
const chosen = (page: Page) => part(page, 'comparison').getByRole('button', { pressed: true });

test('Сравнение. Выбор в строке, по кривой и стрелками связан с показателями', async ({ page }) => {
  const errors = await watch(page);
  await openState(page, 'special-series-selected');
  const graph = area(page, 'plot');
  await expect(chosen(page)).toHaveAttribute('data-series', 'pin-1');
  await expect(part(page, 'source')).toContainText('0,1755');
  await expect(indicator(page, 'phaseMargin')).toHaveText('17,9°');
  const snapshot = () => graph.locator('canvas').evaluate((c: HTMLCanvasElement) => c.toDataURL());
  const before = await snapshot();
  await row(page, 'current').click();
  await expect(indicator(page, 'phaseMargin')).toHaveText('34,7°');
  await expect.poll(async () => (await snapshot()) !== before).toBe(true);
  await page.keyboard.press('ArrowDown');
  await expect(row(page, 'pin-1')).toBeFocused();
  await expect(chosen(page)).toHaveAttribute('data-series', 'pin-1');
  // Попадание по настоящей линии, без привязки к полям графика или цвету темы.
  const color = await row(page, 'pin-2').locator('canvas').evaluate((c: HTMLCanvasElement) => {
    const value = getComputedStyle(c).getPropertyValue('--curve-2').trim();
    return value.slice(1).match(/../g)?.map((pair) => parseInt(pair, 16)) ?? [];
  });
  const point = await graph.locator('canvas').evaluate((c: HTMLCanvasElement, rgb) => {
    const context = c.getContext('2d');
    if (!context) throw new Error('Нет контекста Canvas');
    const pixels = context.getImageData(0, 0, c.width, c.height).data;
    // Крайняя слева точка, где кривые расходятся.
    for (let x = 0; x < c.width; x++) {
      for (let y = 0; y < c.height; y++) {
        const at = (y * c.width + x) * 4;
        if (pixels[at + 3] === 255 && rgb.length === 3 && rgb.every((v, n) => pixels[at + n] === v)) {
          return { x: x * c.clientWidth / c.width, y: y * c.clientHeight / c.height };
        }
      }
    }
    throw new Error('Вторая закреплённая кривая не найдена');
  }, color);
  await graph.locator('canvas').click({ position: point });
  await expect(chosen(page)).toHaveAttribute('data-series', 'pin-2');
  await expect(part(page, 'source')).toContainText('0,702');
  await expect(part(page, 'cursor')).not.toBeEmpty();
  await expect(part(page, 'series-values')).toHaveCount(0);
  await page.keyboard.press('ArrowUp');
  await expect(chosen(page)).not.toHaveAttribute('data-series', 'pin-2');
  await expect(graph).toBeFocused();
  expect(errors).toEqual([]);
});

test('Семейство. Сворачивание, отдельное закрепление, снятие группы', async ({ page }) => {
  const errors = await watch(page);
  await openState(page, 'special-series-family');
  const list = part(page, 'comparison');
  const rows = list.locator('[data-series]');
  await expect(rows).toHaveCount(8);
  const family = list.getByRole('button', { name: /Семейство A/ });
  await family.click();
  await expect(rows).toHaveCount(2);
  await family.click();
  const member = rows.nth(3);
  await member.click();
  await list.locator('[data-series-row]').nth(3).locator('[data-more]').click();
  await list.getByRole('button', { name: 'Закрепить', exact: true }).last().click();
  await expect(rows).toHaveCount(9);
  await list.getByRole('button', { name: 'Снять семейство' }).click();
  await expect(rows).toHaveCount(3);
  await expect(chosen(page)).toHaveCount(1);
  expect(errors).toEqual([]);
});

test('Девять кривых. Шапка и текущая строка остаются, выбор доступен с клавиатуры', async ({ page }) => {
  await openState(page, 'special-series-eight');
  const list = part(page, 'comparison');
  await expect(list.locator('[data-series]')).toHaveCount(9);
  const pin = list.getByRole('button', { name: 'Закрепить', exact: true });
  const top = page.getByRole('toolbar').getByRole('button', { name: 'Закрепить вариант' });
  await expect(pin).toBeDisabled();
  await expect(top).toBeDisabled();
  await expect(pin).toHaveAttribute('aria-disabled', 'true');
  await expect(top).toHaveAttribute('title', (await pin.getAttribute('title')) ?? '');
  await expect(list.getByText('устойчива', { exact: true })).toHaveCount(0);
  await expect(pin).toHaveAttribute('title', /8|восем/i);
  const current = row(page, 'current');
  const before = await current.boundingBox();
  await current.focus();
  await page.keyboard.press('End');
  await expect(chosen(page)).toBeFocused();
  await expect(chosen(page)).toBeInViewport();
  expect(await current.boundingBox()).toEqual(before);
  await page.keyboard.press('Home');
  await expect(current).toBeFocused();
  await expect(current).toHaveAttribute('aria-pressed', 'true');
});

test('Ввод с задержкой возвращает выбор на текущий вариант и оставляет снимок', async ({ page }) => {
  const errors = await watch(page);
  await page.goto('/ui.html?scenario=uc-05&tab=process&latency=150');
  await expect(part(page, 'tab')).toHaveAttribute('data-status', 'ready');
  const list = part(page, 'comparison');
  await list.getByRole('button', { name: 'Закрепить', exact: true }).click();
  const shot = list.locator('[data-series]').nth(1);
  await expect(shot).toContainText('Совпадает с текущим');
  await shot.click();
  const a = input(page, 'letter.A');
  await a.focus();
  await page.keyboard.press('ControlOrMeta+A');
  await page.keyboard.type('4,07396');
  await page.keyboard.press('Enter');
  await expect(a).toBeFocused();
  await expect(chosen(page)).toHaveAttribute('data-series', 'current');
  await expect(indicator(page, 'overshoot')).toHaveText('46,5\u00a0%');
  await expect(shot).not.toContainText('Совпадает с текущим');
  await list.locator('[data-series-row]').nth(1).locator('[data-more]').click();
  await list.getByRole('button', { name: 'Снять снимок' }).click();
  await expect(list.locator('[data-series]')).toHaveCount(1);
  await expect(chosen(page)).toBeFocused();
  expect(errors).toEqual([]);
});

test('Список замечаний в настройках открывается без сдвига поля, Esc возвращает фокус', async ({ page }) => {
  await openState(page, 'special-series-family');
  const settings = area(page, 'settings');
  await expect(settings.getByRole('status')).toContainText('Готово');
  const plot = area(page, 'plot');
  const bounds = await plot.boundingBox();
  const notes = settings.getByText(/Замечания · [1-9]/);
  await notes.focus();
  await page.keyboard.press('Enter');
  const close = settings.getByRole('button', { name: 'Закрыть' });
  await expect(close).toBeVisible();
  expect(await plot.boundingBox()).toEqual(bounds);
  await close.focus();
  await page.keyboard.press('Escape');
  await expect(close).toBeHidden();
  await expect(notes).toBeFocused();
});

test('Отказ в расчёте снимка остаётся в строке, сведения открываются с клавиатуры', async ({ page }) => {
  await openState(page, 'special-series-refused');
  const refused = part(page, 'comparison').locator('[data-series-row]').last();
  await expect(refused).toContainText('Расчёт не удался');
  const more = refused.locator('[data-more]');
  await more.focus();
  await page.keyboard.press('Enter');
  await expect(part(page, 'comparison')).toContainText('Число больше предела');
  await page.keyboard.press('Escape');
  await expect(more).toBeFocused();
  await expect(more).toHaveAttribute('aria-expanded', 'false');
});

test('Масштаб рамкой и возврат восстанавливают число точек и размеры', async ({ page }) => {
  await openState(page, 'special-series-family');
  const graph = area(page, 'plot');
  const points = await graph.getAttribute('data-points');
  const rect = await graph.boundingBox();
  if (!rect || !points) throw new Error('Нет поля');
  await page.keyboard.down('Shift');
  await page.mouse.move(rect.x + rect.width * 0.2, rect.y + rect.height * 0.2);
  await page.mouse.down();
  await page.mouse.move(rect.x + rect.width * 0.6, rect.y + rect.height * 0.65, { steps: 4 });
  await page.mouse.up();
  await page.keyboard.up('Shift');
  await expect(graph).not.toHaveAttribute('data-points', points);
  await page.keyboard.press('Backspace');
  await expect(graph).toHaveAttribute('data-points', points);
  expect(await graph.boundingBox()).toEqual(rect);
});

test('Стенд с 100 000 точек укладывается в четыре точки на пиксель поля', async ({ page }) => {
  await openState(page, 'special-stress');
  const graph = area(page, 'plot');
  const { count, width } = await graph.evaluate((node) => {
    const css = getComputedStyle(node);
    const side = (name: string) => parseFloat(css.getPropertyValue('--plot-margin-' + name));
    return { count: Number(node.getAttribute('data-points')), width: node.clientWidth - side('left') - side('right') };
  });
  expect(count).toBeGreaterThan(0);
  expect(count).toBeLessThanOrEqual(4 * width);
});

test.describe('При 200 %', () => {
  test.use({ viewport: { width: 640, height: 320 }, deviceScaleFactor: 2 });
  test('Поле A доступно, сравнение открывается поверх диаграммы и закрывается по Esc', async ({ page }) => {
    const errors = await watch(page);
    await page.goto('/ui.html?scenario=uc-05&tab=process');
    await expect(part(page, 'tab')).toHaveAttribute('data-status', 'ready');
    const toggle = page.getByRole('button', { name: 'Сравнение', exact: true });
    const plot = area(page, 'plot');
    const before = await plot.boundingBox();
    await expect(input(page, 'letter.A')).toBeInViewport();
    await expect(part(page, 'comparison')).toBeHidden();
    await toggle.focus();
    await page.keyboard.press('Enter');
    await expect(chosen(page)).toBeFocused();
    expect(await plot.boundingBox()).toEqual(before);
    await page.keyboard.press('Escape');
    await expect(toggle).toBeFocused();
    await expect(part(page, 'comparison')).toBeHidden();
    expect(errors).toEqual([]);
  });
});

test('Команда Pin variant, короткая подпись Pin и источник Snapshot', async ({ page }) => {
  await openState(page, 'special-series-selected', 'en');
  const list = part(page, 'comparison');
  await expect(page.getByRole('toolbar').getByRole('button', { name: 'Pin variant', exact: true })).toBeVisible();
  await expect(list.getByRole('button', { name: 'Pin', exact: true })).toBeVisible();
  await expect(part(page, 'source')).toContainText('Snapshot');
  await list.locator('[data-more]').first().click();
  await expect(list.getByRole('button', { name: 'Unpin', exact: true })).toBeVisible();
});

test('Кегль подписей меняется на границе 999/1000, индекс остаётся 12 px', async ({ page }) => {
  await page.addInitScript(() => {
    const proto = CanvasRenderingContext2D.prototype;
    const write = proto.fillText;
    proto.fillText = function (text, x, y, ...rest) {
      // Названия вертикальных осей рисуются выше поля. Запоминаем реальный шрифт Canvas.
      if (this.canvas.closest('[data-area=plot]')) {
        if (y < 0) this.canvas.dataset.axisFont = this.font;
        if (text === 'max') this.canvas.dataset.indexFont = this.font;
      }
      write.call(this, text, x, y, ...rest);
    };
  });
  await openState(page, 'view-uc-04-bode');
  const graph = area(page, 'plot');
  const canvas = graph.locator('canvas');
  for (const [width, font] of [[999, 13], [1000, 16], [999, 13]] as const) {
    await page.setViewportSize({ width: 1920, height: 1080 });
    const outside = await graph.evaluate((el) => {
      const left = getComputedStyle(el).getPropertyValue('--plot-margin-left');
      return window.innerWidth - el.clientWidth + 2 * parseFloat(left);
    });
    await page.setViewportSize({ width: width + outside, height: 1080 });
    await expect(canvas).toHaveAttribute('data-axis-font', new RegExp('(^| )' + font + 'px '));
  }
  // У процесса есть подпись y с индексом max. Проверяем размер при каждой отрисовке.
  await openState(page, 'process-ready');
  for (const [width, font] of [[1280, 13], [1920, 16]] as const) {
    await canvas.evaluate((el) => el.removeAttribute('data-index-font'));
    await page.setViewportSize({ width, height: 900 });
    await expect(canvas).toHaveAttribute('data-axis-font', new RegExp('(^| )' + font + 'px '));
    await expect(canvas).toHaveAttribute('data-index-font', /^12px /);
  }
});
