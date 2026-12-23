// Описание типов звеньев для показа: имя, формула, имена и смысл параметров
// (FR-SCH-009…014, 022…025). Порядок параметров — порядок файла варианта;
// правил расчёта здесь нет.
import type { MathNode, Position } from '../contract';
import type { Key } from '../i18n';

export interface ParamInfo {
  /** Имя с индексом: `T_{1}`. */
  name: string;
  hint: Key;
  unit?: Key;
  group?: 'num' | 'den';
}

export interface TypeInfo {
  type: number;
  name: Key;
  formula: MathNode;
  params: ParamInfo[];
  /** Файл в `ui/icons`: рисунок типа. */
  icon: string;
}

// ------------------------------------------------------------ запись формул

const sym = (text: string): MathNode => ({ t: 'sym', text });
const num = (text: string): MathNode => ({ t: 'num', text });
const sub = (base: string, index: string): MathNode => ({ t: 'sub', base: sym(base), index: sym(index) });
const pow = (base: MathNode, exp: string): MathNode => ({ t: 'pow', base, exp: num(exp) });
const mul = (...items: MathNode[]): MathNode => ({ t: 'mul', items });
const frac = (top: MathNode, below: MathNode): MathNode => ({ t: 'frac', num: top, den: below });
const sum = (...items: MathNode[]): MathNode => ({
  t: 'sum',
  items: items.map((node) => ({ minus: false, node })),
});
const minus = (first: MathNode, second: MathNode): MathNode => ({
  t: 'sum',
  items: [
    { minus: false, node: first },
    { minus: true, node: second },
  ],
});

const p = sym('p');
const one = num('1');
const [K, T, tau, lambda] = [sym('K'), sym('T'), sym('τ'), sym('λ')];
const Tn = (n: string) => sub('T', n);
/** T·p + 1 */
const lag = (time: MathNode) => sum(mul(time, p), one);
/** T²p² + 2λTp + 1 */
const wave = (time: MathNode, damping: MathNode) =>
  sum(mul(pow(time, '2'), pow(p, '2')), mul(num('2'), damping, time, p), one);
/** ·e^(−τp) */
const late = (node: MathNode): MathNode =>
  mul(node, {
    t: 'pow',
    base: sym('e'),
    exp: { t: 'sum', items: [{ minus: true, node: mul(tau, p) }] },
  });
/** a при условии: «a, t ≤ t₁». */
const when = (value: string, condition: string): MathNode => sym(`${value}, ${condition}`);

// ---------------------------------------------------------------- параметры

const gain = (name = 'K'): ParamInfo => ({ name, hint: 'par.gain' });
const time = (name = 'T'): ParamInfo => ({ name, hint: 'par.time', unit: 'unit.s' });
const delay: ParamInfo = { name: 'τ', hint: 'par.delay', unit: 'unit.s' };
const damp = (name = 'λ'): ParamInfo => ({ name, hint: 'par.damping' });
const info = (name: string, hint: Key, unit?: Key): ParamInfo => ({ name, hint, ...(unit && { unit }) });
const coefficients = (letter: string, from: number, to: number, group: 'num' | 'den') =>
  Array.from({ length: to - from + 1 }, (_, i): ParamInfo => ({
    name: `${letter}_{${from + i}}`,
    hint: 'par.coefficient',
    group,
  }));

const two = (n: number) => String(n).padStart(2, '0');
const build = (
  kind: 'link' | 'nonlinear' | 'signal',
  rows: [formula: MathNode, params: ParamInfo[]][],
): TypeInfo[] =>
  rows.map(([formula, params], i) => ({
    type: i + 1,
    name: `${kind}.${i + 1}` as Key,
    formula,
    params,
    icon: `${kind}-${two(i + 1)}`,
  }));

/** W, R, H, G. */
export const LINKS: TypeInfo[] = build('link', [
  [K, [gain()]],
  [
    sum(sub('K', '1'), frac(sub('K', '2'), p), frac(mul(sub('K', '3'), p), lag(T))),
    [gain('K_{1}'), gain('K_{2}'), gain('K_{3}'), time()],
  ],
  [frac(K, lag(T)), [gain(), time()]],
  [
    late(frac(mul(K, lag(T)), mul(p, lag(Tn('1')), lag(Tn('2'))))),
    [gain(), time(), time('T_{1}'), time('T_{2}'), delay],
  ],
  [late(frac(K, mul(lag(Tn('1')), lag(Tn('2'))))), [gain(), delay, time('T_{1}'), time('T_{2}')]],
  [frac(mul(K, lag(T)), p), [gain(), time()]],
  [
    frac(mul(K, lag(Tn('1')), lag(Tn('2'))), mul(p, lag(T))),
    [gain(), time(), time('T_{1}'), time('T_{2}')],
  ],
  [
    late(frac(K, mul(p, lag(T), wave(Tn('1'), lambda)))),
    [gain(), time(), time('T_{1}'), damp(), delay],
  ],
  [
    late(frac(mul(K, lag(Tn('1')), lag(Tn('2'))), mul(lag(Tn('3')), wave(Tn('4'), lambda)))),
    [gain(), delay, time('T_{1}'), time('T_{2}'), time('T_{3}'), time('T_{4}'), damp()],
  ],
  [frac(one, lag(T)), [time()]],
  [frac(p, lag(T)), [time()]],
  [
    mul(
      K,
      frac(
        sum(mul(sub('b', '0'), pow(p, '8')), sym('…'), sub('b', '8')),
        sum(mul(sub('a', '0'), pow(p, '9')), sym('…'), sub('a', '9')),
      ),
    ),
    [gain(), ...coefficients('b', 0, 8, 'num'), ...coefficients('a', 0, 9, 'den')],
  ],
  [frac(K, pow(p, '2')), [gain()]],
  [frac(mul(K, p), lag(T)), [gain(), time()]],
  [frac(K, wave(T, sym('ξ'))), [gain(), time(), damp('ξ')]],
  [frac(K, sum(mul(pow(T, '2'), pow(p, '2')), one)), [gain(), time()]],
  [frac(mul(K, minus(one, mul(T, p))), sum(one, mul(T, p))), [gain(), time()]],
  [frac(mul(K, lag(Tn('1'))), lag(Tn('2'))), [gain(), time('T_{1}'), time('T_{2}')]],
  [
    mul(
      sub('K', 'p'),
      sum(
        one,
        frac(one, mul(sub('T', 'i'), p)),
        frac(mul(sub('T', 'd'), p), sum(one, frac(mul(sub('T', 'd'), p), sym('N')))),
      ),
    ),
    [gain('K_{p}'), time('T_{i}'), time('T_{d}'), info('N', 'par.filter')],
  ],
  [late(K), [gain(), delay]],
  [mul(sym('X'), sym('(p)')), []],
]);

