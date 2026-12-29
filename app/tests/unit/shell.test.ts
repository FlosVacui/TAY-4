// Части оболочки, которым Electron не нужен.
import { readFileSync, readdirSync } from 'node:fs';
import { join, resolve, sep } from 'node:path';
import { describe, expect, it } from 'vitest';
import type { AnyCommand } from '../../session';
import { parseCommand } from '../../session';
import { resolveAsset } from '../../shell/assets';
import { CSP } from '../../shell/csp';
import { folders, programFolder } from '../../shell/folders';
import type { LogEvent } from '../../shell/journal';
import { faultName, line } from '../../shell/journal';
import { cleanEnv, senderOf, trusted } from '../../shell/trust';
import { CrashCount } from '../../shell/windows';

describe('протокол app: (arc42, У-12)', () => {
  const root = resolve('/build/renderer');
  it('отдаёт файлы сборки с типом', () => {
    expect(resolveAsset(root, 'app://tay4/index.html')).toEqual({
      path: join(root, 'index.html'),
      type: 'text/html; charset=utf-8',
    });
    expect(resolveAsset(root, 'app://tay4/assets/tay4.wasm?x#y')?.type).toBe('application/wasm');
  });

  it.each([
    'app://tay4/%2e%2e/shell/main.js',
    'app://tay4/%2e%2e%2fshell/main.js',
    'app://tay4/..%5c..%5csecret.js',
    'app://tay4/C:/Windows/win.js',
    'app://tay4/%00.js',
    'app://tay4/%zz.js',
    'app://other/index.html',
    'app://tay4:80/index.html',
    'app://user@tay4/index.html',
    'file:///etc/passwd.js',
    'https://tay4/index.html',
    'app://tay4/',
    'app://tay4/secret.txt',
    'app://tay4/noextension',
    'nonsense',
  ])('%s — отказ', (address) => {
    const asset = resolveAsset(root, address);
    // Точки, которые свернул разбор адреса, остаются внутри папки: это не выход
    expect(asset === null || asset.path.startsWith(root + sep)).toBe(true);
  });

  it('политика не разрешает ни eval, ни строчных скриптов и стилей', () => {
    expect(CSP).toContain("default-src 'none'");
    expect(CSP).not.toMatch(/unsafe-inline|'unsafe-eval'|https?:|\*/);
  });
});

describe('команды из окна (arc42, У-5)', () => {
  const png = { format: 'png' as const, bytes: new Uint8Array(1) };
  const csv = { format: 'csv' as const, bytes: new Uint8Array(1) };
  const output = { t: 'shell.export' as const, kind: 'figure' as const, name: 'lah' };
  const good: AnyCommand[] = [
    { t: 'edit.param', position: 'W', type: 5, index: 0, text: '1' },
    { t: 'letters.accept', values: [{ letter: 'A', text: '2.5' }] },
    { t: 'slider.start', gesture: 1, target: { by: 'param', position: 'g', type: 1, index: 0 } },
    { t: 'params.set', patch: { marks: { from: '0', to: '1', step: '0.1' }, pade: 4, popov: true } },
    { t: 'settings.set', patch: { lang: 'en' } },
    { t: 'file.open', window: 'new' },
    { t: 'shell.copyPicture', png: new Uint8Array(1) },
    { ...output, files: [png, { ...png, format: 'svg' }] },
    { ...output, kind: 'curves', files: [csv] },
  ];
  it('верные проходят', () => {
    for (const command of good) expect(parseCommand(command)).toBe(command);
  });

  it.each([
    [undefined],
    [[]],
    [{ t: '__proto__' }],
    [{ t: 'toString' }],
    [{ t: 'edit.param', position: 'Q', type: 5, index: 0, text: '1' }],
    [{ t: 'edit.param', position: 'W', type: 5, index: 0 }],
    [{ t: 'edit.param', position: 'W', type: 5.5, index: 0, text: '1' }],
    [{ t: 'edit.param', position: 'W', type: 5, index: 0, text: 'x'.repeat(65) }],
    [{ t: 'edit.param', position: 'W', type: 5, index: 0, text: { toString: 1 } }],
    [{ t: 'edit.formula', position: 'W', text: 'p'.repeat(2001) }],
    [{ t: 'letters.accept', values: Array.from({ length: 5 }, () => ({ letter: 'A', text: '1' })) }],
    [{ t: 'params.set', patch: { mode: 'root' } }],
    [{ t: 'params.set', patch: { marks: { from: '0' } } }],
    [{ t: 'params.set', patch: { constructor: 1 } }],
    [{ t: 'settings.set', patch: { theme: 'pink' } }],
    [{ t: 'file.open', window: 'C:/x.json' }],
    [{ t: 'edit.swap', path: '/etc' }],
    [{ t: 'shell.copyPicture', png: [1, 2] }],
    [{ t: 'shell.copyPicture', png: new Uint8Array(0) }],
    // Папку и расширение окно не выбирает
    [{ ...output, name: '../lah', files: [png] }],
    [{ ...output, name: 'a.exe', files: [png] }],
    [{ ...output, files: [] }],
    [{ ...output, files: [{ ...png, format: 'exe' }] }],
    [{ ...output, files: [png, csv] }],
    [{ ...output, files: [png, png, png, png] }],
    [{ ...output, files: [{ ...png, path: 'C:/x' }] }],
  ])('%j — отказ', (command) => {
    expect(parseCommand(command)).toBeNull();
  });
});

