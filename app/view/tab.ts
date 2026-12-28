import type {
  Cell,
  CellCode,
  Clock,
  CoreClient,
  Envelope,
  JobRequest,
  Letter,
  Priority,
  Problem,
  ProcessPath,
  StudyResult,
  Subject,
  SyncCore,
  Table,
} from '../contract';
import { envelope } from '../contract';
import type { Key, Rich } from '../i18n';
import { parseRich, richText } from '../i18n';
import type { Plotted } from '../plot';
import { PlotController, plotted } from '../plot';
import type { SessionClient, Snapshot } from '../session';
import { systemOf } from '../session';
import type { CommandId } from './command-ids';
import { differences } from './pins';
import { settingField } from './fields';
import type { ProblemModel, TabModel, TabStatus, TableModel } from './models';
import { Runner } from './runner';
import { Store } from './store';
import type { TabSpec, ViewId, ViewSpec } from './studies';
import { isProblem } from './studies';
import type { Words } from './words';

/** Закреплённые кривые вида. */
interface Pin extends Plotted {
  data: Envelope<StudyResult>;
  /** По какому запросу посчитаны: чем они отличаются от нынешних, видно из него. */
  request: JobRequest;
  /** Номер закрепления: подпись, когда других отличий нет. */
  n: number;
}

/** Закрепление с подписью: она зависит и от нынешней схемы. */
export interface Named extends Pin {
  caption: Rich;
  /** Подпись без букв: то, чего подпись самой кривой не скажет. */
  rest: string;
}

const NO_PINS: Pin[] = [];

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

/** Процесс, каким его задают схема и параметры: полоса на кривую не влияет. */
function processOf({ system, calc, study }: JobRequest): string | null {
  if (study.kind !== 'process') return null;
  const { from, to, second } = study;
  return JSON.stringify([system, calc, from, to, second]);
}

/** Семейство, которое считается: по задаче на кривую, кроме последней. */
interface Family {
  /** Схема и параметры счёта, для которых его начали. */
  base: string;
  total: number;
  left: number;
  results: ({ data: Envelope<StudyResult>; request: JobRequest } | null)[];
}

export interface TabOwner {
  readonly core: SyncCore;
  readonly client: CoreClient;
  readonly clock: Clock;
  readonly session: SessionClient;
  /** Без автопересчёта, даже при первом показе. */
  readonly careful: boolean;
  words(): Words;
  /** Кривая семейства не построена: `at` — при каком значении. */
  refused(at: string, problem: Problem): void;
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

/** Закрепление, которому принадлежит закреплённая кривая с номером `index`. */
function pinOf(pins: readonly Named[], index: number): Named | null {
  let rest = index;
  for (const pin of pins) {
    if (rest < pin.diagram.curves.length) return pin;
    rest -= pin.diagram.curves.length;
  }
  return null;
}

/** Вкладка: виды, их задачи, диаграммы и закрепления. */
export class Tab {
  readonly spec: TabSpec;
  readonly model: Store<TabModel>;
  readonly #owner: TabOwner;
  readonly #runners = new Map<string, Runner>();
  readonly #plots = new Map<string, PlotController>();
  readonly #pins = new Map<string, Pin[]>();
  readonly #families = new Map<string, Family>();
  #drawn: { data: Envelope<StudyResult>; plot: Plotted | null } | null = null;
  readonly #resumes = new Map<string, Resume>();
  /** Закрепления, которые сейчас пересчитываются на другую полосу. */
  readonly #bands = new Map<string, string>();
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
      plot = new PlotController(this.#owner.core, this.#owner.words().plot, () => this.refresh());
      this.#plots.set(place, plot);
    }
    return plot;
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

  /** На экране — ответ не на нынешний запрос: его числа недействительны (FR-QLT-007). */
  get outdated(): boolean {
    const { answer, behind, brief, running } = this.runner;
    const key = this.#wanted()?.key;
    if (!answer || answer.key === key) return false;
    if (this.#snapshot.sliding !== null) return behind;
    // Быстрый счёт сменит числа раньше, чем пометку успеют прочесть
    return !(brief && running?.key === key);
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
    return { key: JSON.stringify(request.meta), request };
  }

  /** Ответ на экране — по нынешнему запросу, и счёт не идёт. */
  get #settled(): StudyResult | null {
    const { answer, running, failure } = this.runner;
    const key = this.#wanted()?.key;
    if (!answer || running || answer.key !== key || failure?.key === key) return null;
    return answer.data.meta;
  }

