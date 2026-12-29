// Витрина: каждая вкладка и каждый диалог во всех состояниях. Состояния
// получаются настоящим путём — диспетчер, сеанс и вид те же, что в программе.
import type { MsgCode, Study } from '../contract';
import { problem } from '../contract';
import { entry } from '../i18n';
import catalog from '../i18n/catalog.json';
import type { CommandId, TabId, TabModel } from '../view';
import { TAB_IDS } from '../view';
import { FORM_NAMES, sampleDialog } from './dialogs';
import type { Behaviour } from './fake-core';
import { NORMAL } from './fake-core';
import type { Stand, StandOptions } from './stand';
import { stress } from './stress';

export interface StateSpec {
  id: string;
  group: string;
  title: string;
  options: StandOptions;
  /** Довести стенд до состояния. `pause` ждёт заданное время. */
  prepare?(stand: Stand, pause: (ms: number) => Promise<void>): Promise<void> | void;
}

const NAMES: Record<TabModel['status'], string> = {
  empty: 'пусто',
  computing: 'идёт счёт',
  ready: 'готово',
  stale: 'устарело',
  partial: 'прервано',
  error: 'ошибка',
};
export const STATUSES = Object.keys(NAMES) as TabModel['status'][];

/** Длинный путь: на диске студента такие и бывают. */
const LONG_PATH =
  'D:\\Занятия\\Теория автоматического управления\\Группа АА-21-05\\Лабораторная работа 3\\Запаздывание и запасы устойчивости\\page07.png';

const nudge = (stand: Stand) => {
  // Любая правка, от которой меняется запрос
  stand.session.run({ t: 'edit.seed', seed: (stand.session.snapshot.variant.randomSeed ?? 0) + 1 });
};

/** После первого вопроса этого вида ядро ведёт себя иначе. */
const once = (engine: Stand['engine'], kind: Study['kind'], next: Behaviour) => {
  const { onAnswer } = engine;
  engine.onAnswer = (study, answer) => {
    onAnswer(study, answer);
    if (study.kind !== kind) return;
    engine.behaviour = next;
    engine.onAnswer = onAnswer;
  };
};

const reach: Record<TabModel['status'], NonNullable<StateSpec['prepare']>> = {
  // Автопересчёт первый показ не держит, поэтому «пусто» — ядро, которое ещё молчит
  empty: ({ view }) => {
    view.stopAll();
  },
  computing: async (stand, pause) => {
    await pause(150);
    stand.engine.behaviour = { ...NORMAL, delay: 40, parts: 10, pauseAt: 4 };
    stand.view.recalc();
    await pause(400);
  },
  ready: async ({ view }, pause) => {
    view.recalc();
    await pause(150);
  },
  stale: async (stand, pause) => {
    stand.view.recalc();
    await pause(150);
    stand.view.run('calc.auto');
    nudge(stand);
  },
  partial: async (stand, pause) => {
    await reach.computing(stand, pause);
    stand.view.run('calc.stop');
    await pause(50);
  },
  error: async (stand, pause) => {
    stand.view.recalc();
    await pause(150);
    stand.engine.behaviour = {
      ...NORMAL,
      failure: problem('MSG-007', undefined, { at: { position: 'W', type: 5 }, args: { blocks: 'W' } }),
    };
    nudge(stand);
    // Долгий расчёт сам не запускается
    stand.view.recalc();
    await pause(150);
  },
};

const tabStates: StateSpec[] = TAB_IDS.flatMap((tab) =>
  STATUSES.map((status) => ({
    id: `${tab}-${status}`,
    group: `Вкладка ${tab}`,
    title: NAMES[status],
    options: { scenario: 'uc-05', tab },
    prepare: reach[status],
  })),
);

