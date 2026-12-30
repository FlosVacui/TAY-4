import { spawn, spawnSync } from 'node:child_process';
import { chmodSync, cpSync, existsSync, mkdirSync, mkdtempSync, readFileSync, readdirSync, rmSync, writeFileSync } from 'node:fs';
import { createServer } from 'node:http';
import type { AddressInfo } from 'node:net';
import { createRequire } from 'node:module';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import type { ElectronApplication, Locator, Page } from '@playwright/test';
import { _electron as electron, expect, test } from '@playwright/test';
import { requireShell } from '../../scripts/shell-ready.mjs';
import { area, indicator, input, part } from '../e2e/tools';

// Без косой черты в конце: на Windows она экранировала бы кавычку пути с пробелом
const app = fileURLToPath(new URL('../..', import.meta.url)).replace(/[\\/]$/, '');

/** Новый вариант системой ещё не стал: ядро отвечает причиной, а не молчит. */
const REFUSED = /Неверно задан элемент|Порядок системы равен 0|Block is not valid|system order is 0/;

/** K звена W: у нового варианта W — тип 1. */
const FIRST = 'W.1.0';

let program: ElectronApplication;
let page: Page;
let errors: string[];
/** Профиль и журнал проверки: своя папка, удаляется в конце. */
let profile: string;

// Свой Electron вместо скачанного — TAY4_ELECTRON
const executablePath = process.env.TAY4_ELECTRON;
// На раннере Linux у песочницы Chromium нет прав: там проверяется только настройка
const argsFor = (folder: string) => [
  ...(process.platform === 'linux' && process.env.CI ? ['--no-sandbox'] : []),
  // Окно невидимо, и Chromium будил бы его таймеры раз в секунду: замеры отзывчивости врали бы
  '--disable-background-timer-throttling',
  '--disable-renderer-backgrounding',
  folder,
];
const envFor = (more: Record<string, string> = {}) => ({
  ...(process.env as Record<string, string>),
  TAY4_HIDDEN: '1',
  TAY4_PROFILE: profile,
  ...more,
});
/** Процесс программы: закрытая программа его уже не отдаёт. */
let child: ReturnType<ElectronApplication['process']>;
const launch = async (more?: Record<string, string>, preload?: string) => {
  requireShell(app);
  const started = await electron.launch({
    // Файл `-r` выполняется раньше самой программы
    args: [...(preload ? ['-r', preload] : []), ...argsFor(app)],
    ...(executablePath && { executablePath }),
    env: envFor(more),
  });
  child = started.process();
  watch(started);
  return started;
};

/** Что было с программой за проверку: окна по событиям и её собственный вывод. */
let story: string[] = [];
function watch(started: ElectronApplication): void {
  const from = Date.now();
  const note = (what: string) => void story.push(`+${Date.now() - from} мс  ${what}`);
  let count = 0;
  note(`программа запущена, процесс ${started.process().pid}`);
  started.on('window', (window) => {
    const n = (count += 1);
    note(`окно ${n} создано`);
    window.on('crash', () => note(`окно ${n} упало`));
    window.on('close', () => note(`окно ${n} закрыто`));
  });
  started.on('close', () => note('программа закрыта'));
  started.process().once('exit', (code, signal) => note(`процесс закончился: ${code ?? signal}`));
  started.process().stderr?.on('data', (data: Buffer) => note(`вывод: ${data.toString().trimEnd()}`));
}
/** Страница могла зависнуть: ждать её без срока нельзя. */
const soon = <T>(work: Promise<T>, other: T): Promise<T> =>
  Promise.race([work.catch(() => other), new Promise<T>((done) => void setTimeout(() => done(other), 3000))]);

/** Проверка упала: журнал, события окон и текст страниц — рядом с её отчётом, на CI это артефакт. */
async function report(): Promise<void> {
  const info = test.info();
  if (info.status === info.expectedStatus) return;
  const pages = await Promise.all(
    program.windows().map((window) => soon(window.evaluate(() => document.body.innerText), 'страница не отвечает')),
  );
  const text = [
    '# События', ...story,
    '', '# Журнал программы', journal(),
    ...pages.flatMap((page_, i) => ['', `# Окно ${i + 1} из открытых`, page_]),
  ].join('\n');
  writeFileSync(info.outputPath('программа.txt'), text);
}

const newProfile = () => mkdtempSync(join(tmpdir(), 'tay4-e2e-'));
/** Chromium отпускает файлы профиля не сразу. */
const remove = (folder: string) => rmSync(folder, { recursive: true, force: true, maxRetries: 10, retryDelay: 200 });
const journal = (): string => {
  const file = join(profile, 'control.log');
  return existsSync(file) ? readFileSync(file, 'utf8') : '';
};

/** Процессы программы с профилем этой проверки. */
function leftovers(): string[] {
  const [command, args] =
    process.platform === 'win32'
      ? ['powershell', ['-NoProfile', '-Command', 'Get-CimInstance Win32_Process | ForEach-Object CommandLine']]
      : ['ps', ['-eo', 'args']];
  const { stdout } = spawnSync(command as string, args as string[], { encoding: 'utf8', windowsHide: true });
  expect(stdout.length).toBeGreaterThan(0);
  const name = profile.split(/[\\/]/).at(-1) ?? '';
  return stdout.split('\n').filter((line) => line.includes(name) && line.includes('--type='));
}

test.beforeEach(async () => {
  // Первый запуск только что скачанного Electron: антивирус читает его целиком
  test.setTimeout(120_000);
  profile = newProfile();
  story = [];
  program = await launch();
  page = await program.firstWindow();
  errors = [];
  page.on('console', (m) => m.type() === 'error' && errors.push(m.text()));
  page.on('pageerror', (e) => errors.push(e.message));
  await expect(part(page, 'window')).toBeAttached();
});

/** Закрыть программу; на вопрос о несохранённом ответить «Не сохранять». */
async function close(): Promise<void> {
  const alive = () => child.exitCode === null && child.signalCode === null;
  if (alive()) {
    // program.close() сначала отпускает страницы, и отвечать было бы некому
    await program.evaluate(({ app: a }) => void setTimeout(() => a.quit())).catch(() => undefined);
    for (let i = 0; i < 50 && alive(); i += 1) {
      for (const window of program.windows()) {
        const button = window.getByRole('button', { name: /^(Не сохранять|Don.t save)$/ });
        // Кадры невидимого окна редки, и обычный щелчок ждал бы их секунды
        if (await soon(button.isVisible(), false)) await soon(button.dispatchEvent('click'), undefined);
      }
      await new Promise((done) => void setTimeout(done, 100));
    }
    // Ждёт ответа на вопрос, которого здесь не знают: проверка уже упала, а следующим мешать нельзя
    if (alive()) child.kill('SIGKILL');
  }
  await program.close();
}

test.afterEach(async () => {
  try {
    await report().catch(() => undefined);
    await close();
  } finally {
    // Запуск мог и не удаться: папка всё равно своя
    remove(profile);
  }
});

const status = () => part(page, 'status');
/** Номер служебного процесса; 0 — его нет. */
const corePid = () =>
  program.evaluate(({ app: a }) => a.getAppMetrics().find((m) => m.name === 'tay4-core')?.pid ?? 0);

/** Окно без файла начинает со стартового экрана: перейти к исследованию. */
const fromStart = (page: Page) =>
  page.getByRole('region', { name: /^(С чего начать|Where to start)$/ })
    .getByRole('button', { name: /^(Новый вариант|New variant)$/ })
    .dispatchEvent('click');

test('окно, сеанс и ядро соединены; окно не показано', async () => {
  await fromStart(page);
  await expect(part(page, 'tab')).toContainText(REFUSED);
  await expect(status()).toContainText(/Счёт: готово|Calculation: done/);
  const visible = await program.evaluate(({ BrowserWindow }) =>
    BrowserWindow.getAllWindows().some((w) => w.isVisible()),
  );
  expect(visible).toBe(false);
  expect(errors).toEqual([]);
});

test('правка идёт через главный процесс и возвращается снимком', async () => {
  const k = input(page, FIRST);
  await k.fill('2,50');
  await k.press('Enter');
  await expect(k).toHaveValue(/2[,.]5$/);
  await area(page, 'plot').focus();
  await page.keyboard.press('Control+Z');
  await expect(k).toHaveValue('');
});

test('песочница: в окне нет Node, моста хватает только на десять вызовов', async () => {
  const inside = await page.evaluate(() => ({
    require: typeof (globalThis as Record<string, unknown>).require,
    process: typeof (globalThis as Record<string, unknown>).process,
    bridge: Object.keys((window as unknown as { tay4: object }).tay4).sort(),
  }));
  expect(inside).toEqual({
    require: 'undefined',
    process: 'undefined',
    bridge: ['drop', 'fault', 'hello', 'onAsk', 'onCore', 'onLists', 'onMenu', 'onNotice', 'onSnapshot', 'send'],
  });
  const prefs = await program.evaluate(({ webContents }) => {
    const [contents] = webContents.getAllWebContents();
    return (contents as unknown as { getLastWebPreferences(): object }).getLastWebPreferences();
  });
  expect(prefs).toMatchObject({ sandbox: true, contextIsolation: true, nodeIntegration: false, webSecurity: true });
});

test('политика: eval, сеть, чужая страница, новое окно и права закрыты', async () => {
  const tries = await page.evaluate(async () => {
    const caught = async (run: () => unknown) => {
      try {
        await run();
        return 'удалось';
      } catch (e) {
        return (e as Error).name;
      }
    };
    return {
      // Отложенно: сам вызов evaluate отладчик выводит из-под политики
      eval: await new Promise((done) => {
        // eslint-disable-next-line no-eval
        setTimeout(() => void caught(() => (0, eval)('1')).then(done));
      }),
      fetch: await caught(() => fetch('https://example.com')),
      escape: (await fetch('app://tay4/%2e%2e/shell/main.js').catch(() => ({ status: 0 }))).status,
      other: await caught(() => fetch('app://other/index.html')),
      open: window.open('https://example.com'),
      media: await caught(() => navigator.mediaDevices.getUserMedia({ audio: true })),
      notify: await Notification.requestPermission(),
    };
  });
  expect(tries).toMatchObject({ eval: 'EvalError', fetch: 'TypeError', open: null, notify: 'denied' });
  expect(tries.escape).not.toBe(200);
  expect(tries.other).not.toBe('удалось');
  expect(tries.media).not.toBe('удалось');
  const before = page.url();
  await page.evaluate(() => {
    location.href = 'https://example.com';
  });
  await page.waitForTimeout(300);
  expect(page.url()).toBe(before);
});

test('сеть и права закрывает сам Electron, а не только политика страницы', async () => {
  let hits = 0;
  const server = createServer((_, answer) => {
    hits += 1;
    answer.end('ok');
  });
  await new Promise<void>((done) => server.listen(0, '127.0.0.1', done));
  const url = `http://127.0.0.1:${(server.address() as AddressInfo).port}/`;
  // Запрос из главного процесса идёт мимо CSP, но через ту же webRequest
  const answer = await program.evaluate(
    ({ session }, address) => session.fromPartition('tay4').fetch(address).then(() => 'удалось', () => 'отказ'),
    url,
  );
  server.close();
  expect({ answer, hits }).toEqual({ answer: 'отказ', hits: 0 });
  const states = await page.evaluate(() =>
    Promise.all(
      (['geolocation', 'camera', 'clipboard-read'] as PermissionName[]).map(async (name) =>
        (await navigator.permissions.query({ name })).state,
      ),
    ),
  );
  expect(states).toEqual(['denied', 'denied', 'denied']);
});

