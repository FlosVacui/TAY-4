import type {
  Cell,
  CellCode,
  Clock,
  CoreClient,
  Envelope,
  JobRequest,
  Letter,
  MarkKind,
  Priority,
  Problem,
  ProcessPath,
  StepGrid,
  StudyResult,
  Subject,
  SyncCore,
  Table,
} from '../contract';
import { envelope } from '../contract';
import type { Key, Rich } from '../i18n';
import { parseRich, richText } from '../i18n';
import type { CurveStyle, LegendItem, PlotModel, Plotted } from '../plot';
import { LOCI, PlotController, plotted } from '../plot';
import type { Pin, SessionClient, SessionCommand, Snapshot } from '../session';
import { PIN_LIMIT, handHeld, pinKey, pinParams, systemOf } from '../session';
import type { CommandId } from './command-ids';
import { differences } from './pins';
import { settingField } from './fields';
import type { FamilyModel, ProblemModel, SeriesModel, TabModel, TabStatus, TableModel } from './models';
import { usedValues } from './params';
import { PinRunner } from './pin-runner';
import { Runner, isOff } from './runner';
import type { Titled } from './series';
import { COMPARED, CURRENT, nameOf, numberOf, styleOf, tagOf, titles } from './series';
import { Store } from './store';
import type { TabSpec, ViewId, ViewSpec } from './studies';
import { isProblem } from './studies';
import type { Words } from './words';

/** Снимок глазами открытого вида: какой у него вопрос и ответ. */
interface Held {
  pin: Pin;
  /** Запрос вида, а если вид у снимка не строится — только схема и параметры. */
  request: JobRequest;
  key: string;
  /** В этом исследовании у снимка строить нечего. */
  refused: Problem | null;
}

/** Строка сравнения с ответом: по ней строятся показатели и легенда. */
export interface Line {
  id: string;
  data: Envelope<StudyResult>;
  /** Буквы и отличия — у снимка; у текущей пусто. */
  caption: string;
  style: CurveStyle;
  /** Числа прежние: вместо них — почему нынешних нет. */
  blank?: string;
}

/** Отметки годографа, у которых своей кривой нет, и как они названы в легенде рисунка. */
const SIGNS: readonly [MarkKind, Key][] = [
  ['pole', 'curve.poles'],
  ['zero', 'curve.zeros'],
  ['current', 'curve.current'],
  ['critical', 'curve.critical'],
];

/** Что нажать при отказе. Скользящий режим повтор не посчитает, а режим 1.1 — да (IMP-004). */
const remedy = ({ reason }: Problem): CommandId[] => (reason === 'slidingMode' ? ['calc.compat'] : ['calc.recalc']);

/**
 * A и B перебор берёт из своих диапазонов, а область — свою букву: значения из
 * «Значений» в запрос не идут, и «Принять» итога не отменяет.
 */
function sweeping(request: JobRequest): JobRequest {
  const { study, system, calc } = request;
  if (study.kind !== 'minimum' && study.kind !== 'cycleRegion') return request;
  // Буква, которой в схеме нет, ответа не меняет и не старит его (R-4.3d-6)
  const uses = (letter: string) =>
    system.elements.some((e) => (e.type === 21 && (e.formula ?? '').includes(letter)) || e.params.includes(letter));
  const letters = Object.fromEntries(Object.entries(system.letters).filter(([letter]) => uses(letter)));
  if (study.kind === 'minimum') {
    const { C, D } = letters;
    return { ...request, system: { ...system, letters: { ...(C !== undefined && { C }), ...(D !== undefined && { D }) } } };
  }
  // Свою букву область меняет сама: ядру достаточно начала отрезка. Шаг процесса и
  // число знаков в неё не входят
  if (study.by !== 'K') letters[study.by] = study.from;
  return { ...request, system: { ...system, letters }, calc: { ...calc, step: '0.01', digits: 5 } };
}

/** Тот же перебор: просят кривую другого варианта или другие знаки, а это сразу. */
function sameSearch(held: string, wanted: JobRequest): boolean {
  const search = (request: JobRequest): string | null => {
    if (request.study.kind !== 'minimum') return null;
    return JSON.stringify({ ...request, calc: { ...request.calc, digits: 0 }, study: { ...request.study, show: 0 } });
  };
  const own = search(wanted);
  return own !== null && search(JSON.parse(held) as JobRequest) === own;
}

/** «Продолжить»: откуда и какой процесс. Другая схема или параметры его отменяют. */
interface Resume {
  base: string;
  path: ProcessPath;
}

/** Исследования, где кривая процесса проверяется вторым расчётом (М-F-016). */
const CHECKED: ReadonlySet<JobRequest['study']['kind']> = new Set(['process', 'weight', 'phasePortrait', 'harmonic']);

/** Есть что проверять: в основном режиме и при включённой N. */
const isChecked = ({ system, calc, study }: JobRequest): boolean =>
  CHECKED.has(study.kind) && calc.mode === 'main' && system.elements.some((e) => e.position === 'N' && e.type !== 1);

const isDraft = (key: string): boolean => (JSON.parse(key) as JobRequest).draft === true;

/** Процесс, каким его задают схема и параметры: полоса на кривую не влияет. */
function processOf({ system, calc, study }: JobRequest): string | null {
  if (study.kind !== 'process') return null;
  const { from, to, second } = study;
  return JSON.stringify([system, calc, from, to, second]);
}

/** Счёт, который держит долгое место. */
interface Job {
  tab: Tab;
  view: Key;
  /** Считается снимок, а не текущая серия. */
  pin: boolean;
  stop(): void;
}

export interface TabOwner {
  readonly core: SyncCore;
  readonly client: CoreClient;
  readonly clock: Clock;
  readonly session: SessionClient;
  /** Без автопересчёта, даже при первом показе. */
  readonly careful: boolean;
  words(): Words;
  /** Отказ сеанса показывает вид, молча он не пропадает. */
  send(command: SessionCommand): void;
  /** Снимок не посчитан: `at` — какой. */
  refused(at: string, problem: Problem): void;
  /** Сводки снимков ещё считаются: кривые — после них, иначе заняты все быстрые места. */
  readonly summing: boolean;
  /** Окно процесса, если его сдвинули «Продолжить». */
  readonly shifted: ProcessPath | null;
  /** Текущее исследование считается: снимки соседнего ждут, быстрых мест всего три. */
  readonly leading: boolean;
  /** У соседнего исследования идёт долгий счёт, а долгое место одно. */
  readonly crowded: boolean;
  /** Соседнему — уступить долгое место текущему. */
  makeRoom(): void;
  /** Чей это счёт среди всех исследований окна. */
  jobOf(id: number): Job | null;
  /** Устойчивость снимка; `null` — ещё не известна. */
  stability(id: string): SeriesModel['stability'];
  explain(problem: NonNullable<Runner['failure']>['problem'], actions?: CommandId[]): ProblemModel;
  changed(): void;
}

