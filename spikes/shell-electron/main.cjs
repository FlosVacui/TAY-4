// Набросок оболочки Electron (2.4). Интерфейс — spikes/ui (собранный),
// ядро — WASM в окне и, если собран, N-API в главном процессе.
//
// Безопасность (R-2.4-7): окно в песочнице (sandbox: true), contextIsolation,
// без nodeIntegration; CSP заголовком протокола app:; навигация и новые окна
// запрещены; служебные вызовы замеров (report, send-key, quit) есть только
// при TAY4_BENCH=1; имя файла отчёта — только [a-z0-9-].
//
// Переменные окружения для замеров:
//   TAY4_BENCH    — 1: служебные вызовы замеров (иначе их нет)
//   TAY4_FLAGS    — строка запроса для интерфейса (bench=1&autoquit=1, keytest=1, keys=default, print=preview)
//   TAY4_OUT      — папка отчётов (по умолчанию <temp>/tay4-spike/electron)
//   TAY4_DISPLAY2 — 1: окно на втором мониторе без активации; второго монитора нет — выход
//   TAY4_HIDDEN   — 1: окно не показывать вовсе (проверки без экрана)
//   TAY4_FORCE_SCALE — масштаб из --force-device-scale-factor: окно делится на него,
//                   чтобы поле в физических точках было то же, что у Tauri (R-2.4-5)
//   TAY4_PRINT_PDF — путь: напечатать страницу в PDF (printToPDF) и выйти (CI)
//   TAY4_PREVIEW_CHECK — путь: открыть свой предпросмотр, проверить PDF в нём, код 0/1 (CI)

const { app, BrowserWindow, Menu, protocol, net, ipcMain, screen, dialog } = require('electron');
const path = require('node:path');
const fs = require('node:fs');
const os = require('node:os');
const { pathToFileURL } = require('node:url');

const T0 = Date.now();
const BENCH = process.env.TAY4_BENCH === '1';
const FLAGS = new URLSearchParams(process.env.TAY4_FLAGS ?? '');
const OUT = process.env.TAY4_OUT ?? path.join(os.tmpdir(), 'tay4-spike', 'electron');
const ROOTS = {
  ui: path.join(__dirname, 'app', 'ui'),
  preview: path.join(__dirname, 'preview'),
};
// 'wasm-unsafe-eval' — для WebAssembly.instantiate; стили KaTeX и Svelte — inline
const CSP =
  "default-src 'self'; script-src 'self' 'wasm-unsafe-eval'; style-src 'self' 'unsafe-inline'; " +
  "img-src 'self' data:; font-src 'self' data:; connect-src 'self'; object-src 'none'; " +
  "frame-src 'self'; base-uri 'none'; form-action 'none'";

let napi = null;
try {
  napi = require(path.join(__dirname, 'app', 'native', 'tay4_ui_napi.node').replace('app.asar', 'app.asar.unpacked'));
} catch {
  napi = null;
}

protocol.registerSchemesAsPrivileged([
  { scheme: 'app', privileges: { standard: true, secure: true, supportFetchAPI: true, stream: true } },
]);

let win = null;
let previewWin = null;
let lastPdf = null;

function report(name, json) {
  if (!/^[a-z0-9-]{1,40}$/.test(String(name))) throw new Error('недопустимое имя отчёта');
  fs.mkdirSync(OUT, { recursive: true });
  fs.writeFileSync(path.join(OUT, `${name}.json`), String(json));
}

// Запрет навигации и новых окон у любого содержимого
app.on('web-contents-created', (_e, wc) => {
  wc.on('will-navigate', (e) => e.preventDefault());
  wc.on('will-redirect', (e) => e.preventDefault());
  wc.setWindowOpenHandler(() => ({ action: 'deny' }));
  wc.on('will-attach-webview', (e) => e.preventDefault());
});

