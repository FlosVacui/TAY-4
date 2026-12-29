// Всё, что видит `ui` (docs/architecture/ui-boundary.md, раздел 2).
export { AppView } from './app-view';
export type { OptionsModel, TabsModel, Theme, ViewDeps } from './app-view';
export type { CommandId } from './command-ids';
export { provideView, t, useTab, useView } from './current';
export type * from './models';
export type { Output, OutputFile } from './outputs';
export type { FocusStop, FocusWish } from './app-view';
export type { Area, KeyPress } from './registry';
export type { Readable } from './store';
export { Store } from './store';
export { TAB_IDS } from './studies';
export type { TabId, ViewId } from './studies';
// Имена контракта, которые встречаются в моделях: из `contract` ui их не берёт
export type {
  CellCode,
  CurveRole,
  IndicatorId,
  IndicatorSource,
  Letter,
  MarkKind,
  MsgCode,
  Position,
  Problem,
  Severity,
  StabilityState,
} from '../contract';
export { CURRENT } from './series';
export { parseRich, plain, richText } from '../i18n';
export type { Key, MessageText, Rich } from '../i18n';
export type { CurveStyle, GuideKind, PlotInput, PlotMetrics, PlotModel, Tick } from '../plot';
