// Правила слоёв (arc42, 5.2) и границы Astra (ui-boundary, раздел 3).
import js from '@eslint/js';
import svelte from 'eslint-plugin-svelte';
import globals from 'globals';
import ts from 'typescript-eslint';
import { tokensOnly } from './scripts/styles.mjs';

/** Слои, которые видит каждый слой, кроме себя самого. */
const LAYERS = {
  contract: [],
  'core-host': ['contract'],
  session: ['contract'],
  i18n: ['contract'],
  plot: ['contract', 'i18n'],
  view: ['contract', 'session', 'plot', 'i18n'],
  ui: ['view'],
};
const ALL = [...Object.keys(LAYERS), 'shell', 'dev', 'web', 'tests'];
const OUTSIDE = ['electron', 'electron/*', 'node:*', 'svelte', 'svelte/*'];

/** Папки слоёв лежат рядом: чужой слой виден только через `../`. */
const forbid = (layers) => `^(\\.\\./)+(${layers.join('|')})(/|$)`;

/** Импорты слоя: чужие слои закрыты, `ui` — ещё и всё, кроме Svelte и KaTeX. */
const layer = (name, seen) => {
  const closed = ALL.filter((other) => other !== name && !seen.includes(other));
  const outside = name === 'ui' ? OUTSIDE.filter((m) => !m.startsWith('svelte')) : OUTSIDE;
  return {
    files: [`${name}/**/*.{ts,svelte}`],
    rules: {
      'no-restricted-imports': [
        'error',
        {
          patterns: [
            { regex: forbid(closed), message: `слой ${name} этого не видит: arc42, 5.2` },
            { group: outside, message: `слой ${name} не знает о среде: arc42, 5.2` },
            ...(name === 'ui'
              ? [{ regex: '^(\\.\\./)+view/', message: 'из view — только то, что отдаёт view/index.ts' }]
              : []),
          ],
        },
      ],
    },
  };
};

const ban = (message) => (selector) => ({ selector, message });

/** `import('../session')` правило no-restricted-imports не видит. */
const DYNAMIC = ['ImportExpression', "MemberExpression[object.type='MetaProperty'][property.name=/^glob/]"].map(
  ban('слой подключают только обычным import: arc42, 5.2'),
);

/** Числа приходят строками: сами компоненты и модели их не пишут. */
const NUMBER_CALLS = ['name', 'value'].map((key) =>
  ban('число строкой даёт ядро: ui-boundary, 3.1')(
    `CallExpression[callee.property.${key}=/^(toFixed|toPrecision|toExponential|toLocaleString)$/]`,
  ),
);

/** `ui` чисел не читает и не округляет. */
const NUMBER_READS = ["UnaryExpression[operator='+']", "MemberExpression[object.name='Number']"].map(
  ban('поле разбирает ядро: ui-boundary, 3.1'),
);
const ROUNDING = ban('округляет ядро: ui-boundary, 3.1')(
  "MemberExpression[object.name='Math'][property.name=/^(round|floor|ceil|trunc|fround)$/]",
);

const MARKUP = [
  'MemberExpression[property.name=/^(innerHTML|outerHTML|insertAdjacentHTML|setHTML|setHTMLUnsafe|parseHTMLUnsafe|createContextualFragment|srcdoc)$/]',
  'MemberExpression[property.value=/HTML/]',
  "CallExpression[callee.object.name='document'][callee.property.name=/^write(ln)?$/]",
].map(ban('разметка строкой запрещена: ui-boundary, 3.3'));

/** Из окна — только размеры, события и кадры. */
const WINDOW = [
  "MemberExpression[object.name='window']:not([property.name=/^(devicePixelRatio|matchMedia|addEventListener|removeEventListener|requestAnimationFrame|cancelAnimationFrame|getComputedStyle)$/])",
  "MemberExpression[property.name='defaultView']",
].map(ban('ui не обращается к среде: ui-boundary, 3.2'));

const ENVIRONMENT = [
  'fetch', 'localStorage', 'sessionStorage', 'indexedDB', 'caches', 'cookieStore', 'open', 'XMLHttpRequest',
  'WebSocket', 'EventSource', 'Worker', 'globalThis', 'self', 'top', 'parent', 'frames', 'location', 'DOMParser',
].map((name) => ({ name, message: 'ui не обращается к среде: ui-boundary, 3.2' }));
const NUMBERS = ['Number', 'parseFloat', 'parseInt', 'Intl', 'BigInt'].map((name) => ({
  name,
  message: 'число читает и пишет ядро: ui-boundary, 3.1',
}));