function placement() {
  // На втором мониторе — без активации, чтобы не забирать фокус (TAY4_DISPLAY2=1)
  if (process.env.TAY4_DISPLAY2 === '1') {
    const prim = screen.getPrimaryDisplay();
    const d = screen.getAllDisplays().find((x) => x.id !== prim.id);
    if (!d) {
      // на основном мониторе работает пользователь: окно туда не ставим
      console.error('второго монитора нет: окно не показываю');
      app.exit(3);
      return null;
    }
    // поле 1600×900 физических точек, как у Tauri; при эмуляции масштаба
    // (--force-device-scale-factor) размер в DIP делится на него
    const f = Number(process.env.TAY4_FORCE_SCALE ?? '1') || 1;
    return { x: d.bounds.x + 40, y: d.bounds.y + 40, width: Math.round(1600 / f), height: Math.round(900 / f), inactive: true };
  }
  return { width: 1280, height: 720, inactive: false };
}

function setMenu() {
  if (FLAGS.get('keys') === 'default') return; // меню по умолчанию — для сравнения
  if (process.platform === 'darwin') {
    // macOS: без меню не работают Cmd+C/V/X/A/Z в полях (R-2.4-9).
    // Только роли программы и правки, без перезагрузки и масштаба.
    Menu.setApplicationMenu(Menu.buildFromTemplate([{ role: 'appMenu' }, { role: 'editMenu' }]));
  } else {
    // Windows и Linux: без меню у Electron нет своих сочетаний (Ctrl+R, Ctrl+±, F11…)
    Menu.setApplicationMenu(null);
  }
}

function createWindow() {
  const hidden = process.env.TAY4_HIDDEN === '1';
  const p = hidden ? { width: 1600, height: 900, inactive: true } : placement();
  if (!p) return;
  win = new BrowserWindow({
    x: p.x,
    y: p.y,
    width: p.width,
    height: p.height,
    useContentSize: true,
    show: false,
    backgroundColor: '#f3f3f3',
    title: 'ТАУ-4 — набросок 2.4 (Electron)',
    webPreferences: {
      preload: path.join(__dirname, 'preload.cjs'),
      contextIsolation: true,
      sandbox: true,
      nodeIntegration: false,
      backgroundThrottling: false,
      spellcheck: false,
    },
  });
  setMenu();
  // масштаб страницы жестом и Ctrl+колесо — не у оболочки (R-2.4-9)
  win.webContents.setVisualZoomLevelLimits(1, 1);
  if (FLAGS.get('keys') !== 'default') win.webContents.on('zoom-changed', () => win.webContents.setZoomFactor(1));
  win.once('ready-to-show', () => {
    if (hidden) return;
    if (p.inactive) win.showInactive();
    else win.show();
    if (BENCH) report('window-shown', JSON.stringify({ epoch_ms: Date.now(), since_main_ms: Date.now() - T0 }));
  });
  const q = FLAGS.toString();
  win.loadURL(`app://ui/index.html${q ? `?${q}` : ''}`);
  if (BENCH) win.webContents.on('render-process-gone', (_e, d) => report('crash', JSON.stringify(d)));
}

// ---------------------------------------------------------------- печать
// Свой предпросмотр: printToPDF с настройками → PDF в окне предпросмотра
// (встроенный просмотрщик PDF Chromium) → «Печать» открывает системный диалог.

function pdfOptions(o) {
  const mm = (x) => x / 25.4; // дюймы
  const n = (x, d, lo, hi) => Math.max(lo, Math.min(hi, Number.isFinite(Number(x)) ? Number(x) : d));
  const margin = n(o?.margin, 15, 0, 50);
  return {
    landscape: !!o?.landscape,
    pageSize: ['A3', 'A4', 'A5'].includes(o?.pageSize) ? o.pageSize : 'A4',
    scale: n(o?.scale, 100, 10, 200) / 100,
    margins: { top: mm(margin), bottom: mm(margin), left: mm(margin), right: mm(margin) },
    printBackground: true,
  };
}