/** Обёртка запроса: вся система, параметры счёта и что считать. */
export function jobRequest(snapshot: Snapshot, study: JobRequest['study']): Envelope<JobRequest> {
  const { mode, pade, step, digits } = snapshot.params;
  return envelope({
    system: systemOf(snapshot.variant),
    calc: { mode, pade, step, digits, historyMb: 192 },
    study,
  });
}

/** Строение схемы: типы звеньев, формулы и порядок блоков, без чисел и букв. */
function shape({ system }: JobRequest): string {
  const { order, elements } = system;
  return JSON.stringify([order, elements.map(({ position, type, formula }) => [position, type, formula ?? ''])]);
}

/** Вкладка: виды, их задачи, диаграммы, выбранная серия. */
export class Tab {
  readonly spec: TabSpec;
  readonly model: Store<TabModel>;
  readonly #owner: TabOwner;
  readonly #runners = new Map<string, Runner>();
  readonly #plots = new Map<string, PlotController>();
  /** Ответы снимков по местам. */
  readonly #held = new Map<string, PinRunner>();
  #drawn: { data: Envelope<StudyResult>; plot: Plotted | null } | null = null;
  #pointedKey = 'null';
  readonly #resumes = new Map<string, Resume>();
  #asked: { snapshot: Snapshot; view: ViewId; list: Held[] } | null = null;
  #shown: Plotted[] = [];
  #faded: { from: PlotModel; to: PlotModel } | null = null;
  #selected = CURRENT;
  /** Выбранный снимок сняли: отмена вернёт и выбор, если с тех пор не выбирали и не правили. */
  #unpinned: string | null = null;
  /** Долгий ли последний спрошенный запрос. */
  readonly #lanes = new Map<string, boolean>();
  /** «Осторожное» окно: пользователь уже попросил считать. */
  #forced = false;
  #view: ViewId;
  #snapshot: Snapshot;
  kept = false;

