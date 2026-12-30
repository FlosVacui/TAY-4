// Замок экземпляра, черновики, последние варианты, снимки в файле, файл мышью, выключение
// компьютера (6.1) — на настоящем Electron, окна скрыты, профиль свой.
import { spawn } from 'node:child_process';
import { cpSync, existsSync, mkdtempSync, readFileSync, readdirSync, rmSync, unlinkSync, writeFileSync } from 'node:fs';
import { createRequire } from 'node:module';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import type { ElectronApplication, Page } from '@playwright/test';
import { _electron as electron, expect, test } from '@playwright/test';
import { requireShell } from '../../scripts/shell-ready.mjs';
import { part } from '../e2e/tools';
import { choose } from './menu';

const app = fileURLToPath(new URL('../..', import.meta.url)).replace(/[\\/]$/, '');
const exe = process.env.TAY4_ELECTRON ?? (createRequire(import.meta.url)('electron') as string);
const argsFor = (...more: string[]) =>
  process.platform === 'linux' && process.env.CI ? ['--no-sandbox', app, ...more] : [app, ...more];

let profile: string;
let program: ElectronApplication;
let page: Page;
/** Процесс программы: закрытая программа его уже не отдаёт. */
let child: ReturnType<ElectronApplication['process']> | undefined;
/** Номер самой программы. */
let pid: number;
const env = (more: Record<string, string> = {}) => ({
  ...(process.env as Record<string, string>),
  TAY4_HIDDEN: '1',
  TAY4_PROFILE: profile,
  ...more,
});

async function launch(files: string[] = [], more?: Record<string, string>): Promise<void> {
  requireShell(app);
  program = await electron.launch({ args: argsFor(...files), executablePath: exe, env: env(more) });
  child = program.process();
  // До ответа программы — хотя бы не номер прежней
  pid = child.pid ?? 0;
  pid = await program.evaluate(() => process.pid);
  page = await program.firstWindow();
  await expect(part(page, 'window')).toBeAttached();
}
const alive = () => child?.exitCode === null && child.signalCode === null;
/**
 * Авария: программу сняли, никого не спросив. На Windows Playwright запускает её через
 * cmd.exe, и `process()` — это он: снимать надо саму программу.
 */
async function kill(): Promise<void> {
  if (!alive()) return;
  const closed = program.waitForEvent('close');
  try {
    process.kill(pid, 'SIGKILL');
  } catch {
    // Успела закончиться сама
  }
  await closed;
}
/** Обычный выход; о несохранённом — «Не сохранять». */
async function quit(): Promise<void> {
  if (!alive()) return;
  await program.evaluate(({ app: a }) => void setTimeout(() => a.quit())).catch(() => undefined);
  for (let i = 0; i < 100 && alive(); i += 1) {
    for (const window of program.windows()) {
      const button = window.getByRole('button', { name: /^(Не сохранять|Don.t save)$/ });
      if (await button.isVisible().catch(() => false)) await button.dispatchEvent('click').catch(() => undefined);
    }
    await new Promise((done) => void setTimeout(done, 100));
  }
  if (alive()) await kill();
}

test.beforeEach(() => {
  test.setTimeout(120_000);
  profile = mkdtempSync(join(tmpdir(), 'tay4-e2e-'));
  child = undefined;
});
test.afterEach(async () => {
  // Проверка упала: журнал программы — рядом с её отчётом, на CI это артефакт
  const info = test.info();
  if (info.status !== info.expectedStatus && existsSync(join(profile, 'control.log'))) {
    writeFileSync(info.outputPath('журнал.txt'), journal());
  }
  await quit();
  rmSync(profile, { recursive: true, force: true, maxRetries: 10, retryDelay: 200 });
});

