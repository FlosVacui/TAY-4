// Доступность самой программы (3.4, раздел 12; R-3.6-6): вся витрина, темы, языки, размеры.
// Правила — в одном файле с макетами: docs/design/mockups/src/audit-screen.js.
import { readFileSync } from 'node:fs';
import type { Browser, Locator, Page } from '@playwright/test';

const RULES = readFileSync(
  new URL('../../../docs/design/mockups/src/audit-screen.js', import.meta.url),
  'utf8',
);

/** Чем программа отличается от макетов. Полоса `.source` — стенда, в программе её нет. */
const APP = {
  skip: '.source',
  // Без рамки: вкладки, меню и «простые» кнопки. Переключатель проверяется своим правилом
  bordered:
    'input:not([type=hidden], [type=range], [role=switch]), select, textarea, button:not(.plain, [role=tab], [role^=menuitem])',
  app: true,
};

interface Look {
  /** Имя для списка исключений. */
  name: string;
  lang: 'ru' | 'en';
  theme: 'light' | 'dark' | 'hc';
  forced?: 'light' | 'dark';
  /** Окно 1280×640 при 200 %: столько точек остаётся. */
  half?: boolean;
}

const LOOKS: readonly Look[] = [
  { name: 'light', lang: 'ru', theme: 'light' },
  { name: 'dark', lang: 'ru', theme: 'dark' },
  { name: 'hc', lang: 'ru', theme: 'hc' },
  { name: '200 %', lang: 'ru', theme: 'light', half: true },
  { name: 'forced-light', lang: 'en', theme: 'light', forced: 'light' },
  { name: 'forced-dark', lang: 'en', theme: 'light', forced: 'dark' },
  { name: '200 %', lang: 'en', theme: 'light', half: true },
];

/** Правила, которым тема безразлична: в списке у них один вид — «100 %». */
const SHAPE = ['smallText', 'small', 'overflow', 'cut', 'unseen', 'nameFail'];

export interface Finding {
  look: string;
  rule: string;
  place: string;
  /** Сколько их самое большее на одном экране. */
  most: number;
  /** Сколько их на всех экранах вместе. */
  sum: number;
  /** Для сообщения: где и что. */
  examples: string[];
}

interface Report {
  text: number;
  nonText: number;
  focus: number;
  targets: number;
  named: number;
  found: { rule: string; place: string; text: string }[];
}

declare global {
  interface Window {
    STATES: { id: string }[];
    showState(id: string, lang: string): void;
    realFrame: typeof requestAnimationFrame;
  }
}

/** Ставит вид: размер, тему и системные цвета. Состояние остаётся тем же. */
export async function wear(page: Page, look: Look): Promise<void> {
  await page.setViewportSize(look.half ? { width: 640, height: 320 } : { width: 1280, height: 640 });
  await page.emulateMedia({
    forcedColors: look.forced ? 'active' : 'none',
    colorScheme: look.forced ?? 'light',
  });
  await page.evaluate(async (theme) => {
    document.documentElement.dataset.theme = theme;
    const strip = document.querySelector<HTMLElement>('.source');
    if (strip) strip.hidden = true;
    // Настоящий кадр: наблюдатели размера сработали. Второй — отрисовано то, что они поменяли
    for (let i = 0; i < 2; i += 1) await new Promise((done) => window.realFrame(done));
  }, look.theme);
  // Плавная смена и отложенная перерисовка — по часам страницы, а они стоят
  await page.clock.runFor(100);
}

export function audit(page: Page, look: Look): Promise<Report> {
  const options = JSON.stringify({ ...APP, contrast: !look.half });
  return page.evaluate(`(() => { ${RULES}\n return auditScreen(${options}); })()`);
}

/**
 * Время страницы стоит и идёт только по `runFor`. Состояния витрины собираются паузами, а
 * уведомления гаснут сами: по настоящим часам на занятой машине вышло бы другое состояние.
 */
export async function openStates(page: Page): Promise<string[]> {
  await page.addInitScript(() => (window.realFrame = window.requestAnimationFrame.bind(window)));
  await page.clock.install({ time: 0 });
  await page.goto('/states.html?bare');
  await page.clock.pauseAt(10_000);
  await settled(page, page.locator('[data-ready="true"]'));
  return page.evaluate(() => window.STATES.map(({ id }) => id));
}

export async function show(page: Page, id: string, lang: string): Promise<void> {
  await page.evaluate(([id, lang]) => window.showState(id, lang), [id, lang] as const);
  await settled(page, page.locator(`[data-state="${id}"][data-ready="true"]`));
}

/** Прожить столько времени страницы, сколько нужно, чтобы состояние собралось. */
async function settled(page: Page, ready: Locator): Promise<void> {
  for (let i = 0; i < 200 && (await ready.count()) === 0; i += 1) await page.clock.runFor(100);
  await ready.waitFor();
}

/** Вся витрина во всех видах, `lanes` страниц разом. */
export async function auditAll(browser: Browser, lanes: number) {
  const found = new Map<string, Finding>();
  const total = { screens: 0, text: 0, nonText: 0, focus: 0, targets: 0, named: 0 };

  const take = (report: Report, look: Look, id: string) => {
    total.screens += 1;
    for (const key of ['text', 'nonText', 'focus', 'targets', 'named'] as const) total[key] += report[key];
    const here = new Map<string, number>();
    for (const { rule, place, text } of report.found) {
      const own = SHAPE.includes(rule) && !look.half ? '100 %' : look.name;
      const key = `${own} | ${rule} | ${place}`;
      const one = found.get(key) ?? { look: own, rule, place, most: 0, sum: 0, examples: [] };
      here.set(key, (here.get(key) ?? 0) + 1);
      one.most = Math.max(one.most, here.get(key) ?? 0);
      one.sum += 1;
      if (one.examples.length < 3) one.examples.push(`${id} ${look.lang}: ${text}`);
      found.set(key, one);
    }
  };

  let queue: string[] | undefined;
  await Promise.all(
    Array.from({ length: lanes }, async () => {
      const context = await browser.newContext();
      const page = await context.newPage();
      const ids = await openStates(page);
      // Своя копия: по `ids` считается номер состояния
      queue ??= [...ids];
      for (let id = queue.shift(); id; id = queue.shift()) {
        const turn = ids.indexOf(id);
        for (const lang of ['ru', 'en'] as const) {
          await page.setViewportSize({ width: 1280, height: 640 });
          await show(page, id, lang);
          for (const look of LOOKS) {
            // Палитры системы — по очереди: цвета в них задаёт не программа
            const other = turn % 2 ? 'dark' : 'light';
            if (look.lang !== lang || (look.forced && look.forced !== other)) continue;
            await wear(page, look);
            take(await audit(page, look), look, id);
          }
        }
      }
      await context.close();
    }),
  );
  return { found: [...found.values()], total };
}