const viewStates: StateSpec[] = (
  [
    ['uc-04', 'freq', 'nyquist'],
    ['uc-04', 'freq', 'bode'],
    ['uc-05', 'freq', 'magnitude'],
    ['uc-04', 'freq', 'freqTable'],
    ['uc-04', 'roots', 'rootLocus'],
    ['uc-03a', 'roots', 'rootLocus'],
    ['uc-03a', 'roots', 'rootTable'],
    ['uc-03a', 'routh', 'routhGrid'],
    ['uc-03a', 'routh', 'hurwitz'],
    ['uc-02', 'process', 'process'],
    ['uc-06', 'process', 'process'],
    ['uc-07', 'process', 'process'],
    ['uc-05', 'minimum', 'minimum'],
    ['uc-05', 'minimum', 'minimumTable'],
    ...(['poleZero', 'nichols', 'phasePortrait', 'closedBode', 'sensitivity', 'weight', 'stepByRoots', 'stepFormula'] as const).map(
      (view) => ['uc-05', 'analysis', view] as const,
    ),
    ['uc-08', 'analysis', 'harmonic'],
    ['uc-08', 'analysis', 'describingFunction'],
    ['uc-08', 'analysis', 'cycleRegion'],
    ['doubt', 'analysis', 'harmonic'],
    ['uc-05', 'analysis', 'harmonic'],
    ['uc-03b', 'analysis', 'rootLocusK'],
    ['holes', 'freq', 'bode'],
    ['holes', 'freq', 'nyquist'],
    ['holes', 'roots', 'rootTable'],
  ] as const
).map(([scenario, tab, view]) => ({
  id: `view-${scenario}-${view}`,
  group: 'Виды',
  title: `${scenario}: ${view}`,
  options: { scenario, tab },
  prepare: async (stand, pause) => {
    stand.view.selectView(tab, view);
    stand.view.recalc();
    await pause(200);
  },
}));

const special = (
  id: string,
  title: string,
  tab: TabId,
  prepare: NonNullable<StateSpec['prepare']> = () => undefined,
): StateSpec => ({
  id: `special-${id}`,
  group: 'Особые случаи',
  title,
  options: { scenario: 'special', tab },
  prepare: async (stand, pause) => {
    await prepare(stand, pause);
    stand.view.recalc();
    await pause(200);
  },
});

