import { isAbsolute, relative, resolve } from 'node:path';
import { HOST, SCHEME } from './bridge';

const TYPES: Record<string, string> = {
  html: 'text/html; charset=utf-8',
  js: 'text/javascript; charset=utf-8',
  css: 'text/css; charset=utf-8',
  json: 'application/json; charset=utf-8',
  svg: 'image/svg+xml',
  png: 'image/png',
  wasm: 'application/wasm',
  woff2: 'font/woff2',
  woff: 'font/woff',
  ttf: 'font/ttf',
};

export interface Asset {
  path: string;
  type: string;
}

/**
 * Файл сборки по адресу `app://tay4/…` или `null`. Чужое имя узла, выход за
 * папку и незнакомый тип — отказ (arc42, У-12).
 */
export function resolveAsset(root: string, address: string): Asset | null {
  let url: URL;
  let name: string;
  try {
    url = new URL(address);
    name = decodeURIComponent(url.pathname);
  } catch {
    return null;
  }
  if (url.protocol !== `${SCHEME}:` || url.host !== HOST || url.username || url.port) return null;
  // Обратная черта и двоеточие на Windows меняют смысл пути
  if (/[\\:\0]/.test(name)) return null;
  const path = resolve(root, `.${name}`);
  const inside = relative(root, path);
  if (inside === '' || inside.startsWith('..') || isAbsolute(inside)) return null;
  const type = TYPES[path.slice(path.lastIndexOf('.') + 1).toLowerCase()];
  return type ? { path, type } : null;
}
