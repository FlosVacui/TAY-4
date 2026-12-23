// Цвет и размер в `ui` — только токеном (ui-boundary, раздел 3, п. 9).
// Разбор — по объявлениям CSS: им пользуются правило ESLint и check-styles.mjs.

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
  const found = [];
  const text = css.replace(/\/\*[\s\S]*?\*\//g, (c) => ' '.repeat(c.length));
  for (const m of text.matchAll(/([\w-]+)\s*:\s*([^;{}]+)(?=[;}]|$)/g)) {
    const message = badValue(m[1].toLowerCase(), m[2]);
    if (message) found.push({ index: m.index, message });
  }
  return found;
}

/** Правило ESLint: `<style>`, `style="…"`, `style:имя="…"` и цвет строкой в коде. */
export const tokensOnly = {
  meta: { type: 'problem', schema: [] },
  create(context) {
    const { sourceCode } = context;
    const at = (index, message) =>
      context.report({ loc: sourceCode.getLocFromIndex(index), message });
    const literal = (node) => {
      if (typeof node.value !== 'string' || !/^\s*(?:#[0-9a-f]{3,8}|(?:rgba?|hsla?|ok\w+)\(.*)\s*$/i.test(node.value)) return;
      at(node.range[0], `цвет «${node.value}» — ${NOTE}`);
    };
    return {
      Literal: literal,
      Program() {
        for (const m of sourceCode.text.matchAll(/(<style[^>]*>)([\s\S]*?)<\/style>/g))
          for (const { index, message } of badStyles(m[2])) at(m.index + m[1].length + index, message);
        const markup = sourceCode.text.replace(/<(script|style)[\s\S]*?<\/\1>/g, (s) => ' '.repeat(s.length));
        for (const m of markup.matchAll(/\sstyle=(["'])([\s\S]*?)\1/g))
          for (const { message } of badStyles(m[2])) at(m.index + 1, message);
        for (const m of markup.matchAll(/\sstyle:([\w-]+)=(["'])([\s\S]*?)\2/g)) {
          const message = badValue(m[1], m[3]);
          if (message) at(m.index + 1, message);
        }
      },
    };
  },
};
