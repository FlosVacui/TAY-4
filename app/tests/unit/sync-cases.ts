// Запросы быстрых функций, на которых сверяются N-API и WASM.
import type { NumberFormat, SyncRequest, Unit } from '../../contract';
import { MINIMUM, job } from './tools';

const NUMBERS = [
  0, -0, 1, -1, 0.1, 1 / 3, Math.PI, -2.675, 0.125, 2.5, 1.6713953, 24.2059283173, 1e-4, 9.99995e-5,
  1e15, 1e14, 123456.789, 5e-324, 1.7976931348623157e308, -1.2345678901234567e-100,
];
const FORMATS: NumberFormat[] = [
  { kind: 'significant', digits: 5 },
  { kind: 'significant', digits: 17 },
  { kind: 'fixed', digits: 0 },
  { kind: 'fixed', digits: 2 },
  { kind: 'shortest' },
];
const DRAFTS = ['', '00.50', '-.5', '1,5', '1E+3', 'b', 'C', '12ABC', '1e', '1e400', ' 7 ', '１', '-0', '.'];
const RANGES: [number, number][] = [[0, 7], [-3, 2], [0.015, 0.065], [1e6, 1e6 + 10], [-1e-12, 1e-12], [5, 5], [2, 1]];

const PLAIN: SyncRequest[] = [
  ...FORMATS.flatMap((format) =>
    (['ru', 'en'] as const).map(
      (lang): SyncRequest => ({
        kind: 'formatNumber',
        values: NUMBERS.map((n) => ({ n, unit: 'none' as Unit, format })),
        lang,
      }),
    ),
  ),
  ...DRAFTS.map(
    (draft): SyncRequest => ({
      kind: 'checkField',
      draft,
      rule: { letters: 'ab', number: { kind: 'any' }, empty: true },
    }),
  ),
  ...RANGES.map(
    ([from, to]): SyncRequest => ({
      kind: 'ticks',
      range: { from, to },
      scale: 'linear',
      rule: 'nice125',
      direction: 'x',
      size: 500,
      lang: 'ru',
    }),
  ),
  { kind: 'ticks', range: { from: 0.013, to: 740 }, scale: 'log10', rule: 'decades', direction: 'x', size: 900, lang: 'en' },
  { kind: 'ticks', range: { from: -1, to: 1 }, scale: 'log10', rule: 'decades', direction: 'x', size: 900, lang: 'en' },
  { kind: 'ticks', range: { from: -291.7, to: 12 }, scale: 'linear', rule: 'phase', direction: 'y', size: 400, lang: 'ru' },
  {
    kind: 'cursorText',
    parts: [
      { quantity: 'omega', unit: 'radPerS', n: 1.6713953 },
      { quantity: 'decibel', unit: 'dB', n: -7.95879 },
    ],
    lang: 'ru',
  },
  {
    kind: 'applyView',
    view: { x: { from: 0, to: 10 }, y: [{ from: 0, to: 10 }] },
    action: { kind: 'wheel', x: 3, y: [4], steps: -3 },
    zoom: 'free',
    xScale: 'linear',
    horizon: 5,
  },
  {
    kind: 'formulaText',
    node: { t: 'frac', num: { t: 'sym', text: 'K' }, den: { t: 'pow', base: { t: 'sym', text: 'p' }, exp: { t: 'num', text: '2' } } },
    style: 'latex',
    lang: 'ru',
  },
  { kind: 'lane', request: job(MINIMUM).meta },
  { kind: 'familyValues', a: { from: '0', to: '1', step: '0.1' } },
];

export const SYNC_CASES: { request: SyncRequest; columns: Float64Array[] }[] = [
  ...PLAIN.map((request) => ({ request, columns: [] })),
  {
    request: {
      kind: 'fit',
      curves: [{ x: 0, y: 1, axis: 0 }],
      axes: 1,
      xScale: 'linear',
      unitCircle: true,
      ratio: 1.5,
    },
    columns: [Float64Array.of(-3, 0.1, Number.NaN, 7), Float64Array.of(1, 2, 3, Number.NaN)],
  },
];
