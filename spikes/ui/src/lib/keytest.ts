// Проверка клавиш, которые оболочка может забрать себе (2.4, п. «клавиши»).
// Хост посылает в собственный веб-движок синтетические нажатия через CDP
// (Input.dispatchKeyEvent): окно не активируется, фокус пользователя не
// трогается. Страница смотрит, дошла ли клавиша, была ли перезагрузка
// (счётчик в sessionStorage), сменился ли масштаб (devicePixelRatio),
// открывалась ли печать (beforeprint). Состояние переживает перезагрузку.

import type { Backend, KeySpec } from './backend';

const CTRL = 2;
const ALT = 1;
const SHIFT = 8;

export const KEYS: (KeySpec & { label: string })[] = [
  { label: 'F1', key: 'F1', code: 'F1', keyCode: 112, modifiers: 0 },
  { label: 'F3', key: 'F3', code: 'F3', keyCode: 114, modifiers: 0 },
  { label: 'Ctrl+F', key: 'f', code: 'KeyF', keyCode: 70, modifiers: CTRL },
  { label: 'F7', key: 'F7', code: 'F7', keyCode: 118, modifiers: 0 },
  { label: 'Alt+Shift+1', key: '!', code: 'Digit1', keyCode: 49, modifiers: ALT | SHIFT },
  { label: 'Ctrl+1', key: '1', code: 'Digit1', keyCode: 49, modifiers: CTRL },
  { label: 'Ctrl+=', key: '=', code: 'Equal', keyCode: 187, modifiers: CTRL },
  { label: 'Ctrl+-', key: '-', code: 'Minus', keyCode: 189, modifiers: CTRL },
  { label: 'Ctrl+0', key: '0', code: 'Digit0', keyCode: 48, modifiers: CTRL },
  { label: 'Ctrl+Shift+I', key: 'I', code: 'KeyI', keyCode: 73, modifiers: CTRL | SHIFT },
  { label: 'F12', key: 'F12', code: 'F12', keyCode: 123, modifiers: 0 },
  { label: 'F5', key: 'F5', code: 'F5', keyCode: 116, modifiers: 0 },
  { label: 'Ctrl+R', key: 'r', code: 'KeyR', keyCode: 82, modifiers: CTRL },
  { label: 'Ctrl+P', key: 'p', code: 'KeyP', keyCode: 80, modifiers: CTRL },
];

interface Row {
  key: string;
  page_got: boolean;
  prevented: boolean;
  reload: boolean;
  zoom_changed: boolean;
  print_opened: boolean;
}

interface State {
  idx: number;
  pending: number | null;
  rows: Row[];
  dpr: number;
}

const SS = 'tay4-keytest';

export function keyLog(): { key: string; prevented: boolean }[] {
  const w = window as unknown as { __tay4keys?: { key: string; prevented: boolean }[] };
  w.__tay4keys ??= [];
  return w.__tay4keys;
}

export async function runKeyTest(b: Backend, mode: string): Promise<void> {
  if (!b.sendKey || !b.report) return;
  const st: State = JSON.parse(sessionStorage.getItem(SS) ?? 'null') ?? { idx: 0, pending: null, rows: [], dpr: window.devicePixelRatio };
  const save = () => sessionStorage.setItem(SS, JSON.stringify(st));
  if (st.pending !== null) {
    // страница перезагрузилась во время проверки клавиши
    const k = KEYS[st.pending];
    st.rows.push({ key: k.label, page_got: false, prevented: false, reload: true, zoom_changed: false, print_opened: false });
    st.idx = st.pending + 1;
    st.pending = null;
    save();
  }
  let printed = 0;
  window.addEventListener('beforeprint', () => printed++);
  await sleep(800);
  for (; st.idx < KEYS.length; st.idx++) {
    const k = KEYS[st.idx];
    const log = keyLog();
    const before = log.length;
    const dpr = window.devicePixelRatio;
    printed = 0;
    st.pending = st.idx;
    save();
    await b.sendKey(k);
    await sleep(900);
    const got = log.slice(before).find((e) => e.key.toLowerCase() === k.label.toLowerCase());
    st.rows.push({
      key: k.label,
      page_got: !!got,
      prevented: got?.prevented ?? false,
      reload: false,
      zoom_changed: window.devicePixelRatio !== dpr,
      print_opened: printed > 0,
    });
    st.pending = null;
    save();
  }
  // Ctrl+колесо над правой панелью (не над канвой): масштаб страницы движка?
  if (b.sendWheel && !st.rows.some((r) => r.key === 'Ctrl+колесо')) {
    const log = keyLog();
    const before = log.length;
    const dpr = window.devicePixelRatio;
    await b.sendWheel({ x: innerWidth - 120, y: Math.round(innerHeight / 2), deltaY: -120, modifiers: CTRL });
    await sleep(900);
    const got = log.slice(before).find((e) => e.key === 'Ctrl+колесо');
    st.rows.push({
      key: 'Ctrl+колесо',
      page_got: !!got,
      prevented: got?.prevented ?? false,
      reload: false,
      zoom_changed: window.devicePixelRatio !== dpr,
      print_opened: false,
    });
  }
  const info = b.info ? await b.info() : {};
  const out = JSON.stringify({ mode, info, rows: st.rows }, null, 1);
  sessionStorage.removeItem(SS);
  await b.report(`keys-${mode}`, out);
}

function sleep(ms: number) {
  return new Promise((r) => setTimeout(r, ms));
}

/** Подпись нажатия в виде «Ctrl+Shift+I». */
export function keyLabel(e: KeyboardEvent): string {
  const parts: string[] = [];
  if (e.ctrlKey) parts.push('Ctrl');
  if (e.altKey) parts.push('Alt');
  if (e.shiftKey) parts.push('Shift');
  let k = e.key;
  if (e.code.startsWith('Digit')) k = e.code.slice(5);
  else if (e.code === 'Equal') k = '=';
  else if (e.code === 'Minus') k = '-';
  else if (e.code.startsWith('Key')) k = e.code.slice(3);
  parts.push(k.length === 1 ? k.toUpperCase() : k);
  return parts.join('+');
}