const example = (name: string, as: string): string => {
  const path = join(profile, as);
  cpSync(join(app, '../schemas/examples', name), path);
  return path;
};
const drafts = () => (existsSync(join(profile, 'drafts')) ? readdirSync(join(profile, 'drafts')) : []);
const journal = () => readFileSync(join(profile, 'control.log'), 'utf8');
const status = (p = page) => part(p, 'status');
type Tay4 = { tay4: { send(c: unknown): Promise<{ ok: boolean }>; hello(): Promise<{ lists: { recent: { id: number; name: string; problem?: { reason: string } }[] | null; drafts: { id: string; name: string | null }[]; crashed: boolean }; snapshot: { pins: unknown[]; variant: { letters: { A?: string } } } }> } };
const send = (command: object, p = page) => p.evaluate((c) => (window as unknown as Tay4).tay4.send(c), command);
const hello = (p = page) => p.evaluate(() => (window as unknown as Tay4).tay4.hello());
const setA = (text: string, p = page) => send({ t: 'letters.set', letter: 'A', text }, p);
const letterA = async (p = page) => (await hello(p)).snapshot.variant.letters.A;
const start = (p = page) => p.getByRole('region', { name: /^(С чего начать|Where to start)$/ });
const pickOpen = (path: string) =>
  program.evaluate(({ dialog }, chosen) => {
    Object.assign(dialog, { showOpenDialog: () => Promise.resolve({ canceled: false, filePaths: [chosen] }) });
  }, path);

/** Второй запуск с тем же профилем: чем кончился. */
async function again(...files: string[]): Promise<number | null> {
  const second = spawn(exe, argsFor(...files), { env: env(), stdio: 'ignore' });
  return new Promise((done) => {
    const timer = setTimeout(() => {
      second.kill();
      done(null);
    }, 20_000);
    second.on('exit', (code) => {
      clearTimeout(timer);
      done(code);
    });
  });
}

test('второй запуск открывает окно в первой программе; открытый файл — его же окно', async () => {
  const path = example('uc-05.json', 'ЛР 4.json');
  await launch();
  await setA('1');
  let next = program.waitForEvent('window');
  expect(await again()).toBe(0);
  const empty = await next;
  await expect(part(empty, 'window')).toBeAttached();
  // Окно, в котором ничего не делали, занимает файл; второго не нужно
  expect(await again(path)).toBe(0);
  await expect(status(empty)).toContainText('ЛР 4.json');
  expect(await again(path)).toBe(0);
  expect(program.windows()).toHaveLength(2);
  const other = example('uc-06.json', 'другой.json');
  next = program.waitForEvent('window');
  expect(await again(other)).toBe(0);
  await expect(status(await next)).toContainText('другой.json');
  expect(await letterA()).toBe('1');
  // На панели задач окна различает имя файла
  const titles = await program.evaluate(({ BrowserWindow }) => BrowserWindow.getAllWindows().map((w) => w.getTitle()));
  expect(titles.some((title) => title.startsWith('ЛР 4.json — '))).toBe(true);
  // Отклики за собой убраны, имён файлов в журнале нет
  expect(readdirSync(profile).filter((name) => name.startsWith('answer-'))).toEqual([]);
  expect(journal()).not.toMatch(/ЛР 4|другой/);
});

test('первая программа не отвечает: вторая работает без замка, настройки и чужие черновики не трогает', async () => {
  await launch();
  await setA('7');
  await expect.poll(drafts, { timeout: 10_000 }).toHaveLength(1);
  const [first, firstChild, firstPid] = [program, child, pid];
  // Просьба дошла, а отклик опаздывает: пять секунд вместо трёх
  await first.evaluate(() => {
    const files = process.getBuiltinModule('node:fs/promises');
    const { open } = files;
    files.open = async (path, ...rest) => {
      if (String(path).includes('answer-')) await new Promise((done) => setTimeout(done, 5000));
      return open(path, ...rest);
    };
    process.getBuiltinModule('node:module').syncBuiltinESMExports();
  });
  try {
    // Внутри: не откроется — первую всё равно надо закрыть, иначе прогон ждал бы её полминуты
    await launch();
    expect(await hello()).toMatchObject({ lists: { drafts: [] } });
    await send({ t: 'settings.set', patch: { grid: false } });
    await expect(part(page, 'notices')).toContainText(/Настройки не сохранены|Settings were not saved/);
    await setA('8');
    await expect.poll(drafts, { timeout: 10_000 }).toHaveLength(2);
    expect(existsSync(join(profile, 'settings.json'))).toBe(false);
    expect(journal()).toContain('"e":"alone"');
    await quit();
    // Своё убрано, чужое цело
    expect(drafts()).toHaveLength(1);
    // Первая опоздала: лишнего окна у неё нет, и отклика за собой не оставила
    await expect.poll(() => readdirSync(profile).filter((name) => name.startsWith('answer-')), { timeout: 10_000 }).toEqual([]);
    expect(await first.evaluate(({ BrowserWindow }) => BrowserWindow.getAllWindows().length)).toBe(1);
    expect(existsSync(join(profile, 'running'))).toBe(true);
  } finally {
    await quit();
    [program, child, pid] = [first, firstChild, firstPid];
  }
});