const x = sym('x');
const level = info('c', 'par.level');
const threshold = info('a', 'par.threshold');
const edge = info('b', 'par.edge');

/** Нелинейность N. */
export const NONLINEAR: TypeInfo[] = build('nonlinear', [
  [x, []],
  [sym('N(x)'), [level, threshold, edge, info('α', 'par.slope', 'unit.deg')]],
  [sym('N(x)'), [level, threshold]],
  [sym('N(x)'), [level, threshold]],
  [sym('N(x)'), [level, threshold, edge]],
  [sym('N(x)'), [level, threshold, edge]],
  [
    sum(mul(sub('a', '1'), x), mul(sub('a', '2'), pow(x, '2')), sym('…'), mul(sub('a', '5'), pow(x, '5'))),
    [1, 2, 3, 4, 5].map((n) => info(`a_{${n}}`, 'par.coefficient')),
  ],
  [sym('N(x)'), [gain('k'), level]],
  [sym('N(x)'), [gain('k'), threshold]],
  [sym('N(x)'), [info('q', 'par.quantum')]],
  [sym('N(x)'), [gain('k'), threshold, info('y_{0}', 'par.start')]],
  [
    sym('N(x)'),
    Array.from({ length: 10 }, (_, i) => [
      info(`x_{${i + 1}}`, 'par.tableX'),
      info(`y_{${i + 1}}`, 'par.tableY'),
    ]).flat(),
  ],
]);

const t = sym('t');
const amplitude = (name = 'a') => info(name, 'par.amplitude');
const moment = info('t_{1}', 'par.moment', 'unit.s');

/** Воздействия f, g, v, z. */
export const SIGNALS: TypeInfo[] = build('signal', [
  [
    sum(sub('a', '0'), mul(sub('a', '1'), t), mul(sub('a', '2'), pow(t, '2'))),
    [
      info('a_{0}', 'par.coefficient'),
      info('a_{1}', 'par.coefficient'),
      info('a_{2}', 'par.coefficient'),
      info('M', 'par.limit'),
    ],
  ],
  [
    mul(
      sym('a'),
      minus(one, {
        t: 'pow',
        base: sym('e'),
        exp: { t: 'sum', items: [{ minus: true, node: mul(sym('b'), t) }] },
      }),
    ),
    [amplitude(), info('b', 'par.rate', 'unit.perS')],
  ],
  [
    sum(mul(sub('a', '1'), sym('sin(ω₁t + φ₁)')), sym('…')),
    [1, 2, 3].flatMap((n) => [
      amplitude(`a_{${n}}`),
      info(`ω_{${n}}`, 'par.frequency', 'unit.radPerS'),
      info(`φ_{${n}}`, 'par.phase', 'unit.rad'),
    ]),
  ],
  [when('a', 't ≤ t₁'), [moment, amplitude()]],
  [sym('ξ(t)'), [info('τ', 'par.interval', 'unit.s'), amplitude()]],
  [when('a', 't ≥ t₁'), [amplitude(), moment]],
  [mul(sym('a'), minus(t, sub('t', '1'))), [amplitude(), moment]],
  [sym('±a'), [amplitude(), info('T', 'par.period', 'unit.s')]],
  [frac(sym('S'), sym('h')), [info('S', 'par.area'), info('h', 'par.interval', 'unit.s'), moment]],
  [sym('±a'), [amplitude(), info('dt', 'par.interval', 'unit.s'), info('seed', 'par.seed')]],
]);

export const typesOf = (position: Position): TypeInfo[] =>
  position === 'N' ? NONLINEAR : 'fgvz'.includes(position) ? SIGNALS : LINKS;

export const typeInfo = (position: Position, type: number): TypeInfo =>
  typesOf(position)[type - 1] ?? (typesOf(position)[0] as TypeInfo);