async function openPreview() {
  if (previewWin && !previewWin.isDestroyed()) {
    previewWin.focus();
    return 'предпросмотр уже открыт';
  }
  const b = win.getBounds();
  previewWin = new BrowserWindow({
    x: b.x + 40,
    y: b.y + 40,
    width: Math.min(1100, b.width - 80),
    height: Math.min(900, b.height - 80),
    parent: win,
    show: false,
    title: 'Предпросмотр печати',
    webPreferences: { preload: path.join(__dirname, 'preview', 'preload.cjs'), contextIsolation: true, sandbox: true, plugins: true },
  });
  previewWin.setMenu(null);
  previewWin.once('ready-to-show', () => {
    // скрытый режим: никаких окон на экране, предпросмотр тоже не показывать (R-2.4-17)
    if (process.env.TAY4_HIDDEN === '1') return;
    if (process.env.TAY4_DISPLAY2 === '1') previewWin.showInactive();
    else previewWin.show();
  });
  await previewWin.loadURL('app://preview/preview.html');
  return 'свой предпросмотр (printToPDF)';
}

ipcMain.handle('preview:render', async (_e, o) => {
  lastPdf = await win.webContents.printToPDF(pdfOptions(o));
  return { bytes: lastPdf.length, url: `app://preview/doc.pdf?t=${Date.now()}` };
});

ipcMain.handle('preview:print', async (_e, o) => {
  const opt = pdfOptions(o);
  const px = (inch) => Math.round(inch * 96);
  return new Promise((res) => {
    win.webContents.print(
      {
        silent: false,
        landscape: opt.landscape,
        pageSize: opt.pageSize,
        scaleFactor: Math.round(opt.scale * 100),
        margins: { marginType: 'custom', top: px(opt.margins.top), bottom: px(opt.margins.bottom), left: px(opt.margins.left), right: px(opt.margins.right) },
      },
      (ok, why) => res(ok ? 'отправлено' : `отменено: ${why}`),
    );
  });
});

ipcMain.handle('preview:save', async () => {
  const r = await dialog.showSaveDialog(previewWin, { defaultPath: 'tay4.pdf', filters: [{ name: 'PDF', extensions: ['pdf'] }] });
  if (r.canceled || !lastPdf) return 'отменено';
  fs.writeFileSync(r.filePath, lastPdf);
  return r.filePath;
});

ipcMain.handle('print', async (_e, how) => {
  if (how === 'preview') return openPreview();
  return new Promise((res) => win.webContents.print({ silent: false }, (ok, why) => res(ok ? 'отправлено' : `отменено: ${why}`)));
});

// ---------------------------------------------------------------- ядро N-API

ipcMain.on('napi:available', (e) => {
  e.returnValue = !!napi;
});
ipcMain.on('bench:enabled', (e) => {
  e.returnValue = BENCH;
});

// Счёт в главном процессе; результат уходит в окно копией через IPC
ipcMain.handle('napi:freq', (_e, flat, n, wmin, wmax) => {
  if (!napi) throw new Error('N-API не собран');
  const t0 = performance.now();
  const data = napi.freq(Float64Array.from(flat), n >>> 0, Number(wmin), Number(wmax));
  return { coreMs: performance.now() - t0, data };
});

// ---------------------------------------------------------------- рисунок

ipcMain.handle('export', async (_e, kind, svg) => {
  const k = kind === 'nyquist' ? 'nyquist' : 'bode';
  const dir = path.join(OUT, 'export');
  fs.mkdirSync(dir, { recursive: true });
  fs.writeFileSync(path.join(dir, `${k}.svg`), String(svg));
  if (napi?.diagramPdf) {
    // PDF из ядра (svg2pdf, детерминированный) — как у Tauri
    const pdf = napi.diagramPdf(String(svg));
    fs.writeFileSync(path.join(dir, `${k}.pdf`), pdf);
    return `${dir}: ${k}.svg, ${k}.pdf (из ядра, ${pdf.length} байт)`;
  }
  const pdf = await win.webContents.printToPDF(pdfOptions({ landscape: true }));
  fs.writeFileSync(path.join(dir, `${k}-page.pdf`), pdf);
  return `${dir}: ${k}.svg, ${k}-page.pdf (printToPDF)`;
});

