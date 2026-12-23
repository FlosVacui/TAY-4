// Главный процесс: сеансы, окна, надзор за ядром (arc42, раздел 5.3). Не считает
// и N-API не загружает. Файлы вариантов, замок экземпляра и настройки — 4.5, 5.9.
import { readFileSync, writeSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import type { IpcMainEvent, IpcMainInvokeEvent } from 'electron';
import { BrowserWindow, Menu, app, dialog, ipcMain, session } from 'electron';
import { WasmCore, problem } from '../contract';
import { Supervisor } from '../core-host';
import { Dictionary } from '../i18n';
import type { AnyCommand, CommandReply, CoreState } from '../session';
import { DEFAULT_SETTINGS, SessionHost, isOutside, parseCommand } from '../session';
import type { CoreNews, Fault, Hello } from './bridge';
import { CHANNELS, ORIGIN } from './bridge';
import { nodeClock } from './clock';
import { CoreLink } from './core-link';
import { folders, programFolder } from './folders';
import { Journal, faultName } from './journal';
import { harden, lockContents, registerScheme } from './security';
import { senderOf } from './trust';
import type { Reopen } from './windows';
import { CrashCount } from './windows';

const here = dirname(fileURLToPath(import.meta.url));
/** Проверки без экрана: окна не показываются. В собранной программе не действует. */
const hidden = !app.isPackaged && process.env.TAY4_HIDDEN === '1';
const native = app.isPackaged
  ? join(process.resourcesPath, 'native', 'tay4_node.node')
  : (process.env.TAY4_NATIVE ?? join(here, '../../native/tay4_node.node'));

const place = folders(
  programFolder(app.getPath('exe'), process.env, process.platform),
  app.getPath('appData'),
  app.getPath('temp'),
);
// Проверка даёт свою папку и сама её удаляет
const chromium = hidden
  ? (process.env.TAY4_PROFILE ?? `${place.chromium}-test-${process.pid}`)
  : place.chromium;
app.setPath('userData', chromium);
app.setPath('sessionData', chromium);
const journal = new Journal(hidden ? join(chromium, 'control.log') : place.journal);

/** Хоть одно окно открылось: до этого сбой запуска заканчивает программу. */
let started = false;
let failing = false;
let faults = 0;

/**
 * Программа не открылась: сообщение и выход с кодом 1. Без этого остался бы
 * процесс без окна.
 */
function fail(): void {
  if (failing) return;
  failing = true;
  // app.exit служебный процесс не гасит: он остался бы без хозяина
  supervisor.stop();
  if (!hidden) showFault();
  app.exit(1);
}

function showFault(): void {
  const text = new Dictionary(app.isReady() ? language() : 'ru').message(problem('MSG-067'));
  dialog.showErrorBox('ТАУ-4: CONTROL', [text.title, text.text, text.todo].filter(Boolean).join('\n'));
}

/** Непойманное исключение: журнал и сообщение, а не английский текст. */
function caught(error: unknown): void {
  journal.write({ e: 'fault', where: 'main', name: faultName(error) });
  // В журнале только имя: на разработке нужен и весь стек
  if (hidden) writeSync(2, `${error instanceof Error ? error.stack : String(error)}\n`);
  if (!started) return fail();
  faults += 1;
  // Сбой в таймере повторялся бы без конца
  if (faults > 20) return;
  for (const { window, greeted } of windows.values()) {
    if (greeted && !window.isDestroyed()) window.webContents.send(CHANNELS.notice, problem('MSG-067'));
  }
}

/** Модуль собран: дальше сбои ловит он, а не `main.ts`. */
export function takeOver(): void {
  process.on('uncaughtException', caught);
  process.on('unhandledRejection', caught);
}

registerScheme();
lockContents();

interface Opened {
  window: BrowserWindow;
  session: number;
  /** Открыто после падения: закреплённые кривые потеряны (MSG-069). */
  reopened: boolean;
  careful: boolean;
  /** Страница поздоровалась: раньше порт отдавать некому. */
  greeted: boolean;
}

/** По номеру содержимого: так проверяется отправитель. */
const windows = new Map<number, Opened>();
const crashes = new Map<number, CrashCount>();
let host: SessionHost;
let core: CoreLink | null = null;
let news: CoreNews = { n: 0, state: { t: 'starting' } };

/** Новое состояние ядра. Окнам уходит оно же. */
function announce(state: CoreState): void {
  news = { n: news.n + 1, state };
  for (const { window, greeted } of windows.values()) {
    if (greeted) window.webContents.send(CHANNELS.core, news);
  }
}

const supervisor = new Supervisor(
  () => new CoreLink(join(here, 'core-process.js'), native, journal),
  {
    ready(process) {
      core = process as CoreLink;
      journal.write({ e: 'core', state: 'ready' });
      for (const opened of windows.values()) if (opened.greeted) connect(opened.window);
      announce({ t: 'ready' });
    },
    lost(reason, final) {
      core = null;
      const { msg, reason: why } = reason;
      journal.write({ e: 'core', state: final ? 'off' : 'lost', ...(msg && { msg }), ...(why && { reason: why }) });
      // Окно узнаёт причину сразу: на вкладке остаётся готовая часть
      announce({ t: 'lost', problem: reason });
      // Новое окно увидит уже запуск: процесс поднимают снова
      if (!final) news = { n: news.n + 1, state: { t: 'starting' } };
    },
  },
  nodeClock,
);

/** Отдать окну порт к ядру: один на окно и процесс. */
function connect(window: BrowserWindow): void {
  if (core) window.webContents.postMessage(CHANNELS.port, null, [core.openPort()]);
}

/** Страница окна не открылась. Других окон нет — программа не запустилась. */
function dead(opened: Opened): void {
  if (!started) return fail();
  if (!hidden) showFault();
  opened.window.destroy();
}

function openWindow(id: number, how: Reopen | 'first' = 'first'): void {
  const window = new BrowserWindow({
    width: 1280,
    height: 720,
    minWidth: 800,
    minHeight: 480,
    show: false,
    title: 'ТАУ-4: CONTROL',
    webPreferences: {
      preload: join(here, 'preload.cjs'),
      sandbox: true,
      contextIsolation: true,
      nodeIntegration: false,
      webSecurity: true,
      spellcheck: false,
      devTools: !app.isPackaged,
      // Раздел без persist: живёт в памяти, на диске общего ПК следов нет
      partition: 'tay4',
    },
  });
  const { webContents } = window;
  const contentsId = webContents.id;
  const opened: Opened = {
    window,
    session: id,
    reopened: how !== 'first',
    careful: how === 'careful',
    greeted: false,
  };
  windows.set(contentsId, opened);
  journal.write({ e: 'window', state: how === 'careful' ? 'careful' : 'open' });
  const off = host.subscribe(id, (snapshot) => {
    // Первый снимок страница берёт из hello
    if (opened.greeted) webContents.send(CHANNELS.snapshot, snapshot);
  });
  // Масштаб страницы жестом — не дело оболочки. До загрузки кадра ещё нет
  webContents.once('did-finish-load', () => {
    webContents.setVisualZoomLevelLimits(1, 1).catch(() => undefined);
  });
  window.once('ready-to-show', () => {
    if (!hidden) window.show();
  });
  // Моста нет — страница о себе не скажет
  webContents.on('preload-error', (_, __, error) => {
    journal.write({ e: 'fault', where: 'window', name: faultName(error) });
    dead(opened);
  });
  // Свой протокол ответил 404: для Electron это удачная загрузка пустой страницы
  webContents.once('did-navigate', (_, __, code) => {
    if (code < 400) return;
    journal.write({ e: 'fault', where: 'window', name: 'pageMissing' });
    dead(opened);
  });
  webContents.on('render-process-gone', () => {
    journal.write({ e: 'window', state: 'gone' });
    host.windowGone(id);
    const count = crashes.get(id) ?? new CrashCount();
    crashes.set(id, count);
    const next = count.next(nodeClock.now());
    windows.delete(contentsId);
    off();
    if (next === 'refuse') {
      journal.write({ e: 'window', state: 'refused' });
      // Сохранить вариант отсюда можно будет с 5.9
      if (!hidden) dialog.showErrorBox('ТАУ-4: CONTROL', 'Окно закрылось три раза за минуту.');
      host.close(id);
    } else openWindow(id, next);
    window.destroy();
  });
  window.on('closed', () => {
    if (!windows.delete(contentsId)) return;
    off();
    host.close(id);
  });
  window.loadURL(`${ORIGIN}/index.html`).catch((error: unknown) => {
    // Окно закрыли или упало раньше, чем страница загрузилась: это не сбой
    if (!windows.has(contentsId)) return;
    journal.write({ e: 'fault', where: 'window', name: faultName(error) });
    dead(opened);
  });
}

/** Окно, от которого пришло сообщение, или `null` — отправителю не верим. */
const sender = (event: IpcMainInvokeEvent | IpcMainEvent) => senderOf(event, windows);

const refused: CommandReply = { ok: false, problem: problem('MSG-067', 'badRequest') };

function outside(command: AnyCommand, from: Opened): CommandReply {
  switch (command.t) {
    case 'shell.quit':
      app.quit();
      break;
    case 'shell.restartCore':
      // Живое ядро не перезапускают: счёт всех окон пропал бы. Кнопки тогда нет
      if (news.state.t !== 'lost') return refused;
      announce({ t: 'starting' });
      supervisor.start();
      break;
    case 'shell.window': {
      const opened = host.open();
      if (opened) openWindow(opened.id);
      break;
    }
    case 'shell.saveLog':
      void dialog.showSaveDialog(from.window, { defaultPath: 'control.log' }).then((answer) => {
        if (!answer.canceled) journal.copyTo(answer.filePath);
      });
      break;
    default:
      // Варианты на диске — 5.9: открыть и сохранить их пока нечем
      return { ok: false, problem: problem('MSG-034', 'notReady', { severity: 'info' }) };
  }
  return { ok: true, version: host.get(from.session)?.snapshot.version ?? 0 };
}

ipcMain.handle(CHANNELS.hello, (event): Hello | null => {
  const from = sender(event);
  const snapshot = from && host.get(from.session)?.snapshot;
  if (!from || !snapshot) return null;
  // Страница загружена: порт дойдёт
  from.greeted = true;
  started = true;
  connect(from.window);
  const mac = process.platform === 'darwin';
  const { careful, reopened } = from;
  return { snapshot, core: news, version: app.getVersion(), mac, careful, reopened };
});

ipcMain.handle(CHANNELS.command, (event, raw: unknown): CommandReply => {
  const from = sender(event);
  const command = parseCommand(raw);
  if (!from || !command) return refused;
  return isOutside(command) ? outside(command, from) : host.run(from.session, command);
});

ipcMain.on(CHANNELS.fault, (event, raw: unknown) => {
  const from = sender(event);
  if (!from) return;
  const { name, fatal } = (raw ?? {}) as Partial<Fault>;
  journal.write({ e: 'fault', where: 'window', name: typeof name === 'string' ? name : '?' });
  if (fatal !== true) return;
  // Окно поздоровалось, но вид не собрало: первым окном это — сбой запуска
  if (windows.size === 1) started = false;
  dead(from);
});

/** Язык системы, если он есть в программе. */
function language(): 'ru' | 'en' {
  const system = app.getPreferredSystemLanguages().map((name) => name.slice(0, 2));
  return system.find((name) => name === 'ru' || name === 'en') ?? 'ru';
}

const whenReady = () => {
  // Без меню у Electron нет своих сочетаний (Ctrl+R, F11); на macOS без него не
  // работают Cmd+C и Cmd+V в полях. Меню из реестра команд — 6.1
  const menu =
    process.platform === 'darwin'
      ? Menu.buildFromTemplate([{ role: 'appMenu' }, { role: 'editMenu' }])
      : null;
  Menu.setApplicationMenu(menu);
  harden(session.fromPartition('tay4'), join(here, '../renderer'));
  const wasm = new WasmCore(new WebAssembly.Module(readFileSync(join(here, 'tay4.wasm'))));
  const insensitive = process.platform !== 'linux';
  host = new SessionHost(wasm, (path) => (insensitive ? path.toLowerCase() : path), {
    ...DEFAULT_SETTINGS,
    lang: language(),
  });
  journal.write({
    e: 'start',
    version: app.getVersion(),
    os: `${process.platform} ${process.getSystemVersion()} ${process.arch}`,
    electron: process.versions.electron,
  });
  supervisor.start();
  const first = host.open();
  if (first) openWindow(first.id);
};
app.whenReady().then(whenReady).catch(caught);

app.on('window-all-closed', () => app.quit());
app.on('will-quit', () => {
  supervisor.stop();
  journal.write({ e: 'quit' });
});