test('исключение в окне: запись в журнал без текста и MSG-067', async () => {
  await page.evaluate(() => {
    setTimeout(() => {
      throw new RangeError('путь C:\\Users\\ivanov');
    });
    void Promise.reject(new TypeError('секрет'));
  });
  await expect(part(page, 'notices')).toContainText(/Внутренняя ошибка|Internal error/);
  await expect.poll(journal).toContain('"name":"RangeError"');
  expect(journal()).toContain('{"');
  await expect.poll(journal).toMatch(/"e":"fault","where":"window","name":"TypeError"/);
  expect(journal()).not.toMatch(/ivanov|секрет/);
  await expect(part(page, 'window')).toBeAttached();
});

test('исключение в главном процессе после запуска: журнал и MSG-067 в окне', async () => {
  await program.evaluate(() => {
    setTimeout(() => {
      throw new RangeError('путь C:\\Users\\ivanov');
    });
  });
  await expect(part(page, 'notices')).toContainText(/Внутренняя ошибка|Internal error/);
  await expect.poll(journal).toMatch(/"e":"fault","where":"main","name":"RangeError"/);
  expect(journal()).not.toContain('ivanov');
  await expect(status()).toContainText(/Счёт: готово|Calculation: done/);
});

test('сбой главного процесса, и сразу выход: запись о сбое до журнала доходит', async () => {
  const gone = program.waitForEvent('close');
  await program.evaluate(({ app: a }) => {
    setTimeout(() => {
      setTimeout(() => a.quit());
      throw new RangeError('перед выходом');
    });
  });
  await gone;
  expect(journal()).toMatch(/"e":"fault","where":"main","name":"RangeError"[\s\S]*"e":"quit"/);
  await again();
});

test('живое ядро команда «Перезапустить расчёт» не трогает', async () => {
  await expect(status()).toContainText(/Счёт: готово|Calculation: done/);
  const pid = await corePid();
  const reply = await page.evaluate(() =>
    (window as unknown as { tay4: { send(c: unknown): Promise<{ ok: boolean }> } }).tay4.send({
      t: 'shell.restartCore',
    }),
  );
  expect(reply.ok).toBe(false);
  await page.waitForTimeout(500);
  expect(await corePid()).toBe(pid);
});

test('негодная команда окна отклоняется', async () => {
  const replies = await page.evaluate(async () => {
    const { send } = (window as unknown as { tay4: { send(c: unknown): Promise<{ ok: boolean }> } }).tay4;
    const bad = [null, 'x', { t: 'nope' }, { t: 'edit.swap', extra: 1 }, { t: 'params.set', patch: { nope: 1 } }];
    const good = await send({ t: 'edit.swap' });
    return [...(await Promise.all(bad.map((c) => send(c)))), good].map((r) => r.ok);
  });
  expect(replies).toEqual([false, false, false, false, false, true]);
});

test('служебный процесс убит: перезапуск, новый порт, вариант цел', async () => {
  const k = input(page, FIRST);
  await k.fill('3');
  await k.press('Enter');
  await expect.poll(corePid).toBeGreaterThan(0);
  const first = await corePid();
  process.kill(first);
  await expect.poll(corePid, { timeout: 15_000 }).not.toBe(first);
  await expect.poll(corePid, { timeout: 15_000 }).toBeGreaterThan(0);
  await expect(status()).toContainText(/Счёт: готово|Calculation: done/);
  await area(page, 'plot').focus();
  await page.keyboard.press('F9');
  await expect(part(page, 'tab')).toContainText(REFUSED);
  await expect(k).toHaveValue('3');
});

test('три остановки за минуту: расчёты выключены, «Перезапустить расчёт» помогает', async () => {
  for (let i = 0; i < 3; i += 1) {
    let pid = 0;
    await expect
      .poll(async () => (pid = await corePid()), { timeout: 15_000 })
      .toBeGreaterThan(0);
    // Процесс должен успеть стать готовым: иначе это «не запустился»
    await expect(status()).toContainText(/Счёт: готово|Calculation: done/);
    await page.waitForTimeout(300);
    process.kill(pid);
    try {
      await expect.poll(corePid, { timeout: 15_000 }).not.toBe(pid);
    } catch (error) {
      // Сбой видели один раз и не объяснили (R-4.3c-14): что было с процессом
      const cores = await program.evaluate(({ app: a }) =>
        a.getAppMetrics().filter((m) => m.name === 'tay4-core').map(({ pid: id, creationTime }) => ({ id, creationTime })),
      );
      const alive = (() => {
        try {
          return process.kill(pid, 0);
        } catch {
          return false;
        }
      })();
      const facts = { round: i, killed: pid, alive, now: Date.now(), cores };
      throw new Error(`${JSON.stringify(facts)}\n${journal()}`, { cause: error });
    }
  }
  await expect(status()).toContainText(/Расчёты остановлены|Calculations stopped/);
  expect(await corePid()).toBe(0);
  // Правка при выключенных расчётах: новый запрос получает отказ, до ядра он не доходит
  const k = input(page, FIRST);
  await k.fill('7');
  await k.press('Enter');
  await expect(part(page, 'tab')).toContainText(/Перезапустить расчёт|Restart/);
  await page.evaluate(() =>
    (window as unknown as { tay4: { send(c: unknown): Promise<unknown> } }).tay4.send({
      t: 'shell.restartCore',
    }),
  );
  await expect(status()).toContainText(/Счёт: готово|Calculation: done/);
  // Сообщение о выключенных расчётах снято, вкладка спросила новое ядро сама
  await expect(part(page, 'tab')).toContainText(REFUSED);
  await expect(part(page, 'tab')).not.toContainText(/Перезапустить расчёт|Restart/);
});

test('окно упало: открывается заново с тем же вариантом', async () => {
  const k = input(page, FIRST);
  await k.fill('4');
  await k.press('Enter');
  await expect(k).toHaveValue('4');
  // Окно падает посреди жеста: отпустить ползунок будет некому
  type Tay4 = { tay4: { send(c: unknown): Promise<unknown>; hello(): Promise<{ snapshot: { sliding: unknown } }> } };
  await page.evaluate(() =>
    (window as unknown as Tay4).tay4.send({
      t: 'slider.start', gesture: 1, target: { by: 'letter', letter: 'A' },
    }),
  );
  const sliding = () => page.evaluate(async () => (await (window as unknown as Tay4).tay4.hello()).snapshot.sliding);
  expect(await sliding()).not.toBeNull();
  const next = program.waitForEvent('window');
  await program.evaluate(({ webContents }) => {
    webContents.getAllWebContents()[0]?.forcefullyCrashRenderer();
  });
  page = await next;
  await expect(input(page, FIRST)).toHaveValue('4');
  await expect(part(page, 'notices')).toContainText(/Окно восстановлено|Window restored/);
  expect(await sliding()).toBeNull();
});

test('два сеанса независимы', async () => {
  const next = program.waitForEvent('window');
  await page.evaluate(() =>
    (window as unknown as { tay4: { send(c: unknown): Promise<unknown> } }).tay4.send({ t: 'shell.window' }),
  );
  const other = await next;
  const field = (p: Page) => input(p, FIRST);
  await field(page).fill('5');
  await field(page).press('Enter');
  await expect(field(page)).toHaveValue('5');
  await expect(field(other)).toHaveValue('');
});

// -------------------------------------------------------------------- файлы

/** Системный диалог на экран не выходит: вместо него — готовый ответ. */
const pick = (kind: 'open' | 'save', path: string) =>
  program.evaluate(
    ({ dialog }, answer) => {
      const { kind: which, path: chosen } = answer;
      const reply = which === 'open' ? { canceled: false, filePaths: [chosen] } : { canceled: false, filePath: chosen };
      Object.assign(dialog, { [which === 'open' ? 'showOpenDialog' : 'showSaveDialog']: () => Promise.resolve(reply) });
    },
    { kind, path },
  );
/** Пример из `schemas/examples` в папке проверки. */
const example = (name: string, as: string): string => {
  const path = join(profile, as);
  cpSync(join(app, '../schemas/examples', name), path);
  return path;
};
const openFile = async (path: string) => {
  await pick('open', path);
  await page.keyboard.press('Control+O');
};
const tab = () => part(page, 'tab');
const letterA = () => input(page, 'letter.A');
/** Строки таблицы: нулевая — заголовок. */
const rows = () => area(page, 'table').getByRole('row');
const dialog = () => page.getByRole('dialog');

test('UC-03: открыть, найти Kкр по Раусу и Гурвицу, сохранить, открыть снова', async () => {
  const path = example('uc-03a.json', 'ЛР 3, схема А.json');
  await openFile(path);
  await expect(status()).toContainText('ЛР 3, схема А.json');
  await page.keyboard.press('Control+Digit3');
  await expect(tab()).toHaveAttribute('data-status', 'ready');
  const to = input(page, 'routhA.to');
  await to.fill('12');
  await to.press('Enter');
  await expect(rows()).toHaveCount(14);
  // Kкр = 10,1849: устойчива при A = 10, два правых корня при A = 11
  await expect(rows().nth(11).getByRole('cell').nth(1)).toHaveText('0');
  await expect(rows().nth(12).getByRole('cell').nth(1)).toHaveText('2');
  await rows().nth(12).getByRole('button').click();
  await expect(letterA()).toHaveValue('11');
  await expect(status()).toContainText(/неустойчива, 2 корня справа|unstable, 2 roots/);
  await tab().getByRole('tab').nth(1).click();
  await expect(rows()).toHaveCount(4);
  const last = rows().nth(3).getByRole('cell').nth(1);
  await expect(last).toHaveText(/^\u2212/);
  for (const [a, sign] of [['10,1848', /^\d/], ['10,1849', /^\u2212/]] as const) {
    await letterA().fill(a);
    await letterA().press('Enter');
    await expect(last).toHaveText(sign);
  }
  // Автозапись: в файле — последнее значение, файл — один
  await expect.poll(() => readFileSync(path, 'utf8')).toContain('"A": "10.1849"');
  const copy = join(profile, 'Kкр.json');
  await pick('save', copy);
  await page.keyboard.press('Control+Shift+S');
  await expect(status()).toContainText('Kкр.json');
  expect(readFileSync(copy, 'utf8')).toBe(readFileSync(path, 'utf8'));
  await close();
  program = await launch();
  page = await program.firstWindow();
  await expect(part(page, 'window')).toBeAttached();
  await openFile(copy);
  await expect(letterA()).toHaveValue(/^10[,.]1849$/);
  await expect(status()).toContainText(/неустойчива|unstable/);
  expect(readdirSync(profile).filter((name) => /\.(tmp|bak)/.test(name))).toEqual([]);
  expect(errors).toEqual([]);
  // В журнале — вид операции и код, а не имя файла
  await expect.poll(journal).toMatch(/"e":"file","action":"write","code":"ok"/);
  expect(journal()).not.toContain('Kкр');
});

// ------------------------------------------------- UC-01…UC-04 на настоящем ядре

/** Число на экране: знак десятичной дроби — любой из двух, минус — U+2212. */
const shown = (text: string) =>
  new RegExp(text.replace('-', '\u2212').replaceAll('.', '[,.]').replaceAll('*', '\\d*'));
const view = async (name: RegExp) => {
  await tab().getByRole('tab', { name }).click();
  await expect(tab()).toHaveAttribute('data-status', 'ready');
};
const type = async (id: string, text: string) => {
  await input(page, id).fill(text);
  await input(page, id).press('Enter');
};
const setA = async (text: string) => {
  await type('letter.A', text);
  await expect(tab()).toContainText(shown(`A = ${text.replace(/0+$/, '').replace(/\.$/, '')}`));
  await expect(tab()).toHaveAttribute('data-status', 'ready');
};
/** Снимки сеанса, как их видит окно. */
const pins = () =>
  page.evaluate(async () => {
    type Tay4 = { tay4: { hello(): Promise<{ snapshot: { pins: { id: string; variant: { letters: { A?: string } } }[] } }> } };
    return (await (window as unknown as Tay4).tay4.hello()).snapshot.pins;
  });
