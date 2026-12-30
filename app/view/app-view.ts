import type {
  Clock,
  CoreClient,
  DecimalSign,
  Lang,
  Position,
  Priority,
  Problem,
  ProcessPath,
  StudyResult,
  Summary,
  SyncCore,
} from '../contract';
import { problem } from '../contract';
import type { Key, MessageText } from '../i18n';
import { Dictionary, entry } from '../i18n';
import type { AnyCommand, CoreState, ExampleId, FileLists, Pin, SessionClient, Settings, Snapshot, SystemMenu } from '../session';
import { COLUMN, DEFAULT_SETTINGS, EXAMPLE_IDS, PIN_LIMIT, handHeld, pinParams, repeated } from '../session';
import { commandSpecs } from './command-specs';
import type { CommandId } from './command-ids';
import { calcForm, familyForm, limitsForm } from './forms';
import { indicatorsModel } from './indicators';
import { Layout } from './layout';
import type {
  DialogModel,
  IndicatorsModel,
  CommandsModel,
  LayoutModel,
  MenuModel,
  NoticeLine,
  NoticeModel,
  ProblemModel,
  PropertiesModel,
  SchemeModel,
  SeriesModel,
  SliderModel,
  StartModel,
  StatusModel,
  ValuesModel,
} from './models';
import { Line, WEIGHT } from './notice-line';
import type { PanelContext } from './panels';
import { propertiesModel, schemeModel, valuesModel } from './panels';
import { Outputs } from './outputs';
import type { Area, KeyPress } from './registry';
import { Registry } from './registry';
import { PinRunner } from './pin-runner';
import { Runner, isOff } from './runner';
import { CURRENT } from './series';
import { Sliders } from './slider';
import type { Readable } from './store';
import { Store } from './store';
import type { TabId } from './studies';
import { TABS, usedLetters } from './studies';
import type { TabOwner } from './tab';
import { Tab, jobRequest } from './tab';
import { Words } from './words';

/** Что окружает вид: сеанс, ядро, часы. Реализации разные у окна и стенда. */
export interface ViewDeps {
  session: SessionClient;
  /** Быстрые функции: WASM. */
  core: SyncCore;
  /** Задачи: порт служебного процесса или подставное ядро. */
  client: CoreClient;
  clock: Clock;
  mac: boolean;
  version: string;
  /** Окно падало: само ничего не считает, только по F9 (ADR-0003, раздел 7). */
  careful?: boolean;
  /** Списки файлов есть только у оболочки. */
  lists?: FileLists;
  /** Окно открыли без файла: показать стартовый экран. */
  start?: boolean;
}

export type Theme = Settings['theme'];

export interface TabsModel {
  active: TabId;
  items: { id: TabId; label: string; status: 'busy' | 'stale' | 'error' | 'none'; select(): void }[];
}

export interface OptionsModel {
  lang: Lang;
  theme: Theme;
  grid: boolean;
  thickLines: boolean;
  /** Десятичный знак CSV; при запятой столбцы разделяет «;», при точке — «,». */
  csvSign: DecimalSign;
}

/** Область и, если она из тела исследования, — чьего: их на экране бывает два. */
export interface FocusStop {
  area: Area;
  tab?: TabId;
}

/** Куда перенести фокус: первая область списка, в которой есть что выбрать. */
export interface FocusWish {
  stops: readonly FocusStop[];
  /** То же без имени исследования: для окна, где оно всегда одно. */
  areas: readonly Area[];
  /** Только если фокус потерян: элемент, где он был, перестроен. */
  lost: boolean;
  /**
   * Не потерян, но попал в эту область сам, пока у вкладки не было содержимого: оттуда
   * его тоже можно увести.
   */
  from?: Area;
  /**
   * Колонка поверх поля. `keep` — она открывается: запомнить элемент в фокусе, сам фокус не
   * трогать. `back` — закрылась: вернуть фокус этому элементу, а нет его — кнопке команды
   * `button`, а нет и её — по `stops`.
   */
  opener?: 'keep' | 'back';
  /** Сначала — кнопка этой команды, если она на экране. Бывает и без `opener`. */
  button?: CommandId;
}

/** Нынешний или только что законченный жест ползунка: что откатывать. */
interface Slide {
  /** Номер из снимка. */
  gesture: number;
  /** Вариант до жеста и последний — по ходу жеста, текстом. */
  before: string;
  value: string;
  /** Значение, откат которого уже отправлен. */
  rolledBack: string | null;
}

/** Области тела исследования: у соседнего они свои. */
const BODY: readonly Area[] = ['settings', 'plot', 'table'];
/** Правая колонка сверху вниз. */
const SIDE: readonly Area[] = ['scheme', 'properties', 'values', 'indicators'];

/** Куда вернуть фокус из `area`: в неё саму, а нет её — в исследование. Прочее места не называет. */
const backTo = (area: Area): Area[] => [
  ...(area === 'other' ? [] : [area]),
  ...(['plot', 'table', 'tabs'] as const).filter((next) => next !== area),
];

/** Уведомлений на экране и в списке: сверх этого уходит наименее важное. */
export const NOTICES = { shown: 5, listed: 100 } as const;

/**
 * Добавить уведомление, оставив не больше `limit`. Новое видно всегда. Из прежних сначала
 * уходит успех, ошибка — последней; среди равных — давнее (R-ui1-18, R-6.0c-7).
 */
function add(before: NoticeModel[], own: NoticeModel, limit: number): NoticeModel[] {
  if (before.length < limit) return [...before, own];
  const least = Math.min(...before.map(({ kind }) => WEIGHT[kind]));
  const gone = before.findIndex(({ kind }) => WEIGHT[kind] === least);
  return add(before.filter((_, i) => i !== gone), own, limit);
}

/** Больше стольких байт ответы снимков не занимают: давние забываются. */
export const HELD_BYTES = 256 * 2 ** 20;

/** Правка: сменилась схема или то, что хранит снимок. Вид — полоса, отметки — не в счёт. */
const edited = (before: Snapshot, now: Snapshot): boolean =>
  JSON.stringify([before.variant, pinParams(before.params)]) !== JSON.stringify([now.variant, pinParams(now.params)]);

