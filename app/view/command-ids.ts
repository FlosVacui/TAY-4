import type { Position } from '../contract';
import type { ExampleId } from '../session';
import type { TabId } from './studies';

/** Виды, у которых есть свой пункт меню (3.2, раздел 5). */
export const FREQ_VIEWS = ['nyquist', 'bode', 'magnitude', 'freqTable'] as const;
export const ANALYSIS_VIEWS = [
  'poleZero',
  'rootLocusK',
  'nichols',
  'describingFunction',
  'harmonic',
  'cycleRegion',
  'phasePortrait',
  'dPartition2',
  'dPartition1',
  'closedBode',
  'sensitivity',
  'weight',
  'stepByRoots',
  'stepFormula',
] as const;

/** Места в подменю «Последние варианты». */
export const RECENT_SLOTS = [1, 2, 3, 4, 5, 6, 7, 8] as const;
type RecentSlot = (typeof RECENT_SLOTS)[number];

/** Имена команд. Меню, панель, клавиши и меню macOS строятся по ним. */
export type CommandId =
  | 'file.new'
  | 'file.open'
  | 'file.openWindow'
  | 'file.start'
  | 'file.recent'
  | `recent.${RecentSlot}`
  | `example.${ExampleId}`
  | 'file.save'
  | 'file.saveAs'
  | 'file.saveControl2'
  | 'file.quit'
  | 'output.picture'
  | 'output.export'
  | 'output.print'
  | 'output.csv'
  | 'csv.comma'
  | 'csv.dot'
  | 'output.table'
  | 'output.screenshot'
  | 'output.windowshot'
  | 'edit.undo'
  | 'edit.redo'
  | 'edit.copy'
  | 'edit.copyPicture'
  | 'edit.copyText'
  | 'edit.copyLatex'
  | 'edit.copyMathcad'
  | 'curves.hold'
  | 'curves.clear'
  | 'scheme.swap'
  | 'scheme.tf'
  | 'scheme.lock'
  | 'scheme.slider'
  | `position.${Position}`
  | `tab.${TabId}`
  | 'tab.next'
  | 'tab.prev'
  | 'view.next'
  | 'view.prev'
  | `view.${(typeof FREQ_VIEWS)[number] | (typeof ANALYSIS_VIEWS)[number]}`
  | 'focus.scheme'
  | 'focus.properties'
  | 'focus.values'
  | 'focus.indicators'
  | 'focus.next'
  | 'study.rootTable'
  | 'study.family'
  | 'study.limits'
  | 'calc.recalc'
  | 'calc.continue'
  | 'calc.acceptBest'
  | 'calc.stop'
  | 'calc.stopAll'
  | 'calc.restart'
  | 'calc.auto'
  | 'calc.params'
  | 'calc.compat'
  | 'plot.back'
  | 'plot.home'
  | 'plot.crossover'
  | 'show.keep'
  | 'show.grid'
  | 'show.thick'
  | 'show.marks'
  | 'layout.left'
  | 'layout.right'
  | 'layout.reset'
  | 'layout.pair'
  | `pair.${TabId}`
  | 'layout.presentation'
  | 'window.new'
  | 'window.detach'
  | 'window.restore'
  | 'scale.in'
  | 'scale.out'
  | 'scale.reset'
  | 'notice.closeAll'
  | 'theme.light'
  | 'theme.dark'
  | 'theme.hc'
  | 'theme.system'
  | 'lang.ru'
  | 'lang.en'
  | 'help.context'
  | 'help.keys'
  | 'help.contents'
  | 'help.cli'
  | 'help.log'
  | 'help.about';