/** Команда сеанса мимо формы: то же, что шлёт форма. */
const send = (command: object) =>
  page.evaluate((c) => (window as unknown as { tay4: { send(c: unknown): Promise<unknown> } }).tay4.send(c), command);
const NYQUIST = /Найквист|Nyquist/;
const BODE = /ЛАЧХ|Bode/;
const MAGNITUDE = /АЧХ$|^Magnitude/;
const TABLE = /Таблица частот|Frequency table/i;
/** Показатель кривой: нулевая — текущая. */
const quality = (id: string, curve = 0) => indicator(page, id).nth(curve);
const openExample = async (name: string) => {
  await openFile(example(name, name));
  await expect(status()).toContainText(name);
  await page.keyboard.press('Control+Digit4');
};
const markAt = async (omega: string) => {
  await type('marks.from', omega);
  await type('marks.to', omega);
  await type('marks.step', '1');
  await expect(tab()).toHaveAttribute('data-status', 'ready');
};

test('UC-01: ЛАЧХ, таблица частот, АЧХ звена и отметка на АФХ', async () => {
  await openExample('uc-01.json');
  await view(BODE);
  await expect(quality('gainCrossover')).toContainText(shown('0.98544'));
  await expect(quality('phaseMargin')).toContainText(shown('24.8'));
  await expect(quality('phaseCrossover')).toContainText(/не доходит до −180|never reaches|does not reach/);
  // Щелчок по показателю ставит курсор на срез: ω, L и φ читаются с кривой
  await quality('gainCrossover').getByRole('button').dispatchEvent('click');
  await expect(part(page, 'cursor')).toContainText(shown('ω = 0.985437'));
  await view(TABLE);
  await expect(rows()).toHaveCount(2);
  await expect(rows().nth(1)).toContainText(shown('0.98544'));
  await expect(rows().nth(1)).toContainText(shown('-155.24'));
  await view(NYQUIST);
  await markAt('0.5554');
  // Само звено: H = 0
  await area(page, 'scheme').focus();
  await send({ t: 'edit.param', position: 'H', type: 1, index: 0, text: '0' });
  await view(MAGNITUDE);
  await expect(quality('resonanceFrequency')).toContainText(shown('0.54943'));
  await expect(quality('peakModulus')).toContainText(shown('4.1378'));
  await expect(quality('resonancePeak')).toContainText(shown('2.0689'));
  expect(errors).toEqual([]);
});

/** Пункт меню: на macOS его рисует система, а не окно. */
const menu = async (section: RegExp, item: RegExp) => {
  if (process.platform !== 'darwin' && process.env.TAY4_MAC !== '1') {
    await page.getByRole('menuitem', { name: section }).click();
    await page.getByRole('menuitem', { name: item }).click();
    return;
  }
  const pressed = await program.evaluate(
    ({ Menu }, [title, label]) => {
      const own = Menu.getApplicationMenu()?.items.find((i) => new RegExp(title).test(i.label));
      const found = own?.submenu?.items.find((i) => new RegExp(label).test(i.label));
      found?.click();
      return found?.enabled;
    },
    [section.source, item.source] as const,
  );
  expect(pressed).toBe(true);
};

test('UC-02: семейства по ξ — закреплением и одной командой', async () => {
  await openExample('uc-02.json');
  await view(MAGNITUDE);
  const table = [
    ['0.2', '0.79931', '2.5516'],
    ['0.35', '0.72409', '1.525'],
    ['0.55', '0.52374', '1.0885'],
    ['0.8', null, '1'],
  ] as const;
  for (const [n, [xi, resonance, m]] of table.entries()) {
    await setA(xi);
    await expect(quality('resonancePeak')).toHaveText(shown(`^${m}$`));
    await expect(quality('resonanceFrequency')).toContainText(
      resonance ? shown(resonance) : /Резонанса нет|No resonance/i,
    );
    if (n < 3) await page.keyboard.press('Control+Shift+KeyP');
  }
  // Четыре кривые: текущая и три закреплённые, у каждой — свои показатели
  await expect(indicator(page, 'resonancePeak')).toHaveCount(4);
  await expect(quality('resonancePeak', 1)).toHaveText(shown('^2.5516$'));
  // H = 1: ЛАЧХ тех же ξ
  await send({ t: 'edit.param', position: 'H', type: 1, index: 0, text: '1' });
  await view(BODE);
  for (const [xi, cut, margin] of [
    ['0.2', '1.8822', '12.4'],
    ['0.35', '1.8453', '21.7'],
    ['0.55', '1.7664', '33.7'],
    ['0.8', '1.6263', '48.0'],
  ] as const) {
    await setA(xi);
    await expect(quality('gainCrossover')).toContainText(shown(cut));
    await expect(quality('phaseMargin')).toContainText(shown(margin));
  }
  // То же одной командой: от 0,2 до 0,8 через 0,2
  await menu(/Исследование|Study/, /Семейство по A|Sweep A/);
  for (const [id, text] of [['from', '0.2'], ['to', '0.8'], ['step', '0.2']] as const) {
    await dialog().locator(`[data-field="${id}"]`).getByRole('textbox').fill(text);
    await dialog().locator(`[data-field="${id}"]`).getByRole('textbox').press('Tab');
  }
  await dialog().getByRole('button', { name: /^(ОК|OK)$/ }).click();
  await expect(dialog()).toHaveCount(0);
  await expect(indicator(page, 'gainCrossover')).toHaveCount(4);
  await expect(letterA()).toHaveValue(/^0[,.]8$/);
  expect(errors).toEqual([]);
});

test('UC-03: Kкр по АФХ и по годографу, схемы А и Б', async () => {
  for (const [name, omega, re, gain] of [
    ['uc-03a.json', '2.6801', '-0.09818', 10.1849],
    ['uc-03b.json', '1.9241', '-0.2455', 4.0726],
  ] as const) {
    await openExample(name);
    await view(NYQUIST);
    await markAt(omega);
    await expect(quality('phaseCrossover')).toContainText(shown(omega));
    await quality('phaseCrossover').getByRole('button').dispatchEvent('click');
    const cursor = part(page, 'cursor');
    await expect(cursor).toContainText(shown(`Re = ${re}`));
    const found = /Re = \u2212(\d+[,.]\d+)/.exec(await cursor.innerText())?.[1]?.replace(',', '.');
    expect(1 / Number(found)).toBeCloseTo(gain, 2);
    await page.keyboard.press('Control+Digit2');
    await view(/годограф|locus/i);
    // Kкр и ω — в панели, событие — словами над графиком
    await type('locusA.to', '12');
    await expect(quality('criticalA')).toContainText(shown(String(Number(gain.toPrecision(5)))));
    await expect(quality('criticalFrequency')).toContainText(shown(omega));
    await expect(tab()).toContainText(/дальше система неустойчива|unstable beyond it/);
    // На границе устойчивости вещественная часть меняет знак
    await view(/Таблица корней|Root table/i);
    for (const [a, sign] of [[gain - 0.001, /\u2212\d/], [gain + 0.001, /^\d/]] as const) {
      await setA(a.toFixed(4));
      // Строки: заголовок, «Знаменатель», корни по убыванию Re
      await expect(rows().nth(2).getByRole('cell').nth(2)).toHaveText(sign);
      await expect(rows().nth(2).getByRole('cell').nth(3)).toHaveText(shown(`^-?${omega.slice(0, 4)}`));
    }
  }
  expect(errors).toEqual([]);
});

test('UC-04: запасы по запаздыванию, закреплённые кривые, Паде в совместимости', async () => {
  await openExample('uc-04.json');
  await view(NYQUIST);
  await type('marks.from', '0.27857');
  await type('marks.to', '1.6714');
  await type('marks.step', '0.27857');
  const margins = [['0', '34.7'], ['0.1755', '17.9'], ['0.3510', '1.1'], ['0.5265', '-15.7'], ['0.7020', '-32.5']] as const;
  for (const [n, [tau, margin]] of margins.entries()) {
    if (n > 0) await page.keyboard.press('Control+Shift+KeyP');
    await setA(tau);
    await expect(quality('phaseMargin')).toContainText(shown(`^${margin}`));
    await expect(quality('gainCrossover')).toContainText(shown('1.6714'));
  }
  await expect(indicator(page, 'phaseMargin')).toHaveCount(5);
  await expect(tab()).not.toContainText(/Паде|Pad/);
  await setA('0');
  await view(TABLE);
  await expect(rows()).toHaveCount(3);
  await expect(rows().nth(1)).toContainText(shown('-145.31'));
  await expect(rows().nth(2)).toContainText(shown('2.6801'));
  await expect(rows().nth(2)).toContainText(shown('-7.9588'));
  // γ по Паде 2 — 1,0805815°, по Паде 4 — 1,0751648°
  for (const [pade, phase] of [[2, '-178.91942'], [4, '-178.92484']] as const) {
    await send({ t: 'params.set', patch: { mode: 'compat11', pade, digits: 8 } });
    await setA('0.351');
    await expect(rows().nth(1)).toContainText(shown(phase));
    await expect(tab()).toContainText(new RegExp(`(Паде|Pad).*${pade}`));
  }
  expect(errors).toEqual([]);
});

/** Окно процесса, с. */
const setWindow = async (to: string) => {
  await type('timeTo', to);
  await expect(input(page, 'timeTo')).toHaveValue(to);
  await expect(tab()).toHaveAttribute('data-status', 'ready');
};
const setWindow07 = async () => {
  await page.keyboard.press('Control+Digit5');
  await setWindow('50');
};
/** Дойти курсором стрелками до узла с такой амплитудой. */
const reach = async (cursor: Locator, a: number) => {
  const now = async () =>
    Number((/a = (\S+)/.exec((await cursor.textContent()) ?? '')?.[1] ?? 'NaN').replace(',', '.'));
  await area(page, 'plot').focus();
  await page.keyboard.press('ArrowRight');
  for (let i = 0; i < 1500; i += 1) {
    const at = await now();
    if (Math.abs(at - a) < 1e-6) return;
    const far = Math.abs(at - a) > 0.05;
    await page.keyboard.press(`${far ? 'Shift+' : ''}${at < a || Number.isNaN(at) ? 'ArrowRight' : 'ArrowLeft'}`);
  }
  throw new Error(`до a = ${a} не дойти: ${await now()}`);
};
/** Команда из меню: окна у неё нет, а клавиша есть. */
const continued = () => page.keyboard.press('Shift+F9');
/** Число клетки: `4,451` — 4.451. */
const numberOf = async (id: string) =>
  Number(((await quality(id).textContent()) ?? '').replace(',', '.').replace('\u2212', '-').replace(/[^\d.eE-].*$/s, ''));

test('снимок — вариант: закреплён в «Найквисте», виден в «Процессе», возвращается одной правкой', async () => {
  await openExample('uc-04.json');
  await view(NYQUIST);
  await setA('0.1755');
  await page.keyboard.press('Control+Shift+KeyP');
  await setA('0.702');
  await expect(quality('phaseMargin', 1)).toContainText(shown('17.9'));
  await page.keyboard.press('Control+Digit5');
  await expect(tab()).toHaveAttribute('data-status', 'ready');
  // Неустойчивый — текущий, а у снимка показатели есть
  await expect(quality('overshoot', 0)).toContainText(/неустойчива|unstable/i);
  await expect(quality('overshoot', 1)).toContainText('%');
  const [pin] = await pins();
  expect(pin?.variant.letters.A).toBe('0.1755');
  await send({ t: 'pins.restore', id: pin?.id, resume: null });
  await expect(letterA()).toHaveValue(/0[.,]1755/);
  await expect(quality('overshoot', 0)).toContainText('%');
  await page.keyboard.press('Control+KeyZ');
  await expect(letterA()).toHaveValue(/0[.,]702/);
  expect(await pins()).toHaveLength(1);
  // Негодную команду сеанс не принимает
  expect(await send({ t: 'pins.remove', id: 7 })).toMatchObject({ ok: false });
  expect(errors).toEqual([]);
  // Окно упало — снимок у сеанса, и новое окно считает его само
  const next = program.waitForEvent('window');
  await program.evaluate(({ webContents }) => {
    webContents.getAllWebContents()[0]?.forcefullyCrashRenderer();
  });
  page = await next;
  await expect(tab()).toHaveAttribute('data-status', 'ready');
  await page.keyboard.press('Control+Digit5');
  await expect(quality('overshoot', 1)).toContainText('%');
});