/** Состояние окна. Всё, что видит `ui`, — хранилища этого объекта. */
export class AppView {
  readonly scheme: Readable<SchemeModel>;
  readonly properties: Readable<PropertiesModel | null>;
  readonly values: Readable<ValuesModel>;
  readonly tabs: Readable<TabsModel>;
  readonly indicators: Readable<IndicatorsModel>;
  readonly status: Readable<StatusModel>;
  readonly menu: Readable<MenuModel>;
  /** Любая команда по имени: действия уведомлений и ошибок. */
  readonly commands: Readable<CommandsModel>;
  readonly options: Readable<OptionsModel>;
  readonly dialog: Readable<DialogModel | null>;
  /** Уведомления на экране. */
  readonly notices: Readable<NoticeModel[]>;
  /** Все, пока их не закрыли: и вытесненные, и ушедшие по времени. */
  readonly noticeLog: Readable<NoticeModel[]>;
  /** Одно уведомление для строки А2: новое — 8 секунд, затем самое важное. */
  readonly noticeLine: Readable<NoticeLine>;
  /** Колонки, соседнее исследование, презентация. */
  readonly layout: Readable<LayoutModel>;
  readonly start: Readable<StartModel | null>;
  /** Над окном держат файл: что будет, если отпустить. */
  readonly dropping: Readable<string | null>;

