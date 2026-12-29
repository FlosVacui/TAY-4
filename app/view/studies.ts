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
  /** Готовую часть и ход показывать не чаще, мс: сотни кривых рисуются дольше, чем считаются. */
  pace?: number;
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
  | 'partitionLetter'
  | 'cycleBy';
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

const TIME_TO: SettingSpec = {
  id: 'timeTo',
  label: 'set.timeTo',
  hint: 'set.timeTo.hint',
  unit: 'unit.s',
  kind: 'number',
  rule: NUMBER_RULES.timeTo,
  read: (p) => p.timeTo,
  write: (text) => ({ timeTo: text }),
};

const cycleEnd = (id: 'cycleFrom' | 'cycleTo', label: Key): SettingSpec => ({
  id,
  label,
  hint: 'set.cycleRange.hint',
  kind: 'number',
  rule: NUMBER_RULES[id],
  read: (p) => p[id],
  write: (text) => ({ [id]: text }),
});

/** Буквы, которые есть в выбранных звеньях; `where` — в каких позициях искать. */
export function usedLetters(variant: Variant, where = POSITIONS): (typeof LETTERS)[number][] {
  return LETTERS.filter((letter) =>
    where.some((position) => {
      const { type, params, formula = '' } = selected(variant, position);
      // В имени exp и в p прописных нет: любая A в формуле — это буква (М-V-005)
      return (type === 21 && formula.includes(letter)) || params.includes(letter);
    }),
  );
}

/** Перебирать нечего: букв A и B нет (FR-MIN-001). */
const noLetters = (variant: Variant): Problem | null =>
  usedLetters(variant).some((l) => l === 'A' || l === 'B') ? null : problem('MSG-006', undefined, { severity: 'info' });

const sweep = (grid: StepGrid, letter: 'A' | 'B', variant: Variant): StepGrid | undefined =>
  usedLetters(variant).includes(letter) ? grid : undefined;

/** W, R, H, G: только их буквы меняют корни (FR-RTH-001). */
const LINKS = POSITIONS.slice(0, 4);
const linear = (variant: Variant) => usedLetters(variant, LINKS);
/** D-разбиение без букв в линейной части (FR-ANL-009). */
const noAxes = (): Problem => problem('MSG-036', undefined, { severity: 'info' });

/** N не включена: линеаризовать нечего (FR-ANL-006). */
const needsLaw =
  (study: (params: SessionParams) => Study): ViewSpec['study'] =>
  (params, variant) =>
    selected(variant, 'N').type === 1
      ? problem('MSG-035', 'harmonicNotIncluded', { severity: 'info' })
      : study(params);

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

type PartitionName =
  | 'partitionAFrom'
  | 'partitionATo'
  | 'partitionBFrom'
  | 'partitionBTo'
  | 'partitionNodes1'
  | 'partitionNodes2';
const partitionField = (id: PartitionName, label: Key, name: string, hint: Key): SettingSpec => ({
  id,
  label,
  args: { name },
  hint,
  kind: 'number',
  rule: NUMBER_RULES[id],
  read: (params) => String(params[id]),
  write: (text, params) => ({ [id]: typeof params[id] === 'number' ? Number(text) : text }),
});
const RANGE_A = [
  partitionField('partitionAFrom', 'set.from', 'A', 'set.range.hint'),
  partitionField('partitionATo', 'set.to', 'A', 'set.partitionTo.hint'),
];
const RANGE_B = [
  partitionField('partitionBFrom', 'set.from', 'B', 'set.range.hint'),
  partitionField('partitionBTo', 'set.to', 'B', 'set.partitionTo.hint'),
];
const rangeOf = (p: SessionParams, letter: string, nodes: number) =>
  letter === 'B'
    ? { from: p.partitionBFrom, to: p.partitionBTo, nodes }
    : { from: p.partitionAFrom, to: p.partitionATo, nodes };