test('вывод: рисунок трёх форматов, кривые и картинка в буфер', async () => {
  await openExample('uc-04.json');
  await view(NYQUIST);
  await setA('0.1755');
  await page.keyboard.press('Control+Shift+KeyP');
  await setA('0.702');
  await view(BODE);
  // Снимок считается после текущей: до того вывод отвечает «кривые ещё не посчитаны»
  await expect(page.getByRole('button', { name: /^(Рисунок|Picture)$/ })).toBeEnabled();
  const notices = part(page, 'notices');
  // F7 и Shift+F7: формат выбирает расширение в диалоге
  for (const [key, name, head] of [
    ['F7', 'рис 1.png', '\u0089PNG'],
    ['Shift+F7', 'рис 1.svg', '<svg'],
    ['F7', 'рис 1.pdf', '%PDF'],
  ] as const) {
    const path = join(profile, name);
    await pick('save', path);
    await page.keyboard.press(key);
    // «Записываю рис 1.png…» — ещё не итог
    await expect(notices).toContainText(new RegExp(`(Файл|File) ${name}`));
    expect(readFileSync(path).subarray(0, 4).toString('latin1')).toBe(head);
  }
  await expect(notices).toContainText(/Рисунок записан|Picture saved/);
  await expect(notices).not.toContainText(/Записываю|Saving/);
  const svg = readFileSync(join(profile, 'рис 1.svg'), 'utf8');
  // Две серии по две кривые; числа — на языке окна
  expect(svg.match(/class="curve"/g)).toHaveLength(4);
  expect(svg).toMatch(shown('ω = 1.6714'));
  // Замена: тот же файл ещё раз, рядом ничего не остаётся
  writeFileSync(join(profile, 'рис 1.svg'), 'прежний');
  await pick('save', join(profile, 'рис 1.svg'));
  await page.keyboard.press('F7');
  await expect.poll(() => readFileSync(join(profile, 'рис 1.svg'), 'utf8') === svg).toBe(true);
  expect(readdirSync(profile).filter((name) => name.endsWith('.tmp'))).toEqual([]);

  const csv = join(profile, 'кривые.csv');
  await pick('save', csv);
  await page.getByRole('menuitem', { name: /^(Файл|File)$/ }).click();
  await page.getByRole('menuitem', { name: /CSV/ }).click();
  await expect(notices).toContainText(/(Файл|File) кривые\.csv/);
  const lines = () => readFileSync(csv, 'utf8').trimEnd().split('\n');
  // Знак — от региона системы, пока его не сменили (FR-OUT-020): у русского — запятая и «;»
  const russian = lines()[0]?.includes('серия');
  expect(lines()[0]).toMatch(russian ? /^\uFEFFсерия;кривая;параметр;x;y;/ : /^\uFEFFseries,curve,parameter,x,y,/);
  expect(lines()[1]).toMatch(russian ? /;\d+,\d+/ : /,\d+\.\d+/);
  expect(lines().length).toBeGreaterThan(500);
  // Обе серии: текущая и снимок
  expect(new Set(lines().slice(1).map((line) => line.split(russian ? ';' : ',')[0])).size).toBe(2);
  // Сменили командой меню — следующий файл уже с другим
  await page.getByRole('menuitem', { name: /^(Файл|File)$/ }).click();
  await page.getByRole('menuitemcheckbox', { name: russian ? /^Точка/ : /^Comma/ }).click();
  await page.getByRole('menuitem', { name: /^(Файл|File)$/ }).click();
  await page.getByRole('menuitem', { name: /CSV/ }).click();
  await expect.poll(() => lines()[0]).toMatch(russian ? /^\uFEFFсерия,кривая/ : /^\uFEFFseries;curve/);

  // Буфер обмена подставной: настоящий проверка не трогает
  await program.evaluate(({ clipboard }) => {
    const seen: number[][] = [];
    Object.assign(globalThis, { copied: seen });
    Object.assign(clipboard, {
      write: async ([item]: Electron.ClipboardItem[]) => {
        const blob = (await item?.getType('image/png')) as Blob;
        seen.push([...new Uint8Array(await blob.arrayBuffer())]);
      },
    });
  });
  await area(page, 'plot').focus();
  await page.keyboard.press('Control+C');
  await expect(notices).toContainText(/скопирована в буфер|copied to the clipboard/);
  const [png = []] = await program.evaluate(() => (globalThis as unknown as { copied: number[][] }).copied);
  // Та же картинка, что в файле
  expect(Buffer.compare(Buffer.from(png), readFileSync(join(profile, 'рис 1.png')))).toBe(0);
  expect(errors).toEqual([]);
});

/** Набрать числа подряд, не дожидаясь ни сеанса, ни счёта. `select` — выделять прежнее самому. */
const typeInRow = async (texts: readonly string[], select: boolean) => {
  await letterA().focus();
  await page.keyboard.press('ControlOrMeta+KeyA');
  for (const [i, text] of texts.entries()) {
    if (select && i > 0) await page.keyboard.press('ControlOrMeta+KeyA');
    await page.keyboard.type(text);
    await page.keyboard.press('Enter');
  }
};
const ROW = ['-1', '2', '4,0740', '1', '0,50'];

test('числа подряд без пауз: приняты все, отмена возвращает их по одному', async () => {
  await openExample('uc-04.json');
  await expect(tab()).toHaveAttribute('data-status', 'ready');
  await typeInRow(ROW, true);
  await expect(letterA()).toHaveValue(/^0[,.]5$/);
  await expect(letterA()).toBeFocused();
  // Из поля без черновика Ctrl+Z отменяет правку варианта
  for (const text of [/^1$/, /^4[,.]074$/, /^2$/, /^\u22121$/, /^0[,.]1755$/]) {
    await page.keyboard.press('Control+KeyZ');
    await expect(letterA()).toHaveValue(text);
  }
  // И так же подряд, без ожидания
  await typeInRow(ROW, true);
  for (let i = 0; i < 3; i += 1) await page.keyboard.press('Control+KeyZ');
  await expect(letterA()).toHaveValue(/^2$/);
  await expect(tab()).toHaveAttribute('data-status', 'ready');
  expect(errors).toEqual([]);
});

// R-ui1-17: поле теряло выделение, когда приходил ответ сеанса
test('числа подряд, не выделяя прежнее: после Enter поле выделено само', async () => {
  await openExample('uc-04.json');
  await expect(tab()).toHaveAttribute('data-status', 'ready');
  await typeInRow(ROW, false);
  await expect(letterA()).toHaveValue(/^0[,.]5$/);
  for (const text of [/^1$/, /^4[,.]074$/, /^2$/, /^\u22121$/]) {
    await page.keyboard.press('Control+KeyZ');
    await expect(letterA()).toHaveValue(text);
  }
});

test('раскладка — в настройках программы: переживает запуск, а испорченный файл запуску не мешает', async () => {
  const restart = async () => {
    await close();
    await again();
  };
  const own = { leftColumn: 'icons', rightColumn: 'closed', rightWidth: 400 };
  expect(await settingsNow()).toMatchObject({ leftColumn: 'full', rightColumn: 'open', rightWidth: 0 });
  // Негодное до сеанса не доходит
  for (const patch of [{ rightWidth: 10 }, { leftColumn: 'overlay' }, { presentation: true }]) {
    expect(await send({ t: 'settings.set', patch })).toMatchObject({ ok: false });
  }
  // Сразу за сменой — выход: запись он дожидается
  expect(await send({ t: 'settings.set', patch: own })).toMatchObject({ ok: true });
  await restart();
  expect(await settingsNow()).toMatchObject(own);
  const file = join(profile, 'settings.json');
  expect(JSON.parse(readFileSync(file, 'utf8'))).toMatchObject({ version: 1, ...own });
  writeFileSync(file, '{"leftColumn": "ico');
  await restart();
  expect(await settingsNow()).toMatchObject({ leftColumn: 'full', rightColumn: 'open' });
  expect(existsSync(`${file}.bad`)).toBe(true);
  expect(errors).toEqual([]);
});

/** Настройки, какими их видит окно. */
const settingsNow = () =>
  page.evaluate(async () => {
    type Tay4 = { tay4: { hello(): Promise<{ snapshot: { settings: Record<string, unknown> } }> } };
    return (await (window as unknown as Tay4).tay4.hello()).snapshot.settings;
  });
/** Перезапустить с кодом, который выполнится раньше программы. */
const relaunch = async (code: string) => {
  await close();
  const preload = join(profile, 'preload.cjs');
  // Число потоков читается при первом обращении к диску, а этот код раньше `main.ts`, где
  // оно задано: на Linux четыре «молчащих» вызова занимали все потоки, и окна не было
  writeFileSync(preload, `process.env.UV_THREADPOOL_SIZE ??= '16';\n${code}`);
  const from = Date.now();
  program = await launch({}, preload);
  page = await program.firstWindow();
  await expect(part(page, 'window')).toBeAttached();
  return Date.now() - from;
};

test('диск настроек молчит с запуска: окно открывается, программа закрывается, файл цел', async () => {
  const file = join(profile, 'settings.json');
  writeFileSync(file, '{"theme":"dark"}');
  const took = await relaunch(`(${mute.toString()})(null, ${JSON.stringify({ mark: 'settings.json', folder: profile })})`);
  // Молчащий диск признают таким через 10 с: окно его не ждало
  expect(took).toBeLessThan(9000);
  expect(await settingsNow()).toMatchObject({ theme: 'system' });
  await expect(status()).toContainText(/Счёт: готово|Calculation: done/);
  expect(await send({ t: 'settings.set', patch: { grid: false } })).toMatchObject({ ok: true });
  await expect(part(page, 'notices')).toContainText(/Настройки не сохранены|Settings/, { timeout: 30_000 });
  await quits();
  expect(readFileSync(file, 'utf8')).toBe('{"theme":"dark"}');
  expect(journal()).toContain('"e":"quit"');
  // Диск ожил: настройки на месте
  await again();
  expect(await settingsNow()).toMatchObject({ theme: 'dark', grid: true });
});

test('диск настроек замолчал при записи: выход его не ждёт', async () => {
  await expect.poll(journal).toContain('"e":"window"');
  await silence('settings.json');
  expect(await send({ t: 'settings.set', patch: { grid: false } })).toMatchObject({ ok: true });
  await quits();
  expect(existsSync(join(profile, 'settings.json'))).toBe(false);
  await again();
});

test('диск настроек ответил через три секунды: прочитанное применяется, сменённое остаётся', async () => {
  writeFileSync(join(profile, 'settings.json'), '{"theme":"dark","grid":true,"thickLines":true}');
  await relaunch(`
    const files = require('node:fs/promises');
    const { open } = files;
    const ready = new Promise((done) => setTimeout(done, 3000));
    files.open = (path, ...rest) => (String(path).includes('settings.json') ? ready : Promise.resolve()).then(() => open(path, ...rest));
    require('node:module').syncBuiltinESMExports();`);
  expect(await settingsNow()).toMatchObject({ theme: 'system' });
  await send({ t: 'settings.set', patch: { grid: false } });
  await expect.poll(settingsNow).toMatchObject({ theme: 'dark', thickLines: true, grid: false });
  await expect
    .poll(() => JSON.parse(readFileSync(join(profile, 'settings.json'), 'utf8')) as object)
    .toEqual({ version: 1, theme: 'dark', grid: false, thickLines: true });
  expect(errors).toEqual([]);
});

