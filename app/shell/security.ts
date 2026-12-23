import { readFile } from 'node:fs/promises';
import type { Session, WebContents } from 'electron';
import { app, protocol } from 'electron';
import { resolveAsset } from './assets';
import { SCHEME } from './bridge';
import { CSP } from './csp';

/** До `ready`: у схемы свой источник, `fetch` и модули работают как у https. */
export function registerScheme(): void {
  protocol.registerSchemesAsPrivileged([
    { scheme: SCHEME, privileges: { standard: true, secure: true, supportFetchAPI: true } },
  ]);
}

/** Окну нельзя уйти со своей страницы и открыть другую (arc42, У-6). */
function lock(contents: WebContents): void {
  contents.on('will-navigate', (event) => event.preventDefault());
  contents.on('will-frame-navigate', (event) => event.preventDefault());
  contents.on('will-redirect', (event) => event.preventDefault());
  contents.on('will-attach-webview', (event) => event.preventDefault());
  contents.setWindowOpenHandler(() => ({ action: 'deny' }));
}

/** Права, устройства и сеть закрыты; отвечает только свой протокол. */
export function harden(session: Session, root: string): void {
  session.setPermissionRequestHandler((_contents, _permission, answer) => answer(false));
  session.setPermissionCheckHandler(() => false);
  session.setDevicePermissionHandler(() => false);
  // Словари проверки правописания Electron качает из сети
  session.setSpellCheckerEnabled(false);
  session.webRequest.onBeforeRequest((details, answer) => {
    // blob: и data: — свои же рисунки предпросмотра
    answer({ cancel: !/^(app|blob|data|devtools):/.test(details.url) });
  });
  session.protocol.handle(SCHEME, async (request) => {
    const asset = resolveAsset(root, request.url);
    if (!asset || request.method !== 'GET') return new Response(null, { status: 404 });
    try {
      const headers = {
        'content-type': asset.type,
        'content-security-policy': CSP,
        'x-content-type-options': 'nosniff',
      };
      return new Response(new Uint8Array(await readFile(asset.path)), { headers });
    } catch {
      return new Response(null, { status: 404 });
    }
  });
}

export function lockContents(): void {
  app.on('web-contents-created', (_event, contents) => lock(contents));
}
