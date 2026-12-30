// Главный процесс: сеансы, окна, файлы вариантов, надзор за ядром (arc42, раздел
// 5.3). Не считает и N-API не загружает. Папки и замок экземпляра — `standing.ts`.
import { writeSync } from 'node:fs';
import { mkdir, readFile, rename } from 'node:fs/promises';
import { basename, dirname, isAbsolute, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import type { IpcMainEvent, IpcMainInvokeEvent } from 'electron';
import { BrowserWindow, ClipboardItem, Menu, app, clipboard, dialog, ipcMain, powerMonitor, session, shell } from 'electron';
import type { Problem } from '../contract';
import { WasmCore, problem } from '../contract';
import { Supervisor } from '../core-host';
import type { Key } from '../i18n';
import { Dictionary, entry } from '../i18n';
import type { CommandReply, Content, CoreState, FileCommand, FileLists, ShellCommand, Snapshot, SystemMenu } from '../session';
import { DEFAULT_SETTINGS, SessionHost, isOutside, parseCommand, readSettings } from '../session';
import type { CoreNews, Fault, Hello, Hush, Notice, Question, Shown } from './bridge';
import { CHANNELS, ORIGIN } from './bridge';
import { nodeClock } from './clock';
import { CoreLink } from './core-link';
import { diskProblem, unanswered } from './disk';
import { Documents } from './documents';
import { Drafts } from './drafts';
import { Exports } from './exports';
import { Journal, faultName } from './journal';
import { Mark } from './mark';
import { FILES_LIMIT } from './instance';
import { menuTemplate } from './menu';
import { FIRST_WAIT, Preferences } from './preferences';
import { Recent } from './recent';
import { decimalOf } from './region';
import { harden, lockContents, registerScheme } from './security';
import { closeDoors, hidden, onVisit, own, place, standing } from './standing';
import { senderOf } from './trust';
import type { Reopen } from './windows';
import { CrashCount } from './windows';

const here = dirname(fileURLToPath(import.meta.url));
const native = app.isPackaged
  ? join(process.resourcesPath, 'native', 'tay4_node.node')
  : (process.env.TAY4_NATIVE ?? join(here, '../../native/tay4_node.node'));

/** Папка настроек наша: чужие черновики, отметку и файл настроек без замка не трогают. */
const first = standing === 'first';
const journal = new Journal(place.journal, nodeClock);
const preferences = new Preferences(
  place.settings,
  nodeClock,
  (reason) => tellAll({ problem: reason, kind: 'warn', actions: [] }),
  !first,
);
/** Читаются, пока готовится Electron. */
const saved = preferences.read();
const recent = new Recent(nodeClock, (store) => {
  if (store && first) preferences.write({ recent: recent.paths });
  tellLists();
});
const drafts = new Drafts(place.drafts, nodeClock);
const mark = new Mark(place.mark, nodeClock);
let crashed = false;

/** Прочитать, что осталось от прошлых запусков. Окно этого не ждёт: списки придут потом. */
async function recall(): Promise<void> {
  if (first) {
    const found = drafts.find().catch((error: unknown) => {
      journal.write({ e: 'file', action: 'draft', code: diskProblem(error).reason });
    });
    crashed = await mark.raise();
    if (crashed) journal.write({ e: 'crashed' });
    await found;
    tellLists();
    // Стартового экрана нет: программу открыли файлом
    if (own.files.length > 0 && drafts.list.length > 0) {
      tellAll({ problem: problem('MSG-070', undefined, { severity: 'warning' }), kind: 'warn', actions: ['file.start'] });
    }
  }
  if (place.portable) return;
  recent.load((await saved)?.recent);
  await recent.checkAll();
}

const lists = (): FileLists => ({ recent: place.portable ? null : recent.list, drafts: drafts.list, crashed });
function tellLists(): void {
  for (const { window, greeted } of windows.values()) {
    if (greeted && !window.isDestroyed()) window.webContents.send(CHANNELS.lists, lists());
  }
}
/** Меню рисует система. Проверка включает это и на Windows. */
const mac = process.platform === 'darwin' || (hidden && process.env.TAY4_MAC === '1');

/** Сколько ждать последние ответы диска при выходе, мс. */
const LAST_WAIT = 1000;
/** Дождаться дела, но не дольше срока. */
const within = (work: () => Promise<void>): Promise<void> =>
  Promise.race([work(), pause(LAST_WAIT)]);
const pause = (ms: number): Promise<void> => new Promise((done) => void setTimeout(done, ms));
/** Диск ответил на всё, журнал и настройки записаны. */
async function lastCalls(): Promise<void> {
  await Promise.all([journal.idle(), preferences.finish(), first && mark.lower()]);
  while (unanswered() > 0) await pause(10);
}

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
  closeDoors();
  // app.exit служебный процесс не гасит: он остался бы без хозяина
  supervisor.stop();
  if (!hidden) showFault();
  // Причина — в журнале, но ждать его диск дольше срока незачем
  void within(() => journal.idle()).then(() => app.exit(1));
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
  tellAll({ problem: problem('MSG-067'), kind: 'error', actions: [] });
}