test('системное меню macOS: из реестра окна, пункт исполняет окно', async () => {
  // На Windows и Linux меню рисует окно, системе его не отдают
  if (process.platform !== 'darwin') {
    expect(await send({ t: 'shell.menu', sections: [] })).toMatchObject({ ok: false });
    await close();
    program = await launch({ TAY4_MAC: '1' });
    page = await program.firstWindow();
    await expect(part(page, 'window')).toBeAttached();
  }
  await expect(area(page, 'menu')).toHaveCount(0);
  const titles = () => program.evaluate(({ Menu }) => Menu.getApplicationMenu()?.items.map((i) => i.label) ?? []);
  await expect.poll(async () => (await titles()).length).toBe(9);
  /** Нажать пункт раздела по началу подписи. */
  const click = (section: number, label: string) =>
    program.evaluate(
      ({ Menu }, [n, text]) => {
        const item = Menu.getApplicationMenu()?.items[n]?.submenu?.items.find((i) => i.label.startsWith(text));
        item?.click();
        return item ? { enabled: item.enabled, accelerator: item.accelerator, checked: item.checked } : null;
      },
      [section, label] as const,
    );
  const roots = /^ru/.test((await page.locator('html').getAttribute('lang')) ?? '') ? 'Вкладка «Корни»' : '“Roots” tab';
  expect(await click(4, roots)).toMatchObject({ enabled: true, accelerator: 'Cmd+2' });
  await expect(page.locator('[data-tab="roots"]')).toHaveAttribute('aria-selected', 'true');
  // В недописанном поле «Отменить» и «Вернуть» — о тексте, а не о варианте (R-6.0c-4)
  const [undo, redo] = roots.startsWith('В') ? ['Отменить', 'Вернуть'] : ['Undo', 'Redo'];
  await send({ t: 'edit.param', position: 'R', type: 1, index: 0, text: '7' });
  await send({ t: 'edit.param', position: 'R', type: 1, index: 0, text: '8' });
  await send({ t: 'history.undo' });
  const k = input(page, FIRST);
  await k.focus();
  await page.keyboard.type('5');
  await expect(k).toHaveAttribute('data-draft', 'true');
  const valueOfR = () =>
    page.evaluate(async () => {
      type Tay4 = { tay4: { hello(): Promise<{ snapshot: { variant: { elements: { position: string; params: string[] }[] } } }> } };
      return (await (window as unknown as Tay4).tay4.hello()).snapshot.variant.elements.find((e) => e.position === 'R')?.params[0];
    });
  expect(await click(2, redo)).toMatchObject({ enabled: true });
  await expect(k).toHaveValue('5');
  expect(await click(2, undo)).toMatchObject({ enabled: true });
  await expect(k).toHaveValue('');
  expect(await click(2, redo)).toMatchObject({ enabled: true });
  await expect(k).toHaveValue('5');
  expect(await valueOfR()).toBe('7');
  expect(errors).toEqual([]);
});

test('UC-05: σ, tр, ε, M, η и μ при семи K; полоса ±2 % и обратно', async () => {
  await openExample('uc-05.json');
  // K = 0,1…0,4 Kкр без округления: последняя цифра таблицы сценария зависит от него
  const table = [
    ['1.0184895', '0.50458', '49.5', '10.1', '4.1156', '1.04', '0.78707', '1.4405'],
    ['1.5277343', '0.60439', '39.6', '17.4', '3.788', '1.1631', '0.6959', '1.916'],
    ['2.0369790', '0.67073', '32.9', '24.2', '4.9975', '1.3248', '0.62073', '2.401'],
    ['2.5462238', '0.71801', '28.2', '30.5', '4.8709', '1.5164', '0.5559', '2.918'],
    ['3.0554685', '0.75342', '24.7', '36.3', '6.0353', '1.7386', '0.4984', '3.484'],
    ['3.5647133', '0.78093', '21.9', '41.6', '5.9511', '1.996', '0.4465', '4.118'],
    ['4.0739580', '0.80292', '19.7', '46.5', '7.1383', '2.296', '0.3989', '4.840'],
  ] as const;
  for (const [k, steady, error, sigma, settling, m, eta, mu] of table) {
    await page.keyboard.press('Control+Digit5');
    if (k === table[0][0]) await setWindow('40');
    await setA(k);
    await expect(quality('overshoot')).toContainText(shown(`^${sigma}\u00a0%`));
    await expect(quality('steadyState')).toContainText(shown(steady));
    await expect(quality('steadyError')).toContainText(shown(`^${error}\u00a0%`));
    await expect(quality('settlingTime')).toContainText(shown(settling));
    await expect(quality('settlingTime')).toHaveAttribute('title', /точный предел|exact limit/);
    await page.keyboard.press('Control+Digit4');
    await view(MAGNITUDE);
    await expect(quality('resonancePeak')).toContainText(shown(m));
    await page.keyboard.press('Control+Digit2');
    await view(/Таблица корней|Root table/i);
    await expect(quality('stabilityDegree')).toContainText(shown(eta));
    await expect(quality('oscillationIndex')).toContainText(shown(mu));
  }
  // Выбранный K = 2,0370: h_max = 0,83308 при 2,4114 с. Хватает и окна 10 с
  await page.keyboard.press('Control+Digit5');
  await setA('2.0370');
  await setWindow('10');
  await expect(quality('maximum')).toContainText(shown('0.83309|0.83308'));
  await expect(quality('peakTime')).toContainText(shown('2.4114'));
  await expect(quality('settlingTime')).toContainText(shown('4.9975'));
  const five = await quality('settlingTime').textContent();
  await send({ t: 'params.set', patch: { band: 'two' } });
  await expect(quality('settlingTime')).not.toHaveText(five ?? '');
  await expect(quality('overshoot')).toContainText(shown('24.2'));
  await send({ t: 'params.set', patch: { band: 'five' } });
  await expect(quality('settlingTime')).toHaveText(five ?? '');
  expect(errors).toEqual([]);
});

test('UC-06: астатическая система рядом со статической', async () => {
  await openExample('uc-06.json');
  await setA('0.92058');
  await view(MAGNITUDE);
  await expect(quality('resonancePeak')).toContainText(shown('1.3248'));
  await expect(quality('resonanceFrequency')).toContainText(shown('0.82947'));
  await page.keyboard.press('Control+Digit2');
  await view(/Таблица корней|Root table/i);
  await expect(quality('stabilityDegree')).toContainText(shown('0.40771'));
  await expect(quality('oscillationIndex')).toContainText(shown('2.3011'));
  await view(/Корневой годограф$|^Root locus$/i);
  await expect(quality('criticalA')).toContainText(shown('4.0726'));
  await page.keyboard.press('Control+Digit5');
  await setWindow('40');
  await expect(quality('steadyState')).toHaveText('1');
  await expect(quality('steadyError')).toContainText(shown('^0\u00a0%'));
  await expect(quality('overshoot')).toContainText(shown('^24.1\u00a0%'));
  await expect(quality('maximum')).toContainText(shown('1.2414'));
  await expect(quality('peakTime')).toContainText(shown('3.6877|3.6876'));
  await expect(quality('settlingTime')).toContainText(shown('7.7038'));
  // Закрепить и сменить R на 1/(1,17p + 1): два процесса на одном рисунке
  await page.keyboard.press('Control+Shift+KeyP');
  await send({ t: 'edit.type', position: 'R', type: 10 });
  await send({ t: 'edit.param', position: 'R', type: 10, index: 0, text: '1.17' });
  await setA('2.0370');
  await expect(quality('overshoot')).toContainText(shown('^24.2\u00a0%'));
  await expect(quality('steadyError')).toContainText(shown('^32.9\u00a0%'));
  await expect(quality('settlingTime')).toContainText(shown('4.9975'));
  // Числа закреплённой — прежние, и предел у неё точный
  await expect(quality('overshoot', 1)).toContainText(shown('^24.1\u00a0%'));
  await expect(quality('steadyState', 1)).toHaveText('1');
  await expect(quality('settlingTime', 1)).toHaveAttribute('title', /точный предел|exact limit/);
  expect(errors).toEqual([]);
});

test('UC-07: автоколебания реле при шести τ; Esc, «Продолжить» и «Повторить»', async () => {
  await openExample('uc-07.json');
  await page.keyboard.press('Control+Digit5');
  await setWindow('50');
  // Амплитуда — по последнему периоду, частота — по нему же: 0,7 % и 0,2 % от цикла
  for (const [tau, amplitude, omega] of [
    ['1', 4.014, 1.1905],
    ['1.6', 4.468, 0.99908],
    ['2.15', 4.451, 0.9055],
    ['3', 4.151, 0.82061],
    ['4', 3.677, 0.76182],
  ] as const) {
    await setA(tau);
    await expect(quality('cycleAmplitude')).not.toHaveText('');
    expect(Math.abs((await numberOf('cycleAmplitude')) / amplitude - 1), tau).toBeLessThan(0.008);
    expect(Math.abs((await numberOf('cycleFrequency')) / omega - 1), tau).toBeLessThan(0.006);
    await expect(quality('settlingTime')).toContainText(/^Автоколебания|^Limit cycle/);
  }
  // Ниже области существования колебания затухают
  await setA('0.35');
  await expect(quality('cycleAmplitude')).toContainText(/колебаний в окне нет|no limit cycle/i);
  // Выше границы — ещё не установились: числа нет, сказано, на сколько меняется
  await setA('5.5');
  await expect(quality('cycleAmplitude')).toContainText(/ещё не установились.*−2[.,]\d %|not steady yet.*−2[.,]\d %/);
  await setA('2.15');
  const [a, w] = [await numberOf('cycleAmplitude'), await numberOf('cycleFrequency')];
  // Мелкий шаг — миллион узлов: счёт идёт секунды, и его видно
  await send({ t: 'params.set', patch: { step: '0.00002' } });
  await expect(tab()).toHaveAttribute('data-status', 'computing');
  await expect(tab()).toContainText(/%|из|of/);
  await area(page, 'plot').focus();
  await page.waitForTimeout(150);
  await page.keyboard.press('Escape');
  await expect(tab()).toHaveAttribute('data-status', 'partial');
  await expect(quality('cycleAmplitude')).toHaveCount(0);
  await expect(quality('overshoot')).toContainText(/прерван|interrupted/i);
  await continued();
  await expect(tab()).toHaveAttribute('data-status', 'ready', { timeout: 60_000 });
  const same = async (limit = 0.002) => {
    expect(Math.abs((await numberOf('cycleAmplitude')) / a - 1)).toBeLessThan(limit);
    expect(Math.abs((await numberOf('cycleFrequency')) / w - 1)).toBeLessThan(limit);
  };
  await same();
  await page.keyboard.press('F9');
  await expect(tab()).toHaveAttribute('data-status', 'computing');
  await expect(tab()).toHaveAttribute('data-status', 'ready', { timeout: 60_000 });
  await same();
  // Окно досчитано — «Продолжить» сдвигает его, «Повторить» возвращает к нулю
  await send({ t: 'params.set', patch: { step: '0.01' } });
  await expect(tab()).toHaveAttribute('data-status', 'ready');
  await continued();
  await expect(tab()).toHaveAttribute('data-status', 'ready');
  // Второе окно ближе к установившемуся циклу
  await same(0.008);
  await area(page, 'plot').focus();
  await page.keyboard.press('ArrowRight');
  // Курсор — на точке второго окна, 50…100 с
  await expect(part(page, 'cursor')).toContainText(/t = ([5-9]\d|100)([.,]\d+)?\s/);
  expect(errors).toEqual([]);
});

