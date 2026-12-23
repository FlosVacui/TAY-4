import type { FieldRule, Problem, StepGrid, Study } from '../contract';
import { problem } from '../contract';
import type { Key } from '../i18n';
import type { SessionParams, Variant } from '../session';
import { GRID_RULES, LETTERS, NUMBER_RULES, POSITIONS, selected } from '../session';

export const TAB_IDS = ['system', 'roots', 'routh', 'freq', 'process', 'minimum', 'analysis'] as const;
export type TabId = (typeof TAB_IDS)[number];

/** Поле полосы настроек: что показать и как записать в параметры сеанса. */
export interface SettingSpec {
  id: string;
  label: Key;
  args?: Record<string, string>;
  hint: Key;
  unit?: Key;
  kind: 'number' | 'choice' | 'switch';
  rule?: FieldRule;
  choices?: { value: string; label: Key }[];
  read(params: SessionParams): string;
  write(text: string, params: SessionParams): Partial<SessionParams>;
}

export interface ViewSpec {
  id: string;
  label: Key;
  /** Место задачи: `freq.nyquist`. */
  place: string;
  show: 'plot' | 'table' | 'formulas';
  /** Что считать; `Problem` — считать нечего, и вот почему. */
  study(params: SessionParams, variant: Variant): Study | Problem;
  /** Долгий расчёт: только по F9 (3.2, раздел 3.9). */
  demand?(params: SessionParams): boolean;
  settings: SettingSpec[];
}

export interface TabSpec {
  id: TabId;
  label: Key;
  views: ViewSpec[];
}

export const isProblem = (value: Study | Problem): value is Problem => 'severity' in value;

// ------------------------------------------------------------------- поля

type GridName = keyof typeof GRID_RULES;

/** «от, до, шаг» одного диапазона. */
function gridFields(name: GridName, symbol: string, hint: Key = 'set.range.hint'): SettingSpec[] {
  return (['from', 'to', 'step'] as const).map((part) => ({
    id: `${name}.${part}`,
    label: `set.${part}`,
    args: { name: symbol },
    hint,
    kind: 'number',
    rule: GRID_RULES[name][part],
    read: (params) => params[name][part],
    write: (text, params) => ({ [name]: { ...params[name], [part]: text } }),
  }));
}

type SwitchName = 'marginArc' | 'popov' | 'magnitudeLog';
const toggle = (id: SwitchName, label: Key, hint: Key): SettingSpec => ({
  id,
  label,
  hint,
  kind: 'switch',
  read: (params) => (params[id] ? 'on' : ''),
  write: (text) => ({ [id]: text === 'on' }),
});

type ChoiceName =
  | 'openNyquist'
  | 'openBode'
  | 'openSystem'
  | 'bodeShift'
  | 'rootsOf'
  | 'second'
  | 'band'
  | 'partitionLetter';
const choice = (
  id: ChoiceName,
  label: Key,
  hint: Key,
  choices: { value: string; label: Key }[],
): SettingSpec => ({
  id,
  label,
  hint,
  kind: 'choice',
  choices,
  read: (params) => params[id],
  write: (text) => (choices.some((c) => c.value === text) ? { [id]: text } : {}),
});

const opening = (id: 'openNyquist' | 'openBode' | 'openSystem') =>
  choice(id, 'set.open', 'set.open.hint', [
    { value: 'h', label: 'set.openH' },
    { value: 'x', label: 'set.openX' },
  ]);

const BAND = choice('band', 'set.band', 'set.band.hint', [
  { value: 'five', label: 'set.band5' },
  { value: 'two', label: 'set.band2' },
]);

/** Буквы, которые есть в выбранных звеньях. */
export function usedLetters(variant: Variant): (typeof LETTERS)[number][] {
  return LETTERS.filter((letter) =>
    POSITIONS.some((position) => {
      const { type, params, formula = '' } = selected(variant, position);
      const inFormula = type === 21 && new RegExp(`(?<![A-Za-z])${letter}(?![A-Za-z])`).test(formula);
      return inFormula || params.includes(letter);
    }),
  );
}

/** Перебирать нечего: букв A и B нет (FR-MIN-001). */
const noLetters = (variant: Variant): Problem | null =>
  usedLetters(variant).some((l) => l === 'A' || l === 'B') ? null : problem('MSG-006', undefined, { severity: 'info' });

const sweep = (grid: StepGrid, letter: 'A' | 'B', variant: Variant): StepGrid | undefined =>
  usedLetters(variant).includes(letter) ? grid : undefined;