test('первая ещё грузится: второй запуск ждёт её, а не работает без замка', async () => {
  const slow = join(profile, 'slow.cjs');
  // Ядро читается пять секунд: к отклику это отношения не имеет
  writeFileSync(slow, `
    const files = require('node:fs/promises');
    const { readFile } = files;
    files.readFile = async (path, ...rest) => {
      if (String(path).endsWith('tay4.wasm')) await new Promise((done) => setTimeout(done, 5000));
      return readFile(path, ...rest);
    };
    require('node:module').syncBuiltinESMExports();`);
  const path = example('uc-05.json', 'a.json');
  const first = spawn(exe, ['-r', slow, ...argsFor()], { env: env(), stdio: 'ignore' });
  try {
    // Замок Chromium: в Windows — файл, в Linux и macOS — ссылка в никуда, existsSync её не видит
    await expect.poll(() => readdirSync(profile).some((name) => name === 'lockfile' || name === 'SingletonLock'), { timeout: 10_000 }).toBe(true);
    await new Promise((done) => void setTimeout(done, 300));
    const from = Date.now();
    expect(await again(path)).toBe(0);
    expect(Date.now() - from).toBeLessThan(4500);
    await expect.poll(() => (existsSync(join(profile, 'control.log')) ? journal() : ''), { timeout: 10_000 }).toContain('"action":"read","code":"ok"');
    expect(journal()).not.toContain('"e":"alone"');
  } finally {
    first.kill('SIGKILL');
    await expect.poll(() => first.exitCode ?? first.signalCode, { timeout: 10_000 }).not.toBeNull();
  }
});

test('несколько файлов в аргументах — каждый в своём окне, о лишних сказано', async () => {
  const files = Array.from({ length: 10 }, (_, i) => example('uc-05.json', `${i}.json`));
  await launch(files.slice(0, 2));
  // Порядок — по номерам окон самой программы. Playwright отдаёт их в том порядке, в каком
  // ответили страницы: первым бывает и второе
  const names = () =>
    program.evaluate(({ BrowserWindow }) =>
      BrowserWindow.getAllWindows().sort((a, b) => a.id - b.id).map((w) => w.getTitle().split(' — ')[0]));
  await expect.poll(names, { timeout: 20_000 }).toEqual(['0.json', '1.json']);
  expect(await again(...files.slice(2))).toBe(0);
  await expect.poll(names, { timeout: 20_000 }).toEqual(files.map((_, i) => `${i}.json`));
  await expect.poll(() => program.windows().length).toBe(10);
  await page.evaluate(() => {
    const data = new DataTransfer();
    data.items.add(new File(['{}'], 'собран.json'));
    window.dispatchEvent(new DragEvent('drop', { dataTransfer: data, bubbles: true, cancelable: true }));
  });
  await expect(part(page, 'notices')).toContainText(/Не открыто файлов: 1|Files not opened: 1/);
});

test('корзины нет: «Удалить» спрашивает, «Отмена» черновик оставляет', async () => {
  await launch();
  await setA('3');
  await expect.poll(drafts, { timeout: 10_000 }).toHaveLength(1);
  await kill();
  await launch([], { TAY4_NO_TRASH: '1' });
  const remove = start().getByRole('button', { name: /^(Удалить|Delete)$/ });
  await remove.dispatchEvent('click');
  const dialog = page.getByRole('dialog');
  await expect(dialog).toContainText(/насовсем|for good/);
  await dialog.getByRole('button', { name: /^(Отмена|Cancel)$/ }).dispatchEvent('click');
  await expect(dialog).toHaveCount(0);
  expect(drafts()).toHaveLength(1);
  await remove.dispatchEvent('click');
  await dialog.getByRole('button', { name: /^(Удалить|Delete)$/ }).dispatchEvent('click');
  await expect.poll(drafts).toEqual([]);
});