const minimum = (id: 'minimum' | 'minimumTable', show: 'plot' | 'table'): ViewSpec => ({
  id,
  label: `view.${id}`,
  place: 'minimum',
  show,
  pace: 1000,
  demand: () => true,
  study: (p, variant) => {
    const refused = noLetters(variant);
    if (refused) return refused;
    const b = sweep(p.minimumB, 'B', variant);
    const show = p.minimumVariant !== '' && { show: Number(p.minimumVariant) };
    return { kind: 'minimum', a: p.minimumA, ...(b && { b }), settling: p.settling, ...show };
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
    {
      id: 'minimumVariant',
      label: 'set.minimumVariant',
      hint: 'set.minimumVariant.hint',
      kind: 'number',
      rule: NUMBER_RULES.minimumVariant,
      read: (p) => p.minimumVariant,
      write: (text) => ({ minimumVariant: text }),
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
        // Без буквы A — один набор корней (FR-ROO-001)
        study: (p) => ({ kind: 'rootLocus', a: p.locusA }),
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
        // Без букв в звеньях таблица — одна клетка (FR-RTH-001)
        study: (p, variant) => {
          const used = linear(variant);
          return {
            kind: 'routhGrid',
            ...(used.includes('A') && { a: p.routhA }),
            ...(used.includes('B') && { b: p.routhB }),
          };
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
          // Правый край — 10ˢ, s = 1, 2, 3 (FR-FRQ-014)
          const to = Number(p.bodeShift);
          const decades = p.bodeShift === 'auto' ? {} : { decades: { from: to - 4, to } };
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
          TIME_TO,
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
      // Точка размыкания — та, что выбрана для Найквиста (FR-ANL-002, 003) или
      // для ЛАЧХ (FR-ANL-004, 011)
      analysis('poleZero', (p) => ({ kind: 'poleZero', open: p.openNyquist }), [opening('openNyquist')]),
      analysis('rootLocusK', (p) => ({ kind: 'rootLocusK', open: p.openNyquist }), [opening('openNyquist')]),
      analysis('nichols', (p) => ({ kind: 'nichols', open: p.openBode }), [opening('openBode')]),
      analysis('describingFunction', needsLaw(() => ({ kind: 'describingFunction' }))),
      // Окно процесса — то же, что на вкладке «Процесс»: числа совпадают
      analysis(
        'harmonic',
        needsLaw((p) => ({ kind: 'harmonic', ...(p.timeTo !== '' && { to: p.timeTo }) })),
        [TIME_TO],
      ),
      {
        ...analysis(
          'cycleRegion',
          needsLaw((p) => ({ kind: 'cycleRegion', by: p.cycleBy, from: p.cycleFrom, to: p.cycleTo })),
          [
            choice('cycleBy', 'set.cycleBy', 'set.cycleBy.hint', [
              { value: 'K', label: 'set.cycleByK' },
              { value: 'A', label: 'letter.A' },
              { value: 'B', label: 'letter.B' },
            ]),
            cycleEnd('cycleFrom', 'set.cycleFrom'),
            cycleEnd('cycleTo', 'set.cycleTo'),
          ],
        ),
        show: 'table',
        demand: () => true,
      },
      analysis('phasePortrait', fixed({ kind: 'phasePortrait' })),
      {
        ...analysis(
          'dPartition2',
          (p, variant) => {
            const used = linear(variant);
            const nodes = p.partitionNodes2;
            return used.includes('A') && used.includes('B')
              ? { kind: 'dPartition2', a: rangeOf(p, 'A', nodes), b: rangeOf(p, 'B', nodes) }
              : noAxes();
          },
          [...RANGE_A, ...RANGE_B, partitionField('partitionNodes2', 'set.nodes', '', 'set.nodes.hint')],
        ),
        demand: () => true,
      },
      {
        ...analysis(
          'dPartition1',
          (p, variant) => {
            const used = linear(variant);
            // Выбранной буквы в звеньях нет, а другая есть — берётся она
            const letter = used.includes(p.partitionLetter) ? p.partitionLetter : used[0];
            if (letter !== 'A' && letter !== 'B') return noAxes();
            return { kind: 'dPartition1', letter, range: rangeOf(p, letter, p.partitionNodes1) };
          },
          [
            choice('partitionLetter', 'set.letter', 'set.letter.hint', [
              { value: 'A', label: 'letter.A' },
              { value: 'B', label: 'letter.B' },
            ]),
            ...RANGE_A,
            ...RANGE_B,
            partitionField('partitionNodes1', 'set.nodes', '', 'set.nodes.hint'),
          ],
        ),
        demand: () => true,
      },
      analysis('closedBode', fixed({ kind: 'closedBode' })),
      analysis('sensitivity', (p) => ({ kind: 'sensitivity', open: p.openBode }), [
        opening('openBode'),
      ]),
      analysis('weight', fixed({ kind: 'weight' })),
      analysis('stepByRoots', fixed({ kind: 'stepByRoots' })),
      // Тот же ответ: формула под кривой не помещается, пока вид показывает что-то одно
      {
        ...analysis('stepByRoots', fixed({ kind: 'stepByRoots' })),
        id: 'stepFormula',
        label: 'view.stepFormula',
        show: 'formulas',
      },
    ],
  },
];

export type ViewId = string;

export const tabSpec = (id: TabId): TabSpec => TABS.find((tab) => tab.id === id) as TabSpec;