/** Уведомление во все открытые окна; страница ещё не готова — подождёт её. */
function tellAll(notice: Notice): void {
  for (const { window, greeted, late } of windows.values()) {
    if (!greeted) late.push(notice);
    else if (!window.isDestroyed()) window.webContents.send(CHANNELS.notice, notice);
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
  /** Открыто без файла. */
  start: boolean;
  /** Страница поздоровалась: раньше порт отдавать некому. */
  greeted: boolean;
  /** Уведомления, которые пришли раньше страницы. */
  late: (Notice | Hush | Shown)[];
  /** macOS: меню этого окна. */
  menu: SystemMenu;
  /** Страница не отвечает: ответа на вопрос от неё не дождаться. */
  hung: boolean;
  /** `asked` — идут вопросы перед закрытием, `agreed` — закрывать можно, `dead` —
   * страницы нет, вариант сохраняется без неё. */
  closing: 'no' | 'asked' | 'agreed' | 'dead';
}

/** По номеру содержимого: так проверяется отправитель. */
const windows = new Map<number, Opened>();
const crashes = new Map<number, CrashCount>();
let host: SessionHost;
let documents: Documents;
let outputs: Exports;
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

/** Страница окна не открылась. Терять нечего и окон ещё не было — программа не запустилась. */
function dead(opened: Opened): void {
  if (!started && documents.settled(opened.session)) return fail();
  if (opened.closing === 'dead') return;
  opened.closing = 'dead';
  // Есть что спасать: дальше сбой — повод для журнала, а не для выхода
  started = true;
  if (!hidden) showFault();
  toSystem(opened.window);
  rescue(opened.session, () => opened.window.destroy());
}

/** Сеансов без окна, которые ещё сохраняются: программа их ждёт. */
let rescuing = 0;
let quitAfterRescue = false;

/** Страницы нет: незаписанное сохраняется системными диалогами, потом `done`. */
function rescue(id: number, done: () => void): void {
  rescuing += 1;
  const { t } = words();
  // Обычный системный диалог мог и сломаться: showErrorBox — самый простой
  const say = (text: string) => dialog.showErrorBox('ТАУ-4: CONTROL', text);
  const told = documents.rescue(id).then(
    (path) => path !== null && say(t('app.rescued', { path })),
    (error: unknown) => {
      caught(error);
      say(t('app.notRescued'));
    },
  );
  void told.catch(caught).then(() => {
    rescuing -= 1;
    done();
    if (rescuing === 0 && (quitAfterRescue || windows.size === 0)) app.quit();
  });
}

// ------------------------------------------------------------- вопросы о файлах

/** Вопрос в окне и кто ждёт ответа. */
interface Pending {
  window: BrowserWindow;
  reason: Problem;
  buttons: readonly Key[];
  answer(button: Key | null): void;
  /** Страница вопрос уже получила. */
  sent: boolean;
}
const questions = new Map<number, Pending>();
let lastQuestion = 0;

const openedOf = (id: number): Opened | undefined =>
  [...windows.values()].find((opened) => opened.session === id && !opened.window.isDestroyed());

/**
 * Вопрос в окне; окна нет или оно зависло — системный. Страница ещё грузится — вопрос её
 * ждёт, если только окно не закрывают: тогда ждать нечего.
 */
function ask(id: number, reason: Problem, own?: readonly Key[]): Promise<Key | null> {
  const buttons = own ?? entry(reason.msg ?? 'MSG-067').buttons;
  const opened = openedOf(id);
  const waits = opened?.greeted || (opened?.closing === 'no' && quitting === 'no');
  if (!opened || !waits || opened.hung || opened.closing === 'dead') return askSystem(reason, buttons);
  const question: Question = { id: ++lastQuestion, problem: reason, buttons };
  return new Promise((answer) => {
    questions.set(question.id, { window: opened.window, reason, buttons, answer, sent: opened.greeted });
    if (opened.greeted) opened.window.webContents.send(CHANNELS.ask, question);
  });
}

/** Тот же вопрос системным окном: странице отвечать нечем. */
async function askSystem(reason: Problem, buttons: readonly Key[]): Promise<Key | null> {
  const book = words();
  const { title, text, todo } = book.message(reason);
  // Esc — отмена, а где её нет — выбор файла: он ничего не теряет
  const cancel = buttons.indexOf('dlg.cancel');
  const { response } = await dialog.showMessageBox({
    type: 'warning',
    title: 'ТАУ-4: CONTROL',
    message: title,
    detail: [text, todo].filter(Boolean).join('\n'),
    buttons: buttons.map((key) => book.t(key)),
    cancelId: cancel < 0 ? Math.max(buttons.indexOf('dlg.saveAs'), 0) : cancel,
    noLink: true,
  });
  return buttons[response] ?? null;
}

/** Страница больше не ответит: её вопросы задаёт система. */
function toSystem(window: BrowserWindow): void {
  for (const [id, pending] of questions) {
    if (pending.window !== window) continue;
    questions.delete(id);
    askSystem(pending.reason, pending.buttons).then(pending.answer, (error: unknown) => {
      caught(error);
      pending.answer(null);
    });
  }
}

/** Ответ окна: только на свой вопрос и только кнопкой из каталога. */
function answered(from: Opened, id: number, button: string | null): boolean {
  const pending = questions.get(id);
  if (pending?.window !== from.window) return false;
  const known = pending.buttons.find((key) => key === button) ?? null;
  if (button !== null && known === null) return false;
  questions.delete(id);
  pending.answer(known);
  return true;
}

function dropQuestions(window: BrowserWindow): void {
  for (const [id, pending] of questions) {
    if (pending.window !== window) continue;
    questions.delete(id);
    pending.answer(null);
  }
}

const words = () => new Dictionary(host.settings.lang);

function createDocuments(core: WasmCore): Documents {
  const filter = (name: Key, ...extensions: string[]) => ({ name: words().t(name), extensions });
  return new Documents(
    host,
    core,
    nodeClock,
    {
      async pickOpen(id, folder) {
        const options: Electron.OpenDialogOptions = {
          defaultPath: folder,
          properties: ['openFile'],
          filters: [filter('file.variants', 'json', 'vrt'), filter('file.all', '*')],
        };
        const window = openedOf(id)?.window;
        const answer = await (window ? dialog.showOpenDialog(window, options) : dialog.showOpenDialog(options));
        return answer.canceled ? null : (answer.filePaths[0] ?? null);
      },
      async pickSave(id, path, kind) {
        const own = [filter('file.v3', 'json'), filter('file.vrt', 'vrt')];
        const options: Electron.SaveDialogOptions = {
          defaultPath: path,
          properties: ['showOverwriteConfirmation'],
          filters: kind === 'own' ? own : [filter('file.control2', 'json')],
        };
        const window = openedOf(id)?.window;
        const answer = await (window ? dialog.showSaveDialog(window, options) : dialog.showSaveDialog(options));
        return answer.canceled || answer.filePath === '' ? null : answer.filePath;
      },
      ask,
      notify: tell,
      open: (id) => openWindow(id),
      activate,
      words,
      caught,
      log: (action, code) => journal.write({ e: 'file', action, code }),
    },
    place.variants,
    undefined,
    { drafts, recent, changed: tellLists, trash, shown: (id, example) => tell(id, { example }) },
  );
}

/** В корзину системы. Проверка пользовательской корзины не трогает: у неё своя папка. */
async function trash(path: string): Promise<void> {
  if (!hidden) return shell.trashItem(path);
  if (process.env.TAY4_NO_TRASH === '1') throw new Error('корзины нет');
  const bin = join(dirname(dirname(path)), 'корзина');
  await mkdir(bin, { recursive: true });
  await rename(path, join(bin, basename(path)));
}

/** Новое окно без файла. */
function openEmpty(): number | null {
  const opened = host.open();
  if (!opened) return null;
  documents.attach(opened.id);
  openWindow(opened.id, 'first', true);
  return opened.id;
}

/** Файлы, которые открываются за раз. О лишних и о тех, у кого нет пути, говорится. */
function accepted(id: number, files: readonly unknown[]): string[] {
  const good = files.filter((path): path is string => typeof path === 'string' && isAbsolute(path)).slice(0, FILES_LIMIT);
  const count = files.length - good.length;
  if (count > 0) tell(id, { problem: { reason: 'files_skipped', args: { count }, severity: 'warning' }, kind: 'warn', actions: [] });
  return good;
}

/** Уведомление окну; страница ещё не поздоровалась — подождёт. */
function tell(id: number, notice: Notice | Hush | Shown): void {
  const opened = openedOf(id);
  if (opened?.greeted) opened.window.webContents.send(CHANNELS.notice, notice);
  else opened?.late.push(notice);
}

/** Просьба второго запуска или проводника: она уже принята. */
function visited(files: readonly string[]): void {
  if (files.length === 0) return void openEmpty();
  const ids = [...windows.values()].filter(({ closing }) => closing === 'no').map((opened) => opened.session);
  const active = BrowserWindow.getFocusedWindow();
  const near = [...windows.values()].find(({ window }) => window === active)?.session;
  const id = ids.find((one) => documents.blank(one)) ?? (near !== undefined && ids.includes(near) ? near : ids[0]) ?? openEmpty();
  if (id === null) return;
  activate(id);
  documents.openFiles(id, accepted(id, files)).catch(caught);
}

function activate(id: number): void {
  const window = openedOf(id)?.window;
  // Невидимое окно проверки фокусом не показываем
  if (!window || hidden) return;
  if (window.isMinimized()) window.restore();
  window.focus();
}

function createExports(): Exports {
  return new Exports(
    nodeClock,
    {
      async pick(id, path, formats) {
        const filters = formats.map((format) => ({ name: words().t(`file.${format}`), extensions: [format] }));
        const window = openedOf(id)?.window;
        if (!window) return null;
        const answer = await dialog.showSaveDialog(window, {
          defaultPath: path,
          properties: ['showOverwriteConfirmation'],
          filters,
        });
        return answer.canceled || answer.filePath === '' ? null : answer.filePath;
      },
      ask,
      notify: tell,
      log: (action, code) => journal.write({ e: 'file', action, code }),
    },
    place.variants,
  );
}

/** Сеанс закрывается насовсем. */
function forget(id: number): void {
  documents.detach(id);
  host.close(id);
}

/** Закрыть окно, если с вариантом всё решено. */
async function closeWindow(opened: Opened): Promise<void> {
  if (opened.closing !== 'no') return;
  opened.closing = 'asked';
  let agreed = false;
  try {
    agreed = await released(opened.session);
  } finally {
    // Пока спрашивали, страница могла пропасть: тогда закрывает не это место
    if (stillAsked(opened)) opened.closing = agreed ? 'agreed' : 'no';
  }
  // С этого мига правки окна не принимаются: сохранять их было бы некому
  if (opened.closing !== 'agreed' || opened.window.isDestroyed()) return;
  // Зависшая страница на обычное закрытие не ответит
  if (opened.hung) opened.window.destroy();
  else opened.window.close();
}

const stillAsked = ({ closing }: Opened): boolean => closing === 'asked';

/** С вариантом всё решено, и после ответа его не правили. */
async function released(id: number): Promise<boolean> {
  for (;;) {
    const left = await documents.leave(id);
    if (left === null) return false;
    if (documents.settled(id, left)) return true;
  }
}

let quitting: 'no' | 'asked' | 'agreed' = 'no';
/** Выход: «Отмена» в любом окне прерывает его целиком (ADR-0005, раздел 5). */
async function quit(): Promise<void> {
  if (quitting !== 'no') return;
  quitting = 'asked';
  const active = BrowserWindow.getFocusedWindow();
  /** С каким вариантом каждого сеанса пользователь согласился расстаться. */
  const left = new Map<number, Content | null>();
  try {
    for (;;) {
      // Пока спрашивали одно окно, другое, уже отпущенное, могли поправить:
      // выход — только когда решено со всеми сразу
      const open = [...windows.values()].filter(
        // Каждое окно спрашивается хоть раз: поверх записанного могла лечь чужая
        // версия. С отпущенным всё решено, и ответить ему уже нечем
        ({ session: id, closing }) =>
          closing !== 'agreed' && (!left.has(id) || !documents.settled(id, left.get(id))),
      );
      const next = open.find(({ window }) => window === active) ?? open[0];
      if (!next) break;
      const variant = await documents.leave(next.session);
      // Сеанс мог закрыться сам, пока его спрашивали
      if (variant === null && host.get(next.session)) return;
      left.set(next.session, variant);
    }
    quitting = 'agreed';
    closeDoors();
  } finally {
    if (stillQuitting()) quitting = 'no';
  }
  for (const { window, hung } of windows.values()) if (hung) window.destroy();
  app.quit();
}
const stillQuitting = (): boolean => quitting === 'asked';

/**
 * Компьютер выключают (ADR-0005, раздел 5, п. 5). `last` — это уже решено; иначе
 * пользователь ещё может передумать, и программа работает дальше.
 */
function shutDown(last: boolean): void {
  documents.saveNow();
  if (!last || quitting === 'agreed') return;
  // Вопросов больше нет: отвечать на них некогда
  quitting = 'agreed';
  closeDoors();
  journal.write({ e: 'shutdown' });
  if (first) mark.lowerNow();
}

function openWindow(id: number, how: Reopen | 'first' = 'first', start = false): void {
  const window = new BrowserWindow({
    width: 1280,
    height: 720,
    minWidth: 800,
    minHeight: 480,
    show: false,
    title: 'ТАУ-4: CONTROL',
    webPreferences: {
      // Окно, которое не показывали, рисует кадр раз в секунду, и поток окна ждёт этого кадра:
      // замеры отзывчивости врали. В память оно рисует с обычной частотой
      offscreen: hidden,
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
    start,
    greeted: false,
    late: [],
    menu: [],
    hung: false,
    closing: 'no',
  };
  windows.set(contentsId, opened);
  journal.write({ e: 'window', state: how === 'careful' ? 'careful' : 'open' });
  /** Окон бывает несколько: на панели задач их различает имя файла. */
  const entitle = ({ file: { name, dirty }, variant }: Snapshot) => {
    const title = `${dirty ? '*' : ''}${words().variantName(name, variant.title)} — ${words().t('app.name')}`;
    if (title !== window.getTitle()) window.setTitle(title);
  };
  const off = host.subscribe(id, (snapshot) => {
    // Первый снимок страница берёт из hello
    if (opened.greeted) webContents.send(CHANNELS.snapshot, snapshot);
    entitle(snapshot);
  });
  const current = host.get(id)?.snapshot;
  if (current) entitle(current);
  // Именно у окна: событие страницы Electron обрабатывает раньше нас, и её заголовок стирал имя
  window.on('page-title-updated', (event) => event.preventDefault());
  window.on('query-session-end', () => shutDown(false));
  window.on('session-end', () => shutDown(true));
  // Масштаб страницы жестом — не дело оболочки. До загрузки кадра ещё нет
  webContents.once('did-finish-load', () => {
    webContents.setVisualZoomLevelLimits(1, 1).catch(() => undefined);
  });
  if (mac) window.on('focus', () => showMenu(opened));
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
    // Вариант уже сохраняют без страницы
    if (opened.closing === 'dead') return;
    // С вариантом всё решено: открывать окно заново незачем
    if (opened.closing === 'agreed' || quitting === 'agreed') {
      window.destroy();
      return;
    }
    host.windowGone(id);
    const count = crashes.get(id) ?? new CrashCount();
    crashes.set(id, count);
    const next = count.next(nodeClock.now());
    windows.delete(contentsId);
    off();
    dropQuestions(window);
    if (next === 'refuse') {
      journal.write({ e: 'window', state: 'refused' });
      // Окна не будет, а вариант цел: незаписанное сохраняется системными диалогами
      if (!hidden) dialog.showErrorBox('ТАУ-4: CONTROL', words().t('app.windowRefused'));
      rescue(id, () => forget(id));
    } else openWindow(id, next);
    window.destroy();
  });
  window.on('close', (event) => {
    if (opened.closing === 'agreed' || quitting === 'agreed') return;
    // Страница ещё не открылась, и вариант цел: спрашивать не о чем
    if (!opened.greeted && !opened.reopened && documents.settled(id)) return;
    event.preventDefault();
    closeWindow(opened).catch(caught);
  });
  window.on('unresponsive', () => {
    opened.hung = true;
    // На обычное закрытие и на открытый вопрос страница уже не ответит
    if (opened.closing === 'agreed' || quitting === 'agreed') window.destroy();
    else toSystem(window);
  });
  window.on('responsive', () => {
    opened.hung = false;
  });
  window.on('closed', () => {
    dropQuestions(window);
    if (!windows.delete(contentsId)) return;
    off();
    forget(id);
  });
  window.loadURL(`${ORIGIN}/index.html`).catch((error: unknown) => {
    // Окно закрыли или упало раньше, чем страница загрузилась: это не сбой
    if (!windows.has(contentsId)) return;
    journal.write({ e: 'fault', where: 'window', name: faultName(error) });
    dead(opened);
  });
}

/** macOS: меню одно на программу и принадлежит окну в фокусе. */
function showMenu(opened: Opened): void {
  const { window, menu } = opened;
  if (menu.length === 0) return;
  const run = (id: string) => {
    if (!window.isDestroyed()) window.webContents.send(CHANNELS.menu, id);
  };
  Menu.setApplicationMenu(Menu.buildFromTemplate(menuTemplate(menu, words(), run)));
}

/** Окно, от которого пришло сообщение, или `null` — отправителю не верим. */
const sender = (event: IpcMainInvokeEvent | IpcMainEvent) => senderOf(event, windows);

const refused: CommandReply = { ok: false, problem: problem('MSG-067', 'badRequest') };

/** «Сохранить журнал…»: не вышло — причина уведомлением. */
async function saveLog(window: BrowserWindow): Promise<void> {
  const answer = await dialog.showSaveDialog(window, { defaultPath: 'control.log' });
  if (answer.canceled) return;
  try {
    await journal.copyTo(answer.filePath);
  } catch (error) {
    const notice: Notice = { problem: { ...diskProblem(error), severity: 'error' }, kind: 'error', actions: [] };
    if (!window.isDestroyed()) window.webContents.send(CHANNELS.notice, notice);
  }
}

/** PNG — в буфер обмена. В проверке буфер подставной: см. `main.ts`. */
async function copyPicture(id: number, png: Uint8Array): Promise<void> {
  const tellOf = (reason: 'pictureCopied' | 'clipboardFailed', kind: 'ok' | 'error') =>
    tell(id, { problem: { reason, args: {}, severity: kind === 'ok' ? 'info' : 'error' }, kind, actions: [] });
  try {
    await clipboard.write([new ClipboardItem({ 'image/png': new Blob([new Uint8Array(png)], { type: 'image/png' }) })]);
    tellOf('pictureCopied', 'ok');
  } catch {
    // Буфер держит другая программа
    tellOf('clipboardFailed', 'error');
  }
}

function outside(command: FileCommand | ShellCommand, from: Opened): CommandReply | Promise<CommandReply> {
  switch (command.t) {
    case 'shell.answer':
      if (!answered(from, command.id, command.button)) return refused;
      break;
    case 'shell.copy':
      // Буфер обмена пользователя проверка не трогает
      if (!hidden) clipboard.writeText(command.text);
      break;
    case 'shell.copyPicture':
      void copyPicture(from.session, command.png);
      break;
    case 'shell.export':
      outputs.run(from.session, command).catch(caught);
      break;
    case 'shell.quit':
      app.quit();
      break;
    case 'shell.restartCore':
      // Живое ядро не перезапускают: счёт всех окон пропал бы. Кнопки тогда нет
      if (news.state.t !== 'lost') return refused;
      announce({ t: 'starting' });
      supervisor.start();
      break;
    case 'shell.window':
      openEmpty();
      break;
    case 'shell.menu':
      if (!mac) return refused;
      from.menu = command.sections;
      // Невидимое окно проверки фокуса не получает
      if (from.window.isFocused() || windows.size === 1) showMenu(from);
      break;
    case 'shell.saveLog':
      void saveLog(from.window);
      break;
    default:
      return documents.run(from.session, command);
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
  const { careful, reopened, late, start } = from;
  for (const notice of late.splice(0)) from.window.webContents.send(CHANNELS.notice, notice);
  for (const [id, pending] of questions) {
    const { window, reason, buttons } = pending;
    if (window !== from.window || pending.sent) continue;
    pending.sent = true;
    window.webContents.send(CHANNELS.ask, { id, problem: reason, buttons } satisfies Question);
  }
  return { snapshot, core: news, version: app.getVersion(), mac, careful, reopened, lists: lists(), start };
});

ipcMain.on(CHANNELS.drop, (event, raw: unknown) => {
  const from = sender(event);
  if (!from || !Array.isArray(raw) || quitting === 'agreed' || from.closing !== 'no') return;
  documents.openFiles(from.session, accepted(from.session, raw), true).catch(caught);
});

ipcMain.handle(CHANNELS.command, (event, raw: unknown): CommandReply | Promise<CommandReply> => {
  const from = sender(event);
  const command = parseCommand(raw);
  if (!from || !command) return refused;
  // Окно уже отпущено: правку сохранять было бы некому
  if (quitting === 'agreed' || from.closing === 'agreed' || from.closing === 'dead') return refused;
  return isOutside(command) ? outside(command, from) : host.run(from.session, command);
});

ipcMain.on(CHANNELS.fault, (event, raw: unknown) => {
  const from = sender(event);
  if (!from) return;
  const { name, fatal } = (raw ?? {}) as Partial<Fault>;
  journal.write({ e: 'fault', where: 'window', name: typeof name === 'string' ? name : '?' });
  if (fatal !== true) return;
  // Окно поздоровалось, но вид не собрало: первым окном это — сбой запуска
  if (windows.size === 1 && !from.reopened) started = false;
  dead(from);
});

/** Язык системы, если он есть в программе. */
function language(): 'ru' | 'en' {
  // Проверки идут на обоих языках, какой бы ни был у системы
  const asked = hidden ? process.env.TAY4_LANG : undefined;
  if (asked === 'ru' || asked === 'en') return asked;
  const system = app.getPreferredSystemLanguages().map((name) => name.slice(0, 2));
  return system.find((name) => name === 'ru' || name === 'en') ?? 'ru';
}

const whenReady = async () => {
  // Без меню у Electron нет своих сочетаний (Ctrl+R, F11). На macOS без него не
  // работают Cmd+C и Cmd+V в полях: своё меню пришлёт окно, до него — это
  const menu =
    mac
      ? Menu.buildFromTemplate([{ role: 'appMenu' }, { role: 'editMenu' }])
      : null;
  Menu.setApplicationMenu(menu);
  harden(session.fromPartition('tay4'), join(here, '../renderer'));
  // Не разом: просьбы второго запуска принимаются и сейчас
  const wasm = new WasmCore(await WebAssembly.compile(await readFile(join(here, 'tay4.wasm'))));
  // Диск молчит — окно открывается с умолчаниями, а прочитанное позже догоняет его
  const region = hidden ? language() : app.getSystemLocale();
  const defaults = { ...DEFAULT_SETTINGS, lang: language(), csvSign: decimalOf(region) };
  const late = Symbol('поздно');
  const found = await Promise.race([saved, pause(FIRST_WAIT).then(() => late)]);
  host = new SessionHost(wasm, readSettings(found, defaults), (patch) => preferences.write(patch));
  if (found === late) void saved.then((raw) => raw && host.adopt(readSettings(raw, defaults)));
  documents = createDocuments(wasm);
  outputs = createExports();
  journal.write({
    e: 'start',
    version: app.getVersion(),
    os: `${process.platform} ${process.getSystemVersion()} ${process.arch}`,
    electron: process.versions.electron,
  });
  if (!first) journal.write({ e: 'alone' });
  supervisor.start();
  // Windows о выключении говорит окнам, остальные — программе
  powerMonitor.on('shutdown', () => shutDown(true));
  if (own.files.length === 0) openEmpty();
  else {
    const session = host.open();
    if (session) {
      documents.attach(session.id);
      openWindow(session.id);
      documents.openFiles(session.id, accepted(session.id, own.files)).catch(caught);
    }
  }
  recall().catch(caught);
  onVisit(visited);
};
app.whenReady().then(whenReady).catch(caught);

app.on('window-all-closed', () => app.quit());
app.on('before-quit', (event) => {
  if (rescuing > 0) {
    event.preventDefault();
    quitAfterRescue = true;
    return;
  }
  // Окон нет — нет и вопросов
  if (quitting === 'agreed' || windows.size === 0) return closeDoors();
  event.preventDefault();
  quit().catch(caught);
});
let waited = false;
app.on('will-quit', (event) => {
  // Сбой запуска: сейчас будет выход с кодом 1
  if (failing) return event.preventDefault();
  // Обычный выход Node ждёт все потоки, а поток с повисшим вызовом не кончится
  // никогда. Electron на Windows не ждёт, про другие ОС не обещано: остался бы
  // процесс без окон. Варианты к этому времени записаны, остались журнал, настройки и уборка
  // временных файлов: им — секунда, потом процесс снимается
  if (!waited) {
    event.preventDefault();
    waited = true;
    supervisor.stop();
    journal.write({ e: 'quit' });
    void within(lastCalls).then(() => app.quit());
    return;
  }
  if (unanswered() > 0) process.kill(process.pid, 'SIGKILL');
});
