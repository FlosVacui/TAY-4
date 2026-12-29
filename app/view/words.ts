import type {
  Curve,
  Diagram,
  Letter,
  PointCode,
  Problem,
  Quantity,
  Subject,
  SyncCore,
  Unit,
  Value,
} from '../contract';
import type { Dictionary, Key, MessageText, Rich } from '../i18n';
import { parseRich } from '../i18n';
import type { PlotTexts } from '../plot';
import type { HistoryLabel } from '../session';
import { typeInfo } from './elements';

/** Подписи кривых по имени из ответа (ADR-0004, `Curve.id`). */
const CURVES: Record<string, Key> = {
  openL: 'curve.openL',
  openPhase: 'curve.openPhase',
  closedL: 'curve.closedL',
  closedPhase: 'curve.closedPhase',
  nyquist: 'curve.nyquist',
  nichols: 'curve.nyquist',
  popov: 'curve.popov',
  harmonic: 'curve.harmonic',
  magnitude: 'curve.magnitude',
  y: 'curve.y',
  second: 'curve.second',
  f: 'signalName.f',
  g: 'signalName.g',
  h: 'signalName.h',
  u: 'signalName.u',
  v: 'signalName.v',
  x: 'signalName.x',
  z: 'signalName.z',
  weight: 'curve.weight',
  step: 'curve.step',
  zeros: 'curve.zeros',
  poles: 'curve.poles',
  closed: 'curve.closed',
  sensitivity: 'curve.sensitivity',
  complementary: 'curve.complementary',
  trajectory: 'curve.trajectory',
  trackMinusOne: 'curve.trackMinusOne',
  trackMinusHalf: 'curve.trackMinusHalf',
  trackHalf: 'curve.trackHalf',
  trackOne: 'curve.trackOne',
  describing: 'curve.describing',
  describingRe: 'curve.describingRe',
  describingIm: 'curve.describingIm',
  stepRoots: 'curve.stepRoots',
  stepNumeric: 'curve.stepNumeric',
  boundary: 'curve.boundary',
  stableNodes: 'curve.stableNodes',
  eta: 'curve.eta',
};

/** Особые точки кривой, у которых есть слово на диаграмме. */
type NamedPoint = 'overflow' | 'pole' | 'zeroModulus' | 'undetermined' | 'phaseUnreliable' | 'modulusUnreliable';
const POINTS: ReadonlySet<PointCode> = new Set<NamedPoint>([
  'overflow',
  'pole',
  'zeroModulus',
  'undetermined',
  'phaseUnreliable',
  'modulusUnreliable',
]);

/** Критерии перебора по порядку строк таблицы. */
const CRITERIA: readonly Key[] = ['q.integral1', 'q.integral2', 'q.settlingTime'];

/** Подстановки, которые ядро присылает числом в виде текста. */
const NUMBERS: ReadonlySet<string> = new Set([
  'from',
  'to',
  'value',
  'omega',
  'turn',
  'step',
  'error',
  'mean',
  'drift',
  'first',
  'second',
  'settling',
  'change',
  'amplitude',
]);

/** Слова и числа на языке интерфейса. Числа строит только ядро. */
export class Words {
  readonly dict: Dictionary;
  readonly #core: SyncCore;

  constructor(dict: Dictionary, core: SyncCore) {
    this.dict = dict;
    this.#core = core;
  }

  get lang() {
    return this.dict.lang;
  }

  t = (key: Key, args = {}): string => this.dict.t(key, args);
  rich = (key: Key, args = {}): Rich => parseRich(this.dict.t(key, args));

  /** Числа строками, одним запросом. Отказ ядра — «—» с причиной у вызывающего. */
  numbers(values: Value[]): (string | null)[] {
    if (values.length === 0) return [];
    const answer = this.#core.ask({ kind: 'formatNumber', values, lang: this.lang });
    return answer.ok ? answer.reply.texts : values.map(() => null);
  }

  /** Единица с пробелом перед ней; градусы — без пробела (3.4, раздел 11). */
  unit(unit: Unit): string {
    if (unit === 'none') return '';
    const text = this.t(`unit.${unit}`);
    return unit === 'deg' ? text : `\u00a0${text}`;
  }

