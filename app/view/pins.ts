import type { JobRequest, Range, Study } from '../contract';
import { typeInfo } from './elements';
import type { Words } from './words';
import { plainName } from './words';

type Calc = JobRequest['calc'];

/** Виды, которым нужен многочлен: запаздывание в них — дробь Паде и в основном режиме. */
const BY_POLYNOMIAL: ReadonlySet<Study['kind']> = new Set(['rootLocus', 'rootTable', 'rootLocusK', 'poleZero']);

/** Больше стольких отличий в звеньях — «прежняя схема» с номером закрепления. */
const NAMED = 3;

const delayOf = (words: Words, { mode, pade }: Calc, kind: Study['kind']): string => {
  if (mode === 'compat11') return words.t('pin.compat', { pade });
  if (BY_POLYNOMIAL.has(kind)) return words.t('pin.pade', { pade });
  // Режим, а не запаздывание: его в схеме может и не быть (R-4.3c-35)
  return kind === 'process' ? words.t('pin.main') : words.t('pin.exact');
};

/** Чем схема кривой отличается от нынешней: `W: K = 2`. Буквы — не здесь. */
function links(words: Words, held: JobRequest['system'], now: JobRequest['system'], n: number): string[] {
  const all = held.elements.flatMap((element) => {
    const { position, type, params, formula } = element;
    const other = now.elements.find((e) => e.position === position);
    if (!other) return [];
    if (other.type !== type) return [words.t('pin.type', { position, type })];
    const { params: names } = typeInfo(position, type);
    const own = params.flatMap((text, i) =>
      (other.params[i] ?? '') === text
        ? []
        : [`${position}: ${plainName(names[i]?.name ?? '')} = ${words.stored(text === '' ? '0' : text)}`],
    );
    return (other.formula ?? '') === (formula ?? '') ? own : [...own, words.t('pin.formula', { position })];
  });
  if (held.order !== now.order) all.push(words.t('pin.order'));
  return all.length > NAMED ? [words.t('pin.scheme', { n })] : all;
}

/** Окно процесса запроса: границы и «Продолжить». */
const windowOf = (study: Study): string =>
  study.kind === 'harmonic' ? JSON.stringify([study.to]) : study.kind === 'process' ? JSON.stringify([study.from, study.to, study.resume?.shifts, study.resume?.nodes]) : '';

/**
 * Чем закреплённая кривая отличается от того, что считалось бы сейчас: звенья,
 * точка размыкания, запаздывание; у годографа — его диапазон A. Буквы названы
 * отдельно и всегда. `n` — номер закрепления: две прежние схемы не путаются.
 * `span` — окно, на котором закреплённый процесс посчитан: I₁ и I₂ зависят от него.
 */
export function differences(words: Words, held: JobRequest, now: JobRequest, n: number, span?: Range): string[] {
  const [mine, wanted] = [held.study, now.study];
  const out: string[] = [];
  if (mine.kind === 'rootLocus') {
    const { from, to, step } = mine.a;
    const [a, b, h] = [from, to, step].map((text) => words.stored(text === '' ? '0' : text));
    out.push(words.t('pin.range', { from: a ?? '', to: b ?? '', step: h ?? '' }));
  }
  out.push(...links(words, held.system, now.system, n));
  if ('open' in mine && 'open' in wanted && mine.open !== wanted.open) {
    out.push(words.t('pin.point', { point: mine.open }));
  }
  const delay = delayOf(words, held.calc, mine.kind);
  if (delay !== delayOf(words, now.calc, mine.kind)) out.push(delay);
  if (held.calc.step !== now.calc.step) out.push(words.t('pin.step', { step: words.stored(held.calc.step) }));
  if (mine.kind === 'harmonic' && windowOf(mine) !== windowOf(wanted)) {
    // Само окно в ответе не видно: оно либо задано, либо подобрано ядром
    out.push(mine.to === undefined ? words.t('pin.windowAuto') : words.t('pin.window', { from: '0', to: words.stored(mine.to) }));
  } else if (span && windowOf(mine) !== windowOf(wanted)) {
    const [from, to] = words.numbers([span.from, span.to].map((x) => ({ n: x, unit: 's', format: { kind: 'shortest' } })));
    out.push(words.t('pin.window', { from: from ?? '', to: to ?? '' }));
  }
  return out;
}
