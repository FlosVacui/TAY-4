// Параметр отдельными частями: обозначение, название, значение, единица. И все
// отличия снимка от текущего варианта теми же частями.
import type { JobRequest, Letter, Position, Range } from '../contract';
import type { Key, Rich } from '../i18n';
import { parseRich } from '../i18n';
import type { Variant } from '../session';
import { LETTERS, POSITIONS, selected, systemOf } from '../session';
import { typeInfo } from './elements';
import type { ParamModel } from './models';
import { usedLetters } from './studies';
import type { Words } from './words';

/** Название без единицы: в словаре она бывает в конце, «Запаздывание, с». */
const bare = (hint: string, unit: string): string =>
  unit !== '' && hint.endsWith(`, ${unit}`) ? hint.slice(0, -unit.length - 2) : hint;

/** Параметр звена. Пустой — ноль. Единица — только у числа: у буквы она в «Значениях». */
export function paramOf(words: Words, position: Position, type: number, index: number, text: string): ParamModel {
  const info = typeInfo(position, type).params[index];
  const unit = info?.unit ? words.t(info.unit) : '';
  return {
    position,
    symbol: parseRich(info?.name ?? '?'),
    name: info ? bare(words.t(info.hint), unit) : '',
    value: words.stored(text === '' ? '0' : text),
    unit: LETTERS.includes(text as Letter) ? '' : unit,
  };
}

/** Где стоит буква: параметры и формулы. */
const placesOf = (variant: Variant, letter: Letter) =>
  POSITIONS.flatMap((position) => {
    const { type, params, formula = '' } = selected(variant, position);
    const own = params.flatMap((text, index) => (text === letter ? [{ position, type, index }] : []));
    return type === 21 && formula.includes(letter) ? [...own, { position, type, index: -1 }] : own;
  });

/**
 * Значение буквы. Она стоит в одном параметре — обозначение его: «τ», а не «A».
 * Название — место буквы в схеме.
 */
export function letterOf(words: Words, variant: Variant, letter: Letter): ParamModel {
  const places = placesOf(variant, letter);
  const [only] = places;
  const own = places.length === 1 && only && only.index >= 0 ? typeInfo(only.position, only.type).params[only.index] : undefined;
  const unit = own?.unit ? words.t(own.unit) : '';
  return {
    ...(own && only && { position: only.position }),
    symbol: parseRich(own?.name ?? letter),
    name: own ? `${letter}: ${bare(words.t(own.hint), unit)}` : letter,
    value: words.stored(variant.letters[letter] || '0'),
    unit,
  };
}

/** Память о неизменяемом: одни слова, один вариант — один ответ. Нужен он каждой вкладке. */
function remember<T>(make: (words: Words, variant: Variant) => T): (words: Words, variant: Variant) => T {
  const all = new WeakMap<Words, WeakMap<Variant, T>>();
  return (words, variant) => {
    const own = all.get(words) ?? new WeakMap<Variant, T>();
    all.set(words, own);
    const value = own.get(variant) ?? make(words, variant);
    own.set(variant, value);
    return value;
  };
}

/** Буквы варианта. */
export const usedValues = remember((words, variant): ParamModel[] =>
  usedLetters(variant).map((letter) => letterOf(words, variant, letter)),
);

/** «τ = 0,1755 с»: строкой с обозначением. */
export const paramText = ({ symbol, value }: ParamModel): Rich => [...symbol, { text: ` = ${value}`, style: 'normal' }];

/** Строка отличия без звена: режим, окно, диапазон. */
const plain = (words: Words, name: Key, value: string, unit = ''): ParamModel => ({
  symbol: [],
  name: words.t(name),
  value,
  unit,
});

/** Окно процесса, если вид от него зависит: у гармонической линеаризации — её строка «процесс». */
const windowKey = (study: JobRequest['study']): string => {
  if (study.kind === 'harmonic') return JSON.stringify([study.to]);
  return study.kind === 'process' ? JSON.stringify([study.from, study.to, study.resume?.shifts]) : '';
};

/** Кривые серии и текущего варианта в этом виде — на одном окне. */
const sameWindow = (a: JobRequest['study'], b: JobRequest['study']): boolean => windowKey(a) === windowKey(b);