/** Узлов в диапазоне — грубо: решает только, запускать ли счёт самому. */
const roughly = ({ from, to, step }: StepGrid): number => {
  const n = (Number(to) - Number(from)) / Number(step);
  return Number.isFinite(n) && n > 0 ? n + 1 : 1;
};

// --------------------------------------------------------------- исследования

const fixed =
  (study: Study): ViewSpec['study'] =>
  () =>
    study;

const analysis = (
  id: Study['kind'],
  study: ViewSpec['study'],
  settings: SettingSpec[] = [],
): ViewSpec => ({
  id,
  label: `view.${id}` as Key,
  place: `analysis.${id}`,
  show: 'plot',
  study,
  settings,
});

const partition = { from: '0', to: '10', nodes: 20 };
const minimum = (id: 'minimum' | 'minimumTable', show: 'plot' | 'table'): ViewSpec => ({
  id,
  label: `view.${id}`,
  place: 'minimum',
  show,
  demand: () => true,
  study: (p, variant) => {
    const refused = noLetters(variant);
    if (refused) return refused;
    const b = sweep(p.minimumB, 'B', variant);
    return { kind: 'minimum', a: p.minimumA, ...(b && { b }), settling: p.settling };
  },
  settings: [
    ...gridFields('minimumA', 'A'),
    ...gridFields('minimumB', 'B'),
    {
      id: 'settling',
      label: 'set.settling',
      hint: 'set.settling.hint',
      unit: 'unit.s',
      kind: 'number',
      rule: NUMBER_RULES.settling,
      read: (p) => p.settling,
      write: (text) => ({ settling: text }),
    },
  ],
});