  quantity = (quantity: Quantity): Rich => this.rich(`q.${quantity}`);

  /** Хранимый текст числа — со знаком языка: `0.5` → `0,5`, `-1E-5` → `−1E−5`. */
  stored(text: string): string {
    const local = text.replaceAll('-', '\u2212');
    return this.lang === 'ru' ? local.replace('.', ',') : local;
  }

  /** «A = 2,5, B = 1». */
  subject(list: readonly Subject[]): string {
    return list.map(({ letter, text }) => `${letter} = ${this.stored(text)}`).join(', ');
  }

  /** Числа замечаний приходят текстом с точкой: знак ставит язык. */
  problem = (problem: Problem): MessageText => {
    const args = Object.entries(problem.args ?? {}).map(([name, value]) => {
      const number = NUMBERS.has(name) && typeof value === 'string';
      return [name, number ? this.stored(value) : value];
    });
    return this.dict.message({ ...problem, args: Object.fromEntries(args) });
  };

  /** Почему команда недоступна, одной строкой. */
  why(reason: Key | Problem): string {
    if (typeof reason === 'string') return this.t(reason);
    const { title, text } = this.problem(reason);
    return [title, text].filter(Boolean).join('. ');
  }

  /** Подпись записи истории: «K в W». */
  history(label: HistoryLabel): string {
    switch (label.t) {
      case 'param': {
        const name = typeInfo(label.position, label.type).params[label.index]?.name ?? '';
        return this.t('undo.param', { param: plainName(name), position: label.position });
      }
      case 'formula':
      case 'type':
        return this.t(`undo.${label.t}`, { position: label.position });
      case 'letter':
        return this.t('undo.letter', { letter: label.letter });
      case 'accept':
        return this.t('undo.accept', { letters: label.letters.join(', ') });
      case 'slider': {
        const { target } = label;
        const name =
          target.by === 'letter'
            ? (target.letter as Letter)
            : plainName(typeInfo(target.position, target.type).params[target.index]?.name ?? '');
        return this.t('undo.slider', { name });
      }
      default:
        return this.t(`undo.${label.t}`);
    }
  }

  curve = ({ kind }: Diagram, { id, subject }: Curve): Rich => {
    const known = CURVES[id];
    if (known) {
      const values = this.subject(subject);
      return [...this.rich(known), ...(values ? parseRich(`, ${values}`) : [])];
    }
    const [head, n = ''] = id.split('-');
    if (kind === 'minimumError') return this.#variant(head ?? '', n, this.subject(subject));
    if (head === 'branch') return this.rich('curve.branch', { n });
    if (subject.length > 0) return parseRich(this.subject(subject));
    return head === 'variant' ? this.rich('curve.variant', { n }) : parseRich(id);
  };

  /** Кривая перебора: «№ 5: A = 1», «лучший по I₁, I₂: A = 4», «выбранный: A = 1». */
  #variant(head: string, n: string, values: string): Rich {
    const by = [...n].map((digit) => plainName(this.t(CRITERIA[Number(digit) - 1] ?? 'q.number'))).join(', ');
    const name =
      head === 'best' ? this.t('curve.best', { by }) : head === 'asked' ? this.t('curve.asked') : `№ ${n}`;
    return parseRich(values ? `${name}: ${values}` : name);
  }

  /** Слова диаграммы. */
  get plot(): PlotTexts {
    return {
      lang: this.lang,
      axis: (quantity, unit) => {
        const text = this.unit(unit).trim();
        return [...this.quantity(quantity), ...parseRich(text && `, ${text}`)];
      },
      curve: this.curve,
      value: (quantity, unit, text) =>
        `${this.quantity(quantity).map((part) => part.text).join('')} = ${text}${this.unit(unit)}`,
      point: (code) => (code === 'gap' || !POINTS.has(code) ? '' : this.t(`point.${code as NamedPoint}`)),
      mark: (quantity, text) => [...this.quantity(quantity), ...parseRich(` = ${text}`)],
    };
  }
}

/** `T_{1}` → `T1`: там, где индексов нет. */
export const plainName = (name: string): string => name.replace(/_\{(.*?)\}/g, '$1');
