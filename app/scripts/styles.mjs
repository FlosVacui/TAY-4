// Цвет и размер в `ui` — только токеном (ui-boundary, раздел 3, п. 9).
// Разбор — по объявлениям CSS: им пользуются правило ESLint и check-styles.mjs.
import { readFileSync } from 'node:fs';

/** Токены дизайна: имя с опечаткой браузер молча пропустил бы. */
const TOKENS = new Set(
  readFileSync(new URL('../../docs/design/tokens/tokens.css', import.meta.url), 'utf8').match(/--[\w-]+(?=\s*:)/g),
);

const NAMED =
  'aliceblue antiquewhite aqua aquamarine azure beige bisque black blanchedalmond blue blueviolet brown burlywood cadetblue chartreuse chocolate coral cornflowerblue cornsilk crimson cyan darkblue darkcyan darkgoldenrod darkgr[ae]y darkgreen darkkhaki darkmagenta darkolivegreen darkorange darkorchid darkred darksalmon darkseagreen darkslateblue darkslategr[ae]y darkturquoise darkviolet deeppink deepskyblue dimgr[ae]y dodgerblue firebrick floralwhite forestgreen fuchsia gainsboro ghostwhite gold goldenrod gr[ae]y green greenyellow honeydew hotpink indianred indigo ivory khaki lavender lavenderblush lawngreen lemonchiffon lightblue lightcoral lightcyan lightgoldenrodyellow lightgr[ae]y lightgreen lightpink lightsalmon lightseagreen lightskyblue lightslategr[ae]y lightsteelblue lightyellow lime limegreen linen magenta maroon mediumaquamarine mediumblue mediumorchid mediumpurple mediumseagreen mediumslateblue mediumspringgreen mediumturquoise mediumvioletred midnightblue mintcream mistyrose moccasin navajowhite navy oldlace olive olivedrab orange orangered orchid palegoldenrod palegreen paleturquoise palevioletred papayawhip peachpuff peru pink plum powderblue purple rebeccapurple red rosybrown royalblue saddlebrown salmon sandybrown seagreen seashell sienna silver skyblue slateblue slategr[ae]y snow springgreen steelblue tan teal thistle tomato turquoise violet wheat white whitesmoke yellow yellowgreen';