const specials: StateSpec[] = [
  special('holes', 'пустая точка и ненадёжная фаза', 'freq', ({ view }) => view.selectView('freq', 'bode')),
  special('jumps', 'скачки второй кривой', 'process'),
  special('nine', 'девять кривых', 'analysis', ({ view }) => view.selectView('analysis', 'stepByRoots')),
  special('stress', '100 000 точек', 'process', ({ engine }) => {
    engine.scenario = { ...engine.scenario, answers: [stress(), ...engine.scenario.answers] };
    engine.scenario.answers = engine.scenario.answers.filter(
      (a, i) => i === 0 || a.study.kind !== 'process',
    );
  }),
  special('scheme', 'ошибки сборки, NL и NG', 'system'),
  {
    id: 'special-uc02-h1',
    group: 'Особые случаи',
    title: 'UC-02, шаги 4–6: H = 1, отметки частот на АФХ',
    options: { scenario: 'uc-02', tab: 'freq' },
    prepare: async ({ view, session }, pause) => {
      session.run({ t: 'edit.param', position: 'H', type: 1, index: 0, text: '1' });
      view.selectView('freq', 'nyquist');
      await pause(200);
    },
  },
  {
    id: 'special-popov',
    group: 'Особые случаи',
    title: 'АФХ и кривая Попова (UC-03, схема Б)',
    options: { scenario: 'uc-03b', tab: 'freq' },
    prepare: async ({ view, session }, pause) => {
      session.run({ t: 'params.set', patch: { popov: true } });
      view.selectView('freq', 'nyquist');
      await pause(200);
    },
  },
  {
    id: 'special-family',
    group: 'Особые случаи',
    title: 'семейство по A: четыре ξ одним действием (UC-02)',
    options: { scenario: 'uc-02', tab: 'freq' },
    prepare: async ({ view }, pause) => {
      view.selectView('freq', 'magnitude');
      await pause(200);
      view.tab.family(['0.2', '0.35', '0.55', '0.8']);
      await pause(300);
    },
  },
  {
    id: 'special-pins',
    group: 'Особые случаи',
    title: 'закреплённые кривые названы отличиями: режим, точка, звено (UC-04)',
    options: { scenario: 'uc-04', tab: 'freq' },
    prepare: async ({ view, session }, pause) => {
      session.run({ t: 'params.set', patch: { mode: 'compat11', pade: 2 } });
      await pause(200);
      view.run('curves.hold');
      session.run({ t: 'params.set', patch: { mode: 'main', pade: 4 } });
      await pause(200);
      view.run('curves.hold');
      session.run({ t: 'edit.param', position: 'R', type: 3, index: 0, text: '2' });
      await pause(200);
    },
  },
  {
    id: 'special-waiting',
    group: 'Особые случаи',
    title: 'медленный вид ждёт отпускания ползунка: устарел вместе с показателями',
    options: { scenario: 'uc-05', tab: 'freq' },
    prepare: async ({ view, session, engine }, pause) => {
      engine.behaviour = { ...NORMAL, delay: 200 };
      for (let i = 0; i < 3; i += 1) {
        view.recalc();
        await pause(300);
      }
      session.run({ t: 'slider.start', gesture: 1, target: { by: 'letter', letter: 'A' } });
      session.run({ t: 'slider.move', gesture: 1, text: '2' });
      await pause(100);
    },
  },
  {
    id: 'special-unstable',
    group: 'Особые случаи',
    title: 'неустойчивая система: показатели с причиной (UC-04)',
    options: { scenario: 'uc-04', tab: 'process' },
    prepare: async ({ session }, pause) => {
      session.run({ t: 'letters.set', letter: 'A', text: '0.702' });
      await pause(200);
    },
  },
  {
    id: 'special-continued',
    group: 'Особые случаи',
    title: 'процесс после «Продолжить»: окно 50…100 с (UC-07)',
    options: { scenario: 'uc-07', tab: 'process' },
    prepare: async ({ view }, pause) => {
      await pause(200);
      view.run('calc.continue');
      await pause(200);
    },
  },
  {
    id: 'special-sliding',
    group: 'Особые случаи',
    title: 'скользящий режим: счёт остановлен, часть готова',
    options: { scenario: 'sliding', tab: 'process' },
  },
  {
    id: 'special-sensitive',
    group: 'Особые случаи',
    title: 'частые переключения: точность кривой названа, выход реле — второй кривой',
    options: { scenario: 'sensitive', tab: 'process' },
    prepare: async ({ session }, pause) => {
      session.run({ t: 'params.set', patch: { second: 'x' } });
      await pause(200);
    },
  },
  {
    id: 'special-band',
    group: 'Особые случаи',
    title: 'закреплённый процесс и полоса ±2 % (UC-05)',
    options: { scenario: 'uc-05', tab: 'process' },
    prepare: async ({ view, session }, pause) => {
      session.run({ t: 'letters.set', letter: 'A', text: '4.07396' });
      await pause(200);
      view.run('curves.hold');
      session.run({ t: 'letters.set', letter: 'A', text: '2.03698' });
      session.run({ t: 'params.set', patch: { band: 'two' } });
      await pause(200);
    },
  },
  ...(['skipped', 'chosen'] as const).map(
    (name): StateSpec => ({
      id: `special-search-${name}`,
      group: 'Особые случаи',
      title: name === 'skipped' ? 'поиск минимума: часть вариантов не посчитана' : 'поиск минимума: кривая выбранного варианта',
      options: { scenario: 'search', tab: 'minimum' },
      prepare: async ({ view, session }, pause) => {
        if (name === 'chosen') session.run({ t: 'params.set', patch: { minimumVariant: '4' } });
        view.recalc();
        await pause(200);
      },
    }),
  ),
  {
    id: 'special-stale-summary',
    group: 'Особые случаи',
    title: 'строка состояния: устойчивость прежней системы',
    options: { scenario: 'uc-05', tab: 'freq' },
    prepare: async (stand, pause) => {
      await pause(150);
      stand.session.run({ t: 'letters.set', letter: 'A', text: '4.07396' });
      stand.crash();
      await pause(100);
    },
  },
  {
    id: 'special-held',
    group: 'Особые случаи',
    title: 'пять закреплённых кривых (UC-04)',
    options: { scenario: 'uc-04', tab: 'freq' },
    prepare: async ({ view, session }, pause) => {
      await pause(150);
      for (const text of ['0.1755', '0.351', '0.5265', '0.702']) {
        view.run('curves.hold');
        session.run({ t: 'letters.set', letter: 'A', text });
        await pause(200);
      }
    },
  },
  {
    id: 'special-series-eight',
    group: 'Сравнение',
    title: 'восемь снимков, девятый — с причиной (UC-02)',
    options: { scenario: 'uc-02', tab: 'process' },
    prepare: async ({ view, session }, pause) => {
      for (const h of ['0', '1']) {
        session.run({ t: 'edit.param', position: 'H', type: 1, index: 0, text: h });
        for (const text of ['0.2', '0.35', '0.55', '0.8']) {
          session.run({ t: 'letters.set', letter: 'A', text });
          view.run('curves.hold');
        }
      }
      session.run({ t: 'letters.set', letter: 'A', text: '0.7' });
      await pause(600);
    },
  },
  {
    id: 'special-series-family',
    group: 'Сравнение',
    title: 'семейство одной группой и снимок вручную (UC-05)',
    options: { scenario: 'uc-05', tab: 'process' },
    prepare: async ({ view, session }, pause) => {
      view.run('curves.hold');
      session.run({ t: 'edit.param', position: 'R', type: 10, index: 0, text: '2' });
      view.tab.family(['1.01849', '1.527735', '2.03698', '2.546225', '3.05547', '3.564715', '4.07396']);
      await pause(600);
    },
  },
  {
    id: 'special-series-refused',
    group: 'Сравнение',
    title: 'один снимок не посчитался, другой в этом виде не строится (UC-08)',
    options: { scenario: 'uc-08', tab: 'analysis' },
    prepare: async ({ view, session, engine }, pause) => {
      session.run({ t: 'edit.type', position: 'N', type: 1 });
      view.run('curves.hold');
      session.run({ t: 'edit.type', position: 'N', type: 2 });
      session.run({ t: 'letters.set', letter: 'A', text: '0.35' });
      view.run('curves.hold');
      session.run({ t: 'letters.set', letter: 'A', text: '2.15' });
      // Текущая считается как обычно, снимки после неё — с отказом
      once(engine, 'harmonic', { ...NORMAL, failure: problem('MSG-034', 'overflow') });
      view.selectView('analysis', 'harmonic');
      await pause(400);
    },
  },
  {
    id: 'special-series-pending',
    group: 'Сравнение',
    title: 'текущая готова, снимки ещё считаются (UC-04)',
    options: { scenario: 'uc-04', tab: 'freq' },
    prepare: async ({ view, session, engine }, pause) => {
      await pause(150);
      for (const text of ['0.1755', '0.351', '0.5265']) {
        view.run('curves.hold');
        session.run({ t: 'letters.set', letter: 'A', text });
        await pause(100);
      }
      once(engine, 'process', { ...NORMAL, delay: 3_600_000 });
      view.selectTab('process');
      await pause(300);
    },
  },
  {
    id: 'special-series-selected',
    group: 'Сравнение',
    title: 'выбран снимок: его дуга запаса, отметки и показатели (UC-04)',
    options: { scenario: 'uc-04', tab: 'freq' },
    prepare: async ({ view, session }, pause) => {
      session.run({ t: 'params.set', patch: { marginArc: true } });
      session.run({ t: 'letters.set', letter: 'A', text: '0.1755' });
      view.run('curves.hold');
      session.run({ t: 'letters.set', letter: 'A', text: '0.702' });
      view.run('curves.hold');
      session.run({ t: 'letters.set', letter: 'A', text: '0' });
      await pause(400);
      view.selectSeries('freq', 'pin-1');
    },
  },
  {
    id: 'special-kept',
    group: 'Особые случаи',
    title: 'показатели трёх вкладок «на виду» (UC-05)',
    options: { scenario: 'uc-05', tab: 'roots' },
    prepare: async ({ view }, pause) => {
      view.selectView('roots', 'rootTable');
      view.run('show.keep');
      view.selectTab('process');
      view.run('show.keep');
      view.selectTab('freq');
      await pause(200);
    },
  },
  {
    id: 'special-routh-ab',
    group: 'Особые случаи',
    title: 'Раус по A и B: «0*», «Принять» — у клетки',
    options: { scenario: 'plane', tab: 'routh' },
  },
  {
    id: 'special-routh-unresolved',
    group: 'Особые случаи',
    title: 'Раус: близость корней к оси не определена',
    options: { scenario: 'cluster', tab: 'routh' },
  },
  {
    id: 'special-eta-gaps',
    group: 'Особые случаи',
    title: 'D-разбиение: η не посчитана, корни не разделены',
    options: { scenario: 'cluster', tab: 'analysis' },
    prepare: async (stand, pause) => {
      stand.view.selectView('analysis', 'dPartition1');
      stand.view.recalc();
      await pause(200);
    },
  },
  ...(['dPartition2', 'dPartition1'] as const).map(
    (view): StateSpec => ({
      id: `special-${view}`,
      group: 'Особые случаи',
      title: view === 'dPartition2' ? 'D-разбиение по A и B' : 'D-разбиение по A: кривая η и границы',
      options: { scenario: 'plane', tab: 'analysis' },
      prepare: async (stand, pause) => {
        stand.view.selectView('analysis', view);
        stand.view.recalc();
        await pause(200);
      },
    }),
  ),
  {
    id: 'special-file-problem',
    group: 'Особые случаи',
    title: 'строка состояния: вариант не записан',
    options: { scenario: 'uc-05', tab: 'freq' },
    prepare: ({ session }) =>
      session.setFile({
        dirty: true,
        problem: problem('MSG-060', 'file_read_only', { args: { name: 'uc-05.json' } }),
      }),
  },
  {
    id: 'special-file-notices',
    group: 'Особые случаи',
    title: 'файл открыт с предупреждениями',
    options: { scenario: 'uc-05', tab: 'freq' },
    prepare: ({ view }) => {
      view.notify({ reason: 'truncated', args: { record: 9 }, severity: 'warning' }, 'warn');
      view.notify({ reason: 'unknown_kept', args: { names: 'note, color (3)', more: 2 }, severity: 'info' }, 'info');
      view.notify(problem('MSG-059', undefined, { args: { items: 'значения букв: A = 3' } }), 'warn', ['file.saveAs']);
    },
  },
  {
    id: 'special-file-bad',
    group: 'Особые случаи',
    title: 'файл не открыт: причина и место',
    options: { scenario: 'uc-05', tab: 'freq' },
    prepare: ({ view }) =>
      view.ask(
        problem('MSG-027', 'record_param_not_number', {
          args: { name: 'ЛР 4.json', record: 1, param: 3, russian: 'А' },
          at: { line: 14, column: 9, path: '/elements/0/params/2' },
        }),
        {},
      ),
  },
  {
    id: 'special-slider-refused',
    group: 'Особые случаи',
    title: 'ползунок: значение вне отрезка',
    options: { scenario: 'uc-05', tab: 'freq' },
    prepare: async ({ view, session }, pause) => {
      await pause(150);
      let slider: { toggle(): void } | undefined;
      view.values.subscribe((v) => (slider = v.letters[0]?.slider))();
      slider?.toggle();
      session.run({ t: 'letters.set', letter: 'A', text: '40' });
      await pause(150);
    },
  },
  {
    id: 'special-formula-refused',
    group: 'Особые случаи',
    title: 'звено-формула: вид есть, в R не годится',
    options: { scenario: 'uc-05', tab: 'system' },
    prepare: async ({ view, session }, pause) => {
      await pause(150);
      session.run({ t: 'edit.type', position: 'R', type: 21 });
      session.run({ t: 'edit.formula', position: 'R', text: 'A*exp(-0.5p)/(p+1)' });
      let blocks: { select(position: 'R'): void } | undefined;
      view.scheme.subscribe((s) => (blocks = s))();
      blocks?.select('R');
    },
  },
  {
    id: 'special-slider',
    group: 'Особые случаи',
    title: 'ползунок: отрезок и положение от ядра',
    options: { scenario: 'uc-05', tab: 'freq' },
    prepare: async ({ view }, pause) => {
      await pause(150);
      let slider: { toggle(): void } | undefined;
      view.values.subscribe((v) => (slider = v.letters[0]?.slider))();
      slider?.toggle();
    },
  },
  {
    id: 'special-locked',
    group: 'Особые случаи',
    title: 'защита от правки',
    options: { scenario: 'uc-04', tab: 'freq' },
    prepare: ({ view }) => view.run('scheme.lock'),
  },
  {
    id: 'special-crash',
    group: 'Особые случаи',
    title: 'ядро остановилось посреди счёта (MSG-063)',
    options: { scenario: 'uc-05', tab: 'process' },
    prepare: async (stand, pause) => {
      await reach.computing(stand, pause);
      stand.engine.behaviour = NORMAL;
      stand.crash();
      await pause(100);
    },
  },
  {
    id: 'special-dead',
    group: 'Особые случаи',
    title: 'расчёты остановлены',
    options: { scenario: 'uc-05', tab: 'process' },
    prepare: async ({ view, client }, pause) => {
      await pause(150);
      const reason = problem('MSG-063', 'coreDisabled');
      client.lose(reason, true);
      view.setCore({ t: 'lost', problem: reason });
      view.recalc();
    },
  },
  {
    id: 'special-notices',
    group: 'Особые случаи',
    title: 'уведомления четырёх видов',
    options: { scenario: 'uc-05', tab: 'freq' },
    prepare: ({ view }) => {
      const args = { name: 'page07.png', count: 49, value: '2,5' };
      view.notify(problem('MSG-021', undefined, { args }), 'ok');
      view.notify(problem('MSG-016', undefined, { args }), 'info');
      view.notify(problem('MSG-066', 'fileError'), 'warn');
      view.notify(problem('MSG-067'), 'error');
    },
  },
  {
    id: 'special-notice-commands',
    group: 'Особые случаи',
    title: 'уведомление с командами: доступной и недоступной, путь длинный',
    options: { scenario: 'uc-05', tab: 'freq' },
    // Ядро работает, поэтому «Перезапустить расчёт» недоступна
    prepare: ({ view }) =>
      view.notify(problem('MSG-021', undefined, { args: { name: LONG_PATH } }), 'ok', ['file.saveAs', 'calc.restart']),
  },
  {
    id: 'special-notices-five',
    group: 'Особые случаи',
    title: 'пять уведомлений сразу: шестое — давний успех — только в списке',
    options: { scenario: 'uc-05', tab: 'freq' },
    prepare: ({ view }) => {
      view.notify(problem('MSG-039'), 'info');
      // Успех вытесняется первым, даже если он не самый давний
      view.notify(problem('MSG-021', undefined, { args: { name: 'page01.png' } }), 'ok');
      view.notify(problem('MSG-021', undefined, { args: { name: LONG_PATH } }), 'ok', ['output.picture']);
      view.notify({ reason: 'unknown_kept', args: { names: 'note, color (3)', more: 2 }, severity: 'info' }, 'info');
      view.notify(problem('MSG-059', undefined, { args: { items: 'значения букв: A = 3' } }), 'warn', ['file.saveAs']);
      view.notify(problem('MSG-067'), 'error', ['help.log', 'calc.restart']);
    },
  },
  {
    id: 'special-locus-critical',
    group: 'Особые случаи',
    title: 'годограф у потери устойчивости: τкр = 0,36223 (UC-04)',
    options: { scenario: 'uc-04', tab: 'roots' },
    prepare: async ({ view, session }, pause) => {
      view.selectView('roots', 'rootLocus');
      session.run({ t: 'params.set', patch: { locusA: { from: '0.34', to: '0.38', step: '0.002' } } });
      await pause(200);
      // Путь пары через ось — сотые доли: на всём поле его не видно
      view.tab.plot.limits({ x: { from: -0.06, to: 0.06 }, y: [{ from: 1.64, to: 1.7 }] });
    },
  },
  {
    id: 'special-type12',
    group: 'Особые случаи',
    title: 'двадцать параметров (тип 12)',
    options: { scenario: 'uc-01', tab: 'freq' },
  },
  {
    id: 'special-formula',
    group: 'Особые случаи',
    title: 'звено-формула (тип 21)',
    options: { scenario: 'uc-05', tab: 'system' },
    prepare: ({ session }) => {
      session.run({ t: 'edit.type', position: 'W', type: 21 });
      session.run({ t: 'edit.formula', position: 'W', text: 'A/((0.73p+1)(0.37p+1))' });
    },
  },
  {
    id: 'special-start',
    group: 'Особые случаи',
    title: 'стартовый экран',
    options: { scenario: 'uc-05', tab: 'freq', start: true },
  },
];