/** Снимок и текущий вариант: схема и вопрос этого исследования. */
export interface Side {
  variant: Variant;
  request: JobRequest;
}

/** Чем отличается сама схема: от исследования это не зависит. Буквы — первыми. */
const schemes = remember((words, now) => {
  const wanted = systemOf(now);
  return remember((_, held) => schemeOf(words, held, now, systemOf(held), wanted));
});

function schemeOf(
  words: Words,
  held: Variant,
  now: Variant,
  mine: JobRequest['system'],
  wanted: JobRequest['system'],
): ParamModel[] {
  const out: ParamModel[] = [];
  const inUse = new Set([...usedLetters(held), ...usedLetters(now)]);
  for (const letter of LETTERS) {
    // Буква, которой нет ни в одной из схем, ничего не меняет
    if (!inUse.has(letter)) continue;
    if ((held.letters[letter] || '0') !== (now.letters[letter] || '0')) out.push(letterOf(words, held, letter));
  }
  for (const { position, type, params, formula = '' } of mine.elements) {
    const other = wanted.elements.find((e) => e.position === position);
    if (!other) continue;
    if (other.type !== type) {
      out.push({ ...plain(words, 'param.type', words.t(typeInfo(position, type).name)), position });
      if (type === 21) out.push({ ...plain(words, 'param.formula', formula), position });
      params.forEach((text, i) => out.push(paramOf(words, position, type, i, text)));
      continue;
    }
    if (type === 21) {
      if ((other.formula ?? '') !== formula) out.push({ ...plain(words, 'param.formula', formula), position });
      continue;
    }
    params.forEach((text, i) => {
      if ((other.params[i] || '0') !== (text || '0')) out.push(paramOf(words, position, type, i, text));
    });
  }
  if (mine.order !== wanted.order) {
    out.push(plain(words, 'param.order', words.t(mine.order === 'R' ? 'param.orderR' : 'param.orderN')));
  }
  if (mine.randomSeed !== wanted.randomSeed) out.push(plain(words, 'param.seed', String(mine.randomSeed)));
  return out;
}

/**
 * Все отличия снимка: значения — его. Схема, затем параметры счёта и вопрос этого
 * исследования. `span` — окно посчитанного процесса: когда его подобрало ядро, из
 * запроса оно не видно.
 */
export function differencesOf(words: Words, held: Side, now: Side, span?: Range): ParamModel[] {
  const [mine, wanted] = [held.request, now.request];
  const out = [...schemes(words, now.variant)(words, held.variant)];
  const { mode, pade, step } = mine.calc;
  if (mode !== wanted.calc.mode) out.push(plain(words, 'param.mode', words.t(mode === 'main' ? 'status.main' : 'status.compat')));
  if (pade !== wanted.calc.pade) out.push(plain(words, 'set.pade', String(pade)));
  if (step !== wanted.calc.step) out.push(plain(words, 'set.calcStep', words.stored(step)));
  const [a, b] = [mine.study, wanted.study];
  if ('open' in a && 'open' in b && a.open !== b.open) {
    out.push(plain(words, 'set.open', words.t(a.open === 'h' ? 'set.openH' : 'set.openX')));
  }
  if (a.kind === 'rootLocus' && b.kind === 'rootLocus' && JSON.stringify(a.a) !== JSON.stringify(b.a)) {
    const [from = '', to = '', h = ''] = [a.a.from, a.a.to, a.a.step].map((text) => words.stored(text || '0'));
    out.push(plain(words, 'param.range', words.t('param.rangeValue', { from, to, step: h })));
  }
  if ((a.kind === 'process' || a.kind === 'harmonic') && !sameWindow(a, b)) {
    const start = a.kind === 'process' ? (a.from ?? '0') : '0';
    const ends = span && a.kind === 'process' ? words.numbers([span.from, span.to].map((n) => ({ n, unit: 's', format: { kind: 'shortest' } }))) : [];
    const [from, to] = ends.length === 2 ? ends : [words.stored(start), a.to === undefined ? null : words.stored(a.to)];
    out.push(plain(words, 'param.window', to === null || to === undefined ? words.t('param.windowAuto') : `${from ?? ''}…${to}`, to ? words.t('unit.s') : ''));
  }
  return out;
}
