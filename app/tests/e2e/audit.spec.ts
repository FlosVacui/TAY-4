import type { Page } from '@playwright/test';
import { expect, test } from '@playwright/test';
import type { Finding } from './audit';
import { audit, auditAll, openStates, show, wear } from './audit';
import { COVERED, KNOWN } from './audit-known';

const keyOf = (look: string, rule: string, place: string) => `${look} | ${rule} | ${place}`;

/** Чем найденное отличается от списка исключений — в обе стороны. */
function compare(found: readonly Finding[]): string[] {
  const known = new Map(KNOWN.map(([look, rule, place, most]) => [keyOf(look, rule, place), most]));
  const wrong: string[] = [];
  for (const { look, rule, place, most, examples } of found) {
    const key = keyOf(look, rule, place);
    const allowed = known.get(key) ?? 0;
    known.delete(key);
    if (most > allowed) wrong.push(`нарушение: ${key}: ${most}, разрешено ${allowed}. ${examples.join(' · ')}`);
    if (most < allowed) wrong.push(`в audit-known.ts уменьшить до ${most}: ${key}`);
  }
  for (const key of known.keys()) wrong.push(`в audit-known.ts убрать, исправлено: ${key}`);
  return wrong;
}

test('R-3.6-6. Витрина доступна: три темы, системные цвета, RU и EN, 100 и 200 %', async ({ browser }) => {
  test.setTimeout(420_000);
  const { found, total } = await auditAll(browser, 4);
  // Аудит, который ничего не увидел, нарушений тоже не найдёт
  expect(total.text).toBeGreaterThan(80_000);
  expect(total.nonText).toBeGreaterThan(8_000);
  expect(total.focus).toBeGreaterThan(25_000);
  expect(total.named).toBeGreaterThan(40_000);
  expect(compare(found)).toEqual([]);
});

// Порча вида: каждое правило обязано её заметить. Селекторы — роли и data-*: классы меняет Astra
const LIGHT = { name: 'light', lang: 'ru', theme: 'light' } as const;
const FORCED = { ...LIGHT, name: 'forced-light', forced: 'light' } as const;
const SPOILED = [
  ['textFail', LIGHT, '[data-part=status] * { color: #c8ccd2 !important }'],
  ['textFail', LIGHT, '[data-area=values] { opacity: 0.4 }'],
  ['textFail', LIGHT, 'input { color: #d6d8db !important }'],
  ['smallText', LIGHT, '[data-part=status] * { font-size: 10px !important }'],
  ['nonTextFail', LIGHT, 'input, select { border-color: #dadde2 !important }'],
  ['nonTextFail', LIGHT, '[data-area=tabs] [role=tab] { border-bottom-color: #eee !important }'],
  ['focusFail', LIGHT, ':focus-visible { outline: none !important }'],
  ['focusFail', FORCED, ':focus-visible { outline-color: Canvas !important }'],
  ['small', LIGHT, '[role=menubar] button { height: 18px !important; min-height: 0 !important }'],
  ['cut', LIGHT, '[data-area=tabs] [role=tab] { max-width: 30px !important; overflow: hidden !important }'],
  ['cut', LIGHT, '[data-area=values] { position: relative !important; left: -40px !important }'],
] as const;

test('R-3.6-6. Аудит замечает порчу по каждому правилу', async ({ page }) => {
  await openStates(page);
  await show(page, 'freq-ready', 'ru');
  const count = async (rule: string, look: Parameters<typeof wear>[1]) => {
    await wear(page, look);
    return (await audit(page, look)).found.filter((f) => f.rule === rule).length;
  };
  const missed: string[] = [];
  for (const [rule, look, css] of SPOILED) {
    const before = await count(rule, look);
    await page.evaluate((text) => {
      const sheet = new CSSStyleSheet();
      sheet.replaceSync(text);
      document.adoptedStyleSheets = [sheet];
    }, css);
    if ((await count(rule, look)) <= before) missed.push(`${rule}: ${css}`);
    await page.evaluate(() => (document.adoptedStyleSheets = []));
  }
  const names = await count('nameFail', LIGHT);
  await page.evaluate(() => {
    for (const e of document.querySelectorAll('[role=menubar] button')) e.replaceChildren('≡');
    for (const e of document.querySelectorAll('label')) e.replaceWith(...e.childNodes);
  });
  if ((await count('nameFail', LIGHT)) < names + 8) missed.push('nameFail');
  expect(missed).toEqual([]);
});

/** Нажимает Tab, пока круг не замкнётся: где фокус был и куда должен был попасть. */
async function tour(page: Page) {
  const all = await page.evaluate(() => {
    const root = document.querySelector('dialog[open]') ?? document.body;
    const list = [...root.querySelectorAll<HTMLElement>('button, input, select, textarea, a[href], [tabindex]')].filter(
      (e) => e.tabIndex >= 0 && !e.matches(':disabled') && e.checkVisibility({ visibilityProperty: true }),
    );
    list.forEach((e, i) => (e.dataset.tour = String(i)));
    (document.activeElement as HTMLElement | null)?.blur();
    getSelection()?.collapse(root, 0);
    return list.map((e) => `${e.closest<HTMLElement>('[data-area]')?.dataset.area ?? ''} ${e.outerHTML.slice(0, 70)}`);
  });
  const went: number[] = [];
  const hidden: string[] = [];
  // Прокручиваемые области Chromium тоже ставит в круг: отсюда запас
  for (let i = 0; i < all.length + 15; i++) {
    await page.keyboard.press('Tab');
    const at = await page.evaluate(() => {
      const e = document.activeElement as HTMLElement;
      const r = e.getBoundingClientRect();
      const top = document.elementFromPoint(r.left + r.width / 2, r.top + r.height / 2);
      return { n: Number(e.dataset.tour ?? -1), seen: e === document.body || e.contains(top), html: e.outerHTML.slice(0, 70) };
    });
    if (at.n >= 0 && went.includes(at.n)) break;
    if (!at.seen) hidden.push(at.html);
    if (at.n >= 0) went.push(at.n);
  }
  return { all, went, hidden };
}

test('R-3.6-6. Tab обходит окно по порядку и нигде не застревает', async ({ page }) => {
  test.setTimeout(120_000);
  const ids = await openStates(page);
  const asked = ['system-ready', 'roots-ready', 'freq-ready', 'process-ready', 'minimum-ready', 'analysis-ready'];
  const special = ['special-notices-five', 'special-start', 'special-slider', 'special-held', 'special-stress'];
  for (const id of [...asked, ...special, ...ids.filter((id) => /^dialog-/.test(id))]) {
    await show(page, id, 'ru');
    const { all, went, hidden } = await tour(page);
    expect(all.length, id).toBeGreaterThan(0);
    // Не дошёл — ловушка или пропуск, не по порядку — `tabindex` больше нуля
    expect(all.filter((_, i) => !went.includes(i)), `${id}: Tab не дошёл`).toEqual([]);
    const from = went.indexOf(0);
    expect([...went.slice(from), ...went.slice(0, from)], `${id}: порядок`).toEqual(all.map((_, i) => i));
    expect(hidden.length, `${id}: фокус не виден: ${hidden.join(' ')}`).toBe(COVERED[id] ?? 0);
  }
});