  /** Есть что продолжить: процесс — всегда, перебор — если его прервали. */
  get resumable(): boolean {
    const answer = this.#settled;
    if (!answer) return false;
    return answer.path !== undefined || (this.view.place === 'minimum' && !answer.complete);
  }

  /** Буквы лучшего варианта: по первому критерию, I₁. */
  get best(): { letter: Letter; text: string }[] | null {
    const table = this.view.place === 'minimum' ? this.#settled?.tables[0] : undefined;
    const subject = table?.rows[0]?.subject ?? [];
    return subject.length > 0 ? subject.map(({ letter, text }) => ({ letter, text })) : null;
  }

  /** «Продолжить»: досчитать прерванное окно или сдвинуть готовое (FR-PRC-006). */
  resume(): void {
    if (!this.resumable) return;
    const path = this.#settled?.path;
    const wanted = this.#wanted();
    const base = wanted && processOf(wanted.request.meta);
    // Перебор ядро помнит само: тот же запрос досчитывает остаток
    if (path && base) this.#resumes.set(this.view.place, { base, path });
    this.sync(this.#snapshot, 'active', true);
    this.#owner.changed();
  }

  /** «Повторить»: посчитать заново, процесс — с начала. */
  repeat(snapshot: Snapshot): void {
    this.#resumes.delete(this.view.place);
    this.sync(snapshot, 'active', true);
  }

  /**
   * Новый снимок или показ вкладки: посчитать то, что видно. Долгое и при
   * выключенном автопересчёте — только `force` (F9) и первый показ.
   */
  sync(snapshot: Snapshot, priority: Priority | null, force = false): void {
    this.#snapshot = snapshot;
    this.#dropFamily();
    this.#dropResume();
    if (priority !== null) this.#reband();
    if (priority !== null || force) {
      const wanted = this.#wanted();
      const { runner, view } = this;
      const same = wanted !== null && runner.answer?.data.meta.complete === true && sameSearch(runner.answer.key, wanted.request.meta);
      const demand = !same && (view.demand?.(snapshot.params) ?? false);
      const manual =
        demand ||
        this.#owner.careful || (!snapshot.settings.autoRecalc && runner.answer !== null);
      if (wanted && (force || !manual)) {
        const sliding = snapshot.sliding !== null;
        const held = runner.answer && (JSON.parse(runner.answer.key) as JobRequest);
        const other = held !== null && shape(held) !== shape(wanted.request.meta);
        runner.want({ ...wanted, priority: priority ?? 'active', sliding, force, other, pace: view.pace ?? 0 });
      } else if (runner.running && (!wanted || runner.running.key !== wanted.key)) {
        // Модель изменилась, а новый счёт не нужен: прежний прерывается
        runner.stop();
      }
    }
    this.refresh();
  }

  /** Другой вариант: ответы, область и закрепления — от прежнего. */
  reset(): void {
    for (const runner of this.#runners.values()) runner.forget();
    // Поле остаётся тем же: размер компонент сообщает только при изменении
    for (const plot of this.#plots.values()) plot.reset();
    this.#pins.clear();
    this.#families.clear();
    this.#resumes.clear();
    this.#bands.clear();
  }

  /** Ядро перезапущено: см. `Runner.revive`. */
  revive(): void {
    for (const runner of this.#runners.values()) runner.revive();
    this.#bands.clear();
  }

  hold(): boolean {
    const { answer } = this.runner;
    return answer !== null && this.#pin(this.view.place, answer.data, JSON.parse(answer.key) as JobRequest);
  }

  #pin(place: string, data: Envelope<StudyResult>, request: JobRequest): boolean {
    const source = plotted(data);
    if (!source || source.diagram.curves.length === 0) return false;
    const pins = this.#pins.get(place) ?? [];
    this.#pins.set(place, [...pins, { ...source, data, request, n: pins.length + 1 }]);
    return true;
  }

  /** Схема и параметры счёта, кроме буквы A: её меняет само семейство. */
  #base(): string {
    const { system, calc } = jobRequest(this.#snapshot, { kind: 'summary' }).meta;
    return JSON.stringify({ system: { ...system, letters: { ...system.letters, A: null } }, calc });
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

  /** Закрепления, у которых tр и N — ещё по прежней полосе. */
  #offBand(): Pin[] {
    const { band } = this.#snapshot.params;
    return this.pins.filter(({ request: { study } }) => study.kind === 'process' && study.band !== band);
  }

  /** Числа закреплений ещё по прежней полосе. */
  get banding(): boolean {
    return this.#offBand().length > 0;
  }

  /**
   * Сменили полосу — tр и N закреплённых кривых тоже по ней (FR-QLT-002). Считает
   * ядро, поэтому точный предел остаётся точным, а кривая — той же.
   */
  #reband(): void {
    const { band } = this.#snapshot.params;
    const { place } = this.view;
    for (const pin of this.#offBand()) {
      const { study } = pin.request;
      const part = `band-${pin.n}`;
      if (study.kind !== 'process' || this.#bands.get(`${place} ${part}`) === band) continue;
      this.#bands.set(`${place} ${part}`, band);
      const meta: JobRequest = { ...pin.request, study: { ...study, band } };
      this.#owner.client.start({
        place,
        part,
        priority: 'visible',
        replace: 'cancel',
        request: envelope(meta),
        on: (event) => {
          // Отказ не повторяется сам: до другой полосы или перезапуска числа закрепления
          // остаются под пометкой
          if (event.t !== 'done') return;
          if (this.#bands.get(`${place} ${part}`) === band) this.#bands.delete(`${place} ${part}`);
          const source = plotted(event.result);
          const all = this.#pins.get(place) ?? [];
          // Закрепление могли уже снять: тогда заменять нечего
          if (source) {
            const fresh = { ...pin, ...source, data: event.result, request: meta };
            this.#pins.set(place, all.map((p) => (p === pin ? fresh : p)));
          }
          this.#owner.changed();
        },
      });
    }
  }

  /** Схему изменили, пока семейство считалось: половина кривых была бы от прежней. */
  #dropFamily(): void {
    for (const [place, family] of this.#families) {
      if (family.base === this.#base()) continue;
      this.#families.delete(place);
      this.#owner.client.stopParts(place);
      this.#owner.refused(this.#owner.words().t('pin.family'), { reason: 'interrupted', args: {}, severity: 'info' });
    }
  }

  /**
   * Семейство по A (М-H-019): кривые всех значений, кроме последнего,
   * закрепляются по порядку, последнее становится буквой A схемы. Кривая,
   * которая не посчиталась, названа уведомлением.
   */
  family(texts: readonly string[]): void {
    const { place } = this.view;
    const last = texts.at(-1);
    if (last === undefined) return;
    const { client } = this.#owner;
    const held = texts.slice(0, -1);
    const base = this.#base();
    const family: Family = { base, total: held.length, left: held.length, results: held.map(() => null) };
    // Прежнее семейство могло быть длиннее: лишние его части никому не нужны
    this.#families.delete(place);
    client.stopParts(place);
    if (held.length > 0) this.#families.set(place, family);
    const { variant } = this.#snapshot;
    held.forEach((text, i) => {
      const own = { ...this.#snapshot, variant: { ...variant, letters: { ...variant.letters, A: text } } };
      const study = this.view.study(own.params, own.variant);
      const finish = (result: Family['results'][number]) => {
        // Новое семейство или другой вариант: прежнее уже никому не нужно
        if (this.#families.get(place) !== family) return;
        family.results[i] = result;
        family.left -= 1;
        if (family.left === 0) {
          this.#families.delete(place);
          for (const done of family.results) if (done) this.#pin(place, done.data, done.request);
        }
        this.#owner.changed();
      };
      if (isProblem(study)) {
        finish(null);
        return;
      }
      const request = jobRequest(own, study);
      client.start({
        place,
        part: `family-${i}`,
        priority: 'visible',
        replace: 'cancel',
        request,
        on: (event) => {
          if (event.t === 'done') finish({ data: event.result, request: request.meta });
          else if (event.t === 'cancelled') finish(null);
          else if (event.t === 'failed') {
            this.#owner.refused(`A = ${this.#owner.words().stored(text)}`, event.problem);
            finish(null);
          }
        },
      });
    });
    void this.#owner.session.send({ t: 'letters.set', letter: 'A', text: last });
    // Последнее значение может быть нынешним: снимок тогда не придёт
    this.#owner.changed();
  }

  clearHeld(): void {
    this.#pins.delete(this.view.place);
  }

  get pins(): Pin[] {
    return this.#pins.get(this.view.place) ?? NO_PINS;
  }

  /** Закрепления с подписями: буквы и всё, чем кривая отличается от нынешней. */
  get named(): Named[] {
    const words = this.#owner.words();
    return this.pins.map((pin) => {
      // С «Продолжить»: сдвинутое окно — тоже другое
      const now = this.#wanted()?.request.meta ?? jobRequest(this.#snapshot, pin.request.study).meta;
      const subject = pin.diagram.curves.find((c) => c.subject.length > 0)?.subject ?? [];
      const rest = differences(words, pin.request, now, pin.n, pin.diagram.home.x).join(', ');
      const text = [words.subject(subject), rest].filter(Boolean).join(', ');
      return { ...pin, rest, caption: parseRich(text || words.t('curve.variant', { n: pin.n })) };
    });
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

  refresh(): void {
    this.model.set(this.#build());
  }

  /** Есть что прерывать: счёт вида или его семейства. */
  get busy(): boolean {
    return this.runner.running !== null || this.#families.has(this.view.place);
  }

  get status(): TabStatus {
    const wanted = this.#wanted();
    const { runner } = this;
    const sliding = this.#snapshot.sliding !== null;
    if (!wanted) return 'empty';
    if ((runner.running && !sliding) || this.#families.has(this.view.place)) return 'computing';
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
    const demand = view.demand?.(params) ?? false;
    const data = runner.answer?.data;

    plot.setOptions({
      marginArc: params.marginArc,
      indicatorMarks: settings.indicatorMarks,
      moving: this.#snapshot.sliding !== null,
    });
    plot.show(data && view.show === 'plot' ? this.#plotted(data) : null, this.pins);
    const drawing = view.show === 'plot' ? plot.model() : undefined;
    const pins = drawing ? this.named : [];
    const own = runner.answer?.data.meta.diagrams[0]?.curves.length ?? 0;
    const family = this.#families.get(view.place);
    const progress = family ? { done: family.total - family.left, total: family.total } : runner.progress;
    const subject = words.subject(data?.meta.subject ?? data?.meta.tables[0]?.preamble ?? []);
    const statusText =
      status === 'empty'
        ? words.t(refused ? idle(refused) : demand ? 'state.emptyDemand' : 'state.empty')
        : words.t(`state.${status}`);
    return {
      id: this.spec.id,
      status,
      statusText,
      ...(progress &&
        progress.total > 0 && { progress: { ...progress, text: words.t('state.progress', progress) } }),
      ...(refused && { problem: this.#owner.explain(refused, status === 'error' ? remedy(refused) : []) }),
      notes: [
        ...(subject ? [subject] : []),
        // Вид для этой схемы не строится: замечания прежнего ответа — не о ней
        ...(isProblem(study) ? [] : (data?.meta.notes ?? [])).map((note) => {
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
      legend: (drawing?.curves ?? []).flatMap(({ style, caption, held, quiet }, i) => {
        // Сотни вариантов перебора подписал бы только список длиннее окна
        if (quiet) return [];
        const pin = held ? pinOf(pins, i - own) : null;
        // Подпись кривой уже может называть значения букв
        const text = richText(caption);
        const same = !pin || text.includes(richText(pin.caption));
        const more = pin?.rest && text.includes(',') ? [...parseRich(`, ${pin.rest}`)] : null;
        return {
          style,
          held,
          text: same ? caption : [...caption, ...(more ?? [...parseRich(' — '), ...pin.caption])],
        };
      }),
      ...(data && view.show === 'table' && this.#table(data)),
      ...(data && view.show === 'formulas' && { formulas: this.#formulas(data) }),
      input: plot,
      actions: [
        ...(this.resumable ? (['calc.continue'] as const) : []),
        ...(this.best ? (['calc.acceptBest'] as const) : []),
      ],
      onDemand: demand,
      kept: this.kept,
    };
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