/** Вкладки, их виды и настройки (3.2, раздел 3.4). */
export const TABS: readonly TabSpec[] = [
  {
    id: 'system',
    label: 'tab.system',
    views: [
      {
        id: 'tf',
        label: 'view.tf',
        place: 'system.tf',
        show: 'formulas',
        study: (p) => ({ kind: 'transferFunctions', open: p.openSystem }),
        settings: [opening('openSystem')],
      },
    ],
  },
  {
    id: 'roots',
    label: 'tab.roots',
    views: [
      {
        id: 'rootLocus',
        label: 'view.rootLocus',
        place: 'roots.locus',
        show: 'plot',
        study: (p, variant) => noLetters(variant) ?? { kind: 'rootLocus', a: p.locusA },
        settings: gridFields('locusA', 'A'),
      },
      {
        id: 'rootTable',
        label: 'view.rootTable',
        place: 'roots.table',
        show: 'table',
        study: (p) => ({ kind: 'rootTable', of: p.rootsOf }),
        settings: [
          choice('rootsOf', 'set.rootsOf', 'set.rootsOf.hint', [
            { value: 'closed', label: 'set.closed' },
            { value: 'openH', label: 'set.openedH' },
            { value: 'openX', label: 'set.openedX' },
          ]),
        ],
      },
    ],
  },
  {
    id: 'routh',
    label: 'tab.routh',
    views: [
      {
        id: 'routhGrid',
        label: 'view.routhGrid',
        place: 'routh.grid',
        show: 'table',
        // Больше 100 клеток считается по запросу
        demand: (p) => roughly(p.routhA) * roughly(p.routhB) > 100,
        study: (p, variant) => {
          const refused = noLetters(variant);
          if (refused) return refused;
          const b = sweep(p.routhB, 'B', variant);
          return { kind: 'routhGrid', a: p.routhA, ...(b && { b }) };
        },
        settings: [...gridFields('routhA', 'A'), ...gridFields('routhB', 'B')],
      },
      {
        id: 'hurwitz',
        label: 'view.hurwitz',
        place: 'routh.hurwitz',
        show: 'table',
        study: fixed({ kind: 'hurwitz' }),
        settings: [],
      },
    ],
  },
  {
    id: 'freq',
    label: 'tab.freq',
    views: [
      {
        id: 'nyquist',
        label: 'view.nyquist',
        place: 'freq.nyquist',
        show: 'plot',
        study: (p) => {
          const { from, to, step } = p.marks;
          const marks = from !== '' && to !== '' && step !== '' ? { marks: p.marks } : {};
          return { kind: 'nyquist', open: p.openNyquist, ...marks, popov: p.popov };
        },
        settings: [
          opening('openNyquist'),
          ...gridFields('marks', 'ω', 'set.marks.hint'),
          toggle('marginArc', 'set.arc', 'set.arc.hint'),
          toggle('popov', 'set.popov', 'set.popov.hint'),
        ],
      },
      {
        id: 'bode',
        label: 'view.bode',
        place: 'freq.bode',
        show: 'plot',
        study: (p) => {
          const from = { auto: null, '1': -2, '2': -1, '3': 0 }[p.bodeShift];
          const decades = from === null ? {} : { decades: { from, to: from + 4 } };
          return { kind: 'bode', open: p.openBode, ...decades };
        },
        settings: [
          opening('openBode'),
          choice('bodeShift', 'set.shift', 'set.shift.hint', [
            { value: 'auto', label: 'set.shiftAuto' },
            { value: '1', label: 'set.shift1' },
            { value: '2', label: 'set.shift2' },
            { value: '3', label: 'set.shift3' },
          ]),
        ],
      },
      {
        id: 'magnitude',
        label: 'view.magnitude',
        place: 'freq.magnitude',
        show: 'plot',
        study: (p) => ({ kind: 'magnitude', log: p.magnitudeLog }),
        settings: [toggle('magnitudeLog', 'set.log', 'set.log.hint')],
      },
      {
        id: 'freqTable',
        label: 'view.freqTable',
        place: 'freq.table',
        show: 'table',
        study: (p) => ({ kind: 'freqTable', open: p.openBode }),
        settings: [opening('openBode')],
      },
    ],
  },
  {
    id: 'process',
    label: 'tab.process',
    views: [
      {
        id: 'process',
        label: 'view.process',
        place: 'process',
        show: 'plot',
        study: (p) => ({
          kind: 'process',
          ...(p.timeTo !== '' && { from: '0', to: p.timeTo }),
          ...(p.second !== 'none' && { second: p.second }),
          band: p.band,
        }),
        settings: [
          choice('second', 'set.second', 'set.second.hint', [
            { value: 'none', label: 'set.none' },
            ...(['f', 'g', 'h', 'u', 'v', 'x', 'z'] as const).map((value) => ({
              value,
              label: `signalName.${value}` as Key,
            })),
          ]),
          {
            id: 'timeTo',
            label: 'set.timeTo',
            hint: 'set.timeTo.hint',
            unit: 'unit.s',
            kind: 'number',
            rule: NUMBER_RULES.timeTo,
            read: (p) => p.timeTo,
            write: (text) => ({ timeTo: text }),
          },
          BAND,
        ],
      },
    ],
  },
  {
    id: 'minimum',
    label: 'tab.minimum',
    views: [minimum('minimum', 'plot'), minimum('minimumTable', 'table')],
  },
  {
    id: 'analysis',
    label: 'tab.analysis',
    views: [
      analysis('poleZero', fixed({ kind: 'poleZero' })),
      analysis('rootLocusK', fixed({ kind: 'rootLocusK' })),
      analysis('nichols', (p) => ({ kind: 'nichols', open: p.openNyquist }), [opening('openNyquist')]),
      analysis('describingFunction', fixed({ kind: 'describingFunction' })),
      analysis('harmonic', fixed({ kind: 'harmonic' })),
      analysis('phasePortrait', fixed({ kind: 'phasePortrait' })),
      {
        ...analysis('dPartition2', (_, variant) => {
          const used = usedLetters(variant);
          return used.includes('A') && used.includes('B')
            ? { kind: 'dPartition2', a: partition, b: partition }
            : problem('MSG-036', undefined, { severity: 'info' });
        }),
        demand: () => true,
      },
      {
        ...analysis(
          'dPartition1',
          (p, variant) =>
            noLetters(variant) ?? {
              kind: 'dPartition1',
              letter: p.partitionLetter,
              range: { ...partition, nodes: 200 },
            },
          [
            choice('partitionLetter', 'set.letter', 'set.letter.hint', [
              { value: 'A', label: 'letter.A' },
              { value: 'B', label: 'letter.B' },
            ]),
          ],
        ),
        demand: () => true,
      },
      analysis('closedBode', fixed({ kind: 'closedBode' })),
      analysis('sensitivity', (p) => ({ kind: 'sensitivity', open: p.openNyquist }), [
        opening('openNyquist'),
      ]),
      analysis('weight', fixed({ kind: 'weight' })),
      analysis('stepByRoots', fixed({ kind: 'stepByRoots' })),
    ],
  },
];

export type ViewId = string;

export const tabSpec = (id: TabId): TabSpec => TABS.find((tab) => tab.id === id) as TabSpec;