export default ts.config(
  {
    ignores: ['dist', 'native', 'test-results', 'contract/generated.ts', 'types/runtime.d.ts'],
  },
  js.configs.recommended,
  ts.configs.strict,
  svelte.configs.recommended,
  {
    languageOptions: { parserOptions: { extraFileExtensions: ['.svelte'] } },
    rules: {
      // Пустой элемент массива проверяет noUncheckedIndexedAccess
      '@typescript-eslint/no-non-null-assertion': 'error',
      'no-console': 'error',
      'no-eval': 'error',
      'no-new-func': 'error',
      // Неизвестные имена находит TypeScript
      'no-undef': 'off',
      eqeqeq: 'error',
    },
  },
  {
    files: ['**/*.svelte'],
    languageOptions: { parserOptions: { parser: ts.parser } },
    rules: { 'svelte/no-at-html-tags': 'error' },
  },
  ...Object.entries(LAYERS).map(([name, seen]) => layer(name, seen)),
  {
    files: ['contract/**/*.ts', 'core-host/**/*.ts', 'i18n/**/*.ts', 'plot/**/*.ts'],
    rules: { 'no-restricted-syntax': ['error', ...DYNAMIC] },
  },
  {
    // Правил расчёта в TypeScript нет; геометрия — только в plot (arc42, 5.2, п. 4)
    files: ['view/**/*.ts', 'session/**/*.ts'],
    rules: { 'no-restricted-syntax': ['error', ...DYNAMIC, ...NUMBER_CALLS] },
  },
  {
    files: ['ui/**/*.{ts,svelte}'],
    // Правило неудобно — просьба в список, а не eslint-disable
    linterOptions: { noInlineConfig: true },
    plugins: { tay4: { rules: { 'tokens-only': tokensOnly } } },
    rules: {
      'no-restricted-syntax': [
        'error', ...DYNAMIC, ...NUMBER_CALLS, ...NUMBER_READS, ROUNDING, ...MARKUP, ...WINDOW,
      ],
      'no-restricted-globals': ['error', ...ENVIRONMENT, ...NUMBERS],
      // Иначе `<!-- eslint-disable -->` в разметке действовал бы
      'svelte/comment-directive': 'off',
      'tay4/tokens-only': 'error',
    },
  },
  {
    // Рисование: точки канвы округляются до пикселя, токены CSS читаются числом
    files: ['ui/plot/**/*.{ts,svelte}'],
    rules: {
      'no-restricted-syntax': ['error', ...DYNAMIC, ...NUMBER_CALLS, ...MARKUP, ...WINDOW],
      'no-restricted-globals': ['error', ...ENVIRONMENT, ...NUMBERS],
    },
  },
  {
    files: ['ui/plot/draw.ts'],
    rules: { 'no-restricted-globals': ['error', ...ENVIRONMENT] },
  },
  {
    // shell видит ui только в точке входа окна; dev в поставку не попадает
    files: ['shell/**/*.ts'],
    ignores: ['shell/renderer/**'],
    rules: {
      'no-restricted-imports': [
        'error',
        { patterns: [{ regex: forbid(['ui', 'view', 'plot', 'dev', 'tests']), message: 'arc42, 5.2, правило 3' }] },
      ],
    },
  },
  {
    files: ['shell/renderer/**/*.ts'],
    rules: {
      'no-restricted-imports': [
        'error',
        {
          patterns: [
            { regex: forbid(['dev', 'tests', 'core-host']), message: 'arc42, 5.2' },
            { group: ['electron', 'node:*'], message: 'окно в песочнице' },
          ],
        },
      ],
    },
  },
  {
    files: ['scripts/**', '*.{js,ts}', 'tests/**', 'shell/*.ts'],
    languageOptions: { globals: globals.node },
  },
  {
    files: ['tests/**/*.ts', 'dev/**/*.{ts,svelte}', 'scripts/**'],
    rules: { 'no-console': 'off' },
  },
);
