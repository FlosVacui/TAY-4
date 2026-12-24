import { expect, test } from '@playwright/test';
import { area as zone, openState, part, watch } from './tools';

const TABS = ['system', 'roots', 'routh', 'freq', 'process', 'minimum', 'analysis'];
const STATUSES = ['empty', 'computing', 'ready', 'stale', 'partial', 'error'];

test('каждая вкладка доходит до каждого состояния, на двух языках и в трёх темах', async ({ page }) => {
  test.setTimeout(240_000);
  const errors = await watch(page);
  const looks = [
    ['ru', 'light'],
    ['en', 'dark'],
    ['ru', 'hc'],
  ] as const;
  let n = 0;
  for (const tab of TABS) {
    for (const status of STATUSES) {
      const [lang, theme] = looks[n++ % looks.length] ?? looks[0];
      await openState(page, `${tab}-${status}`, lang, theme);
      const area = part(page, 'tab');
      await expect(area, `${tab}-${status}`).toHaveAttribute('data-status', status);
      // Состояние названо словом, а не одним цветом
      await expect(area.getByRole('status').first()).not.toBeEmpty();
    }
  }
  expect(errors).toEqual([]);
});

test('вся витрина открывается без ошибок и нарушений CSP', async ({ page }) => {
  test.setTimeout(300_000);
  const errors = await watch(page);
  await page.goto('/states.html');
  await page.locator('details').first().waitFor();
  const ids = await page.evaluate(() =>
    (window as unknown as { STATES: { id: string }[] }).STATES.map((s) => s.id),
  );
  expect(ids.length).toBeGreaterThan(90);
  for (const id of ids.filter((id) => !STATUSES.some((s) => id.endsWith(`-${s}`)))) {
    await openState(page, id, id.length % 2 ? 'ru' : 'en');
    if (/^(dialog|message)-/.test(id)) {
      await expect(page.getByRole('dialog'), id).toBeVisible();
    }
    const text = await page.locator('[data-state]').innerText();
    expect(text, id).not.toMatch(/undefined|NaN|\[object|\{\w+\}/);
  }
  expect(errors).toEqual([]);
});

test('чужой текст в сообщении остаётся текстом', async ({ page }) => {
  await openState(page, 'message-MSG-027');
  const dialog = page.getByRole('dialog');
  await expect(dialog).toContainText('<b>ЛР3</b>_запаздывание.json');
  await expect(dialog.locator('b')).toHaveCount(0);
});

test('100 000 точек: рисуется не больше четырёх на точку ширины', async ({ page }) => {
  await openState(page, 'special-stress');
  const plot = zone(page, 'plot');
  const drawn = Number(await plot.getAttribute('data-points'));
  const width = (await plot.boundingBox())?.width ?? 0;
  expect(drawn).toBeGreaterThan(width / 2);
  expect(drawn).toBeLessThanOrEqual(4 * width);
});

test('диаграмма действительно нарисована во всех темах', async ({ page }) => {
  for (const theme of ['light', 'dark', 'hc']) {
    await openState(page, 'view-uc-04-nyquist', 'ru', theme);
    const colors = await zone(page, 'plot').locator('canvas').evaluate((canvas: HTMLCanvasElement) => {
      const c = canvas.getContext('2d');
      const { data } = c?.getImageData(0, 0, canvas.width, canvas.height) ?? { data: [] };
      const seen = new Set<number>();
      for (let i = 0; i < data.length; i += 4) {
        seen.add(((data[i] ?? 0) << 16) | ((data[i + 1] ?? 0) << 8) | (data[i + 2] ?? 0));
      }
      return seen.size;
    });
    expect(colors, theme).toBeGreaterThan(20);
  }
});

test('раскладка держится на 1280×640: схема видна, вкладкам не меньше 560', async ({ page }) => {
  await openState(page, 'freq-ready');
  const center = await part(page, 'center').boundingBox();
  expect(center?.width).toBeGreaterThanOrEqual(560);
  await expect(zone(page, 'scheme')).toBeInViewport({ ratio: 1 });
  const wide = await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth);
  expect(wide).toBe(true);
});

test('стенд: одна команда и один сервер, с первой страницы открываются обе', async ({ page }) => {
  await page.goto('/');
  await page.getByRole('link', { name: 'Страница программы' }).click();
  await expect(part(page, 'tab')).toHaveAttribute('data-status', 'ready');
  await page.goBack();
  await page.getByRole('link', { name: 'Витрина состояний' }).click();
  await expect(page.locator('[data-state]').first()).toBeVisible();
});