test('снята посреди работы: следующий запуск предлагает черновик, он открывается и живёт до сохранения', async () => {
  await launch();
  await setA('2.5');
  await expect.poll(drafts, { timeout: 10_000 }).toHaveLength(1);
  await kill();
  await launch();
  expect(journal()).toContain('"e":"crashed"');
  await expect(start()).toContainText(/Несохранённая работа|Unsaved work/);
  expect((await hello()).lists).toMatchObject({ crashed: true, drafts: [{ name: null }] });
  await start().getByRole('button', { name: /^(Открыть|Open)$/ }).first().dispatchEvent('click');
  await expect.poll(() => letterA()).toBe('2.5');
  await expect(start()).toHaveCount(0);
  await expect(status()).toContainText(/без имени|untitled|unnamed/i);
  expect(drafts()).toHaveLength(1);
  // Не сохранили и ещё раз сняли — работа всё равно есть
  await kill();
  await launch();
  expect((await hello()).lists.drafts).toHaveLength(1);
  await start().getByRole('button', { name: /^(Удалить|Delete)$/ }).dispatchEvent('click');
  await expect.poll(drafts).toEqual([]);
  // В корзине он цел
  expect(readdirSync(join(profile, 'корзина'))).toHaveLength(1);
  await quit();
  // Обычный выход отметку снимает
  expect(existsSync(join(profile, 'running'))).toBe(false);
  await launch();
  expect((await hello()).lists).toMatchObject({ crashed: false, drafts: [] });
});

test('открыта файлом, а черновик остался: уведомление ведёт на стартовый экран', async () => {
  await launch();
  await setA('3');
  await expect.poll(drafts, { timeout: 10_000 }).toHaveLength(1);
  await kill();
  await launch([example('uc-05.json', 'a.json')]);
  await expect(status()).toContainText('a.json');
  await expect(start()).toHaveCount(0);
  await expect(part(page, 'notices')).toContainText(/Найдена несохранённая работа|Unsaved work found/);
  // Действия уведомлений рисует новый вид; в прежнем дорога одна — меню
  await choose(program, page, /^(Файл|File)$/, /^(Стартовый экран|Start screen)$/);
  await expect(start()).toContainText(/Несохранённая работа|Unsaved work/);
});

test('последние варианты: меню и стартовый экран, пропавший файл — с причиной', async () => {
  const [a, b] = [example('uc-05.json', 'a.json'), example('uc-06.json', 'b.json')];
  await launch([a]);
  await expect(status()).toContainText('a.json');
  await pickOpen(b);
  await page.keyboard.press('Control+O');
  await expect(status()).toContainText('b.json');
  await expect.poll(() => (existsSync(join(profile, 'settings.json')) ? readFileSync(join(profile, 'settings.json'), 'utf8') : '')).toContain('b.json');
  await quit();
  unlinkSync(b);
  await launch();
  await expect(start()).toContainText('a.json');
  await expect.poll(async () => (await hello()).lists.recent?.map(({ name, problem }) => [name, problem?.reason])).toEqual([
    ['b.json', 'file_not_found'], ['a.json', undefined],
  ]);
  await start().getByRole('button', { name: 'b.json' }).dispatchEvent('click');
  await expect(part(page, 'notices')).toContainText(/Файл не найден|File not found/);
  await expect(start()).toHaveCount(1);
  await start().getByRole('button', { name: 'a.json' }).dispatchEvent('click');
  await expect(status()).toContainText('a.json');
  await expect(start()).toHaveCount(0);
});

