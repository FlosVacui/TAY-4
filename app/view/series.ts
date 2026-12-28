// Серия: текущий вариант и снимки глазами одного исследования.
import type { IndicatorId, JobRequest, Range } from '../contract';
import type { Rich } from '../i18n';
import { parseRich, richText } from '../i18n';
import type { CurveStyle } from '../plot';
import type { Pin, Variant } from '../session';
import type { ParamModel } from './models';
import type { Side } from './params';
import { differencesOf, paramText, usedValues } from './params';
import type { ViewId } from './studies';
import type { Words } from './words';

export const CURRENT = 'current';

/**
 * Виды, которые отвечают об одном варианте: у них есть свой ответ у каждой серии. Для
 * сравнения — два главных показателя; пусто — показателей нет, но таблица или формула
 * выбранной серии есть. Остальные перебирают значения сами: сетка Рауса, D-разбиение,
 * поиск минимума.
 */
export const COMPARED: Partial<Record<ViewId, readonly IndicatorId[]>> = {
  rootLocus: ['stabilityDegree', 'oscillationIndex'],
  rootTable: ['stabilityDegree', 'oscillationIndex'],
  nyquist: ['phaseMargin', 'gainMargin'],
  bode: ['phaseMargin', 'gainMargin'],
  magnitude: ['resonancePeak', 'bandwidth'],
  freqTable: ['phaseMargin', 'gainMargin'],
  process: ['overshoot', 'settlingTime'],
  poleZero: ['stabilityDegree', 'oscillationIndex'],
  rootLocusK: ['criticalGain', 'criticalFrequency'],
  nichols: ['phaseMargin', 'gainMargin'],
  describingFunction: ['gainPeak', 'gainPeakAmplitude'],
  harmonic: ['cycleInput', 'cycleFrequency'],
  phasePortrait: ['portraitScale'],
  closedBode: ['resonancePeak', 'bandwidth'],
  sensitivity: ['sensitivityPeak', 'complementaryPeak'],
  weight: ['weightPeak', 'stepEnd'],
  stepByRoots: ['steadyState', 'stepDeviation'],
  stepFormula: [],
  tf: [],
  hurwitz: [],
};

/**
 * Стилей девять: нулевой — текущей серии, остальные восемь — снимкам, по одному. У
 * семейства стиль свой, поэтому у разных систем одинаковых нет (R-uib-19).
 */
export const styleOf = (pin: Pin | null): CurveStyle =>
  pin?.group ? { role: 'family', index: 1 + ((pin.slot - 1) % 8) } : { role: 'main', index: pin?.slot ?? 0 };

/** Номер снимка — номер его стиля, 1…8. */
export const numberOf = (pin: Pin): number => pin.slot;

/** Имя снимка, у которого нет ни букв, ни отличий. Кривые семейства различает A. */
export const nameOf = (words: Words, pin: Pin): Rich =>
  pin.group ? tagOf(words, pin) : words.rich('series.name', { n: numberOf(pin) });

/** «A = 2»: у конца кривой семейства. */
export const tagOf = (words: Words, { variant }: Pin): Rich => parseRich(`A = ${words.stored(variant.letters.A || '0')}`);

const comma: Rich = [{ text: ', ', style: 'normal' }];

/** Отличие подписью: «R: K = 2», «Паде 2». */
const short = (param: ParamModel): Rich => {
  const place: Rich = param.position ? [{ text: `${param.position}: `, style: 'normal' }] : [];
  return param.symbol.length > 0
    ? [...place, ...paramText(param)]
    : [...place, { text: `${param.name}: ${[param.value, param.unit].filter(Boolean).join(' ')}`, style: 'normal' }];
};

/** Буквы варианта: «τ = 0,1755, K = 2». */
const lettersOf = (words: Words, variant: Variant): Rich =>
  usedValues(words, variant).flatMap((param, i) => [...(i > 0 ? comma : []), ...paramText(param)]);

export interface Titled {
  title: Rich;
  differences: ParamModel[];
}

/**
 * Подписи серий: сначала текущая. Коротко — буквы; совпали с чужими или букв нет —
 * первое отличие, а сколько их ещё, говорит многоточие.
 */
export function titles(
  words: Words,
  now: Side,
  held: readonly { pin: Pin; request: JobRequest; span?: Range | undefined }[],
): { current: Rich; pins: Titled[] } {
  const own = lettersOf(words, now.variant);
  const current = own.length > 0 ? own : words.rich('ind.current');
  const all = held.map(({ pin, request, span }) => ({
    pin,
    letters: lettersOf(words, pin.variant),
    differences: differencesOf(words, { variant: pin.variant, request }, now, span),
  }));
  const seen = [richText(current), ...all.map(({ letters }) => richText(letters))];
  const pins = all.map(({ pin, letters, differences }): Titled => {
    const text = richText(letters);
    if (text !== '' && seen.filter((other) => other === text).length === 1) return { title: letters, differences };
    // Буквы уже названы: нужно то, чего по ним не видно
    const known = usedValues(words, pin.variant).map((param) => JSON.stringify(param));
    const [first, ...more] = differences.filter((param) => !known.includes(JSON.stringify(param)));
    const extra: Rich = first ? [...short(first), ...(more.length > 0 ? [{ text: '…', style: 'normal' as const }] : [])] : [];
    const title = [...letters, ...(text !== '' && first ? comma : []), ...extra];
    return { title: title.length > 0 ? title : nameOf(words, pin), differences };
  });
  return { current, pins };
}