test('UC-08: гармоническая линеаризация, процесс рядом и область по τ', async () => {
  await openExample('uc-07.json');
  await setWindow07();
  await setA('2.15');
  await page.keyboard.press('Control+Digit7');
  // N(a): курсор по узлам доходит до a = 3 и показывает N(3)
  await view(/Описывающая функция|Describing function/i);
  await expect(quality('gainPeak')).toContainText(shown('0.74272'));
  await expect(quality('gainPeakAmplitude')).toContainText(shown('2.5456'));
  const cursor = part(page, 'cursor');
  for (const [a, n] of [
    ['3', '0.713014'],
    ['4.425', '0.551998'],
  ] as const) {
    await reach(cursor, Number(a));
    await expect(cursor).toContainText(shown(`a = ${a}\\D`));
    const [, seen = ''] = /N = (\S+)/.exec((await cursor.textContent()) ?? '') ?? [];
    expect(Math.abs(Number(seen.replace(',', '.')) - Number(n)), a).toBeLessThan(6e-5);
  }
  // Два решения: сначала меньшая частота, это неустойчивое
  await view(/Гармоническая линеаризация|Harmonic linearization/i);
  for (const [row, a, omega] of [
    [0, '1.9703', '0.90794'],
    [1, '4.4252', '0.90802'],
  ] as const) {
    await expect(quality('cycleInput', row)).toContainText(shown(`^${a}`));
    await expect(quality('cycleFrequency', row)).toContainText(shown(`^${omega}`));
  }
  await expect(area(page, 'indicators')).toContainText(/неустойчивое|unstable/);
  // Процесс — рядом и в пределах процента
  const text = (await quality('cycleAmplitude', 2).textContent()) ?? '';
  expect(Math.abs(Number(text.replace(',', '.')) / 4.4252 - 1)).toBeLessThan(0.01);
  await expect(tab()).toContainText(/Метод против процесса|Method against process/);
  // Область существования по τ
  await tab().getByRole('tab', { name: /Область автоколебаний|Limit cycle region/ }).click();
  await send({ t: 'params.set', patch: { cycleBy: 'A', cycleFrom: '0.01', cycleTo: '10' } });
  await page.keyboard.press('F9');
  await expect(tab()).toHaveAttribute('data-status', 'ready');
  for (const border of ['0.5838', '5.6526', '0.58368', '5.6538']) {
    await expect(rows().filter({ hasText: /граница|border/ }).filter({ hasText: shown(border) })).not.toHaveCount(0);
  }
  expect(errors).toEqual([]);
});

test('UC-09: непрерывный аналог дискретного ПИ', async () => {
  await openExample('uc-09.json');
  await view(MAGNITUDE);
  await expect(quality('resonancePeak')).toContainText(shown('1.0235'));
  await expect(quality('resonanceFrequency')).toContainText(shown('0.37374'));
  await page.keyboard.press('Control+Digit2');
  await view(/Таблица корней|Root table/i);
  await expect(quality('stabilityDegree')).toContainText(shown('0.52075'));
  await expect(quality('oscillationIndex')).toContainText(shown('1.227'));
  await page.keyboard.press('Control+Digit5');
  // Опора — точный предел: на 10 с числа те же, что на 40 с
  for (const to of ['40', '10']) {
    await setWindow(to);
    await expect(quality('overshoot')).toContainText(shown('^8.1\u00a0%'));
    await expect(quality('maximum')).toContainText(shown('1.0809'));
    await expect(quality('peakTime')).toContainText(shown('5.1672'));
    await expect(quality('settlingTime')).toContainText(shown('6.552'));
    await expect(quality('steadyState')).toHaveText('1');
  }
  expect(errors).toEqual([]);
});

test('поиск минимума: окно отвечает, Esc сразу, итог один, «Принять» отменяется', async () => {
  const slack = process.env.CI ? 5 : 1;
  await openExample('uc-05.json');
  // Две буквы: K и постоянная времени
  await send({ t: 'edit.param', position: 'W', type: 5, index: 2, text: 'B' });
  await send({ t: 'letters.set', letter: 'B', text: '0.73' });
  await page.keyboard.press('Control+Digit6');
  const minimum = (step: string) =>
    send({
      t: 'params.set',
      patch: { minimumA: { from: '1', to: '3', step }, minimumB: { from: '0.3', to: '2.3', step } },
    });
  const probe = (on: boolean) =>
    page.evaluate((start) => {
      const w = window as unknown as { probe?: { worst: number; last: number; on: boolean } };
      if (!start) {
        if (w.probe) w.probe.on = false;
        return w.probe?.worst ?? 0;
      }
      const own = { worst: 0, last: performance.now(), on: true };
      w.probe = own;
      const step = () => {
        const now = performance.now();
        own.worst = Math.max(own.worst, now - own.last);
        own.last = now;
        if (own.on) setTimeout(step);
      };
      step();
      return 0;
    }, on);
  await minimum('0.1');
  await expect(tab()).toHaveAttribute('data-status', 'empty');
  await area(page, 'settings').getByRole('textbox').first().focus();
  await probe(true);
  await page.keyboard.press('F9');
  await expect(tab()).toHaveAttribute('data-status', 'ready');
  const worst = await probe(false);
  console.log(`441 вариант: поток окна занят не дольше ${worst.toFixed(0)} мс`);
  // На свободном ПК — 50…80 мс, на занятом бывает 200. Проверка ловит зависшее окно, а не
  // меряет скорость: до правок R-4.3c-3 счёт шёл на секунды
  expect(worst).toBeLessThan(300 * slack);
  await expect(tab()).toContainText(/441 из 441|441 of 441/);
  await expect(quality('integral1')).not.toHaveText('');
  // Лучшие видны и в таблице; «Принять» — одна правка
  await view(/Результаты|Results/);
  await expect(rows()).toHaveCount(4);
  await expect(rows().nth(1)).toContainText(shown('0.3'));
  // Сетка на 10 201 вариант: Esc посреди счёта, затем снова F9
  await minimum('0.02');
  await expect(tab()).toHaveAttribute('data-status', 'stale');
  await probe(true);
  await page.keyboard.press('F9');
  await expect(tab()).toHaveAttribute('data-status', 'computing');
  await page.waitForTimeout(300);
  // Из ряда исследований и из поля A Esc счёта не останавливает (3.2, раздел 6)
  await area(page, 'tabs').getByRole('tab').first().focus();
  await page.keyboard.press('Escape');
  await letterA().focus();
  await page.keyboard.press('Escape');
  await expect(tab()).toHaveAttribute('data-status', 'computing');
  // В полосе настроек первый Esc возвращает прежнее число, второй прерывает счёт
  const from = area(page, 'settings').getByRole('textbox').first();
  const before = await from.inputValue();
  await from.focus();
  await page.keyboard.type('77');
  await page.keyboard.press('Escape');
  await expect(from).toHaveValue(before);
  await expect(tab()).toHaveAttribute('data-status', 'computing');
  const stopped = Date.now();
  await page.keyboard.press('Escape');
  await expect(tab()).toHaveAttribute('data-status', 'partial');
  console.log(`Esc: ${Date.now() - stopped} мс вместе с проверкой`);
  await expect(tab()).toContainText(/Счёт прерван на варианте|Stopped at variant/);
  // Остаток досчитывает F9; другая вкладка тем временем считает своё
  await page.keyboard.press('F9');
  await page.keyboard.press('Control+Digit4');
  await expect(tab()).toHaveAttribute('data-status', 'ready');
  await page.keyboard.press('Control+Digit6');
  await expect(tab()).toHaveAttribute('data-status', 'ready', { timeout: 60_000 });
  const long = await probe(false);
  console.log(`10 201 вариант: поток окна занят не дольше ${long.toFixed(0)} мс`);
  expect(long).toBeLessThan(1000 * slack);
  await expect(tab()).toContainText(/10[\s\u00a0]?201 (из|of) 10[\s\u00a0]?201/);
  await send({ t: 'letters.accept', values: [{ letter: 'A', text: '3' }, { letter: 'B', text: '0.3' }] });
  await expect(input(page, 'letter.B')).toHaveValue(/^0[.,]3$/);
  // Перебор берёт A и B из диапазонов: итог не устарел
  await expect(tab()).toHaveAttribute('data-status', 'ready');
  await area(page, 'table').focus();
  await page.keyboard.press('Control+Z');
  await expect(input(page, 'letter.B')).toHaveValue(/^0[.,]73$/);
  await expect(tab()).toHaveAttribute('data-status', 'ready');
  // Правка схемы — устарел
  await send({ t: 'edit.param', position: 'R', type: 10, index: 0, text: '1' });
  await expect(tab()).toHaveAttribute('data-status', 'stale');
  expect(errors).toEqual([]);
});

test('годограф порядка 60 на 10 001 узле: окно отвечает, Esc действует сразу', async () => {
  /** На занятой машине CI сроки растягиваются. */
  const slack = process.env.CI ? 5 : 1;
  await openExample('uc-03a.json');
  await page.keyboard.press('Control+Digit2');
  await send({ t: 'params.set', patch: { locusA: { from: '0', to: '1', step: '1' } } });
  await send({ t: 'edit.type', position: 'W', type: 21 });
  // Вместе с R — порядок 60, предел сборки
  await send({ t: 'edit.formula', position: 'W', text: 'A/((p+1)^19*(p+2)^20*(p^2+p+3)^10)' });
  await expect(tab()).toHaveAttribute('data-status', 'ready', { timeout: 60_000 });
  await page.evaluate(() => {
    const probe = { worst: 0, last: performance.now(), on: true };
    Object.assign(window, { probe });
    const step = () => {
      const now = performance.now();
      probe.worst = Math.max(probe.worst, now - probe.last);
      probe.last = now;
      if (probe.on) setTimeout(step);
    };
    step();
  });
  await send({ t: 'params.set', patch: { locusA: { from: '0', to: '10', step: '0.001' } } });
  await expect(tab()).toHaveAttribute('data-status', 'computing');
  await page.waitForTimeout(2000);
  const reaction = await page.evaluate(async () => {
    const part = document.querySelector('[data-part="tab"]') as HTMLElement;
    if (part.dataset.status !== 'computing') return -1;
    (document.querySelector('[data-area="plot"]') as HTMLElement).focus();
    const from = performance.now();
    document.activeElement?.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', code: 'Escape', bubbles: true }));
    while (part.dataset.status === 'computing') await new Promise((done) => setTimeout(done, 1));
    return performance.now() - from;
  });
  expect(reaction).toBeGreaterThanOrEqual(0);
  expect(reaction).toBeLessThan(150 * slack);
  await expect(tab()).toHaveAttribute('data-status', 'partial');
  const worst = await page.evaluate(() => {
    const { probe } = window as unknown as { probe: { worst: number; on: boolean } };
    probe.on = false;
    return probe.worst;
  });
  // До правки здесь было 166 с (R-4.3c-3)
  expect(worst).toBeLessThan(400 * slack);
  // Готовая часть на экране: точки есть, Kкр честно не назван
  expect(Number(await area(page, 'plot').getAttribute('data-points'))).toBeGreaterThan(100);
  await expect(quality('criticalA')).toContainText(/Счёт прерван|interrupted/i);
});

test('испорченный файл: причина и место окном, прежний вариант остаётся', async () => {
  const good = example('uc-03a.json', 'good.json');
  await openFile(good);
  await expect(status()).toContainText('good.json');
  const bad = join(profile, 'bad.json');
  writeFileSync(bad, readFileSync(good, 'utf8').replace('"0.73"', '"0,73"'));
  await openFile(bad);
  await expect(dialog()).toContainText(/параметр 3 не число|parameter 3 is not a number/);
  await expect(dialog()).toContainText('/elements/0/params/2');
  await page.keyboard.press('Escape');
  await expect(dialog()).toHaveCount(0);
  await expect(status()).toContainText('good.json');
});

