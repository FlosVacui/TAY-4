// Образцы ответов ядра: contract/samples. Собраны тестом Rust, руками не
// правятся (docs/architecture/dev-setup.md).
import type { ElementInput, Envelope, Letters, Problem, StudyResult, Study, SystemInput } from '../contract';
import { envelope } from '../contract';
import type { SessionParams, Variant } from '../session';

export interface SampleSource {
  /** `recorded` — ответ ядра, `staged` — собран из эталонов. */
  kind: 'recorded' | 'staged';
  from: string;
}

export interface SampleAnswer {
  source: SampleSource;
  letters: Letters;
  /** Звенья, которые отличаются от схемы сценария: у UC-02 это H = 1. */
  elements: ElementInput[];
  study: Study;
  result: Envelope<StudyResult> | null;
  problem: Problem | null;
}

export interface Scenario {
  id: string;
  title: string;
  system: SystemInput;
  params: Partial<SessionParams>;
  answers: SampleAnswer[];
}

interface RawAnswer {
  source: SampleSource;
  letters: Letters;
  elements: ElementInput[];
  study: Study;
  result: StudyResult | null;
  problem: Problem | null;
  columns: (number | null)[][];
}

/** В JSON нет NaN: пустая точка записана `null`. */
const read = (raw: Omit<Scenario, 'answers'> & { answers: RawAnswer[] }): Scenario => ({
  ...raw,
  answers: raw.answers.map(({ columns, result, ...rest }) => ({
    ...rest,
    result: result && envelope(result, columns.map((c) => Float64Array.from(c, (v) => v ?? NaN))),
  })),
});

const files = import.meta.glob<Parameters<typeof read>[0]>('../contract/samples/*.json', {
  eager: true,
  import: 'default',
});

export const SCENARIOS: Scenario[] = Object.values(files).map(read);

export const scenario = (id: string): Scenario => {
  const found = SCENARIOS.find((s) => s.id === id);
  if (!found) throw new Error(`нет образца ${id}`);
  return found;
};

/** Вариант сеанса из системы образца. */
export const variantOf = ({ title, system }: Scenario): Variant => ({
  title,
  order: system.order,
  randomSeed: system.randomSeed,
  letters: { ...system.letters },
  elements: system.elements.map((e) => ({ ...e, selected: true })),
});
