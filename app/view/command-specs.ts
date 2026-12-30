import type { Key, Rich } from '../i18n';
import { richText } from '../i18n';
import type { Settings } from '../session';
import { EXAMPLE_IDS, POSITIONS } from '../session';
import type { AppView, ViewDeps } from './app-view';
import type { CommandId } from './command-ids';
import { ANALYSIS_VIEWS, FREQ_VIEWS, RECENT_SLOTS } from './command-ids';
import type { Area, CommandSpec } from './registry';
import { TABS } from './studies';

/** Клавиши — 3.2, раздел 6. */
export function commandSpecs(view: AppView, { mac }: ViewDeps): CommandSpec[] {
  /** Сочетания, у которых и на macOS — Ctrl: Cmd+Tab занят системой. */
  const ctrl = (key: string) => (mac ? [`Ctrl+${key}`, `Mod+${key}`] : [`Mod+${key}`]);
  /** Область слева: Alt+1…3, на macOS — Ctrl+1…3. */
  const focus = (to: 'scheme' | 'properties' | 'values' | 'indicators', label: Key, digit?: number): CommandSpec => ({
    id: `focus.${to}`,
    label,
    ...(digit && { keys: [`${mac ? 'Ctrl' : 'Alt'}+Digit${digit}`] }),
    offered: () => view.focusing,
    run: (area) => {
      // A видно и при закрытой колонке: внизу окна
      if (to !== 'values') view.reveal(area);
      view.focus([to]);
    },
  });
  /** Чего в программе ещё нет: 3.2 отводит команде место и клавишу. */
  const soon = (id: CommandId, label: Key, ...keys: string[]): CommandSpec => ({ id, label, keys, soon: true });
  /** Умеет только вид А2: он сообщил размер окна. */
  const layout = (spec: CommandSpec): CommandSpec => ({ ...spec, offered: () => view.arranged });
  /** Смена вкладки или вида: содержимое строится заново, фокус надо вернуть. */
  const turning = (turn: () => void) => (area: Area) => {
    turn();
    view.keepFocus(area);
  };
  const settings = () => view.snapshot.settings;
  const params = () => view.snapshot.params;
  const setting = (patch: Partial<Settings>) => () => view.send({ t: 'settings.set', patch });
  const noPlot = () => (view.tab.plot.source === null ? 'why.noPlot' : null);
  const locked = () => (params().locked ? 'why.locked' : null);
  /** Рисунок и кривые: пока диаграмма считается — недоступны с причиной. */
  const noOutput = () => (view.tab.view.show === 'plot' ? view.outputs.refusal(view.tab) : 'why.noPlot');
  const formulas = () => view.tab.model.value.formulas;
  const noFormulas = () => (formulas() ? null : 'why.noFormulas');
  const file = (t: 'file.new' | 'file.save' | 'file.saveAs' | 'file.saveControl2') => () => view.send({ t });

  const theme = (id: Settings['theme'], label: Key): CommandSpec => ({
    id: `theme.${id}`,
    label,
    checked: () => settings().theme === id,
    run: setting({ theme: id }),
  });
  const csv = (id: Settings['csvSign'], label: Key): CommandSpec => ({
    id: `csv.${id}`,
    label,
    checked: () => settings().csvSign === id,
    run: setting({ csvSign: id }),
  });
  const lang = (id: Settings['lang'], label: Key): CommandSpec => ({
    id: `lang.${id}`,
    label,
    checked: () => settings().lang === id,
    run: setting({ lang: id }),
  });
  const flag = (
    id: CommandId,
    label: Key,
    name: 'grid' | 'thickLines' | 'indicatorMarks' | 'autoRecalc',
  ): CommandSpec => ({
    id,
    label,
    checked: () => settings()[name],
    run: () => setting({ [name]: !settings()[name] })(),
  });
  /** Текст формул отдаёт владелец буфера обмена. */
  const copy = (text: string) => view.outputs.deliver({ to: 'clipboard', text });
  const copyFormulas = (style: 'text' | 'latex') => () =>
    copy((formulas() ?? []).map((f) => `${nameOf(f.name, style)} = ${f[style]}`).join('\n'));

  return [
    { id: 'file.new', label: 'cmd.new', keys: ['Mod+KeyN'], run: file('file.new') },
    {
      id: 'file.open',
      label: 'cmd.open',
      keys: ['Mod+KeyO'],
      run: () => view.send({ t: 'file.open', window: 'same' }),
    },
    {
      id: 'file.openWindow',
      label: 'cmd.openWindow',
      run: () => view.send({ t: 'file.open', window: 'new' }),
    },
    { id: 'window.new', label: 'cmd.windowNew', run: () => view.send({ t: 'shell.window' }) },
    { id: 'file.start', label: 'cmd.start', run: () => view.openStart() },
    {
      id: 'file.recent',
      label: 'start.noRecent',
      gone: () => (view.lists.recent?.length ?? 0) > 0,
      why: () => (view.lists.recent ? 'why.noRecent' : 'why.portable'),
    },
    ...RECENT_SLOTS.map((slot): CommandSpec => {
      const file = () => view.lists.recent?.[slot - 1];
      return {
        id: `recent.${slot}`,
        label: 'cmd.recentFile',
        args: () => ({ name: file()?.name ?? '' }),
        tail: () => view.why(file()?.problem),
        gone: () => !file(),
        run: () => {
          const { id } = file() ?? {};
          if (id !== undefined) view.send({ t: 'file.recent', id });
        },
      };
    }),
    ...EXAMPLE_IDS.map((id): CommandSpec => ({
      id: `example.${id}`,
      label: `example.${id}`,
      run: () => view.send({ t: 'file.example', id }),
    })),
    { id: 'file.save', label: 'cmd.save', keys: ['Mod+KeyS'], run: file('file.save') },
    { id: 'file.saveAs', label: 'cmd.saveAs', keys: ['Mod+Shift+KeyS'], run: file('file.saveAs') },
    { id: 'file.saveControl2', label: 'cmd.saveControl2', run: file('file.saveControl2') },
    {
      id: 'file.quit',
      label: 'cmd.quit',
      keys: mac ? ['Mod+KeyQ', 'F10'] : ['F10'],
      run: () => view.send({ t: 'shell.quit' }),
    },
    {
      id: 'output.picture',
      label: 'cmd.picture',
      keys: ['F7'],
      why: noOutput,
      run: () => view.outputs.figure(view.tab, ['png', 'svg', 'pdf']),
    },
    {
      id: 'output.export',
      label: 'cmd.export',
      keys: ['Shift+F7'],
      why: noOutput,
      run: () => view.outputs.figure(view.tab, ['svg', 'pdf', 'png']),
    },
    soon('output.print', 'cmd.print', 'Mod+KeyP'),
    { id: 'output.csv', label: 'cmd.csv', why: noOutput, run: () => view.outputs.csv(view.tab) },
    csv('comma', 'cmd.csvComma'),
    csv('dot', 'cmd.csvDot'),
    // Байты таблицы ядро ещё не отдаёт. `Outputs` готов: останется назвать здесь его метод
    soon('output.table', 'cmd.tableOut'),
    soon('output.screenshot', 'cmd.screenshot', 'F5'),
    soon('output.windowshot', 'cmd.windowshot', 'F6'),
    {
      id: 'edit.undo',
      label: 'cmd.undo',
      keys: ['Mod+KeyZ'],
      tail: () => (view.snapshot.undo ? view.words.history(view.snapshot.undo) : ''),
      why: () => locked() ?? (view.snapshot.undo ? null : 'why.noUndo'),
      run: () => view.send({ t: 'history.undo' }),
    },
    {
      id: 'edit.redo',
      label: 'cmd.redo',
      keys: mac ? ['Mod+Shift+KeyZ'] : ['Mod+KeyY', 'Mod+Shift+KeyZ'],
      tail: () => (view.snapshot.redo ? view.words.history(view.snapshot.redo) : ''),
      why: () => locked() ?? (view.snapshot.redo ? null : 'why.noRedo'),
      run: () => view.send({ t: 'history.redo' }),
    },
    // В остальных областях Ctrl+C остаётся выделенному тексту. Прежний вид отдавал бы и его
    layout({
      id: 'edit.copy',
      label: 'cmd.copy',
      keys: ['Mod+KeyC'],
      areas: ['indicators'],
      why: () => (view.copyText ? null : 'why.noIndicators'),
      run: () => copy(view.copyText),
    }),
    {
      id: 'edit.copyPicture',
      label: 'cmd.copyPicture',
      keys: ['Mod+KeyC'],
      areas: ['plot'],
      why: noOutput,
      run: () => view.outputs.copy(view.tab),
    },
    { id: 'edit.copyText', label: 'cmd.copyText', why: noFormulas, run: copyFormulas('text') },
    { id: 'edit.copyLatex', label: 'cmd.copyLatex', why: noFormulas, run: copyFormulas('latex') },
    soon('edit.copyMathcad', 'cmd.copyMathcad'),
    {
      id: 'curves.hold',
      label: 'cmd.hold',
      keys: ['Mod+Shift+KeyP'],
      why: () => view.holdRefusal,
      run: () => view.hold(),
    },
    {
      id: 'curves.clear',
      label: 'cmd.unhold',
      why: () => (view.snapshot.pins.length > 0 ? null : 'why.noPins'),
      run: () => view.send({ t: 'pins.clear' }),
    },
    {
      id: 'scheme.swap',
      label: 'cmd.swap',
      why: locked,
      run: () => view.send({ t: 'edit.swap' }),
    },
    { id: 'scheme.tf', label: 'cmd.tf', run: () => view.selectTab('system') },
    {
      id: 'scheme.lock',
      label: 'cmd.lock',
      checked: () => params().locked,
      run: () => view.send({ t: 'params.set', patch: { locked: !params().locked } }),
    },
    {
      id: 'scheme.slider',
      label: 'cmd.slider',
      why: () => locked() ?? (view.slider ? null : 'why.noSlider'),
      run: (area) => {
        const { slider, area: to } = view.slider ?? {};
        if (!slider || !to) return;
        if (!slider.open) slider.toggle();
        view.reveal(area);
        view.focus([to]);
      },
    },
    ...POSITIONS.map(
      (position): CommandSpec => ({
        id: `position.${position}`,
        label: `role.${position}`,
        // Буква G занята местной обратной связью
        keys: [position === 'g' ? 'KeyQ' : `Key${position.toUpperCase()}`],
        areas: ['scheme'],
        run: (area) => {
          view.reveal(area);
          view.select(position);
        },
      }),
    ),
    ...TABS.map(
      ({ id, label }, i): CommandSpec => ({
        id: `tab.${id}`,
        label: 'cmd.tab',
        args: (words) => ({ name: words.t(label) }),
        keys: [`Mod+Digit${i + 1}`],
        run: turning(() => view.selectTab(id)),
      }),
    ),
    ...([['freq', FREQ_VIEWS], ['analysis', ANALYSIS_VIEWS]] as const).flatMap(([tab, views]) =>
      views.map(
        (id): CommandSpec => ({
          id: `view.${id}`,
          label: `view.${id}`,
          run: () => {
            view.selectView(tab, id);
            view.selectTab(tab);
          },
        }),
      ),
    ),
    { id: 'tab.next', label: 'cmd.nextTab', keys: ctrl('Tab'), run: turning(() => view.turnTab(1)) },
    { id: 'tab.prev', label: 'cmd.prevTab', keys: ctrl('Shift+Tab'), run: turning(() => view.turnTab(-1)) },
    {
      id: 'view.next',
      label: 'cmd.nextView',
      keys: ctrl('PageDown'),
      run: turning(() => {
        view.tab.turn(1);
        view.refresh();
      }),
    },
    {
      id: 'view.prev',
      label: 'cmd.prevView',
      keys: ctrl('PageUp'),
      run: turning(() => {
        view.tab.turn(-1);
        view.refresh();
      }),
    },
    focus('scheme', 'cmd.focusScheme', 1),
    focus('properties', 'cmd.focusProperties', 2),
    focus('values', 'cmd.focusValues', 3),
    focus('indicators', 'cmd.focusIndicators'),
    {
      id: 'focus.next',
      label: 'cmd.focusNext',
      // Ctrl+F6 на macOS занято системой: там первым показывается Cmd+F6
      keys: mac ? ['Mod+F6', 'Ctrl+F6'] : ['Mod+F6'],
      offered: () => view.focusing,
      run: (area) => view.focusNext(area),
    },
    {
      id: 'study.rootTable',
      label: 'cmd.rootTable',
      run: () => {
        view.selectView('roots', 'rootTable');
        view.selectTab('roots');
      },
    },
    {
      id: 'study.family',
      label: 'cmd.family',
      // Годограф сам перебирает A, а долгое считается только по одному (FR-GRF-029).
      // Последнее значение семейства становится буквой A: защита его не примет
      why: () =>
        locked() ?? noPlot() ?? (view.tab.view.id === 'rootLocus' || view.tab.view.demand ? 'why.sweeps' : null),
      run: () => view.open('family'),
    },
    {
      id: 'study.limits',
      label: 'cmd.limits',
      why: () => noPlot() ?? (view.tab.plot.source?.diagram.zoom === 'none' ? 'why.fixedLimits' : null),
      run: () => view.open('limits'),
    },
    { id: 'calc.recalc', label: 'cmd.recalc', keys: ['F9', 'Mod+KeyR'], run: () => view.recalc() },
    {
      id: 'calc.continue',
      label: 'cmd.continue',
      keys: ['Shift+F9'],
      why: () => (view.tab.resumable ? null : 'why.noContinue'),
      run: () => view.tab.resume(),
    },
    {
      id: 'calc.acceptBest',
      label: 'cmd.acceptBest',
      why: () => locked() ?? (view.tab.best ? null : 'why.noBest'),
      run: () => {
        const values = view.tab.best;
        if (values) view.send({ t: 'letters.accept', values });
      },
    },
    {
      id: 'calc.stop',
      label: 'cmd.stop',
      // Для меню и списка F2: порядок проверок у Esc — в `AppView.escape`
      keys: ['Escape'],
      areas: ['plot', 'table', 'settings'],
      why: () => (view.tab.busy ? null : 'why.idle'),
      run: () => view.tab.stop(),
    },
    { id: 'calc.stopAll', label: 'cmd.stopAll', keys: ['Shift+Escape'], run: () => view.stopAll() },
    {
      id: 'calc.restart',
      label: 'cmd.restart',
      why: () => (view.coreState.t === 'lost' ? null : 'why.coreAlive'),
      run: () => view.send({ t: 'shell.restartCore' }),
    },
    flag('calc.auto', 'cmd.auto', 'autoRecalc'),
    { id: 'calc.params', label: 'cmd.calcParams', run: () => view.open('calc') },
    {
      id: 'calc.compat',
      label: 'cmd.compat',
      checked: () => params().mode === 'compat11',
      run: () => {
        const mode = params().mode === 'main' ? 'compat11' : 'main';
        view.send({ t: 'params.set', patch: { mode } });
      },
    },
    {
      id: 'plot.back',
      label: 'cmd.zoomBack',
      keys: ['Backspace'],
      areas: ['plot'],
      why: noPlot,
      run: () => view.tab.plot.back(),
    },
    {
      id: 'plot.home',
      label: 'cmd.zoomHome',
      keys: ['Home'],
      areas: ['plot'],
      why: noPlot,
      run: () => view.tab.plot.home(),
    },
    {
      id: 'plot.crossover',
      label: 'cmd.cursorCrossover',
      keys: ['KeyC'],
      areas: ['plot'],
      why: () => (crossover(view) ? null : 'why.noCrossover'),
      run: () => {
        const at = crossover(view);
        if (at) view.tab.plot.point(at.x, at.y);
      },
    },
    {
      id: 'show.keep',
      label: 'cmd.keepInView',
      checked: () => view.tab.kept,
      run: () => {
        view.tab.kept = !view.tab.kept;
        view.refresh();
      },
    },
    flag('show.grid', 'cmd.grid', 'grid'),
    flag('show.thick', 'cmd.thick', 'thickLines'),
    flag('show.marks', 'cmd.marks', 'indicatorMarks'),
    layout({
      id: 'layout.left',
      label: 'cmd.leftColumn',
      checked: () => view.arrangement.left === 'full',
      why: () => (view.folded ? 'why.folded' : null),
      run: () => setting({ leftColumn: settings().leftColumn === 'full' ? 'icons' : 'full' })(),
    }),
    layout({
      id: 'layout.right',
      label: 'cmd.rightColumn',
      checked: () => view.arrangement.right !== 'closed',
      run: (area) => {
        if (view.arrangement.right === 'overlay') view.uncover(area);
        else if (view.folded) view.reveal(area);
        else setting({ rightColumn: settings().rightColumn === 'open' ? 'closed' : 'open' })();
      },
    }),
    layout({ id: 'layout.reset', label: 'cmd.resetLayout', run: () => view.resetLayout() }),
    layout({
      id: 'layout.pair',
      label: 'cmd.pair',
      checked: () => view.arrangement.pair !== null,
      why: () => (view.arrangement.pairAt ? null : 'why.small'),
      run: () => view.pair(view.arrangement.pair ? null : view.lastPair),
    }),
    ...TABS.map(({ id, label }) =>
      layout({
        id: `pair.${id}`,
        label,
        checked: () => view.arrangement.pair === id,
        why: () => (view.arrangement.pairAt ? (view.active === id ? 'why.same' : null) : 'why.small'),
        run: () => view.pair(view.arrangement.pair === id ? null : id),
      }),
    ),
    layout({
      id: 'layout.presentation',
      label: 'cmd.presentation',
      keys: ['F4'],
      checked: () => view.arrangement.presentation,
      run: (area) => view.present(!view.arrangement.presentation, area),
    }),
    soon('window.detach', 'cmd.detach'),
    soon('window.restore', 'cmd.restoreWindows'),
    soon('scale.in', 'cmd.scaleIn', 'Mod+Equal', 'Mod+Shift+Equal', 'Mod+NumpadAdd'),
    soon('scale.out', 'cmd.scaleOut', 'Mod+Minus', 'Mod+NumpadSubtract'),
    soon('scale.reset', 'cmd.scaleReset', 'Mod+Digit0', 'Mod+Numpad0'),
    {
      id: 'notice.closeAll',
      label: 'cmd.closeAll',
      why: () => (view.told ? null : 'why.noNotices'),
      run: () => view.closeNotices(),
    },
    theme('light', 'cmd.themeLight'),
    theme('dark', 'cmd.themeDark'),
    theme('hc', 'cmd.themeHc'),
    theme('system', 'cmd.themeSystem'),
    lang('ru', 'cmd.langRu'),
    lang('en', 'cmd.langEn'),
    soon('help.context', 'cmd.help', ...(mac ? ['F1', 'Mod+Shift+Slash'] : ['F1'])),
    { id: 'help.keys', label: 'cmd.keys', keys: ['F2'], run: () => view.open('keys') },
    soon('help.contents', 'cmd.helpContents', 'F3'),
    soon('help.cli', 'cmd.helpCli'),
    { id: 'help.log', label: 'cmd.saveLog', run: () => view.send({ t: 'shell.saveLog' }) },
    { id: 'help.about', label: 'cmd.about', run: () => view.open('about') },
  ];
}

/** Имя формулы: `Wраз(p)`, в LaTeX — `W_{\\text{раз}}(p)` (FR-SCH-027). */
const nameOf = (name: Rich, style: 'text' | 'latex'): string =>
  style === 'text'
    ? richText(name)
    : name.map(({ text, style: part }) => (part === 'sub' ? `_{\\text{${text}}}` : text.replace('Φ', '\\Phi '))).join('');

const crossover = (view: AppView) =>
  view.tab.plot.source?.diagram.marks.find((m) => m.kind === 'gainCrossover' && m.axis === 0);
