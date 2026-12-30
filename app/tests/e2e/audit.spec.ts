import type { Page } from '@playwright/test';
import { expect, test } from '@playwright/test';
import type { Finding } from './audit';
import { audit, auditAll, openStates, show, wear } from './audit';
import { COVERED, KNOWN } from './audit-known';

const keyOf = (look: string, rule: string, place: string) => `${look} | ${rule} | ${place}`;

/**
 * Список снят на Windows. На других системах у браузера свои высоты полей, и на экран попадает
 * другое. Поэтому точно и везде сверяется то, что от вёрстки не зависит: имена и кегль.
 */
const EXACT = ['nameFail', 'smallText'];
/** Есть ли место, решает вёрстка: эти правила — только на Windows. Альфа для неё. */
const LAYOUT = ['cut', 'overflow', 'unseen'];

/**
 * Чем найденное отличается от списка исключений — в обе стороны. Цвет, рамка фокуса и мишени
 * зависят от системы наполовину: правило то же, а видно больше или меньше. На чужой системе новое
 * место или лишнее на экране — ошибка, а меньше и другая сумма — нет.
 */
function compare(all: readonly Finding[], home = process.platform === 'win32'): string[] {
  const ours = (rule: string) => home || !LAYOUT.includes(rule);
  const exact = (rule: string) => home || EXACT.includes(rule);
  const found = all.filter(({ rule }) => ours(rule));
  const known = new Map(
    KNOWN.filter(([, rule]) => ours(rule)).map(([look, rule, place, most, sum]) => [keyOf(look, rule, place), { rule, most, sum }]),
  );
  const wrong: string[] = [];
  for (const { look, rule, place, most, sum, examples } of found) {
    const key = keyOf(look, rule, place);
    const allowed = known.get(key) ?? { rule, most: 0, sum: 0 };
    known.delete(key);
    const own = `${key}: ${most} на экране и ${sum} всего, в списке ${allowed.most} и ${allowed.sum}`;
    if (most > allowed.most || (exact(rule) && sum > allowed.sum)) wrong.push(`нарушение: ${own}. ${examples.join(' · ')}`);
    else if (exact(rule) && (most < allowed.most || sum < allowed.sum)) wrong.push(`исправлено, уменьшить в audit-known.ts: ${own}`);
  }
  for (const [key, { rule }] of known) if (exact(rule)) wrong.push(`в audit-known.ts убрать, исправлено: ${key}`);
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

test('R-3.6-6. Сверка со списком: на своей системе — до единицы, на чужой — что не от вёрстки', () => {
  const listed: Finding[] = KNOWN.map(([look, rule, place, most, sum]) => ({ look, rule, place, most, sum, examples: [] }));
  const change = (rule: string, change: Partial<Finding>) => {
    const at = listed.findIndex((f) => f.rule === rule);
    return listed.map((f, i) => (i === at ? { ...f, ...change } : f));
  };
  const verdicts = (found: Finding[]) => [true, false].map((home) => compare(found, home).length);
  expect(verdicts(listed)).toEqual([0, 0]);
  // Новое место: вёрстку на чужой системе не судим, остальное — ошибка везде
  for (const rule of ['cut', 'overflow', 'unseen']) expect(verdicts(change(rule, { place: 'новое' })), rule).toEqual([2, 0]);
  expect(verdicts(change('nameFail', { place: 'новое' }))).toEqual([2, 2]);
  for (const rule of ['textFail', 'nonTextFail']) {
    expect(verdicts(change(rule, { place: 'новое' })), rule).toEqual([2, 1]);
    // Больше на экране — ошибка везде, другая сумма — только на своей
    expect(verdicts(change(rule, { most: 999, sum: 9999 })), rule).toEqual([1, 1]);
    expect(verdicts(change(rule, { sum: 9999 })), rule).toEqual([1, 0]);
    expect(verdicts(change(rule, { most: 0, sum: 0 })), rule).toEqual([1, 0]);
  }
  for (const rule of ['nameFail', 'smallText']) expect(verdicts(change(rule, { sum: 9999 })), rule).toEqual([1, 1]);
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
  test.setTimeout(90_000);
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
  // Чужой слой: текст под ним не виден, кнопка с фокусом — тоже (R-a11y-4)
  await show(page, 'special-held', 'ru');
  await wear(page, LIGHT);
  const open = await audit(page, LIGHT);
  await page.evaluate(() => {
    const { left, top, width, height } = document.querySelector('[data-area=indicators]')?.getBoundingClientRect() ?? new DOMRect();
    const cover = document.body.appendChild(document.createElement('div'));
    Object.assign(cover.style, { position: 'fixed', background: 'white', left: `${left}px`, top: `${top}px`, width: `${width}px`, height: `${height}px` });
    cover.id = 'cover';
  });
  const under = await audit(page, LIGHT);
  const unseen = (r: typeof open) => r.found.filter((f) => f.rule === 'unseen').length;
  if (under.text > open.text - 10 || unseen(under) <= unseen(open)) missed.push('чужой слой');
  await page.evaluate(() => document.getElementById('cover')?.remove());
  // Цвет ползунка виден, только если его задали (R-a11y-3)
  await show(page, 'special-slider', 'ru');
  const plain = await count('nonTextFail', LIGHT);
  await page.evaluate(() => (document.documentElement.style.accentColor = '#e8e8e8'));
  if ((await count('nonTextFail', LIGHT)) <= plain) missed.push('ползунок');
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
  // Обычно 16 с. На GitHub в Windows рядом с аудитом раз не хватило 120 с (62e378b), причина не выяснена
  test.setTimeout(360_000);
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
    // Что под чем лежит — тоже вёрстка
    if (process.platform === 'win32') expect(hidden.length, `${id}: фокус не виден: ${hidden.join(' ')}`).toBe(COVERED[id] ?? 0);
  }
});
