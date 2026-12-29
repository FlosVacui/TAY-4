import { problem } from '../contract';
import type { Key, Rich } from '../i18n';
import { richText } from '../i18n';
import type { Settings } from '../session';
import type { AppView, ViewDeps } from './app-view';
import type { CommandId } from './command-ids';
import type { Area, CommandSpec } from './registry';
import { AREAS } from './registry';
import { TABS } from './studies';

/** Клавиши — 3.2, раздел 6. */
export function commandSpecs(view: AppView, { mac }: ViewDeps): CommandSpec[] {
  /** Сочетания, у которых и на macOS — Ctrl: Cmd+Tab занят системой. */
  const ctrl = (key: string) => (mac ? [`Ctrl+${key}`, `Mod+${key}`] : [`Mod+${key}`]);
  /** Область слева: Alt+1…3, на macOS — Ctrl+1…3. */
  const focus = (to: 'scheme' | 'properties' | 'values', label: Key, digit: number): CommandSpec => ({
    id: `focus.${to}`,
    label,
    keys: [`${mac ? 'Ctrl' : 'Alt'}+Digit${digit}`],
    offered: () => view.focusing,
    run: () => view.focus([to]),
  });
  /** Смена вкладки или вида: содержимое строится заново, фокус надо вернуть. */
  const turning = (turn: () => void) => (area: Area) => {
    turn();
    view.keepFocus(area);
  };
  const settings = () => view.snapshot.settings;
  const params = () => view.snapshot.params;
  const setting = (patch: Partial<Settings>) => () => view.send({ t: 'settings.set', patch });
  const hasPlot = () => view.tab.plot.source !== null;
  /** Рисунок и кривые: есть у вида с диаграммой, а пока она считается — недоступны с причиной. */
  const output = {
    enabled: () => view.tab.view.show === 'plot',
    refusal: () => view.outputs.refusal(view.tab),
  };
  const formulas = () => view.tab.model.value.formulas;
  const file = (t: 'file.new' | 'file.save' | 'file.saveAs' | 'file.saveControl2') => () => view.send({ t });

  const theme = (id: Settings['theme'], label: Key): CommandSpec => ({
    id: `theme.${id}`,
    label,
    checked: () => settings().theme === id,
    run: setting({ theme: id }),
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
  const copy = (style: 'text' | 'latex') => () => {
    const lines = (formulas() ?? []).map((f) => `${nameOf(f.name, style)} = ${f[style]}`);
    view.outputs.deliver({ to: 'clipboard', text: lines.join('\n') });
  };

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
      ...output,
      run: () => view.outputs.figure(view.tab, ['png', 'svg', 'pdf']),
    },
    {
      id: 'output.export',
      label: 'cmd.export',
      keys: ['Shift+F7'],
      ...output,
      run: () => view.outputs.figure(view.tab, ['svg', 'pdf', 'png']),
    },
    {
      id: 'output.print',
      label: 'cmd.print',
      keys: ['Mod+KeyP'],
      enabled: hasPlot,
      // Печать с предпросмотром — 6.6: молчать нельзя
      run: () => view.notify(problem('MSG-034', 'notReady', { severity: 'info' }), 'info'),
    },
    { id: 'output.csv', label: 'cmd.csv', ...output, run: () => view.outputs.csv(view.tab) },
    {
      id: 'output.table',
      label: 'cmd.tableOut',
      enabled: () => view.tab.model.value.table !== undefined,
      run: () => view.outputs.table(view.tab),
    },
    {
      id: 'edit.undo',
      label: 'cmd.undo',
      keys: ['Mod+KeyZ'],
      tail: () => (view.snapshot.undo ? view.words.history(view.snapshot.undo) : ''),
      enabled: () => view.snapshot.undo !== null && !params().locked,
      run: () => view.send({ t: 'history.undo' }),
    },
    {
      id: 'edit.redo',
      label: 'cmd.redo',
      keys: mac ? ['Mod+Shift+KeyZ'] : ['Mod+KeyY', 'Mod+Shift+KeyZ'],
      tail: () => (view.snapshot.redo ? view.words.history(view.snapshot.redo) : ''),
      enabled: () => view.snapshot.redo !== null && !params().locked,
      run: () => view.send({ t: 'history.redo' }),
    },
    {
      id: 'edit.copyPicture',
      label: 'cmd.copyPicture',
      keys: ['Mod+KeyC'],
      // В полях Ctrl+C копирует текст
      areas: ['plot'],
      ...output,
      run: () => view.outputs.copy(view.tab),
    },
    { id: 'edit.copyText', label: 'cmd.copyText', enabled: () => !!formulas(), run: copy('text') },
    { id: 'edit.copyLatex', label: 'cmd.copyLatex', enabled: () => !!formulas(), run: copy('latex') },
    {
      id: 'curves.hold',
      label: 'cmd.hold',
      keys: ['Mod+Shift+KeyP'],
      refusal: () => view.holdRefusal,
      run: () => view.hold(),
    },
    {
      id: 'curves.clear',
      label: 'cmd.unhold',
      enabled: () => view.snapshot.pins.length > 0,
      run: () => view.send({ t: 'pins.clear' }),
    },
    {
      id: 'scheme.swap',
      label: 'cmd.swap',
      enabled: () => !params().locked,
      run: () => view.send({ t: 'edit.swap' }),
    },
    { id: 'scheme.tf', label: 'cmd.tf', run: () => view.selectTab('system') },
    {
      id: 'scheme.lock',
      label: 'cmd.lock',
      checked: () => params().locked,
      run: () => view.send({ t: 'params.set', patch: { locked: !params().locked } }),
    },
    ...TABS.map(
      ({ id, label }, i): CommandSpec => ({
        id: `tab.${id}`,
        label: 'cmd.tab',
        args: (words) => ({ name: words.t(label) }),
        keys: [`Mod+Digit${i + 1}`],
        run: turning(() => view.selectTab(id)),
      }),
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
    {
      id: 'focus.next',
      label: 'cmd.focusNext',
      // Ctrl+F6 на macOS занято системой: там первым показывается Cmd+F6
      keys: mac ? ['Mod+F6', 'Ctrl+F6'] : ['Mod+F6'],
      offered: () => view.focusing,
      run: (area) => {
        const at = AREAS.indexOf(area) + 1;
        view.focus([...AREAS.slice(at), ...AREAS.slice(0, at)]);
      },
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
      enabled: () => !params().locked && hasPlot() && view.tab.view.id !== 'rootLocus' && !view.tab.view.demand,
      run: () => view.open('family'),
    },
    {
      id: 'study.limits',
      label: 'cmd.limits',
      enabled: () => hasPlot() && view.tab.plot.source?.diagram.zoom !== 'none',
      run: () => view.open('limits'),
    },
    { id: 'calc.recalc', label: 'cmd.recalc', keys: ['F9', 'Mod+KeyR'], run: () => view.recalc() },
    {
      id: 'calc.continue',
      label: 'cmd.continue',
      keys: ['Shift+F9'],
      enabled: () => view.tab.resumable,
      run: () => view.tab.resume(),
    },
    {
      id: 'calc.acceptBest',
      label: 'cmd.acceptBest',
      enabled: () => !params().locked && view.tab.best !== null,
      run: () => {
        const values = view.tab.best;
        if (values) view.send({ t: 'letters.accept', values });
      },
    },
    {
      id: 'calc.stop',
      label: 'cmd.stop',
      enabled: () => view.tab.busy,
      run: () => view.tab.stop(),
    },
    { id: 'calc.stopAll', label: 'cmd.stopAll', keys: ['Shift+Escape'], run: () => view.stopAll() },
    {
      id: 'calc.restart',
      label: 'cmd.restart',
      enabled: () => view.coreState.t === 'lost',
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
      enabled: hasPlot,
      run: () => view.tab.plot.back(),
    },
    {
      id: 'plot.home',
      label: 'cmd.zoomHome',
      keys: ['Home'],
      areas: ['plot'],
      enabled: hasPlot,
      run: () => view.tab.plot.home(),
    },
    {
      id: 'plot.crossover',
      label: 'cmd.cursorCrossover',
      keys: ['KeyC'],
      areas: ['plot'],
      enabled: () => crossover(view) !== undefined,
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
    theme('light', 'cmd.themeLight'),
    theme('dark', 'cmd.themeDark'),
    theme('hc', 'cmd.themeHc'),
    theme('system', 'cmd.themeSystem'),
    lang('ru', 'cmd.langRu'),
    lang('en', 'cmd.langEn'),
    { id: 'help.keys', label: 'cmd.keys', keys: ['F2'], run: () => view.open('keys') },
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