test('файл изменила другая программа: чужое цело, «Заменить» оставляет копию', async () => {
  const path = example('uc-03a.json', 'a.json');
  await openFile(path);
  await expect(status()).toContainText('a.json');
  const foreign = readFileSync(path, 'utf8').replace('"0.73"', '"0.99"');
  writeFileSync(path, foreign);
  await letterA().fill('3');
  await letterA().press('Enter');
  await expect(dialog()).toContainText(/изменён другой программой|changed by another/);
  expect(readFileSync(path, 'utf8')).toBe(foreign);
  await page.getByRole('button', { name: /^(Заменить|Replace)$/ }).click();
  await expect.poll(() => readFileSync(path, 'utf8')).toContain('"A": "3"');
  expect(readFileSync(`${path}.bak`, 'utf8')).toBe(foreign);
});

test('только для чтения: строка состояния, а по Ctrl+S — окно; файл цел', async () => {
  const path = example('uc-03a.json', 'a.json');
  const before = readFileSync(path, 'utf8');
  await openFile(path);
  await expect(status()).toContainText('a.json');
  chmodSync(path, 0o444);
  await letterA().fill('3');
  await letterA().press('Enter');
  await expect(status()).toContainText(/только для чтения|read-only/);
  await page.keyboard.press('Control+S');
  await expect(dialog()).toContainText(/Не удалось записать|could not be|Could not/);
  await page.keyboard.press('Escape');
  expect(readFileSync(path, 'utf8')).toBe(before);
  chmodSync(path, 0o666);
});

/**
 * Диск замолчал по-настоящему: вызов `open` к файлу с `mark` в пути занимает поток
 * Node и не кончается. Ещё четыре потока заняты заранее: столько их всего обычно.
 */
const mute = async (_: unknown, { mark, folder }: { mark: string; folder: string }) => {
  const fs = process.getBuiltinModule('node:fs');
  const files = process.getBuiltinModule('node:fs/promises');
  const net = process.getBuiltinModule('node:net');
  const { execFileSync } = process.getBuiltinModule('node:child_process');
  let count = 0;
  const block = async () => {
    count += 1;
    if (process.platform !== 'win32') {
      // Канал, в который никто не пишет: open ждёт
      const fifo = `${folder}/${process.pid}-${count}.fifo`;
      execFileSync('mkfifo', [fifo]);
      fs.open(fifo, 'r', () => undefined);
      return;
    }
    const pipe = `\\\\.\\pipe\\tay4-${process.pid}-${count}`;
    await new Promise<void>((done) => void net.createServer(() => undefined).listen(pipe, done));
    fs.read(fs.openSync(pipe, 'r'), Buffer.alloc(1), 0, 1, null, () => undefined);
  };
  const { open, appendFile } = files;
  const hang = () => new Promise<never>(() => void block());
  files.open = ((path: string, ...rest: [string]) =>
    path.includes(mark) ? hang() : open(path, ...rest)) as typeof open;
  files.appendFile = ((path: string, ...rest: [string]) =>
    path.includes(mark) ? hang() : appendFile(path, ...rest)) as typeof appendFile;
  process.getBuiltinModule('node:module').syncBuiltinESMExports();
  for (let i = 0; i < 4; i += 1) await block();
};
const silence = (mark: string) => program.evaluate(mute, { mark, folder: profile });

/**
 * Программа выходит сама, хотя часть вызовов повисла. Снимая себя, Node сперва ждёт,
 * пока отключится отладчик, а это Playwright: на занятой машине — до полуминуты.
 * Поэтому срок меряется до снятия, о нём Node сообщает сам.
 */
async function quits(): Promise<void> {
  test.setTimeout(240_000);
  const gone = program.waitForEvent('close', { timeout: 120_000 });
  const alive = () => child.exitCode === null && child.signalCode === null;
  await program.evaluate(({ app: a }) => void setTimeout(() => a.quit()));
  await expect
    .poll(() => !alive() || story.some((line) => line.includes('Waiting for the debugger')), { timeout: 10_000 })
    .toBe(true);
  await gone;
  await expect.poll(alive).toBe(false);
}

test('диск замолчал: окно говорит об этом, вариант пишется на другой, программа закрывается', async () => {
  const path = example('uc-03a.json', 'сеть.json');
  const before = readFileSync(path, 'utf8');
  await openFile(path);
  await expect(status()).toContainText('сеть.json');
  await silence('сеть.json');
  await letterA().fill('3');
  await letterA().press('Enter');
  await expect(status()).toContainText(/Диск не отвечает|disk is not responding/, { timeout: 30_000 });
  await expect(letterA()).toHaveValue('3');
  // Живой диск отвечает, хотя повисших вызовов больше, чем потоков у Node обычно
  const live = join(profile, 'живой.json');
  await pick('save', live);
  await page.evaluate(() =>
    (window as unknown as { tay4: { send(c: unknown): Promise<unknown> } }).tay4.send({ t: 'file.saveAs' }),
  );
  await expect(status()).toContainText('живой.json');
  await expect(status()).not.toContainText(/Диск не отвечает|disk is not responding/);
  expect(readFileSync(live, 'utf8')).toContain('"A": "3"');
  await quits();
  expect(readFileSync(path, 'utf8')).toBe(before);
  expect(journal()).toContain('"e":"quit"');
  // Дочерние процессы уходят следом, на занятой машине — через секунды
  await expect.poll(leftovers, { timeout: 30_000 }).toEqual([]);
  await again();
});

test('замолчал диск журнала: окно работает, вариант пишется, программа закрывается', async () => {
  await expect.poll(journal).toContain('"e":"window"');
  await silence('control.log');
  const path = example('uc-03a.json', 'a.json');
  await openFile(path);
  await expect(status()).toContainText('a.json');
  for (const value of ['3', '4']) {
    await letterA().fill(value);
    await letterA().press('Enter');
    await expect.poll(() => readFileSync(path, 'utf8')).toContain(`"A": "${value}"`);
  }
  // «Сохранить журнал…» ждёт обычный срок и говорит, почему не вышло
  const copy = join(profile, 'копия.log');
  await pick('save', copy);
  await page.evaluate(() =>
    (window as unknown as { tay4: { send(c: unknown): Promise<unknown> } }).tay4.send({ t: 'shell.saveLog' }),
  );
  await expect(part(page, 'notices')).toContainText(/Диск не отвечает|disk is not responding/, { timeout: 30_000 });
  expect(existsSync(copy)).toBe(false);
  await quits();
  expect(journal()).not.toContain('"e":"quit"');
  await again();
});

test('выход с несохранённым вариантом спрашивает; «Отмена» оставляет окно', async () => {
  await input(page, FIRST).fill('5');
  await input(page, FIRST).press('Enter');
  await expect(input(page, FIRST)).toHaveValue('5');
  await program.evaluate(({ app: a }) => a.quit());
  await expect(dialog()).toContainText(/Вариант не сохранён|not saved/);
  await page.getByRole('button', { name: /^(Отмена|Cancel)$/ }).click();
  await expect(dialog()).toHaveCount(0);
  await expect(input(page, FIRST)).toHaveValue('5');
  const path = join(profile, 'мой');
  await pick('save', path);
  await program.evaluate(({ app: a }) => a.quit());
  const gone = program.waitForEvent('close');
  await page.getByRole('button', { name: /^(Сохранить как…|Save as…)$/ }).click();
  await gone;
  expect(readFileSync(`${path}.json`, 'utf8')).toContain('"5"');
  program = await launch();
  page = await program.firstWindow();
  await expect(part(page, 'window')).toBeAttached();
});

/** Ответы на системные диалоги по очереди: кнопки вопросов и пути сохранения. */
const system = (buttons: RegExp[], paths: (string | null)[] = []) =>
  program.evaluate(
    ({ dialog: d }, { labels, files }) => {
      const asked: string[] = [];
      Object.assign(globalThis, { asked });
      Object.assign(d, {
        showMessageBox: ({ message, buttons: own = [] }: Electron.MessageBoxOptions) => {
          asked.push(message);
          const label = labels.shift();
          // Ответов больше нет: вопрос висит, как и на экране, пока не ответит проверка
          if (label === undefined) {
            return new Promise((done) => {
              const answer = (response: number) => done({ response, checkboxChecked: false });
              Object.assign(globalThis, { answer });
            });
          }
          const response = own.findIndex((text) => new RegExp(label).test(text));
          return Promise.resolve({ response, checkboxChecked: false });
        },
        showSaveDialog: () => {
          asked.push('файл');
          const file = files.shift() ?? null;
          return Promise.resolve({ canceled: file === null, filePath: file ?? '' });
        },
      });
    },
    { labels: buttons.map((b) => b.source), files: paths },
  );
const asked = () => program.evaluate(() => (globalThis as unknown as { asked: string[] }).asked.length);
const SAVE_AS = /^(Сохранить как|Save as)/;
/** Щелчок, после которого окно закрывается: ответ о нём может уже не прийти. */
const lastClick = (window: Page, name: RegExp) =>
  window
    .getByRole('button', { name })
    .dispatchEvent('click')
    .catch((error: unknown) => {
      if (!String(error).includes('has been closed')) throw error;
    });
const DONT_SAVE = /^(Не сохранять|Don.t save)/;
const CANCEL = /^(Отмена|Cancel)$/;
const setFirst = async (window: Page, text: string) => {
  await input(window, FIRST).fill(text);
  await input(window, FIRST).press('Enter');
  await expect(input(window, FIRST)).toHaveValue(text);
};
const crash = () =>
  program.evaluate(({ webContents }) => void webContents.getAllWebContents()[0]?.forcefullyCrashRenderer());
/** Окно, как его видит главный процесс: `n`-е по порядку открытия. */
const tell = (what: 'unresponsive' | 'responsive' | 'close', n = 0) =>
  program.evaluate(
    ({ BrowserWindow }, { event, index }) => {
      const window = BrowserWindow.getAllWindows().sort((x, y) => x.id - y.id)[index];
      if (event === 'close') window?.close();
      else window?.emit(event);
    },
    { event: what, index: n },
  );
/** Программа закончилась: дальше нужна новая. */
const again = async () => {
  program = await launch();
  page = await program.firstWindow();
  await expect(part(page, 'window')).toBeAttached();
};
const secondWindow = async (): Promise<Page> => {
  const next = program.waitForEvent('window');
  await page.evaluate(() =>
    (window as unknown as { tay4: { send(c: unknown): Promise<unknown> } }).tay4.send({ t: 'shell.window' }),
  );
  const other = await next;
  await expect(part(other, 'window')).toBeAttached();
  return other;
};

test('окно упало трижды: вопрос повторяется, пока вариант не сохранён', async () => {
  await setFirst(page, '6');
  const locked = join(profile, 'занят.json');
  writeFileSync(locked, 'чужой файл');
  chmodSync(locked, 0o444);
  const path = join(profile, 'спасён.json');
  // Файл только для чтения → «Сохранить как» → диалог закрыли → вопрос снова
  await system([SAVE_AS, SAVE_AS, SAVE_AS], [locked, null, path]);
  const gone = program.waitForEvent('close');
  for (let i = 0; i < 3; i += 1) {
    const next = i < 2 ? program.waitForEvent('window') : null;
    await crash();
    if (next) {
      page = await next;
      await expect(input(page, FIRST)).toHaveValue('6');
    }
  }
  await gone;
  expect(readFileSync(path, 'utf8')).toContain('"6"');
  chmodSync(locked, 0o666);
  expect(readFileSync(locked, 'utf8')).toBe('чужой файл');
  await again();
});

test('вид сломался, а правка есть: программа не выходит, а спрашивает', async () => {
  await setFirst(page, '6');
  const path = join(profile, 'спасён.json');
  await system([SAVE_AS], [path]);
  const gone = program.waitForEvent('close');
  await page.evaluate(() =>
    (window as unknown as { tay4: { fault(f: unknown): void } }).tay4.fault({ name: 'TypeError', fatal: true }),
  );
  await gone;
  expect(readFileSync(path, 'utf8')).toContain('"6"');
  await expect.poll(journal).toMatch(/"e":"fault","where":"window","name":"TypeError"/);
  await again();
});