describe('перечень безопасности Electron', () => {
  it('отправитель — только главный кадр своей страницы', () => {
    const page = { url: 'app://tay4/index.html', parent: null };
    expect(trusted(page)).toBe(true);
    expect(trusted(null)).toBe(false);
    expect(trusted({ ...page, parent: {} })).toBe(false);
    for (const url of ['https://tay4/', 'app://tay4.example/', 'about:blank', 'app://other/index.html']) {
      expect(trusted({ ...page, url }), url).toBe(false);
    }
  });

  it('чужой кадр известного окна и своя страница неизвестного — не отправители', () => {
    const windows = new Map([[7, 'окно']]);
    const frame = { url: 'app://tay4/index.html', parent: null };
    expect(senderOf({ sender: { id: 7 }, senderFrame: frame }, windows)).toBe('окно');
    expect(senderOf({ sender: { id: 8 }, senderFrame: frame }, windows)).toBeNull();
    expect(senderOf({ sender: { id: 7 }, senderFrame: null }, windows)).toBeNull();
    expect(senderOf({ sender: { id: 7 }, senderFrame: { ...frame, url: 'https://evil/' } }, windows)).toBeNull();
    expect(senderOf({ sender: { id: 7 }, senderFrame: { ...frame, parent: frame } }, windows)).toBeNull();
  });

  it('служебный процесс не получает переменных пользователя', () => {
    const env = cleanEnv({ TEMP: '/t', PATH: '/bin', USERNAME: 'ivanov', NODE_OPTIONS: '--inspect' });
    expect(env).toEqual({ TEMP: '/t', UV_THREADPOOL_SIZE: '4' });
  });

  it('опасные настройки и вызовы в оболочке не встречаются', () => {
    const folder = new URL('../../shell/', import.meta.url);
    const names = readdirSync(folder, { recursive: true, encoding: 'utf8' }).filter((n) => n.endsWith('.ts'));
    const source = names.map((name) => readFileSync(new URL(name.replaceAll(sep, '/'), folder), 'utf8')).join('\n');
    // Пункты 2, 5, 6, 8, 9, 11, 15, 18 перечня: electronjs.org/docs/latest/tutorial/security
    const forbidden =
      /nodeIntegration(InWorker|InSubFrames)?: true|contextIsolation: false|sandbox: false|webSecurity: false|allowRunningInsecureContent|experimentalFeatures|enableBlinkFeatures|webviewTag|openExternal|loadFile|file:\/\/|crashReporter|exposeInMainWorld\([^)]*ipcRenderer/;
    expect(source).not.toMatch(forbidden);
  });
});

describe('журнал (ADR-0005, раздел 7)', () => {
  const now = new Date(0);
  it('свободный текст не проходит ни в одно поле', () => {
    const events: LogEvent[] = [
      { e: 'panic', at: 'C:\\Users\\Иванов\\src\\x.rs:1' },
      { e: 'fault', where: 'main', name: "ENOENT: no such file '/home/ivanov/ЛР3.json'" },
      { e: 'file', action: 'write', code: 'EACCES /home/ivanov' },
    ];
    for (const event of events) expect(line(event, now)).not.toMatch(/ivanov|Иванов|ЛР3/);
    expect(line({ e: 'panic', at: 'core/src/ode.rs:12' }, now)).toContain('core/src/ode.rs:12');
  });

  it('у системной ошибки остаётся только код', () => {
    const error = Object.assign(new Error('EACCES: /home/ivanov/x'), { code: 'EACCES' });
    expect(faultName(error)).toBe('EACCES');
    expect(faultName(new TypeError('секрет'))).toBe('TypeError');
    expect(faultName('строка')).toBe('unknown');
  });
});

describe('папки (ADR-0005, раздел 4)', () => {
  it('переносный режим — по варианту рядом с программой', () => {
    const here = (path: string) => path.endsWith('CONTROL.json');
    expect(folders('/usb', '/home/u/.config', '/tmp', '/home/u/docs', here)).toMatchObject({
      portable: true,
      variants: '/usb',
      journal: join('/usb', 'CONTROL.log'),
    });
    const installed = folders('/opt/tay4', '/home/u/.config', '/tmp', '/home/u/docs', () => false);
    expect(installed.variants).toBe(join('/home/u/docs', 'TAY-4'));
    expect(installed.journal).toBe(join('/home/u/.config', 'TAY-4', 'logs', 'control.log'));
    // Служебные данные Chromium — не в профиле и не рядом
    expect(installed.chromium.startsWith(join('/tmp', 'tay4-'))).toBe(true);
    expect(folders('/other', '/home/u/.config', '/tmp', '/home/u/docs', () => false).chromium).toBe(installed.chromium);
  });

  it('«рядом» — у AppImage сам файл, у macOS — папка с .app', () => {
    expect(programFolder('/tmp/.mount_x/tay4', { APPIMAGE: '/usb/TAY-4.AppImage' }, 'linux')).toBe('/usb');
    expect(programFolder('/Volumes/U/TAY-4.app/Contents/MacOS/TAY-4', {}, 'darwin')).toBe('/Volumes/U');
  });
});

it('падения окна: второе за минуту — без пересчёта, третье — отказ (ADR-0003, раздел 7)', () => {
  const c = new CrashCount();
  expect([0, 10_000, 20_000].map((at) => c.next(at))).toEqual(['normal', 'careful', 'refuse']);
  expect(c.next(200_000)).toBe('normal');
});