const COLOR = new RegExp(
  `#[0-9a-f]{3,8}\\b|\\b(?:rgba?|hsla?|hwb|lab|lch|oklab|oklch|color)\\(|(?<![\\w-])(?:${NAMED.replaceAll(' ', '|')})(?![\\w-])`,
  'i',
);
/** Доли (%, fr, em, vh) — от соседей, токенов и окна, их писать можно. */
const SIZE =
  /(?<![\w.#-])-?(?:\d+\.?\d*|\.\d+)(?:px|rem|pt|pc|cm|mm|in|q|ex|ch|ms|s)\b/i;

const NOTE = 'только токен: ui-boundary, раздел 3, п. 9';

const NAME_ONLY = new RegExp(`^\\s*(?:${NAMED.replaceAll(' ', '|')})\\s*$`, 'i');
/** Адрес в сети. Имя пространства SVG — не адрес. */
const REMOTE = /(?:https?:|wss?:|(?<![:\w])\/\/(?=[\w-]+\.))(?!\/\/www\.w3\.org\/)/i;
const NET = 'из сети ничего не берём: ui-boundary, раздел 3, п. 3';
/** Краска SVG: слово, ссылка на свой градиент или токен. */
const PAINT = /^\s*(?:none|currentcolor|transparent|inherit|context-(?:fill|stroke)|url\(#[^)]*\)|var\(.*\)|)\s*$/i;
const PAINTED = 'fill|stroke|color|stop-color|flood-color|lighting-color|bgcolor';

/** Неизвестные токены в `var(--…)`. `own` — объявленные в этом же файле. */
export function badTokens(text, own = text) {
  const local = new Set(own.match(/--[\w-]+(?=\s*:)/g));
  const all = [...TOKENS, ...local];
  return [...text.matchAll(/var\(\s*(--[\w-]*)([{$]?)/g)].flatMap(({ index, 1: name, 2: open }) => {
    // Имя собирается по частям: `--curve-{номер}` — сверяется начало
    const known = open ? all.some((t) => t.startsWith(name)) : TOKENS.has(name) || local.has(name);
    return known ? [] : [{ index, message: `нет токена ${name}: docs/design/tokens` }];
  });
}

/** Что не так в значении одного свойства; `null` — всё в порядке. */
export function badValue(property, value) {
  const plain = value
    // Имя токена и строки — не значения
    .replace(/--[\w-]+/g, '')
    .replace(/(["'])(?:\\.|(?!\1).)*\1/g, '')
    .replace(/url\([^)]*\)/g, '');
  if (/^(?:animation-name|grid-area|grid-template-areas|content|font-family)$/.test(property)) return null;
  const color = COLOR.exec(plain);
  if (color) return `${property}: цвет «${color[0]}» — ${NOTE}`;
  const sizes = plain.match(new RegExp(SIZE, 'gi')) ?? [];
  const size = sizes.find((s) => Number.parseFloat(s) !== 0);
  if (size) return `${property}: размер «${size}» — ${NOTE}`;
  if (/^(?:font-weight|font-size)$/.test(property) && /^\s*[\d.]+\s*$/.test(plain))
    return `${property}: число — ${NOTE}`;
  return null;
}

/** Нарушения в тексте CSS: `{ index, message }`. Условия @media не проверяются: `var()` там нет. */
export function badStyles(css) {
  const text = css.replace(/\/\*[\s\S]*?\*\//g, (c) => ' '.repeat(c.length));
  const found = badTokens(text);
  for (const m of text.matchAll(/(?:url\(\s*|@import\s+(?!url))["']?([^"')\s]+)/g)) {
    if (REMOTE.test(m[1])) found.push({ index: m.index, message: `адрес «${m[1]}»: ${NET}` });
  }
  for (const m of text.matchAll(/([\w-]+)\s*:\s*([^;{}]+)(?=[;}]|$)/g)) {
    const message = badValue(m[1].toLowerCase(), m[2]);
    if (message) found.push({ index: m.index, message });
  }
  return found;
}

/** Нарушения в разметке: краска SVG, адреса, отключение линтера. */
export function badMarkup(markup) {
  const found = [];
  const add = (index, message) => found.push({ index, message });
  for (const m of markup.matchAll(new RegExp(`\\s(${PAINTED})=(?:"([^"{]*)"|'([^'{]*)')`, 'gi'))) {
    const value = m[2] ?? m[3];
    if (!PAINT.test(value)) add(m.index + 1, `${m[1]}="${value}": цвет — ${NOTE}`);
  }
  for (const m of markup.matchAll(/=(["'])([^"']*)\1/g)) {
    if (REMOTE.test(m[2])) add(m.index + 1, `адрес «${m[2]}»: ${NET}`);
  }
  for (const m of markup.matchAll(/<!--\s*eslint-/g)) add(m.index, 'линтер в ui не отключают: ui-boundary, раздел 3');
  return found;
}

/** Правило ESLint: `<style>`, `style="…"`, `style:имя="…"` и цвет строкой в коде. */
export const tokensOnly = {
  meta: { type: 'problem', schema: [] },
  create(context) {
    const { sourceCode } = context;
    const at = (index, message) =>
      context.report({ loc: sourceCode.getLocFromIndex(index), message });
    /** `open` — дальше в шаблоне идёт выражение: известно только начало имени. */
    const text = (node, value, open = false) => {
      const color = /^\s*(?:#[0-9a-f]{3,8}|(?:rgba?|hsla?|ok\w+)\(.*)\s*$/i.test(value) || NAME_ONLY.test(value);
      if (color) at(node.range[0], `цвет «${value}» — ${NOTE}`);
      else if (REMOTE.test(value)) at(node.range[0], `адрес «${value}»: ${NET}`);
      // Имя токена строкой: его читает рисование
      else if (/^--[\w-]+$/.test(value) && !(open ? [...TOKENS].some((t) => t.startsWith(value)) : TOKENS.has(value))) at(node.range[0], `нет токена ${value}: docs/design/tokens`);
    };
    const literal = (node) => typeof node.value === 'string' && text(node, node.value);
    return {
      Literal: literal,
      TemplateElement: (node) => text(node, node.value.raw, !node.tail),
      Program() {
        if (/\.svelte$/.test(context.filename)) {
          const outside = sourceCode.text.replace(/<(script|style)[\s\S]*?<\/\1>/g, (s) => ' '.repeat(s.length));
          for (const { index, message } of badMarkup(outside)) at(index, message);
        }
        for (const m of sourceCode.text.matchAll(/(<style[^>]*>)([\s\S]*?)<\/style>/g))
          for (const { index, message } of badStyles(m[2])) at(m.index + m[1].length + index, message);
        const markup = sourceCode.text.replace(/<(script|style)[\s\S]*?<\/\1>/g, (s) => ' '.repeat(s.length));
        for (const m of markup.matchAll(/\sstyle=(["'])([\s\S]*?)\1/g))
          for (const { message } of badStyles(m[2])) at(m.index + 1, message);
        for (const m of markup.matchAll(/\sstyle:([\w-]+)=(["'])([\s\S]*?)\2/g)) {
          const message = badValue(m[1], m[3]) ?? badTokens(m[3])[0]?.message;
          if (message) at(m.index + 1, message);
        }
      },
    };
  },
};