  constructor(spec: TabSpec, owner: TabOwner) {
    this.spec = spec;
    this.#owner = owner;
    this.#view = spec.views[0]?.id ?? '';
    this.#snapshot = owner.session.snapshot;
    this.model = new Store(this.#build());
  }

  get view(): ViewSpec {
    return this.spec.views.find((v) => v.id === this.#view) as ViewSpec;
  }

  get plot(): PlotController {
    const { place } = this.view;
    let plot = this.#plots.get(place);
    if (!plot) {
      plot = new PlotController(this.#owner.core, this.#owner.words().plot, () => {
        this.refresh();
        // Показатели корней — у выбранной точки свои: панель живёт отдельно от вида
        const key = JSON.stringify(this.pointed);
        if (key === this.#pointedKey) return;
        this.#pointedKey = key;
        this.#owner.changed();
      });
      this.#plots.set(place, plot);
    }
    return plot;
  }

  /** Точка годографа, на которой стоит курсор: показатели — при её A или K. */
  get pointed(): { series: string; at: number } | null {
    const { view } = this;
    return view.id === 'rootLocus' || view.id === 'rootLocusK' ? this.plot.pointed : null;
  }

  get runner(): Runner {
    const { place } = this.view;
    let runner = this.#runners.get(place);
    if (!runner) {
      const { client, clock } = this.#owner;
      runner = new Runner(place, client, clock, () => this.#owner.changed());
      this.#runners.set(place, runner);
    }
    return runner;
  }

  /** Счёт снимков этого вида. */
  get #pins(): PinRunner {
    const { place } = this.view;
    let held = this.#held.get(place);
    if (!held) {
      const { client } = this.#owner;
      held = new PinRunner(place, {
        client,
        lane: (request) => this.#lane(request),
        failed: (id, reason) => {
          const at = this.model.value.series.find((s) => s.id === id);
          this.#owner.refused(richText(at?.title ?? []), reason);
        },
        changed: () => this.#owner.changed(),
      });
      this.#held.set(place, held);
    }
    return held;
  }

  /** Ответы снимков всех видов: по ним считается память. */
  get heldRunners(): PinRunner[] {
    return [...this.#held.values()];
  }

  #lane(request: JobRequest) {
    const answer = this.#owner.core.ask({ kind: 'lane', request });
    return answer.ok ? answer.reply.lane : ('fast' as const);
  }

  /** Сравнивает ли открытый вид серии. */
  get compares(): boolean {
    return COMPARED[this.#view] !== undefined;
  }

  /** Снимки и что у них спрашивает этот вид. */
  get #questions(): Held[] {
    const { pins, params } = this.#snapshot;
    if (this.#asked?.snapshot === this.#snapshot && this.#asked.view === this.#view) return this.#asked.list;
    const list = pins.map((pin): Held => {
      const own = { ...this.#snapshot, variant: pin.variant, params: { ...params, ...pin.params } };
      const study = this.view.study(own.params, own.variant);
      if (isProblem(study)) {
        return { pin, request: jobRequest(own, { kind: 'summary' }).meta, key: '', refused: study };
      }
      const asked = study.kind === 'process' && pin.resume ? { ...study, resume: pin.resume } : study;
      const request = jobRequest(own, asked).meta;
      return { pin, request, key: JSON.stringify(request), refused: null };
    });
    this.#asked = { snapshot: this.#snapshot, view: this.#view, list };
    return list;
  }

  /** На экране — ответ не на нынешний запрос: его числа недействительны (FR-QLT-007). */
  get outdated(): boolean {
    const { answer, behind, brief, running } = this.runner;
    const key = this.#wanted()?.key;
    if (!answer || answer.key === key) return false;
    if (this.#snapshot.sliding !== null) return behind;
    // Быстрый счёт сменит числа раньше, чем пометку успеют прочесть
    return !(brief && running !== null && running.key === key);
  }

  /** Чем кончился счёт по нынешнему запросу; `null` — считается или не нужен. */
  get outcome(): 'done' | 'failed' | null {
    const key = this.#wanted()?.key;
    const { runner } = this;
    if (key === undefined || runner.running?.key === key) return null;
    // Неподключённый вид не считается ни при каком значении: откатывать нечего
    if (runner.failure?.key === key) return runner.failure.problem.reason === 'notReady' ? 'done' : 'failed';
    return runner.answer?.key === key ? 'done' : null;
  }

  select(view: ViewId): void {
    if (this.spec.views.some((v) => v.id === view)) this.#view = view;
  }

  /** Соседний вид: Ctrl+PageDown и PageUp. */
  turn(step: 1 | -1): void {
    const { views } = this.spec;
    const at = views.findIndex((v) => v.id === this.#view);
    this.#view = views[(at + step + views.length) % views.length]?.id ?? this.#view;
  }

  #wanted(): { key: string; request: Envelope<JobRequest> } | null {
    const study = this.#study();
    if (!study) return null;
    const request = jobRequest(this.#snapshot, study);
    request.meta = sweeping(request.meta);
    const from = this.#resumes.get(this.view.place);
    if (from && study.kind === 'process' && from.base === processOf(request.meta)) {
      request.meta.study = { ...study, resume: from.path };
    }
    const key = JSON.stringify(request.meta);
    // Пока ползунок движется, второй расчёт не нужен. Признак входит в ключ: после
    // отпускания черновик за ответ не сойдёт. Готовый полный ответ остаётся
    if (this.#snapshot.sliding === null || !isChecked(request.meta) || this.runner.settled(key)) return { key, request };
    request.meta.draft = true;
    return { key: JSON.stringify(request.meta), request };
  }

  /** Ответ на экране — по нынешнему запросу, и счёт не идёт. */
  get #settled(): StudyResult | null {
    const { answer, running, failure } = this.runner;
    const key = this.#wanted()?.key;
    if (!answer || running || answer.key !== key || failure?.key === key) return null;
    return answer.data.meta;
  }

  /** Есть что продолжить: только процесс. Прерванный перебор досчитывает F9. */
  get resumable(): boolean {
    return this.#settled?.path !== undefined;
  }

  /** Буквы лучшего варианта: по первому критерию, I₁. */
  get best(): { letter: Letter; text: string }[] | null {
    const table = this.view.place === 'minimum' ? this.#settled?.tables[0] : undefined;
    const subject = table?.rows[0]?.subject ?? [];
    return subject.length > 0 ? subject.map(({ letter, text }) => ({ letter, text })) : null;
  }

  /** Окно процесса, если его сдвинули: снимок запоминает и его. */
  get shifted(): ProcessPath | null {
    const study = this.#study();
    const from = this.#resumes.get(this.view.place);
    if (!from || study?.kind !== 'process') return null;
    return from.base === processOf(jobRequest(this.#snapshot, study).meta) ? from.path : null;
  }

  /** «Сделать текущим»: окно процесса — то, которое помнит снимок. */
  adopt(snapshot: Snapshot, path: ProcessPath | null): void {
    this.#snapshot = snapshot;
    this.#selected = CURRENT;
    for (const { place, study: ask } of this.spec.views) {
      const study = ask(snapshot.params, snapshot.variant);
      if (isProblem(study) || study.kind !== 'process') continue;
      const base = processOf(jobRequest(snapshot, study).meta);
      if (path && base) this.#resumes.set(place, { base, path });
      else this.#resumes.delete(place);
    }
  }

  /** «Продолжить»: досчитать прерванное окно или сдвинуть готовое (FR-PRC-006). */
  resume(): void {
    if (!this.resumable) return;
    const path = this.#settled?.path;
    const wanted = this.#wanted();
    const base = wanted && processOf(wanted.request.meta);
    if (path && base) this.#resumes.set(this.view.place, { base, path });
    this.sync(this.#snapshot, 'active', true);
    this.#owner.changed();
  }

  /** «Повторить»: посчитать заново, процесс — с начала. */
  repeat(snapshot: Snapshot, priority: Priority): void {
    this.#resumes.delete(this.view.place);
    this.#forced = true;
    this.#pins.retry();
    this.sync(snapshot, priority, true);
  }

  /** Считается прямо сейчас: вид или его снимки. */
  get counting(): boolean {
    return this.runner.running !== null || this.#pins.running;
  }

  /** Долгий счёт, о котором не просили: начатый по F9 места не уступает. */
  get long(): boolean {
    const { running } = this.runner;
    return (running !== null && !this.onDemand && this.#isLong(running.key)) || this.#pins.long;
  }

  /** Чей это счёт и как его прервать: вида, даже закрытого, или снимка; `null` — не отсюда. */
  jobOf(id: number): Job | null {
    for (const { place, label } of this.spec.views) {
      const runner = this.#runners.get(place);
      if (runner?.running?.id === id) return { tab: this, view: label, pin: false, stop: () => runner.stop() };
      const stop = this.#held.get(place)?.stopper(id);
      if (stop) return { tab: this, view: label, pin: true, stop };
    }
    return null;
  }

  /** Очередь запроса спрашивают на каждом куске счёта, а запрос всё тот же. */
  #isLong(key: string): boolean {
    let long = this.#lanes.get(key);
    if (long === undefined) {
      long = this.#lane(JSON.parse(key) as JobRequest) === 'long';
      this.#lanes.clear();
      this.#lanes.set(key, long);
    }
    return long;
  }

  /** Уступить долгое место. Своё продолжит ближайшее `sync`. */
  makeRoom(): void {
    this.#pins.yield();
    if (this.long) this.runner.yield();
  }

  /** Долгий расчёт сам не запускается: движение ползунка его не касается. */
  get onDemand(): boolean {
    return this.view.demand?.(this.#snapshot.params) ?? false;
  }

  /**
   * Новый снимок или показ вкладки: посчитать то, что видно. Долгое и при
   * выключенном автопересчёте — только `force` (F9) и первый показ.
   */
  sync(snapshot: Snapshot, priority: Priority | null, force = false): void {
    this.#snapshot = snapshot;
    this.#dropResume();
    const pinned = (id: string | null) => snapshot.pins.some((pin) => pin.id === id);
    if (this.#selected !== CURRENT && !pinned(this.#selected)) {
      this.#unpinned = this.#selected;
      this.#selected = CURRENT;
    } else if (this.#unpinned && pinned(this.#unpinned)) this.choose(this.#unpinned);
    if (priority !== null || force) {
      const wanted = this.#wanted();
      const { runner, view } = this;
      const same = wanted !== null && runner.answer?.data.meta.complete === true && sameSearch(runner.answer.key, wanted.request.meta);
      const demand = !same && this.onDemand;
      // Черновик на экране — ещё не ответ: после отпускания он досчитывается и тогда,
      // когда автопересчёт выключили посреди жеста
      const draft = snapshot.sliding === null && runner.answer !== null && isDraft(runner.answer.key);
      const manual =
        demand ||
        this.#owner.careful || (!snapshot.settings.autoRecalc && runner.answer !== null && !draft);
      if (wanted && (force || !manual)) {
        const sliding = snapshot.sliding !== null;
        const pins = this.#pins;
        const crowded = priority === 'active' && this.#owner.crowded;
        if ((pins.long || crowded) && (force || !runner.settled(wanted.key)) && this.#lane(wanted.request.meta) === 'long') {
          pins.yield();
          if (crowded) this.#owner.makeRoom();
        }
        const held = runner.answer && (JSON.parse(runner.answer.key) as JobRequest);
        const other = held !== null && shape(held) !== shape(wanted.request.meta);
        runner.want({ ...wanted, priority: priority ?? 'active', sliding, force, other, pace: view.pace ?? 0 });
      } else if (runner.running && (!wanted || runner.running.key !== wanted.key)) {
        // Модель изменилась, а новый счёт не нужен: прежний прерывается
        runner.stop();
      }
    }
    this.#follow(priority);
    this.refresh();
  }

  /** Снимки: в открытом виде — считать после текущей серии, в остальных — ничего. */
  #follow(priority: Priority | null): void {
    const { pins } = this.#snapshot;
    const ids = new Set(pins.map((pin) => pin.id));
    const open = priority !== null && this.compares ? this.view.place : null;
    for (const [place, held] of this.#held) if (place !== open) held.idle(ids);
    if (open === null || (pins.length === 0 && !this.#held.has(open))) return;
    const { runner } = this;
    const { summing, careful, leading } = this.#owner;
    const wait = runner.running !== null || summing || (priority === 'visible' && leading) || this.#snapshot.sliding !== null || (careful && !this.#forced);
    const wishes = this.#questions.flatMap(({ pin, request, key, refused }) =>
      refused ? [] : [{ id: pin.id, key, request: envelope(request) }],
    );
    this.#pins.want(wishes, priority as Priority, wait, runner.answer);
  }

  /** Выбрать серию: чьи показатели и отметки показаны. Ничего не считает. */
  choose(id: string): void {
    this.#unpinned = null;
    if (id === CURRENT || this.#snapshot.pins.some((pin) => pin.id === id)) this.#selected = id;
  }

  /** Esc: прервать счёт вида вместе со снимками. */
  stop(): void {
    this.#pins.stop();
    this.runner.stop();
    this.#owner.changed();
  }

  /** Другой вариант: ответы, область и закрепления — от прежнего. */
  reset(): void {
    for (const runner of this.#runners.values()) runner.forget();
    // Поле остаётся тем же: размер компонент сообщает только при изменении
    for (const plot of this.#plots.values()) plot.reset();
    for (const held of this.#held.values()) held.forget();
    this.#resumes.clear();
    this.#selected = CURRENT;
  }

  /** Ядро перезапущено: см. `Runner.revive`. */
  revive(): void {
    for (const runner of this.#runners.values()) runner.revive();
    for (const held of this.#held.values()) held.revive(isOff);
  }

  /** Процесс изменился: вернуться к прежней букве — не значит вернуться в то же окно. */
  #dropResume(): void {
    for (const spec of this.spec.views) {
      const from = this.#resumes.get(spec.place);
      if (!from) continue;
      const study = spec.study(this.#snapshot.params, this.#snapshot.variant);
      const now = isProblem(study) ? null : processOf(jobRequest(this.#snapshot, study).meta);
      if (from.base !== now) this.#resumes.delete(spec.place);
    }
  }

  /** Полоса tр словами: «±5 %». */
  get band(): string {
    return this.#owner.words().t(this.#snapshot.params.band === 'two' ? 'set.band2' : 'set.band5');
  }

  /** Полосу сменили, а tр текущей — ещё по прежней: подпись столбца уже новая. */
  get banding(): boolean {
    const { answer } = this.runner;
    const wanted = this.#wanted();
    if (!answer || wanted?.request.meta.study.kind !== 'process' || answer.key === wanted.key) return false;
    const { study } = JSON.parse(answer.key) as JobRequest;
    return study.kind === 'process' && study.band !== wanted.request.meta.study.band;
  }

  /** Семейство по A: снимки и последнее значение приходят вместе (М-H-019). */
  family(texts: readonly string[], range?: StepGrid): void {
    const own = range ?? { from: texts[0] ?? '', to: texts.at(-1) ?? '', step: '' };
    this.#owner.send({ t: 'pins.family', texts: [...texts], range: own });
  }

  /** Снимки этого вида с запросами. */
  get pins(): { id: string; request: JobRequest }[] {
    return this.#questions.map(({ pin, request }) => ({ id: pin.id, request }));
  }

  /** Что считалось бы сейчас: с ним сравниваются снимки. */
  #now(): JobRequest {
    return this.#wanted()?.request.meta ?? jobRequest(this.#snapshot, { kind: 'summary' }).meta;
  }

  /** Серии с ответами: текущая и снимки. Подпись снимка — буквы и все отличия. */
  get lines(): Line[] {
    const { answer } = this.runner;
    const own: Line[] = answer ? [{ id: CURRENT, data: answer.data, caption: '', style: styleOf(null) }] : [];
    if (!this.compares) return own;
    const now = this.#now();
    const titled = this.#titles(now);
    return own.concat(
      this.#questions.flatMap(({ pin, request, key }) => {
        const data = this.#pins.answer(pin.id)?.data;
        if (!data) return [];
        const blank = this.#fresh({ pin, key }) ? '' : this.#whyNot(pin);
        const name = this.#nameOf(pin, request, now, data, titled);
        return [{ id: pin.id, data, caption: name, style: styleOf(pin), ...(blank && { blank }) }];
      }),
    );
  }

  /** Ответ снимка — на нынешний вопрос. Прежний бывает о другом: полосе, многочлене. */
  #fresh({ pin, key }: Pick<Held, 'pin' | 'key'>): Envelope<StudyResult> | undefined {
    const answer = this.#pins.answer(pin.id);
    return answer?.key === key ? answer.data : undefined;
  }

  /** Почему у снимка нет чисел. */
  #whyNot({ id }: Pin): string {
    const words = this.#owner.words();
    const reason = this.#pins.failure(id) ?? (this.#pins.halted(id) ? HALTED : null);
    if (!reason) return words.t('state.computing');
    const { title, text } = words.problem(reason);
    return [title, text].filter(Boolean).join('. ');
  }

  /** Имена серий в списке сравнения. */
  #titles(now: JobRequest): ReturnType<typeof titles> {
    const all = this.#questions.map((held) => {
      const data = this.compares ? this.#pins.answer(held.pin.id)?.data : undefined;
      return { ...held, span: data?.meta.diagrams[0]?.home.x };
    });
    return titles(this.#owner.words(), { variant: this.#snapshot.variant, request: now }, all);
  }

  /** Имя снимка у кривой и чисел: буквы и все отличия. Букв в схеме нет — то же, что в списке. */
  #nameOf(
    pin: Pin,
    request: JobRequest,
    now: JobRequest,
    data: Envelope<StudyResult>,
    { pins }: ReturnType<typeof titles>,
  ): string {
    const words = this.#owner.words();
    const own = [words.subject(subjectOf(data)), this.#rest(pin, request, now, data)].filter(Boolean).join(', ');
    if (own !== '' && usedValues(words, pin.variant).length > 0) return own;
    return richText(pins[this.#snapshot.pins.indexOf(pin)]?.title ?? []);
  }

  /** Чем кривая снимка отличается, кроме букв. */
  #rest(pin: Pin, request: JobRequest, now: JobRequest, data: Envelope<StudyResult>): string {
    const span = data.meta.diagrams[0]?.home.x;
    return differences(this.#owner.words(), request, now, numberOf(pin), span).join(', ');
  }

  #study(): JobRequest['study'] | null {
    const study = this.view.study(this.#snapshot.params, this.#snapshot.variant);
    return isProblem(study) ? null : study;
  }

  /** Перечитать слова и подписи: сменился язык. */
  relabel(): void {
    for (const plot of this.#plots.values()) plot.setTexts(this.#owner.words().plot);
  }

  /** Диаграмма ответа: у того же ответа — та же, и ход счёта её не перерисовывает. */
  #plotted(data: Envelope<StudyResult>): Plotted | null {
    if (this.#drawn?.data !== data) this.#drawn = { data, plot: plotted(data) };
    return this.#drawn.plot;
  }

  /** Ответ текущей устарел — пометка и у её кривых. Та же картина — тот же объект. */
  #fade(model: PlotModel | undefined): PlotModel | undefined {
    if (!model || !this.outdated) return model;
    if (this.#faded?.from !== model) {
      const curves = model.curves.map((curve) => (curve.series === CURRENT ? { ...curve, stale: true } : curve));
      this.#faded = { from: model, to: { ...model, curves } };
    }
    return this.#faded.to;
  }

  refresh(): void {
    this.model.set(this.#build());
  }

  /** Есть что прерывать: счёт вида или его снимков. */
  get busy(): boolean {
    return this.runner.running !== null || (this.compares && this.#pins.busy);
  }

  /** Семейство ещё строится: сколько готово. */
  get #family(): { done: number; total: number } | null {
    if (!this.compares) return null;
    const own = this.#questions.filter(({ pin, refused }) => pin.group && !refused);
    const left = own.filter(({ pin }) => this.#pins.pending(pin.id)).length;
    return left > 0 && this.#pins.active ? { done: own.length - left, total: own.length } : null;
  }

  get status(): TabStatus {
    const wanted = this.#wanted();
    const { runner } = this;
    const sliding = this.#snapshot.sliding !== null;
    if (!wanted) return 'empty';
    if ((runner.running && !sliding) || (this.#family && !sliding)) return 'computing';
    if (runner.failure?.key === wanted.key) return 'error';
    if (runner.answer?.key === wanted.key) return runner.answer.data.meta.complete ? 'ready' : 'partial';
    // Пока ползунок движется и вид за ним успевает, прежняя кривая устаревшей не
    // считается; вид, который ждёт отпускания, — устарел сразу (ADR-0003, 3.4)
    if (runner.answer) return this.outdated ? 'stale' : 'ready';
    return 'empty';
  }

  #build(): TabModel {
    const { core, session } = this.#owner;
    const words = this.#owner.words();
    const { view, runner, plot } = this;
    const { params, settings } = this.#snapshot;
    const status = this.status;
    const study = view.study(params, this.#snapshot.variant);
    const refused = isProblem(study) ? study : status === 'error' ? runner.failure?.problem : undefined;
    const demand = this.onDemand;
    const data = runner.answer?.data;

    plot.setOptions({
      marginArc: params.marginArc,
      indicatorMarks: settings.indicatorMarks,
      moving: this.#snapshot.sliding !== null,
    });
    plot.show(data && view.show === 'plot' ? this.#plotted(data) : null, this.#heldPlots());
    plot.select(this.#selected);
    const drawing = view.show === 'plot' ? this.#fade(plot.model()) : undefined;
    const now = this.#now();
    const titled = this.#titles(now);
    // Таблица, формулы и замечания — выбранной серии, как и показатели
    const { chosen } = this;
    const series = this.#series(status, refused, titled);
    const progress = this.#family ?? runner.progress;
    const subject = words.subject(chosen?.meta.subject ?? chosen?.meta.tables[0]?.preamble ?? []);
    const waiting = this.#waiting(words);
    const statusText = waiting
      ? waiting.text
      : status === 'empty'
        ? words.t(refused ? idle(refused) : demand ? 'state.emptyDemand' : 'state.empty')
        : words.t(`state.${status}`);
    return {
      id: this.spec.id,
      status,
      statusText,
      ...(waiting && { waiting }),
      ...(progress &&
        progress.total > 0 && { progress: { ...progress, text: words.t('state.progress', progress) } }),
      ...(refused && { problem: this.#owner.explain(refused, status === 'error' ? remedy(refused) : []) }),
      notes: [
        ...(subject ? [subject] : []),
        // Вид для этой схемы не строится: замечания прежнего ответа — не о ней
        ...(isProblem(study) && this.#selected === CURRENT ? [] : (chosen?.meta.notes ?? [])).map((note) => {
          const { title, text } = words.problem(note);
          return [title, text].filter(Boolean).join('. ');
        }),
        ...(drawing && plot.unnamed > 0 ? [words.t('state.unnamed', { count: plot.unnamed })] : []),
      ],
      ...(subject && { subject }),
      settings: view.settings.map((spec) =>
        settingField(words, core, spec, spec.read(params), (draft) => {
          // Черновик проверяет поле; сеанс получает хранимую запись
          const text = spec.rule ? storedText(core, draft, spec) : draft;
          if (text !== null) {
            void session.send({ t: 'params.set', patch: spec.write(text, session.snapshot.params) });
          }
        }),
      ),
      views: this.spec.views.map((v) => ({ id: v.id, label: words.t(v.label) })),
      activeView: this.#view,
      ...(drawing && { plot: drawing }),
      legend: this.#legend(drawing, now, titled, false),
      series,
      held: handHeld(this.#snapshot.pins),
      limit: PIN_LIMIT,
      families: this.#families(),
      whose: this.#whose(series, chosen),
      selected: this.#selected,
      summary: [...(COMPARED[this.#view] ?? [])],
      noCompare: this.compares ? '' : words.t('series.noCompare'),
      resumable: this.resumable,
      ...(chosen && view.show === 'table' && this.#table(chosen)),
      ...(chosen && view.show === 'formulas' && { formulas: this.#formulas(chosen) }),
      input: plot,
      actions: [
        ...(this.resumable ? (['calc.continue'] as const) : []),
        ...(this.best ? (['calc.acceptBest'] as const) : []),
      ],
      onDemand: demand,
      kept: this.kept,
    };
  }

  /** Легенда рисунка: цвета на бумаге нет, поэтому у годографа одна запись на серию. */
  get paperLegend(): LegendItem[] {
    const now = this.#now();
    return this.#legend(this.model.value.plot, now, this.#titles(now), true);
  }

  /**
   * Подписи кривых. Ветви годографа одного стиля — одна запись: при снимках стиль у
   * серии один и в окне, без них ветви там различает цвет. `mono` — цвета нет.
   */
  #legend(drawing: PlotModel | undefined, now: JobRequest, titled: ReturnType<typeof titles>, mono: boolean): LegendItem[] {
    const words = this.#owner.words();
    const { sources } = this.plot;
    const locus = LOCI.has(sources[0]?.diagram.kind ?? 'process');
    const join = locus && (mono || sources.length > 1);
    const joined = new Set<string>();
    const rows = (drawing?.curves ?? []).flatMap(({ series, style, caption: own, held, quiet, dots, mark }): LegendItem[] => {
      // Сотни вариантов перебора подписал бы только список длиннее окна
      if (quiet) return [];
      if (join && joined.has(series)) return [];
      joined.add(series);
      const caption = join ? words.rich('curve.branches') : own;
      const item = { style, held, ...(dots && { dots }), ...(mark && { mark }) };
      const pin = held ? this.#questions.find((one) => one.pin.id === series) : undefined;
      const answer = pin && this.#pins.answer(pin.pin.id)?.data;
      if (!pin || !answer) return [{ ...item, text: caption }];
      // Подпись кривой уже может называть значения букв
      const rest = this.#rest(pin.pin, pin.request, now, answer);
      const whole = this.#nameOf(pin.pin, pin.request, now, answer, titled);
      const text = richText(caption);
      const more = rest && whole.endsWith(rest) && text.includes(',') ? parseRich(`, ${rest}`) : parseRich(` — ${whole}`);
      return [{ ...item, text: text.includes(whole) ? caption : [...caption, ...more] }];
    });
    if (!locus || !mono) return rows;
    // Знаки, которыми отмечено остальное: в окне их называет таблица
    const signs = SIGNS.filter(([mark]) => drawing?.marks.some(({ kind, current }) => (current ? 'current' : kind) === mark));
    return rows.concat(
      signs.map(([mark, name]) => ({ style: styleOf(null), held: false, text: words.rich(name), dots: true, mark })),
    );
  }

  /** Имя серии для файла: то же, что в списке сравнения. */
  nameOf(series: string | undefined): string {
    return richText(this.model.value.series.find(({ id }) => id === (series ?? CURRENT))?.title ?? []);
  }

  /** Место для долгих занято: чего ждёт открытый вид. Кто его держит, говорит диспетчер. */
  #waiting(words: Words): TabModel['waiting'] | null {
    const by = this.runner.running?.waits ?? null;
    if (by === null) return null;
    if (by === 0) return { text: words.t('state.waitingWindow') };
    const job = this.#owner.jobOf(by);
    if (!job) return null;
    const name = words.t(job.tab === this ? job.view : job.tab.spec.label);
    return { text: words.t(job.pin ? 'state.waitingPin' : 'state.waiting', { name }), stop: job.stop };
  }

  /** Диаграммы снимков. Тот же состав — тот же массив: модель поля не строится заново. */
  #heldPlots(): Plotted[] {
    if (!this.compares) return this.#shown.length === 0 ? this.#shown : (this.#shown = []);
    const words = this.#owner.words();
    const next = this.#questions.flatMap(({ pin, key }) => {
      const fresh = this.#fresh({ pin, key });
      // Прежняя кривая — только пока считается новая: после отказа она была бы ответом
      const stale = !fresh && this.#pins.pending(pin.id);
      const data = fresh ?? (stale ? this.#pins.answer(pin.id)?.data : undefined);
      const source = data && plotted(data);
      if (!source || source.diagram.curves.length === 0) return [];
      const known = this.#shown.find((p) => p.series === pin.id && p.columns === source.columns && p.diagram === source.diagram && (p.stale ?? false) === stale);
      const tag = pin.group && { tag: tagOf(words, pin) };
      return [known ?? { ...source, series: pin.id, style: styleOf(pin), ...tag, ...(stale && { stale }) }];
    });
    const same = next.length === this.#shown.length && next.every((p, i) => p === this.#shown[i]);
    if (!same) this.#shown = next;
    return this.#shown;
  }

  /** Ответ серии, чьи таблица, формулы и замечания показаны; `undefined` — его ещё нет. */
  get chosen(): Envelope<StudyResult> | undefined {
    if (this.#selected === CURRENT || !this.compares) return this.runner.answer?.data;
    const held = this.#questions.find(({ pin }) => pin.id === this.#selected);
    return held && this.#fresh(held);
  }

  /** Сеанс глазами выбранной серии: из него берётся схема рисунка и таблицы. */
  get subject(): Snapshot {
    const pin = this.selectedPin;
    const { params } = this.#snapshot;
    return pin ? { ...this.#snapshot, variant: pin.variant, params: { ...params, ...pin.params } } : this.#snapshot;
  }

  /** Снимок, чьи данные показаны; у вида без сравнения — всегда текущий вариант. */
  get selectedPin(): Pin | undefined {
    if (!this.compares) return undefined;
    return this.#snapshot.pins.find((pin) => pin.id === this.#selected);
  }

  /** Чьи данные перед глазами. Перебор по A говорит только о значениях, которых не меняет. */
  #whose(series: readonly SeriesModel[], data: Envelope<StudyResult> | undefined): Rich {
    const words = this.#owner.words();
    const own = this.compares ? series.find((s) => s.id === this.#selected) : undefined;
    const known = parseRich(words.subject(data?.meta.subject ?? []));
    const letters = own && (own.current ? usedValues(words, this.#snapshot.variant).length > 0 : true) ? own.title : known;
    // Имя без букв и отличий — «Снимок 1», а не «Снимок · снимок 1»
    const pin = this.selectedPin;
    if (own && pin && !pin.group && richText(own.title) === richText(nameOf(words, pin))) {
      return words.rich('series.numbered', { n: numberOf(pin) });
    }
    const name = words.rich(own?.group ? 'series.family' : own && !own.current ? 'series.held' : 'series.current');
    return letters.length > 0 ? [...name, { text: ' · ', style: 'normal' }, ...letters] : name;
  }

  /** Заголовки семейств. */
  #families(): FamilyModel[] {
    const words = this.#owner.words();
    const { pins, variant } = this.#snapshot;
    const ids = [...new Set(pins.flatMap((pin) => (pin.group ? [pin.group.id] : [])))];
    return ids.flatMap((id) => {
      const own = pins.filter((pin) => pin.group?.id === id);
      const [first] = own;
      if (!first?.group) return [];
      const { range, last } = first.group;
      // Последняя кривая — текущая, пока её не изменили
      const ends = { ...first.variant, letters: { ...first.variant.letters, A: last } };
      const params = pinParams(this.#snapshot.params);
      const current =
        pinKey({ variant: ends, params: first.params, resume: null }) === pinKey({ variant, params, resume: null });
      const values = [...own.map((pin) => pin.variant.letters.A || '0'), ...(current ? [last || '0'] : [])];
      const [from = '', to = ''] = [values[0], values.at(-1)].map((text) => words.stored(text ?? ''));
      const asked = this.compares ? this.#questions.filter(({ pin }) => pin.group?.id === id) : [];
      return [
        {
          id,
          title: words.rich('series.familyTitle', { from, to, n: values.length }),
          range: { from: words.stored(range.from), to: words.stored(range.to), step: words.stored(range.step) },
          curves: values.length,
          current,
          ready: asked.filter((held) => this.#fresh(held)).length,
          total: own.length,
          style: styleOf(first),
          remove: () => this.#owner.send({ t: 'pins.remove', id: first.id }),
        },
      ];
    });
  }

  /** Строки сравнения. */
  #series(status: TabStatus, refused: Problem | undefined, named: ReturnType<typeof titles>): SeriesModel[] {
    const { stability, explain, send } = this.#owner;
    const { params } = this.#snapshot;
    const { compares } = this;
    const { answer } = this.runner;
    // Ответ текущей — нынешний: только тогда под ней может лежать снимок
    const settled = answer !== null && answer.key === this.#wanted()?.key;
    const current: SeriesModel = {
      id: CURRENT,
      current: true,
      style: styleOf(null),
      title: named.current,
      differences: [],
      same: true,
      stale: this.outdated,
      stability: stability(CURRENT),
      pending: status === 'computing' && this.runner.running !== null,
      ...(refused && { problem: explain(refused) }),
    };
    const rows = this.#questions.map(({ pin, key, refused: unfit }, i): SeriesModel => {
      const { title, differences: list } = named.pins[i] as Titled;
      const failure = compares ? (unfit ?? this.#pins.failure(pin.id)) : null;
      const halted = compares && this.#pins.halted(pin.id);
      const reason = failure ?? (halted ? HALTED : null);
      // Место причины — на схеме снимка, а не на той, что сейчас в окне
      const problem = reason && { ...explain(reason, unfit ? [] : ['calc.recalc']) };
      if (problem) delete problem.goTo;
      return {
        id: pin.id,
        current: false,
        style: styleOf(pin),
        title,
        differences: list,
        same: list.length === 0 && settled && this.#fresh({ pin, key }) !== undefined,
        stale: compares && this.#pins.answer(pin.id) !== null && !this.#fresh({ pin, key }),
        stability: stability(pin.id),
        pending: compares && !unfit && this.#pins.pending(pin.id),
        ...(problem && { problem }),
        ...(pin.group && { group: pin.group.id }),
        remove: () => send({ t: 'pins.remove', id: pin.id }),
        ...(!params.locked && { restore: () => send({ t: 'pins.restore', id: pin.id, resume: this.#owner.shifted }) }),
        ...(pin.group && { hold: () => send({ t: 'pins.copy', id: pin.id }) }),
      };
    });
    return [current, ...rows];
  }

  #table(data: Envelope<StudyResult>): { table: TableModel } | null {
    const [table] = data.meta.tables;
    if (!table) return null;
    if (table.kind === 'roots') return { table: this.#rootTable(data.meta.tables) };
    const words = this.#owner.words();
    const { session } = this.#owner;
    const { letters } = this.#snapshot.variant;
    const numbers = words.numbers([
      ...table.columns.flatMap((c) => c.value ?? []),
      ...table.rows.flatMap((r) => r.cells.flatMap((c) => (c.t === 'value' ? [c.value] : []))),
    ]);
    const next = () => numbers.shift() ?? '';
    const isCurrent = (subject: readonly Subject[]) =>
      subject.length > 0 && subject.every((s) => letters[s.letter] === s.text);
    const accept = (subject: readonly Subject[]) => () => {
      const values = subject.map(({ letter, text }) => ({ letter, text }));
      void session.send({ t: 'letters.accept', values });
    };
    // У сетки A × B значение A — в столбце, B — в строке: принимается клетка
    const byCell = table.columns.some((c) => (c.subject ?? []).length > 0);
    const columns = table.columns.map((c, i) => {
      const unit = words.unit(c.unit).trim();
      const name = [...words.quantity(c.quantity), ...parseRich(unit && `, ${unit}`)];
      return {
        label: c.value ? [...name, ...parseRich(` = ${next()}`)] : name,
        align: i === 0 ? ('left' as const) : ('right' as const),
      };
    });
    const rows = table.rows.map((row) => {
      const { subject = [] } = row;
      return {
        cells: row.cells.map((cell, i) => {
          const own = [...(table.columns[i]?.subject ?? []), ...subject];
          const chosen = byCell && own.length > subject.length;
          return {
            ...this.#cell(cell, next),
            ...(chosen && { accept: accept(own), current: isCurrent(own) }),
          };
        }),
        current: !byCell && isCurrent(subject),
        ...(!byCell && subject.length > 0 && { accept: accept(subject) }),
      };
    });
    return { table: { columns, rows } };
  }

  /**
   * Таблица корней: две половины одна под другой, знаменатель и числитель
   * (FR-ROO-010). Подсказка клетки — число со всеми цифрами (FR-ROO-012).
   */
  #rootTable(tables: Table[]): TableModel {
    const words = this.#owner.words();
    const values = tables.flatMap((t) => t.rows.flatMap((r) => r.cells.flatMap((c) => (c.t === 'value' ? [c.value] : []))));
    const texts = words.numbers(values);
    const full = words.numbers(values.map((v) => ({ ...v, format: { kind: 'shortest' as const } })));
    const rows = tables.flatMap((table) => [
      {
        cells: table.columns.map((_, i) => ({
          text: i === 0 ? words.t(table.kind === 'roots' ? 'table.den' : 'table.num') : '',
        })),
        current: false,
      },
      ...table.rows.map((row) => ({
        cells: row.cells.map((cell) => {
          const exact = cell.t === 'value' ? (full.shift() ?? '') : '';
          const own = this.#cell(cell, () => texts.shift() ?? '');
          if (exact === '' || exact === own.text) return own;
          const hint = [own.hint, words.t('table.exact', { value: exact })].filter(Boolean).join('. ');
          return { ...own, hint };
        }),
        current: false,
      })),
    ]);
    const columns = (tables[0]?.columns ?? []).map((c, i) => ({
      label: words.quantity(c.quantity),
      align: i === 0 ? ('left' as const) : ('right' as const),
    }));
    return { columns, rows };
  }

  /** Клетка: `next` отдаёт готовую строку следующего числа. */
  #cell(cell: Cell, next: () => string): TableModel['rows'][number]['cells'][number] {
    const words = this.#owner.words();
    const why = (reason: Parameters<Words['problem']>[0]) => {
      const { title, text } = words.problem(reason);
      return [title, text].filter(Boolean).join('. ');
    };
    if (cell.t === 'blank') return { text: '' };
    if (cell.t === 'empty') return { text: '—', hint: why(cell.reason) };
    if (cell.t === 'code') {
      const { code, reason } = cell;
      const hint = reason ? why(reason) : HINTED.has(code) ? words.t(`table.${code as HintedCode}Hint`) : '';
      return { text: words.t(`table.${code}`), code, ...(hint && { hint }) };
    }
    const { code, near } = cell;
    const star = near === 'exact' || near === 'noise';
    const hint =
      code === 'border' || code === 'best' || code === 'doubtful'
        ? words.t(`table.${code}Hint`)
        : star
          ? words.t('table.nearHint')
          : near === 'unresolved'
            ? words.t('table.unresolvedHint')
            : '';
    // У двузначного числа звёздочке места нет: признак остаётся в подсказке (М-D-010)
    const tail = code === 'doubtful' ? '\u00a0?' : star && cell.value.n < 10 ? '*' : '';
    const text = `${next()}${tail}`;
    return {
      text,
      ...(code && { code }),
      ...(hint && { hint }),
      ...(star && { near: 'near' as const }),
      ...(near === 'unresolved' && { near: 'unknown' as const }),
    };
  }

  #formulas(data: Envelope<StudyResult>) {
    const { core } = this.#owner;
    const words = this.#owner.words();
    return data.meta.formulas.map(({ id, node }) => {
      const write = (style: 'latex' | 'text') => {
        const answer = core.ask({ kind: 'formulaText', node, style, lang: words.lang });
        return answer.ok ? answer.reply.text : '';
      };
      return { name: words.rich(`formula.${id}`), latex: write('latex'), text: write('text') };
    });
  }
}

const HALTED: Problem = { reason: 'interrupted', args: {}, severity: 'info' };

/** При каких буквах посчитаны кривые ответа. */
const subjectOf = ({ meta }: Envelope<StudyResult>): readonly Subject[] =>
  meta.diagrams[0]?.curves.find((c) => c.subject.length > 0)?.subject ?? (meta.diagrams.length > 0 ? [] : (meta.subject ?? []));

/** Считать нечего: нет букв для перебора или схема исследованию не подходит. */
const idle = ({ msg }: Problem): Key =>
  msg === 'MSG-006' || msg === 'MSG-036' ? 'state.noLetters' : 'state.unsuitable';

/** Знаки клеток, у которых есть пояснение. */
type HintedCode = 'border' | 'degenerate' | 'best' | 'doubtful' | 'byFormula' | 'byLaw' | 'cycleAbsent';
const HINTED: ReadonlySet<CellCode> = new Set<HintedCode>([
  'border',
  'degenerate',
  'best',
  'doubtful',
  'byFormula',
  'byLaw',
  'cycleAbsent',
]);

function storedText(core: SyncCore, draft: string, spec: ViewSpec['settings'][number]): string | null {
  if (!spec.rule) return draft;
  const answer = core.ask({ kind: 'checkField', draft: draft.replace('\u2212', '-'), rule: spec.rule });
  return answer.ok ? answer.reply.value.stored : null;
}