  readonly #deps: ViewDeps;
  readonly #tabs: Map<TabId, Tab>;
  readonly #summary: Runner;
  /** Сводки снимков: устойчивость каждого. */
  readonly #pinSummary: PinRunner;
  readonly #registry: Registry;
  readonly #sliders: Sliders;
  readonly #outputs: Outputs;
  readonly #stores: {
    scheme: Store<SchemeModel>;
    properties: Store<PropertiesModel | null>;
    values: Store<ValuesModel>;
    tabs: Store<TabsModel>;
    indicators: Store<IndicatorsModel>;
    status: Store<StatusModel>;
    menu: Store<MenuModel>;
    commands: Store<CommandsModel>;
    options: Store<OptionsModel>;
    layout: Store<LayoutModel>;
  };
  readonly #dialog = new Store<DialogModel | null>(null);
  /** Вопросы, которые ждут, пока закроется открытый диалог. */
  readonly #questions: (() => void)[] = [];
  readonly #notices = new Store<NoticeModel[]>([]);
  readonly #noticeLog = new Store<NoticeModel[]>([]);
  readonly #line: Line;
  readonly #layout = new Layout();
  /** Фокус — в теле соседнего исследования. */
  #aside = false;
  /** Откуда раскрыли колонку поверх поля: туда вернётся фокус. */
  #coveredFrom: Area = 'other';
  readonly #start: Store<StartModel | null>;
  #starting: boolean;
  #lists: FileLists;
  readonly #dropping = new Store<string | null>(null);
  #words: Words;
  #snapshot: Snapshot;
  #active: TabId = 'freq';
  #selected: Position | null = 'W';
  #coreState: CoreState = { t: 'starting' };
  #noticeId = 0;
  #busy = false;
  /** Обновить и схему со свойствами: на каждом куске счёта это сотни мс вёрстки. */
  #panels = true;
  #again = false;
  #slide: Slide | null = null;
  /** Об откате сказано: за сеанс — один раз (М-K-137). */
  #saidRollback = false;
  /** Кто переносит фокус: корневой компонент окна. */
  #focus: ((wish: FocusWish) => void) | null = null;
  /** После смены вкладки фокус был в её теле: какой вид его держит. */
  #bodyFocus: { areas: readonly Area[]; tab: Tab; content: string; empty: boolean } | null = null;
  /** Нажатий, без Ctrl, Shift и Alt. */
  #presses = 0;
  /** Последняя смена вкладки клавишей: откуда был фокус и какое это нажатие. */
  #turned: { from: Area; press: number } | null = null;
  /** Система, для которой нужна сводка сейчас. */
  #summaryKey = '';
  /** Сводка, которую уже повторили после перезапуска ядра. */
  #retried = '';
  /** «Осторожное» окно: пользователь уже попросил считать. */
  #forced = false;
  #refusal: { snapshot: Snapshot; pin: Pin | undefined; shifted: ProcessPath | null; problem: Problem | null } | null = null;
  #visits = 0;
  /** Готовые слова устойчивости: их просит каждая вкладка для каждой серии. */
  readonly #states = new Map<string, NonNullable<SeriesModel['stability']>>();
  readonly #off: () => void;

  constructor(deps: ViewDeps) {
    this.#deps = deps;
    const { session, core, client, clock } = deps;
    this.#snapshot = session.snapshot;
    this.#words = new Words(new Dictionary(this.#snapshot.settings.lang), core);
    const changed = () => this.#sync();
    // Ход счёта вкладки: схема, свойства и меню букв от него не меняются
    const moved = () => this.#sync(false, false);
    this.#summary = new Runner('summary', client, clock, changed);
    this.#pinSummary = new PinRunner('pins', {
      client,
      lane: () => 'fast',
      // Причину назовёт каждое исследование: здесь она лишь лишила бы строку устойчивости
      failed: () => undefined,
      changed: () => this.#sync(false, false),
    });
    this.#sliders = new Sliders(session, core, () => this.#redraw());
    const pinSummary = this.#pinSummary;
    const shifted = () => this.#shifted;
    const leading = () => this.#tabs.get(this.#active)?.counting ?? false;
    const neighbour = () => this.#pair;
    const owner: TabOwner = {
      get summing() {
        return pinSummary.busy;
      },
      get shifted() {
        return shifted();
      },
      get leading() {
        return leading();
      },
      jobOf: (id) => {
        for (const tab of this.#tabs.values()) {
          const job = tab.jobOf(id);
          if (!job) continue;
          const stop = () => {
            job.stop();
            this.#vanished();
          };
          return { ...job, stop };
        }
        return null;
      },
      get crowded() {
        return neighbour()?.long ?? false;
      },
      makeRoom: () => neighbour()?.makeRoom(),
      core,
      client,
      clock,
      session,
      careful: deps.careful ?? false,
      words: () => this.#words,
      explain: (reason, actions) => this.#explain(reason, actions),
      send: (command) => this.send(command),
      refused: (at, reason) => this.#refuse(at, reason),
      stability: (id) => this.#stabilityOf(id),
      changed: moved,
    };
    this.#tabs = new Map(TABS.map((spec) => [spec.id, new Tab(spec, owner)]));
    this.#outputs = new Outputs(deps, () => this.#words, (reason) => this.notify(reason));
    this.#registry = new Registry(commandSpecs(this, deps), deps.mac, (why) =>
      typeof why === 'string' ? this.#tell({ title: this.t(why), text: '', todo: '' }, 'info') : this.notify(why, 'info'),
    );
    this.#starting = deps.start === true;
    this.#lists = deps.lists ?? { recent: [], drafts: [], crashed: false };
    this.#start = new Store<StartModel | null>(this.#startModel());
    const context = this.#context();
    this.#stores = {
      scheme: new Store(schemeModel(context)),
      properties: new Store(propertiesModel(context)),
      values: new Store(valuesModel(context)),
      tabs: new Store(this.#tabsModel()),
      layout: new Store(this.#layoutModel()),
      indicators: new Store(indicatorsModel(this.#shown, this.#kept(), this.#words)),
      status: new Store(this.#statusModel()),
      // Команды спрашивают остальные хранилища: их заполнит первый же обмен, ниже
      menu: new Store({} as MenuModel),
      commands: new Store({} as CommandsModel),
      options: new Store(this.#optionsModel()),
    };
    const stores = this.#stores;
    this.scheme = stores.scheme;
    this.properties = stores.properties;
    this.values = stores.values;
    this.tabs = stores.tabs;
    this.indicators = stores.indicators;
    this.status = stores.status;
    this.menu = stores.menu;
    this.commands = stores.commands;
    this.options = stores.options;
    this.dialog = this.#dialog;
    this.notices = this.#notices;
    this.noticeLog = this.#noticeLog;
    this.#line = new Line(clock);
    this.noticeLine = this.#line.model;
    this.#dialog.subscribe((dialog) => this.#line.hold('dialog', dialog !== null));
    this.layout = stores.layout;
    this.start = this.#start;
    this.dropping = this.#dropping;
    this.#off = session.subscribe((snapshot) => this.#receive(snapshot));
  }

  // ------------------------------------------------------------ для `ui`

  /** macOS: команды — с Cmd, а Ctrl — отдельная клавиша (`KeyPress.ctrl`). */
  get mac(): boolean {
    return this.#deps.mac;
  }

  t = (key: Key, args = {}): string => this.#words.t(key, args);
  rich = (key: Key, args = {}) => this.#words.rich(key, args);
  message = (reason: Problem) => this.#words.problem(reason);

  model(id: TabId) {
    return (this.#tabs.get(id) as Tab).model as Readable<Tab['model']['value']>;
  }

  /** Открыть исследование. Соседнее меняется местами с текущим: на экране остаются оба. */
  selectTab(id: TabId): void {
    this.closeStart();
    if (id === this.#layout.neighbour) this.#layout.neighbour = this.#active;
    this.#active = id;
    this.#aside = false;
    this.#sync();
  }

  /** Размер окна в точках CSS: сообщает корневой компонент. */
  resize(width: number, height: number): void {
    const before = this.#pair;
    this.#layout.resize(width, height);
    this.#rearrange(before);
  }

  /** Фокус вошёл в тело исследования: клавиши и команды теперь его. */
  focusTab(id: TabId): void {
    const aside = id !== this.#active && id === this.#pair?.spec.id;
    if (aside === this.#aside || (!aside && id !== this.#active)) return;
    this.#aside = aside;
    this.#publish();
  }

  selectView(id: TabId, view: string): void {
    this.#tabs.get(id)?.select(view);
    this.#sync();
  }

  /**
   * Выбрать серию вкладки: её показатели и отметки. Ничего не считает и не меняет:
   * любая правка вернёт выбор на текущую.
   */
  selectSeries(id: TabId, series: string): void {
    this.#tabs.get(id)?.choose(series);
    this.#sync(false, false);
  }

  /** Клавиша из области `area`: `true` — занята программой. */
  press(press: KeyPress, area: Area): boolean {
    // Сама Ctrl — ещё не другая клавиша
    if (!/^(Control|Shift|Alt|Meta|OS)/.test(press.code)) this.#presses += 1;
    if (press.code === 'Escape' && !press.mod && !press.alt) {
      // Одно нажатие — одно действие: удержание второго не делает
      if (press.repeat) return true;
      if (press.shift) this.#registry.run('calc.stopAll');
      else this.escape(area);
      return true;
    }
    return this.#registry.press(press, area);
  }

  /**
   * Esc после того, как компонент закрыл своё (3.2, раздел 6, п. 1–4): колонка поверх поля,
   * счёт исследования, курсор, презентация (п. 5–8) — первое, что есть.
   */
  escape(area: Area): void {
    if (this.#dialog.value) {
      const dialog = this.#dialog.value;
      if ('cancel' in dialog) dialog.cancel();
      else dialog.close();
      return;
    }
    if (this.arrangement.right === 'overlay') {
      this.uncover(area);
      return;
    }
    if (BODY.includes(area) && this.tab.busy) return this.stop();
    // Здесь поля ввода: Esc в них — о тексте, прежнее число уже вернул компонент
    if (area === 'values' || area === 'properties' || area === 'settings') return;
    if (this.tab.plot.hasCursor) this.tab.plot.clearCursor();
    else if (this.#layout.presentation) this.present(false, area);
  }

  run(id: CommandId): void {
    this.#registry.run(id);
  }

  /**
   * Кто умеет переносить фокус: до этого клавиш областей у программы нет. Вызов
   * приходит, когда модели уже новые, а разметка — ещё нет. Возвращает отписку.
   */
  onFocus(run: (wish: FocusWish) => void): () => void {
    this.#focus = run;
    this.#publish();
    return () => {
      if (this.#focus === run) this.#focus = null;
    };
  }

  get focusing(): boolean {
    return this.#focus !== null;
  }

  /** Перенести фокус в первую подходящую область. Из диалога он не уходит. */
  focus(areas: readonly Area[]): void {
    if (!this.#dialog.value) this.#wish(this.#stops(areas), false);
  }

  /** Следующая область по кругу, слева направо: у соседнего исследования — свои. */
  focusNext(area: Area): void {
    const ring = [
      ...this.#stops(['tabs']),
      ...this.#stops(BODY, this.#active),
      ...(this.#pair ? this.#stops(BODY, this.#pair.spec.id) : []),
      ...this.#stops(SIDE),
    ];
    const own = this.tab.spec.id;
    const at = ring.findIndex((stop) => stop.area === area && (stop.tab ?? own) === own) + 1;
    if (!this.#dialog.value) this.#wish([...ring.slice(at), ...ring.slice(0, at)], false);
  }

  #stops(areas: readonly Area[], tab = this.tab.spec.id): FocusStop[] {
    return areas.map((area) => ({ area, ...(BODY.includes(area) && { tab }) }));
  }

  #wish(stops: readonly FocusStop[], lost: boolean, from?: Area, more: Pick<FocusWish, 'opener' | 'button'> = {}): void {
    this.#focus?.({ stops, areas: stops.map(({ area }) => area), lost, ...(from && { from }), ...more });
  }

  // ----------------------------------------------------------- раскладка

  /** Размер окна известен: раскладкой есть кому пользоваться. */
  get arranged(): boolean {
    return this.#layout.sized;
  }

  get arrangement(): LayoutModel {
    return this.#layoutModel();
  }

  /** Окно тесное или показ: колонки свёрнуты. */
  get folded(): boolean {
    return this.#layout.folded;
  }

  get lastPair(): TabId {
    const { last } = this.#layout;
    return last !== this.#active ? last : this.#active === 'freq' ? 'process' : 'freq';
  }

  /** Поставить рядом второе исследование или убрать его. */
  pair(id: TabId | null): void {
    if (id === this.#active) return;
    const before = this.#pair;
    this.#layout.neighbour = id;
    this.#rearrange(before);
  }

  /** `area` — где фокус: область могла исчезнуть вместе с колонкой, и тогда его надо вернуть. */
  present(on: boolean, area: Area): void {
    const before = this.#pair;
    this.#layout.present(on);
    this.#rearrange(before);
    this.#wish(this.#stops(backTo(area)), true);
  }

  /** Показать закрытую правую колонку поверх поля. `from` — куда потом вернуть фокус. */
  reveal(from: Area): void {
    if (this.#dialog.value || this.arrangement.right !== 'closed') return;
    this.#coveredFrom = from;
    // Раньше, чем сменится разметка: кнопка или поле ещё в фокусе
    this.#focus?.({ stops: [], areas: [], lost: false, opener: 'keep' });
    this.#cover(true);
  }

  /**
   * Убрать колонку поверх поля. `area` — где фокус: из самой колонки он возвращается туда,
   * откуда её открыли, а с диаграммы, куда человек перешёл сам, не уходит.
   */
  uncover(area: Area): void {
    this.#cover(false);
    const from = this.#coveredFrom;
    const stops = this.#stops(backTo(from));
    this.#wish(stops, !SIDE.includes(area), undefined, {
      opener: 'back',
      // Кнопку могли построить заново: её находят по имени команды
      ...(from === 'other' && { button: 'layout.right' as const }),
    });
  }

  #cover(on: boolean): void {
    this.#layout.cover(on);
    this.#publish();
  }

  /** Исходная раскладка: колонки и ширины, без соседнего исследования и презентации. */
  resetLayout(): void {
    const before = this.#pair;
    const { leftColumn, rightColumn, leftWidth, rightWidth } = DEFAULT_SETTINGS;
    this.#layout.reset();
    this.send({ t: 'settings.set', patch: { leftColumn, rightColumn, leftWidth, rightWidth } });
    this.#rearrange(before);
  }

  /** Соседнее исследование открылось — посчитать его; исчезло — фокус ему больше не нужен. */
  #rearrange(before: Tab | null): void {
    const gone = this.#aside && this.#pair !== before;
    if (gone) this.#aside = false;
    this.#sync(false, false);
    if (gone) this.#wish(this.#stops(['plot', 'table', 'tabs']), true);
  }

  #layoutModel(): LayoutModel {
    const { settings } = this.#snapshot;
    const model = this.#layout.model(settings);
    return {
      ...model,
      focused: this.tab.spec.id,
      resize: (column, width) => {
        const { min, max } = COLUMN[column];
        const own = Math.round(Math.min(Math.max(width, min), max));
        this.send({ t: 'settings.set', patch: column === 'left' ? { leftWidth: own } : { rightWidth: own } });
      },
    };
  }

  /** Соседнее исследование, если оно на экране. */
  get #pair(): Tab | null {
    const { pair } = this.#layout.model(this.#snapshot.settings);
    return (pair && this.#tabs.get(pair)) ?? null;
  }

  /** Исследования на экране: текущее — первым. */
  get #shown(): Tab[] {
    return [this.#tabs.get(this.#active) as Tab, ...(this.#pair ? [this.#pair] : [])];
  }

  /** Главная кнопка окна (3.2, «Верхняя полоса»). */
  get #main(): CommandId {
    if (this.tab.busy) return 'calc.stop';
    return this.tab.status === 'partial' && this.tab.resumable ? 'calc.continue' : 'calc.recalc';
  }

  /**
   * Вкладку или вид сменили клавишей: её тело строится заново, и фокус, который был
   * в нём, пропал бы. Таблица приходит вместе с ответом, поэтому просьба
   * повторяется, когда сменится содержимое.
   */
  keepFocus(area: Area): void {
    const body: readonly Area[] = ['plot', 'table', 'settings', 'tabs'];
    if (!body.includes(area)) return;
    // В «Системе» ни диаграммы, ни таблицы: фокус ушёл на кнопку вкладки сам. Следующая
    // такая клавиша возвращает его туда, откуда он пришёл
    const last = this.#turned;
    const back = area === 'tabs' && last?.press === this.#presses - 1 ? last.from : null;
    const from = back ?? area;
    this.#turned = { from, press: this.#presses };
    const areas = [from, ...(['plot', 'table', 'tabs'] as const).filter((a) => a !== from)];
    const empty = from !== 'tabs' && !this.#hasBody;
    this.#bodyFocus = { areas, tab: this.tab, content: this.#content, empty };
    this.#wish(this.#stops(areas), back === null);
  }

  get #hasBody(): boolean {
    return this.#content === 'plot' || this.#content === 'table';
  }

  get #content(): string {
    const { plot, table, formulas } = this.tab.model.value;
    return table ? 'table' : formulas ? 'formulas' : plot ? 'plot' : 'none';
  }

  #restoreFocus(): void {
    const kept = this.#bodyFocus;
    if (!kept) return;
    if (kept.tab === this.tab && kept.content !== this.#content) {
      kept.content = this.#content;
      this.#wish(this.#stops(kept.areas), true, kept.empty ? 'tabs' : undefined);
      kept.empty = !this.#hasBody;
    }
    // Ответ пришёл: дальше разметка тела не меняется
    if (kept.tab !== this.tab || this.tab.outcome !== null) this.#bodyFocus = null;
  }

  get commandIds(): CommandId[] {
    return this.#registry.ids;
  }

  /** Меню для macOS: рисует его система. */
  get systemMenu(): SystemMenu {
    return this.#registry.system(this.#stores.menu.value);
  }

  /** Состояние ядра: сообщает владелец порта. */
  setCore(state: CoreState): void {
    this.#coreState = state;
    if (state.t === 'ready') {
      for (const tab of this.#tabs.values()) tab.revive();
      this.#pinSummary.revive(isOff);
    }
    // Сводку прервало падение: новое ядро считает её заново, но один раз на
    // систему — вдруг падает именно на ней. Вкладку повторяет пользователь (F9).
    const { failure } = this.#summary;
    const again = state.t === 'ready' && failure?.key === this.#summaryKey && this.#retried !== failure.key;
    if (again) this.#retried = failure.key;
    this.#sync(again);
  }

  /** Уведомление в углу; дубль не копится, а новое о том же (`topic`) заменяет прежнее. */
  notify(reason: Problem, kind: NoticeModel['kind'] = 'warn', actions: CommandId[] = [], topic?: string): void {
    this.#tell(this.#words.problem(reason), kind, actions, topic);
  }

  /** Пример открыт: его название и на что смотреть. Уйдёт вместе с примером. */
  showExample(id: ExampleId): void {
    this.#tell({ title: this.t(`example.${id}`), text: this.t(`exampleNote.${id}`), todo: '' }, 'info', [], 'example');
  }

  /** Сказанное об этом больше не верно. */
  hush(topic: string): void {
    this.#noticeLog.value.find((n) => n.topic === topic)?.close();
  }

  #tell(text: MessageText, kind: NoticeModel['kind'], actions: CommandId[] = [], topic?: string): void {
    const id = ++this.#noticeId;
    const drop = (from: Store<NoticeModel[]>) => from.update((all) => all.filter((n) => n.id !== id));
    const hide = () => {
      drop(this.#notices);
      this.#line.leave(id);
    };
    const close = () => {
      drop(this.#noticeLog);
      drop(this.#notices);
      this.#line.follow(this.#noticeLog.value);
      this.#publish();
      this.#vanished();
    };
    const repeats = (n: NoticeModel) => n.text.title === text.title && n.text.text === text.text;
    const known = this.#noticeLog.value.find(repeats);
    // Ошибка, о которой напомнили сведением, остаётся ошибкой
    const own = known && WEIGHT[known.kind] > WEIGHT[kind] ? known : { kind, actions };
    const notice: NoticeModel = { id, kind: own.kind, text, actions: own.actions, ...(topic !== undefined && { topic }), hide, close };
    const others = (all: NoticeModel[]) => all.filter((n) => !repeats(n) && (topic === undefined || n.topic !== topic));
    this.#noticeLog.update((all) => add(others(all), notice, NOTICES.listed));
    this.#notices.update((all) => add(others(all), notice, NOTICES.shown));
    const read = this.#line.read;
    this.#line.follow(this.#noticeLog.value, id);
    // Идёт обмен — команды обновит он
    if (!this.#busy) this.#publish();
    // Фокус был на кнопке прежнего: её сменило новое
    if (read !== null) this.#vanished();
  }

  /** Есть незакрытые уведомления. */
  get told(): boolean {
    return this.#noticeLog.value.length > 0;
  }

  /** «Закрыть все»: и те, что на экране, и список. */
  closeNotices(): void {
    this.#notices.set([]);
    this.#noticeLog.set([]);
    this.#line.follow([]);
    this.#publish();
    this.#vanished();
  }

  /**
   * Окно с вопросом. Кнопки — из каталога. Открыт другой диалог — вопрос ждёт:
   * набранное в форме не пропадает. `closed` — закрыли без ответа (Esc).
   */
  ask(reason: Problem, answers: Partial<Record<Key, () => void>>, closed?: () => void): void {
    if (this.#dialog.value) {
      this.#questions.push(() => this.ask(reason, answers, closed));
      return;
    }
    const { buttons } = entry(reason.msg ?? 'MSG-067');
    const close = () => this.show(null);
    const keys = buttons.length > 0 ? buttons : (['dlg.ok'] as Key[]);
    this.#dialog.set({
      kind: 'message',
      text: this.#words.problem(reason),
      buttons: keys.map((key, i) => ({
        label: this.t(key),
        main: i === 0,
        run: () => {
          close();
          answers[key]?.();
        },
      })),
      close: () => {
        close();
        closed?.();
      },
    });
  }

  /** Отказ одной кривой семейства: уведомление называет значение буквы. */
  #refuse(at: string, reason: Problem): void {
    const text = this.#words.problem(reason);
    this.#tell({ ...text, title: `${at}: ${text.title}` }, 'warn');
  }

  open(dialog: 'calc' | 'family' | 'limits' | 'about' | 'keys'): void {
    const close = () => this.show(null);
    const { session, core } = this.#deps;
    const context = {
      words: this.#words,
      core,
      session,
      explain: (reason: Problem) => this.#explain(reason),
      show: (model: DialogModel | null) => this.show(model),
    };
    if (dialog === 'about') this.#dialog.set({ kind: 'about', version: this.#deps.version, close });
    else if (dialog === 'keys') {
      this.#dialog.set({ kind: 'keys', list: this.#registry.keys(this.#words), close });
    } else if (dialog === 'calc') calcForm(context);
    else if (dialog === 'family') {
      // Буквы A в звеньях нет: строить семейство не по чему
      if (!usedLetters(this.#snapshot.variant).includes('A')) this.notify(problem('MSG-030'));
      else familyForm(context, this.#snapshot.params.locusA, (texts, range) => this.tab.family(texts, range));
    }
    else limitsForm(context, this.tab.plot);
  }

  /** Диалог, который собрал владелец: стенд показывает так каждый вид. */
  show(dialog: DialogModel | null): void {
    this.#dialog.set(dialog);
    if (dialog === null) this.#questions.shift()?.();
  }

  /** Списки файлов сменились: сообщает оболочка. */
  setLists(lists: FileLists): void {
    this.#lists = lists;
    this.#start.set(this.#startModel());
    this.#publish();
  }

  get lists(): FileLists {
    return this.#lists;
  }

  /** Причина одной строкой; нет её — пусто. */
  why(reason: Problem | undefined): string {
    return reason ? this.#words.why(reason) : '';
  }

  openStart(): void {
    this.#starting = true;
    this.#start.set(this.#startModel());
  }

  /** Стартовый экран закрывают кнопкой, правкой, выбором исследования и другим вариантом. */
  closeStart(): void {
    this.#starting = false;
    if (this.#start.value) this.#start.set(null);
  }

  setDropping(on: boolean): void {
    const text = on ? this.t('file.drop') : null;
    if (text !== this.#dropping.value) this.#dropping.set(text);
  }

  dispose(): void {
    this.#off();
    this.#line.dispose();
    this.#deps.client.stopAll();
  }

  // ----------------------------------------------------------- для команд

  /** Исследование, которому достаются клавиши и команды: текущее или соседнее. */
  get tab(): Tab {
    return (this.#aside && this.#pair) || (this.#tabs.get(this.#active) as Tab);
  }
  get active(): TabId {
    return this.#active;
  }
  get copyText(): string {
    return this.#stores.indicators.value.copyText;
  }
  /** Первый ползунок: у буквы, а без букв — у параметра выбранного звена. */
  get slider(): { slider: SliderModel; area: Area } | null {
    const { values, properties } = this.#stores;
    const letter = values.value.letters.find((row) => row.slider)?.slider;
    if (letter) return { slider: letter, area: 'values' };
    const param = properties.value?.params.find((row) => row.slider)?.slider;
    return param ? { slider: param, area: 'properties' } : null;
  }
  select(position: Position): void {
    this.#context().select(position);
  }
  get snapshot(): Snapshot {
    return this.#snapshot;
  }
  get outputs(): Outputs {
    return this.#outputs;
  }
  get words(): Words {
    return this.#words;
  }
  get coreState(): CoreState {
    return this.#coreState;
  }

  send(command: AnyCommand): void {
    void this.#deps.session.send(command).then((reply) => {
      if (!reply.ok) this.notify(reply.problem);
    });
  }

  /** Почему вариант сейчас не закрепить: предел или такой уже есть. */
  get holdRefusal(): Problem | null {
    const [pin, shifted] = [this.#familyPin, this.#shifted];
    const known = this.#refusal;
    // «Продолжить» и «Повторить» сеанса не меняют, а окно у процесса уже другое
    if (known?.snapshot !== this.#snapshot || known.pin !== pin || known.shifted !== shifted) {
      this.#refusal = { snapshot: this.#snapshot, pin, shifted, problem: this.#checkHold() };
    }
    return this.#refusal?.problem ?? null;
  }

  #checkHold(): Problem | null {
    const { variant, params, pins } = this.#snapshot;
    const own = this.#familyPin ?? { variant, params: pinParams(params), resume: this.#shifted };
    if (repeated(pins, own)) return { reason: 'pinRepeated', args: {}, severity: 'info' };
    const full = handHeld(pins) >= PIN_LIMIT;
    return full ? { reason: 'pinLimit', args: { limit: PIN_LIMIT }, severity: 'info' } : null;
  }

  /** Окно процесса, если его сдвинули «Продолжить». */
  get #shifted() {
    return this.#tabs.get('process')?.shifted ?? null;
  }

  /** Выбрана кривая семейства: закрепляется она, а не текущая. */
  get #familyPin(): Pin | undefined {
    const pin = this.tab.selectedPin;
    return pin?.group ? pin : undefined;
  }

  /** «Закрепить вариант»: снимок виден во всех исследованиях. */
  hold(): void {
    const pin = this.#familyPin;
    if (pin) this.send({ t: 'pins.copy', id: pin.id });
    else this.send({ t: 'pins.hold', resume: this.#shifted });
  }

  /** Пересчитать активную вкладку и сводку: F9. */
  recalc(): void {
    this.#forced = true;
    this.#pinSummary.retry();
    this.tab.repeat(this.#snapshot, this.#priority(this.tab.spec.id) ?? 'active');
    this.#sync(true);
  }

  /** Прервать счёт исследования. */
  stop(): void {
    this.tab.stop();
    this.#vanished();
  }

  stopAll(): void {
    for (const tab of this.#tabs.values()) if (tab.busy) tab.stop();
    this.#vanished();
  }

  /**
   * Кнопки больше нет: счёт прерван (R-esc-2), уведомление закрыто (R-a11y-5). Если фокус был
   * на ней, он уходит в исследование.
   */
  #vanished(): void {
    this.#wish(this.#stops(['plot', 'table', 'tabs']), true);
  }

  turnTab(step: 1 | -1): void {
    const ids = TABS.map((tab) => tab.id);
    const at = ids.indexOf(this.#active);
    this.selectTab(ids[(at + step + ids.length) % ids.length] as TabId);
  }

  refresh(): void {
    this.#sync();
  }

  // --------------------------------------------------------------- обмен

  #receive(snapshot: Snapshot): void {
    const before = this.#snapshot;
    const { right } = this.arrangement;
    this.#snapshot = snapshot;
    this.#follow(before);
    if (snapshot.settings.lang !== this.#words.lang) {
      this.#words = new Words(new Dictionary(snapshot.settings.lang), this.#deps.core);
      for (const tab of this.#tabs.values()) tab.relabel();
      this.#start.set(this.#startModel());
    }
    if (snapshot.opened !== before.opened || snapshot.variant !== before.variant) this.closeStart();
    // Другой вариант: закрепления и область от прежнего не нужны
    if (snapshot.opened !== before.opened) {
      for (const tab of this.#tabs.values()) tab.reset();
      this.#sliders.reset();
      this.#summary.forget();
      this.#pinSummary.forget();
    } else {
      if (edited(before, snapshot)) for (const tab of this.#tabs.values()) tab.choose(CURRENT);
      const { adopted } = snapshot;
      if (adopted && adopted.version !== before.adopted?.version) {
        for (const tab of this.#tabs.values()) tab.adopt(snapshot, adopted.resume);
      }
    }
    this.#sync();
    this.#sideMoved(right);
    // О чём говорило пояснение примера, того в окне больше нет
    if (snapshot.opened !== before.opened) this.hush('example');
  }

  /**
   * Правую колонку открыли или закрыли в широком окне. Кнопка, на которой был фокус, исчезла
   * вместе с закрытой колонкой, поле — вместе с открытой (R-esc-1).
   */
  #sideMoved(before: LayoutModel['right']): void {
    const { right } = this.arrangement;
    if (right === before || this.#dialog.value) return;
    if (right === 'open') this.#wish(this.#stops(SIDE), true);
    else if (before === 'open') this.#wish(this.#stops(backTo('other')), true, undefined, { button: 'layout.right' });
  }

  /** Посчитать видимое и обновить модели. Повторный вход откладывается. */
  #sync(forceSummary = false, panels = true): void {
    this.#panels ||= panels;
    if (this.#busy) {
      this.#again = true;
      return;
    }
    this.#busy = true;
    do {
      this.#again = false;
      const snapshot = this.#snapshot;
      const { meta } = jobRequest(snapshot, { kind: 'summary' });
      const key = JSON.stringify(meta);
      this.#summaryKey = key;
      const force = forceSummary && this.#summary.running?.key !== key;
      forceSummary = false;
      // «Осторожное» окно само не считает ничего, и сводку тоже
      if (force || !this.#deps.careful) {
        const request = { meta, columns: [], blobs: [] };
        const sliding = snapshot.sliding !== null;
        this.#summary.want({ key, request, priority: 'active', sliding, force });
      }
      this.#summarizePins(snapshot);
      // Текущее — первым: его задачи и в очередь встают раньше
      for (const tab of new Set([...this.#shown, ...this.#tabs.values()])) tab.sync(snapshot, this.#priority(tab.spec.id));
      this.#trim();
    } while (this.#again);
    this.#busy = false;
    this.#settleSlide();
    this.#publish();
  }

  /** Устойчивость снимков: сводка каждого, после сводки текущего. */
  #summarizePins(snapshot: Snapshot): void {
    const wishes = snapshot.pins.map((pin) => {
      const own = { ...snapshot, variant: pin.variant, params: { ...snapshot.params, ...pin.params } };
      const { meta } = jobRequest(own, { kind: 'summary' });
      return { id: pin.id, key: JSON.stringify(meta), request: { meta, columns: [], blobs: [] } };
    });
    const wait = this.#summary.running !== null || ((this.#deps.careful ?? false) && !this.#forced);
    this.#pinSummary.want(wishes, 'visible', wait, this.#summary.answer);
  }

  #stabilityOf(id: string): SeriesModel['stability'] {
    const own = id === CURRENT;
    // Сводка прежней схемы — не о текущей серии
    const answer = own ? (this.#summary.stale(this.#summaryKey) ? null : this.#summary.answer) : this.#pinSummary.answer(id);
    const summary = answer?.data.meta.summary;
    if (!summary) return null;
    const key = `${summary.state} ${summary.right} ${this.#words.lang}`;
    let known = this.#states.get(key);
    if (!known) {
      known = { state: summary.state, text: this.t(`status.${summary.state}`, { right: summary.right }) };
      this.#states.set(key, known);
    }
    return known;
  }

  /** Ответы снимков, которых давно нет на экране, при нехватке места забываются. */
  #trim(): void {
    const all = [...this.#tabs.values()].flatMap((tab) => tab.heldRunners);
    this.#visits += 1;
    for (const held of all) if (held.active) held.seen = this.#visits;
    let total = all.reduce((n, held) => n + held.bytes, 0);
    for (const held of all.filter((h) => !h.active).sort((a, b) => a.seen - b.seen)) {
      if (total <= HELD_BYTES) return;
      total -= held.bytes;
      held.forget();
    }
  }

  #priority(id: TabId): Priority | null {
    if (id === this.#active) return 'active';
    if (id === this.#pair?.spec.id) return 'visible';
    return this.#tabs.get(id)?.kept ? 'held' : null;
  }

  #kept(): Tab[] {
    return [...this.#tabs.values()].filter((tab) => tab.kept);
  }

  /** Запомнить, с чего начался жест и до чего дошёл. */
  #follow(before: Snapshot): void {
    const { sliding, variant } = this.#snapshot;
    const value = JSON.stringify(variant);
    if (sliding === null) {
      // Правка после жеста: откатывать уже нечего
      if (this.#slide?.value !== value) this.#slide = null;
      return;
    }
    if (this.#slide?.gesture !== sliding) {
      this.#slide = { gesture: sliding, before: JSON.stringify(before.variant), value, rolledBack: null };
    } else {
      this.#slide.value = value;
      if (this.#slide.rolledBack !== value) this.#slide.rolledBack = null;
    }
  }

  /**
   * Вид не посчитался по значению этого жеста: вернуть прежнее (М-K-137). Отказ
   * по старому значению не в счёт. Ответ может прийти и после отпускания.
   */
  #settleSlide(): void {
    const slide = this.#slide;
    if (!slide || slide.value === slide.before || slide.rolledBack === slide.value) return;
    // Долгий расчёт за ползунком не следит: его прежний отказ — не об этом значении
    const shown = [...this.#tabs].filter(([id, tab]) => this.#priority(id) !== null && !tab.onDemand);
    const outcomes = shown.map(([, tab]) => tab.outcome);
    if (!outcomes.includes('failed')) {
      const over = this.#snapshot.sliding === null && !outcomes.includes(null);
      if (over) this.#slide = null;
      return;
    }
    slide.rolledBack = slide.value;
    void this.#deps.session.send({ t: 'slider.rollback', sliding: slide.gesture });
    if (this.#saidRollback) return;
    this.#saidRollback = true;
    this.notify(problem('MSG-039'));
  }

  // -------------------------------------------------------------- модели

  get #result(): StudyResult | null {
    return this.#summary.answer?.data.meta ?? null;
  }

  #context(): PanelContext {
    const { core } = this.#deps;
    const explain = (reason: Problem) => this.#explain(reason);
    return {
      snapshot: this.#snapshot,
      session: { send: (command) => this.send(command) },
      core,
      words: this.#words,
      summary: this.#result?.summary ?? null,
      selected: this.#selected,
      select: (position) => {
        this.#selected = position;
        this.#redraw();
      },
      explain,
      slider: (target, value) => this.#sliders.model(target, value, this.#words, explain),
    };
  }

  #explain(reason: Problem, actions: CommandId[] = []): ProblemModel {
    const position = reason.at?.position;
    const restart = reason.reason === 'coreDisabled' || reason.msg === 'MSG-064';
    return {
      problem: reason,
      text: this.#words.problem(reason),
      ...(position && { goTo: () => this.#context().select(position) }),
      actions: restart ? ['calc.restart'] : actions,
    };
  }

  /** Всё окно, вместе с панелями. */
  #redraw(): void {
    this.#panels = true;
    this.#publish();
  }

  #publish(): void {
    const s = this.#stores;
    if (this.#panels) {
      const context = this.#context();
      s.scheme.set(schemeModel(context));
      s.properties.set(propertiesModel(context));
      s.values.set(valuesModel(context));
    }
    this.#panels = false;
    s.tabs.set(this.#tabsModel());
    const layout = this.#layoutModel();
    if (JSON.stringify(layout) !== JSON.stringify(s.layout.value)) s.layout.set(layout);
    s.indicators.set(indicatorsModel(this.#shown, this.#kept(), this.#words));
    s.status.set(this.#statusModel());
    const commands = this.#registry.commands(this.#words);
    s.commands.set(commands);
    s.menu.set(this.#registry.menu(this.#words, commands, this.#main));
    s.options.set(this.#optionsModel());
    this.#restoreFocus();
  }

  #tabsModel(): TabsModel {
    const marks = { computing: 'busy', stale: 'stale', error: 'error' } as const;
    return {
      active: this.#active,
      items: TABS.map(({ id, label }) => {
        const status = this.#tabs.get(id)?.status ?? 'empty';
        return {
          id,
          label: this.t(label),
          status: status in marks ? marks[status as keyof typeof marks] : 'none',
          select: () => {
            // Мышью вкладку выбрали сами: фокус на её кнопке — намеренный
            this.#turned = null;
            this.selectTab(id);
          },
        };
      }),
    };
  }

  #optionsModel(): OptionsModel {
    const { lang, theme, grid, thickLines, csvSign } = this.#snapshot.settings;
    return { lang, theme, grid, thickLines, csvSign };
  }

  #statusModel(): StatusModel {
    const { file, params } = this.#snapshot;
    const summary: Summary | null = this.#result?.summary ?? null;
    const core = this.#coreState;
    const failed = this.#summary.failure?.problem;
    const busy = this.#summary.running !== null || [...this.#tabs.values()].some((tab) => tab.busy);
    const state = summary?.state ?? 'unknown';
    // Пока новая сводка считается, прежняя не мигает пометкой
    const stale =
      this.#summary.stale(this.#summaryKey) && !this.#summary.running && this.#snapshot.sliding === null;
    const name = this.t(`status.${state}`, { right: summary?.right ?? 0 });
    const order =
      summary?.pade === undefined
        ? this.t('status.order', { order: summary?.order ?? 0 })
        : this.t('status.orderPade', { order: summary.order, pade: summary.pade });
    const calc =
      core.t === 'starting' ? 'status.coreStarting' : core.t === 'lost' ? 'status.coreLost' : busy ? 'state.computing' : 'status.idle';
    // Отказ без места на схеме (порядок, петля R–G) виден только здесь
    const whole = summary?.problems.find((p) => !p.at?.position);
    const reason = core.t === 'lost' ? core.problem : (failed ?? whole);
    const why = file.problem && this.#fileProblem(file.problem);
    return {
      file: {
        name: this.#words.dict.variantName(file.name, this.#snapshot.variant.title),
        ...(file.path !== undefined && { path: file.path }),
        dirty: file.dirty,
        ...(why && { problem: why }),
        ...(file.partial && { partial: this.why(file.partial) }),
      },
      stability: summary && {
        state,
        text: [summary.order > 0 ? `${order}: ${name}` : name]
          .concat(stale ? this.t('status.stale') : [])
          .join(' · '),
        stale,
      },
      openAt: this.t('status.openAt', { nyquist: params.openNyquist, bode: params.openBode }),
      mode: `${this.t(params.mode === 'main' ? 'status.main' : 'status.compat')}, ${this.t('status.pade', { pade: params.pade })}`,
      calc: this.t(calc),
      busy,
      ...(reason && { problem: this.#explain(reason) }),
    };
  }

  /** Почему вариант не в файле — одной строкой: место в строке состояния мало. */
  #fileProblem(reason: Problem): string {
    const { title, text } = this.#words.problem(reason);
    if (reason.msg !== 'MSG-060' || !reason.reason) return [title, text].filter(Boolean).join('. ');
    const { args, severity } = reason;
    const why = this.#words.problem({ reason: reason.reason, args, severity }).title;
    return this.t('status.notSaved', { why });
  }

  #startModel(): StartModel | null {
    const { recent, drafts, crashed } = this.#lists;
    if (!this.#starting) return null;
    const when = new Intl.DateTimeFormat(this.#words.lang, { dateStyle: 'short', timeStyle: 'short' });
    return {
      recent: (recent ?? []).map(({ id, name, path, problem: why }) => ({
        id,
        name,
        path,
        ...(why && { reason: this.why(why) }),
        forget: () => this.send({ t: 'file.forget', id }),
      })),
      noRecent: recent ? null : this.t('why.portable'),
      examples: EXAMPLE_IDS.map((id) => ({ id, title: this.t(`example.${id}`), note: this.t(`exampleNote.${id}`) })),
      drafts: drafts.map(({ id, name, at }) => ({ id, name, time: when.format(at) })),
      unsaved: drafts.length > 0 ? this.message(problem('MSG-070')) : null,
      crashed,
      // Файл мог и не открыться: экран закроет сам другой вариант
      open: (what) => {
        if ('recent' in what) this.send({ t: 'file.recent', id: what.recent });
        else if ('example' in what) this.send({ t: 'file.example', id: what.example });
        else this.send({ t: 'file.draft', id: what.draft, action: 'open' });
      },
      removeDraft: (id) => this.send({ t: 'file.draft', id, action: 'remove' }),
    };
  }
}