test('примеры: со стартового экрана и из меню; правка — в черновик, «Сохранить как» — свой файл', async () => {
  await launch();
  await start().getByRole('button', { name: /^(ПИ-регулятор и ограничение привода|PI controller with actuator saturation)$/ }).dispatchEvent('click');
  await expect(start()).toHaveCount(0);
  await expect(status()).toContainText(/без имени|untitled|unnamed/i);
  await expect(status()).toContainText(/ПИ-регулятор и ограничение привода|PI controller with actuator saturation/);
  await expect(part(page, 'notices')).toContainText(/насыщение интегратора|integrator windup/);
  const { pins, variant } = (await hello()).snapshot;
  expect([pins.length, variant.letters.A]).toEqual([1, '4']);
  // Имя не из списка и путь главный процесс не принимает
  expect((await send({ t: 'file.example', id: '../../package' })).ok).toBe(false);
  await setA('6');
  await expect.poll(drafts, { timeout: 10_000 }).toHaveLength(1);
  const path = join(profile, 'мой привод.json');
  await program.evaluate(({ dialog }, chosen) => {
    Object.assign(dialog, { showSaveDialog: () => Promise.resolve({ canceled: false, filePath: chosen }) });
  }, path);
  await page.keyboard.press('Control+S');
  await expect(status()).toContainText('мой привод.json');
  expect(readFileSync(path, 'utf8')).toMatch(/"A": "6"[^]*"snapshots"/);
  await expect.poll(drafts, { timeout: 10_000 }).toEqual([]);
  await page.getByRole('menuitem', { name: /^(Файл|File)$/ }).dispatchEvent('click');
  await page.getByRole('menuitem', { name: /^(Сервопривод под нагрузкой|Servo drive under load)$/ }).dispatchEvent('click');
  await expect(status()).toContainText(/без имени|untitled|unnamed/i);
  expect(await letterA()).toBe('1');
  await expect(start()).toHaveCount(0);
  await expect(part(page, 'notices')).toContainText(/на 4-й секунде|at 4 s/);
  await expect(part(page, 'notices')).not.toContainText(/насыщение интегратора|integrator windup/);
});

test('переносный режим: списка последних нет', async () => {
  await launch([example('uc-05.json', 'a.json')], { TAY4_PORTABLE: '1' });
  await expect(status()).toContainText('a.json');
  expect((await hello()).lists.recent).toBeNull();
  await quit();
  expect(existsSync(join(profile, 'settings.json')) ? readFileSync(join(profile, 'settings.json'), 'utf8') : '').not.toContain('a.json');
});

test('снимок — в файле: закрепили, вышли, открыли — на месте', async () => {
  const path = example('uc-05.json', 'a.json');
  await launch([path]);
  await expect(status()).toContainText('a.json');
  await send({ t: 'pins.hold', resume: null });
  await quit();
  expect(readFileSync(path, 'utf8')).toContain('"snapshots"');
  await launch([path]);
  await expect(status()).toContainText('a.json');
  await expect.poll(async () => (await hello()).snapshot.pins.length).toBe(1);
});

test('файлы мышью: первый — в это окно, остальные — в свои; папка — отказ с причиной', async () => {
  const [a, b] = [example('uc-05.json', 'a.json'), example('uc-06.json', 'b.vrt.json')];
  await launch();
  const drop = async (...paths: string[]) => {
    await page.evaluate(() => {
      const own = document.createElement('input');
      Object.assign(own, { type: 'file', multiple: true });
      own.setAttribute('aria-label', 'мышь');
      document.body.append(own);
    });
    await page.getByLabel('мышь').setInputFiles(paths);
    await page.evaluate(() => {
      const own = document.querySelector<HTMLInputElement>('[aria-label="мышь"]');
      const data = new DataTransfer();
      for (const file of own?.files ?? []) data.items.add(file);
      const fire = (type: string) => window.dispatchEvent(new DragEvent(type, { dataTransfer: data, bubbles: true, cancelable: true }));
      if (fire('dragover') || fire('drop')) throw new Error('файл ушёл браузеру');
      own?.remove();
    });
  };
  const next = program.waitForEvent('window');
  await drop(a, b);
  await expect(status()).toContainText('a.json');
  await expect(status(await next)).toContainText('b.vrt.json');
  // Собранный страницей файл пути не имеет, и главный процесс его не видит
  await page.evaluate(() => {
    const data = new DataTransfer();
    data.items.add(new File(['{}'], 'C:\\чужой.json'));
    window.dispatchEvent(new DragEvent('drop', { dataTransfer: data, bubbles: true, cancelable: true }));
  });
  await setA('5');
  expect(await letterA()).toBe('5');
  await expect(page.getByRole('dialog')).toHaveCount(0);
});