ipcMain.handle('info', () => ({
  shell: 'electron',
  electron: process.versions.electron,
  chrome: process.versions.chrome,
  node: process.versions.node,
  platform: `${process.platform}-${process.arch}`,
  packaged: String(app.isPackaged),
  gpu_features: JSON.stringify(app.getGPUFeatureStatus()),
}));

// ---------------------------------------------------------------- только замеры

if (BENCH) {
  ipcMain.handle('report', (_e, name, json) => report(name, json));

  // CDP: синтетические клавиши и колесо без активации окна
  const cdp = async (method, params) => {
    const dbg = win.webContents.debugger;
    if (!dbg.isAttached()) dbg.attach('1.3');
    return dbg.sendCommand(method, params);
  };
  ipcMain.handle('send-key', async (_e, k) => {
    const base = { key: k.key, code: k.code, windowsVirtualKeyCode: k.keyCode, nativeVirtualKeyCode: k.keyCode, modifiers: k.modifiers };
    await cdp('Input.dispatchKeyEvent', { type: 'rawKeyDown', ...base });
    await cdp('Input.dispatchKeyEvent', { type: 'keyUp', ...base });
  });
  ipcMain.handle('send-wheel', async (_e, w) => {
    await cdp('Input.dispatchMouseEvent', { type: 'mouseWheel', x: w.x, y: w.y, deltaX: 0, deltaY: w.deltaY, modifiers: w.modifiers });
  });

  ipcMain.handle('quit', () => setTimeout(() => app.quit(), 50));
}

app.whenReady().then(async () => {
  protocol.handle('app', async (req) => {
    const u = new URL(req.url);
    if (u.host === 'preview' && u.pathname === '/doc.pdf') {
      return new Response(lastPdf ?? Buffer.alloc(0), { headers: { 'content-type': 'application/pdf' } });
    }
    const root = ROOTS[u.host];
    if (!root) return new Response('нет', { status: 404 });
    const file = path.resolve(root, '.' + decodeURIComponent(u.pathname));
    const rel = path.relative(root, file);
    if (rel.startsWith('..') || path.isAbsolute(rel)) return new Response('нет', { status: 403 });
    const r = await net.fetch(pathToFileURL(file).toString());
    const headers = new Headers(r.headers);
    if (file.endsWith('.html')) headers.set('content-security-policy', CSP);
    return new Response(r.body, { status: r.status, headers });
  });
  createWindow();
  if (!win) return;
  if (process.env.TAY4_PREVIEW_CHECK) {
    // CI: свой предпросмотр в песочнице и с CSP — PDF построен и показан в iframe (R-2.4-17)
    win.webContents.once('did-finish-load', () => {
      setTimeout(async () => {
        const out = { opened: false };
        try {
          out.status = await openPreview();
          out.opened = !!previewWin;
          await new Promise((r) => setTimeout(r, 3000));
          out.page = await previewWin.webContents.executeJavaScript(
            "({ info: document.getElementById('info').textContent, iframe: document.getElementById('doc').src })",
          );
          out.ok = /^PDF \d+/.test(out.page.info) && out.page.iframe.startsWith('app://preview/doc.pdf');
        } catch (e) {
          out.error = String(e);
        }
        fs.mkdirSync(path.dirname(process.env.TAY4_PREVIEW_CHECK), { recursive: true });
        fs.writeFileSync(process.env.TAY4_PREVIEW_CHECK, JSON.stringify(out, null, 1));
        app.exit(out.ok ? 0 : 1);
      }, 3000);
    });
  }
  if (process.env.TAY4_PRINT_PDF) {
    // CI: PDF страницы через printToPDF после первого кадра
    win.webContents.once('did-finish-load', () => {
      setTimeout(async () => {
        const pdf = await win.webContents.printToPDF(pdfOptions({ landscape: true }));
        fs.mkdirSync(path.dirname(process.env.TAY4_PRINT_PDF), { recursive: true });
        fs.writeFileSync(process.env.TAY4_PRINT_PDF, pdf);
        app.quit();
      }, 3000);
    });
  }
});

app.on('window-all-closed', () => app.quit());