test('окно зависло: вопрос задаёт система, «Отмена» оставляет окно', async () => {
  await setFirst(page, '6');
  const path = join(profile, 'спасён.json');
  await system([CANCEL]);
  await tell('unresponsive');
  await tell('close');
  await expect.poll(asked).toBe(1);
  await tell('responsive');
  await expect(input(page, FIRST)).toHaveValue('6');
  // Вопрос уже в окне, и тут оно зависает: вопрос переходит к системе
  await tell('close');
  await expect(dialog()).toContainText(/Вариант не сохранён|not saved/);
  await system([SAVE_AS], [path]);
  const gone = program.waitForEvent('close');
  await tell('unresponsive');
  await gone;
  expect(readFileSync(path, 'utf8')).toContain('"6"');
  await again();
});

test('окно упало с открытым вопросом: открывается заново, вариант цел', async () => {
  await setFirst(page, '6');
  await tell('close');
  await expect(dialog()).toContainText(/Вариант не сохранён|not saved/);
  const next = program.waitForEvent('window');
  await crash();
  page = await next;
  await expect(input(page, FIRST)).toHaveValue('6');
  await expect(dialog()).toHaveCount(0);
  // И закрывается обычным порядком
  await tell('close');
  await expect(dialog()).toContainText(/Вариант не сохранён|not saved/);
});

test('окно закрывают, пока оно открывается после падения: вариант не пропадает', async () => {
  await setFirst(page, '6');
  const path = join(profile, 'спасён.json');
  await system([SAVE_AS], [path]);
  const gone = program.waitForEvent('close');
  await program.evaluate(({ app: a, webContents }) => {
    // Новое окно создано, страница ещё не поздоровалась
    a.once('browser-window-created', (_, window) => setImmediate(() => window.close()));
    webContents.getAllWebContents()[0]?.forcefullyCrashRenderer();
  });
  await gone;
  expect(readFileSync(path, 'utf8')).toContain('"6"');
  await again();
});

test('выход из двух окон: правка в уже отпущенном окне не теряется', async () => {
  const path = example('uc-03a.json', 'a.json');
  await openFile(path);
  await expect(status()).toContainText('a.json');
  const other = await secondWindow();
  await setFirst(other, '6');
  await program.evaluate(({ app: a }) => a.quit());
  const question = other.getByRole('dialog');
  await expect(question).toContainText(/Вариант не сохранён|not saved/);
  // Первое окно уже спросили, но оно ещё правится
  await letterA().fill('7.25');
  await letterA().press('Enter');
  const gone = program.waitForEvent('close');
  await lastClick(other, DONT_SAVE);
  await gone;
  expect(readFileSync(path, 'utf8')).toContain('"A": "7.25"');
  await again();
});

test('выход из двух окон без имени: спрошено о каждой правке, «Отмена» оставляет оба', async () => {
  const other = await secondWindow();
  await setFirst(page, '5');
  await setFirst(other, '6');
  const ask = (window: Page) => expect(window.getByRole('dialog')).toContainText(/Вариант не сохранён|not saved/);
  const press = (window: Page, name: RegExp) => window.getByRole('button', { name }).dispatchEvent('click');
  await program.evaluate(({ app: a }) => a.quit());
  await ask(page);
  await press(page, DONT_SAVE);
  await ask(other);
  // Отказались от 5, а теперь там 8: вопрос обязан прозвучать ещё раз
  await setFirst(page, '8');
  await press(other, DONT_SAVE);
  await ask(page);
  await press(page, CANCEL);
  await expect(dialog()).toHaveCount(0);
  await expect(input(page, FIRST)).toHaveValue('8');
  await expect(input(other, FIRST)).toHaveValue('6');
  // Прежние «Не сохранять» забыты вместе с отменённым выходом
  await program.evaluate(({ app: a }) => a.quit());
  await ask(page);
  await press(page, CANCEL);
  await expect(dialog()).toHaveCount(0);
});

test('на вопрос отвечает только своё окно и только своей кнопкой', async () => {
  const other = await secondWindow();
  await setFirst(page, '5');
  await tell('close');
  await expect(dialog()).toContainText(/Вариант не сохранён|not saved/);
  const answer = (window: Page, id: number, button: string) =>
    window.evaluate(
      (command) =>
        (globalThis as unknown as { tay4: { send(c: unknown): Promise<{ ok: boolean }> } }).tay4.send(command),
      { t: 'shell.answer', id, button },
    );
  for (let id = 0; id < 4; id += 1) {
    expect((await answer(other, id, 'dlg.dontSave')).ok).toBe(false);
    expect((await answer(page, id, 'dlg.replace')).ok).toBe(false);
  }
  await expect(input(page, FIRST)).toHaveValue('5');
  await expect(dialog()).toHaveCount(1);
  expect(program.windows()).toHaveLength(2);
});

/** Уронить единственную страницу три раза: окна больше не будет. */
const crashThrice = async (value: string) => {
  for (let i = 0; i < 3; i += 1) {
    const next = i < 2 ? program.waitForEvent('window') : null;
    await crash();
    if (next) {
      page = await next;
      await expect(input(page, FIRST)).toHaveValue(value);
    }
  }
};

test('выход, пока вариант спасают без окна: программа ждёт ответа', async () => {
  await setFirst(page, '6');
  const path = join(profile, 'спасён.json');
  // Вопрос висит: ответ даст проверка
  await system([]);
  await crashThrice('6');
  await expect.poll(asked).toBe(1);
  await program.evaluate(({ app: a }) => a.quit());
  await new Promise((done) => void setTimeout(done, 500));
  expect(child.exitCode).toBeNull();
  expect(existsSync(path)).toBe(false);
  await program.evaluate(({ dialog: d }, file) => {
    Object.assign(d, { showSaveDialog: () => Promise.resolve({ canceled: false, filePath: file }) });
  }, path);
  const gone = program.waitForEvent('close');
  await program.evaluate(() => (globalThis as unknown as { answer(n: number): void }).answer(0));
  await gone;
  expect(readFileSync(path, 'utf8')).toContain('"6"');
  await again();
});

test('спросить не удаётся: вариант — новым файлом в папке данных', async () => {
  await setFirst(page, '6');
  await program.evaluate(({ dialog: d }) => {
    Object.assign(d, { showMessageBox: () => Promise.reject(new Error('диалог сломан')) });
  });
  const gone = program.waitForEvent('close');
  await crashThrice('6');
  await gone;
  const folder = join(profile, 'documents');
  const [file = ''] = readdirSync(folder);
  expect(file).toMatch(/^Вариант — (спасено|rescued)\.json$/);
  expect(readFileSync(join(folder, file), 'utf8')).toContain('"6"');
  await again();
});

test('отпущенное окно правок не принимает', async () => {
  // Окно держит проверка: иначе оно закроется раньше, чем пришлёт команду
  await program.evaluate(({ BrowserWindow }) => {
    BrowserWindow.getAllWindows()[0]?.on('close', (event) => event.preventDefault());
  });
  const send = () =>
    page.evaluate(() =>
      (window as unknown as { tay4: { send(c: unknown): Promise<{ ok: boolean }> } }).tay4.send({
        t: 'letters.set', letter: 'A', text: String(Math.random()).slice(0, 6),
      }),
    );
  expect((await send()).ok).toBe(true);
  await tell('close');
  await page.getByRole('button', { name: DONT_SAVE }).dispatchEvent('click');
  await expect.poll(async () => (await send()).ok).toBe(false);
  await program.evaluate(({ BrowserWindow }) => void BrowserWindow.getAllWindows()[0]?.removeAllListeners('close'));
});

test('выход, когда поверх записанного легла чужая версия: спрошено, своя цела', async () => {
  const path = example('uc-03a.json', 'a.json');
  await openFile(path);
  await expect(status()).toContainText('a.json');
  await letterA().fill('7.25');
  await letterA().press('Enter');
  await expect.poll(() => readFileSync(path, 'utf8')).toContain('"A": "7.25"');
  const foreign = readFileSync(path, 'utf8').replace('"7.25"', '"1.5"');
  writeFileSync(path, foreign);
  await program.evaluate(({ app: a }) => a.quit());
  await expect(dialog()).toContainText(/изменён другой программой|changed by another/);
  const gone = program.waitForEvent('close');
  await lastClick(page, /^(Перечитать|Reload)$/);
  await gone;
  expect(readFileSync(path, 'utf8')).toBe(foreign);
  const kept = readdirSync(profile).find((name) => /^a — (моя правка|my edit)\.json$/.test(name)) ?? '';
  expect(readFileSync(join(profile, kept), 'utf8')).toContain('"A": "7.25"');
  await again();
});

// ------------------------------------------------------------------- запуск

test.describe('запуск', () => {
  // Своя программа в каждой проверке: общая здесь не нужна
  test.beforeEach(async () => {
    await close();
  });

  test('ядро готово в любой миг запуска окна: строка состояния это видит', async () => {
    test.setTimeout(90_000);
    const native = process.env.TAY4_NATIVE ?? join(app, 'native', 'tay4_node.node');
    for (const ms of [25, 45, 65, 85, 105, 125, 400]) {
      const slow = join(profile, `slow-${ms}.cjs`);
      writeFileSync(
        slow,
        `const end = Date.now() + ${ms}; while (Date.now() < end) {}\nmodule.exports = require(${JSON.stringify(native)});\n`,
      );
      program = await launch({ TAY4_NATIVE: slow });
      page = await program.firstWindow();
      await expect(status(), `задержка ${ms} мс`).toContainText(/Счёт: готово|Calculation: done/);
      await fromStart(page);
      await expect(part(page, 'tab')).toContainText(REFUSED);
      await program.close();
    }
  });

  /** Копия программы без файла: распаковали не всё. Чем кончился запуск. */
  async function broken(without: string): Promise<{ code: number | null; log: string }> {
    const copy = join(profile, 'app');
    mkdirSync(copy);
    cpSync(join(app, 'package.json'), join(copy, 'package.json'));
    cpSync(join(app, 'dist'), join(copy, 'dist'), { recursive: true });
    const folder = join(copy, 'dist', without.split('/').slice(0, -1).join('/'));
    const wanted = new RegExp(`^${without.split('/').at(-1)}$`);
    const names = readdirSync(folder).filter((name) => wanted.test(name));
    expect(names).toHaveLength(1);
    rmSync(join(folder, names[0] ?? ''));
    // Без входного файла или package.json Electron открыл бы окно ошибки
    requireShell(copy, ['package.json', 'dist/shell/main.js']);
    const exe = executablePath ?? (createRequire(import.meta.url)('electron') as string);
    const partial = spawn(exe, argsFor(copy), {
      env: envFor({ TAY4_NATIVE: process.env.TAY4_NATIVE ?? join(app, 'native', 'tay4_node.node') }),
      stdio: 'ignore',
    });
    const code = await new Promise<number | null>((done) => {
      const timer = setTimeout(() => {
        partial.kill();
        done(null);
      }, 15_000);
      partial.on('exit', (n) => {
        clearTimeout(timer);
        done(n);
      });
    });
    // Служебный процесс не должен остаться без хозяина
    await expect.poll(leftovers, { timeout: 10_000 }).toEqual([]);
    return { code, log: journal() };
  }

  for (const [what, file, where] of [
    ['самой программы', 'shell/program\\.js', null],
    ['ядра быстрых функций', 'shell/tay4\\.wasm', 'main'],
    ['моста', 'shell/preload\\.cjs', 'window'],
    ['страницы', 'renderer/index\\.html', 'window'],
    ['WASM окна', 'renderer/assets/tay4.*\\.wasm', 'window'],
  ] as const) {
    test(`нет ${what}: программа закончилась с кодом 1, а не осталась без окна`, async () => {
      const { code, log } = await broken(file);
      expect(code).toBe(1);
      // До загрузки программы журнала ещё нет
      if (where) expect(log).toMatch(new RegExp(`"e":"fault","where":"${where}"`));
    });
  }
});