test('компьютер выключают: вопросов нет, всё незаписанное — на диске до снятия процесса', async () => {
  const path = example('uc-05.json', 'a.json');
  await launch();
  await setA('6');
  const next = program.waitForEvent('window');
  expect(await again(path)).toBe(0);
  const other = await next;
  await expect(status(other)).toContainText('a.json');
  await setA('7', other);
  // Сигнал подменён: настоящий гасит компьютер
  await program.evaluate(({ BrowserWindow, powerMonitor }) => {
    const [window] = BrowserWindow.getAllWindows();
    if (process.platform !== 'win32') return void powerMonitor.emit('shutdown');
    window?.emit('query-session-end', {});
    window?.emit('session-end', {});
  });
  const saved = drafts().map((name) => readFileSync(join(profile, 'drafts', name), 'utf8')).join('') + readFileSync(path, 'utf8');
  expect(saved).toMatch(/"A": "6"/);
  expect(saved).toMatch(/"A": "7"/);
  expect(existsSync(join(profile, 'running'))).toBe(false);
  await expect(page.getByRole('dialog')).toHaveCount(0);
  await kill();
  await launch();
  const { crashed, drafts: left } = (await hello()).lists;
  expect(crashed).toBe(false);
  expect(left.map(({ name }) => name)).toContain(null);
});

test('случайные цепочки: сняли в любой миг — правка старше срока автозаписи цела', async () => {
  test.setTimeout(240_000);
  let state = 611;
  const dice = (n: number) => {
    state = (Math.imul(state, 1103515245) + 12345) >>> 0;
    return (state >>> 8) % n;
  };
  const wait = (ms: number) => new Promise<void>((done) => void setTimeout(done, ms));
  for (let round = 0; round < 8; round += 1) {
    const named = dice(2) === 0;
    const path = example('uc-05.json', `${round}.json`);
    writeFileSync(path, readFileSync(path, 'utf8').replace(/"A": "[^"]*"/, '"A": "0"'));
    rmSync(join(profile, 'drafts'), { recursive: true, force: true });
    await launch(named ? [path] : []);
    if (named) await expect(status()).toContainText(`${round}.json`);
    const said: [text: number, at: number][] = [];
    for (let i = 1 + dice(5); i > 0; i -= 1) {
      const text = 100 * (round + 1) + said.length;
      await setA(String(text));
      said.push([text, Date.now()]);
      await wait(dice(900));
    }
    await wait(dice(1500));
    const killed = Date.now();
    await kill();
    // Срок — секунда от первой незаписанной правки и время самой записи
    const safe = said.filter(([, at]) => killed - at > 1000 + 700).at(-1)?.[0] ?? 0;
    const places = [readFileSync(path, 'utf8'), ...drafts().filter((n) => n.endsWith('.json')).map((n) => readFileSync(join(profile, 'drafts', n), 'utf8'))];
    const found = Math.max(...places.map((text) => Number(/"A": "([\d.]+)"/.exec(text)?.[1] ?? 0)));
    expect(found, `круг ${round}, ${named ? 'с файлом' : 'без имени'}`).toBeGreaterThanOrEqual(safe);
  }
  await launch();
});

test('файл из аргументов не прочитать: вопрос задаёт окно, один раз, а не система', async () => {
  await launch([join(profile, 'нет такого.json')]);
  const dialog = page.getByRole('dialog');
  await expect(dialog).toContainText('нет такого.json');
  // Второй привет того же окна вопроса не повторяет
  await hello();
  await dialog.getByRole('button', { name: 'OK' }).dispatchEvent('click');
  await expect(dialog).toHaveCount(0);
  await expect(status()).toContainText(/без имени|untitled|unnamed/i);
});