/** Раскладка: размер окна сообщает корневой компонент, прежний вид её не рисует. */
const windowState = (id: string, title: string, commands: CommandId[], size: [number, number] = [1280, 640]): StateSpec => ({
  id: `window-${id}`,
  group: 'Окно',
  title,
  options: { scenario: 'uc-04', tab: 'freq' },
  prepare: async ({ view }, pause) => {
    view.resize(...size);
    for (const command of commands) view.run(command);
    await pause(200);
  },
});
const windows: StateSpec[] = [
  windowState('pair', 'соседнее исследование: Найквист и процесс', ['pair.process']),
  windowState('icons', 'обе колонки свёрнуты', ['layout.left', 'layout.right']),
  windowState('presentation', 'презентация', ['layout.presentation']),
  windowState('tight', 'узкое окно, колонка поверх поля', ['layout.right'], [853, 427]),
];

const dialogs: StateSpec[] = [
  ...(['calc', 'family', 'limits', 'about', 'keys'] as const).map((name) => ({
    id: `dialog-${name}`,
    group: 'Диалоги',
    title: name,
    options: { scenario: 'uc-05', tab: 'freq' as const },
    prepare: async ({ view }: Stand, pause: (ms: number) => Promise<void>) => {
      await pause(200);
      view.open(name);
    },
  })),
  {
    id: 'dialog-family-refused',
    group: 'Диалоги',
    title: 'family, отказ',
    options: { scenario: 'uc-05', tab: 'freq' },
    prepare: async ({ view, session }, pause) => {
      // Двадцать одна кривая — больше предела
      session.run({ t: 'params.set', patch: { locusA: { from: '0', to: '20', step: '1' } } });
      await pause(200);
      view.open('family');
      view.dialog.subscribe((d) => {
        if (d?.kind === 'form' && !d.problem) queueMicrotask(d.ok);
      })();
    },
  },
  ...FORM_NAMES.flatMap((name) =>
    [false, true].map((refused) => ({
      id: `dialog-${name}${refused ? '-refused' : ''}`,
      group: 'Диалоги',
      title: `${name}${refused ? ', отказ' : ''} (данные стенда)`,
      options: { scenario: 'uc-05', tab: 'freq' as const },
      prepare: ({ view }: Stand) => view.show(sampleDialog(name, view, refused)),
    })),
  ),
];

/** Подстановки, похожие на настоящие; имя файла нарочно с разметкой. */
const ARGS: Record<string, string | number> = {
  name: '<b>ЛР3</b>_запаздывание.json',
  blocks: 'W, R',
  position: 'W',
  limit: 60,
  count: 121,
  values: 'A = 2,5; B = 1',
  value: '0,5',
  old: '2',
  text: '/pade: 2 или 4',
  items: 'значения букв, порядок блоков',
};
const messages: StateSpec[] = (Object.keys(catalog) as MsgCode[])
  .filter((code) => entry(code).kind === 'window')
  .map((code) => ({
    id: `message-${code}`,
    group: 'Сообщения окном',
    title: code,
    options: { scenario: 'uc-05', tab: 'freq' },
    prepare: ({ view }) => {
      const args = Object.fromEntries(entry(code).args.map((name) => [name, ARGS[name] ?? '?']));
      view.ask(problem(code, undefined, { args }), {});
    },
  }));

export const STATES: StateSpec[] = [...tabStates, ...viewStates, ...specials, ...windows, ...dialogs, ...messages];
