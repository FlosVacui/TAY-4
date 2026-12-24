import type {
  Cell,
  Clock,
  CoreClient,
  Envelope,
  JobRequest,
  Priority,
  Problem,
  StudyResult,
  Subject,
  SyncCore,
  Table,
} from '../contract';
import { envelope } from '../contract';
import type { Rich } from '../i18n';
import { parseRich, richText } from '../i18n';
import type { Plotted } from '../plot';
import { PlotController, plotted } from '../plot';
import type { SessionClient, Snapshot } from '../session';
import { systemOf } from '../session';
import type { CommandId } from './command-ids';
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
  caption: Rich;
}

const NO_PINS: Pin[] = [];

/** Семейство, которое считается: по задаче на кривую, кроме последней. */
interface Family {
  total: number;
  left: number;
  results: (Envelope<StudyResult> | null)[];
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

/** Вкладка: виды, их задачи, диаграммы и закрепления. */
export class Tab {
  readonly spec: TabSpec;
  readonly model: Store<TabModel>;
  readonly #owner: TabOwner;
  readonly #runners = new Map<string, Runner>();
  readonly #plots = new Map<string, PlotController>();
  readonly #pins = new Map<string, Pin[]>();
  readonly #families = new Map<string, Family>();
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
    const study = this.view.study(this.#snapshot.params, this.#snapshot.variant);
    if (isProblem(study)) return null;
    const request = jobRequest(this.#snapshot, study);
    return { key: JSON.stringify(request.meta), request };
  }

  /**
   * Новый снимок или показ вкладки: посчитать то, что видно. Долгое и при
   * выключенном автопересчёте — только `force` (F9) и первый показ.
   */
  sync(snapshot: Snapshot, priority: Priority | null, force = false): void {
    this.#snapshot = snapshot;
    if (priority !== null || force) {
      const wanted = this.#wanted();
      const { runner, view } = this;
      const demand = view.demand?.(snapshot.params) ?? false;
      const manual =
        demand ||
        this.#owner.careful || (!snapshot.settings.autoRecalc && runner.answer !== null);
      if (wanted && (force || !manual)) {
        const sliding = snapshot.sliding !== null;
        runner.want({ ...wanted, priority: priority ?? 'active', sliding, force });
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
  }

  /** Ядро перезапущено: см. `Runner.revive`. */
  revive(): void {
    for (const runner of this.#runners.values()) runner.revive();
  }

  hold(): boolean {
    const { answer } = this.runner;
    return answer !== null && this.#pin(this.view.place, answer.data);
  }

  #pin(place: string, data: Envelope<StudyResult>): boolean {
    const source = plotted(data);
    if (!source || source.diagram.curves.length === 0) return false;
    const words = this.#owner.words();
    const pins = this.#pins.get(place) ?? [];
    const subject = source.diagram.curves.find((c) => c.subject.length > 0)?.subject ?? [];
    const caption = parseRich(words.subject(subject) || words.t('curve.variant', { n: pins.length + 1 }));
    this.#pins.set(place, [...pins, { ...source, data, caption }]);
    return true;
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
    const family: Family = { total: held.length, left: held.length, results: held.map(() => null) };
    // Прежнее семейство могло быть длиннее: лишние его части никому не нужны
    this.#families.delete(place);
    client.stopParts(place);
    if (held.length > 0) this.#families.set(place, family);
    const { variant } = this.#snapshot;
    held.forEach((text, i) => {
      const own = { ...this.#snapshot, variant: { ...variant, letters: { ...variant.letters, A: text } } };
      const study = this.view.study(own.params, own.variant);
      const finish = (result: Envelope<StudyResult> | null) => {
        // Новое семейство или другой вариант: прежнее уже никому не нужно
        if (this.#families.get(place) !== family) return;
        family.results[i] = result;
        family.left -= 1;
        if (family.left === 0) {
          this.#families.delete(place);
          for (const data of family.results) if (data) this.#pin(place, data);
        }
        this.#owner.changed();
      };
      if (isProblem(study)) {
        finish(null);
        return;
      }
      client.start({
        place,
        part: `family-${i}`,
        priority: 'visible',
        replace: 'cancel',
        request: jobRequest(own, study),
        on: (event) => {
          if (event.t === 'done') finish(event.result);
          else if (event.t === 'cancelled') finish(null);
          else if (event.t === 'failed') {
            this.#owner.refused(`A = ${this.#owner.words().stored(text)}`, event.problem);
            finish(null);
          }
        },
      });
    });
    void this.#owner.session.send({ t: 'letters.set', letter: 'A', text: last });
  }

  clearHeld(): void {
    this.#pins.delete(this.view.place);
  }

  get pins(): Pin[] {
    return this.#pins.get(this.view.place) ?? NO_PINS;
  }

  /** Перечитать слова и подписи: сменился язык. */
  relabel(): void {
    for (const plot of this.#plots.values()) plot.setTexts(this.#owner.words().plot);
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
    // Пока ползунок движется, прежняя кривая устаревшей не считается
    if (runner.answer) return sliding ? 'ready' : 'stale';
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

    plot.setOptions({ marginArc: params.marginArc, indicatorMarks: settings.indicatorMarks });
    plot.show(data && view.show === 'plot' ? plotted(data) : null, this.pins);
    const drawing = view.show === 'plot' ? plot.model() : undefined;
    const family = this.#families.get(view.place);
    const progress = family ? { done: family.total - family.left, total: family.total } : runner.progress;
    const subject = words.subject(data?.meta.subject ?? data?.meta.tables[0]?.preamble ?? []);
    const statusText =
      status === 'empty'
        ? words.t(refused ? 'state.noLetters' : demand ? 'state.emptyDemand' : 'state.empty')
        : words.t(`state.${status}`);
    return {
      id: this.spec.id,
      status,
      statusText,
      ...(progress &&
        progress.total > 0 && { progress: { ...progress, text: words.t('state.progress', progress) } }),
      ...(refused && { problem: this.#owner.explain(refused, status === 'error' ? ['calc.recalc'] : []) }),
      notes: [
        ...(subject ? [subject] : []),
        ...(data?.meta.notes ?? []).map((note) => {
          const { title, text } = words.problem(note);
          return [title, text].filter(Boolean).join('. ');
        }),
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
      legend: (drawing?.curves ?? []).map(({ style, caption, held }, i) => {
        const pin = held ? this.#pinOf(i) : null;
        // Подпись кривой уже может называть значения букв
        const named = !pin || richText(caption).includes(richText(pin.caption));
        return { style, held, text: named ? caption : [...caption, ...parseRich(' — '), ...pin.caption] };
      }),
      ...(data && view.show === 'table' && this.#table(data)),
      ...(data && view.show === 'formulas' && { formulas: this.#formulas(data) }),
      input: plot,
      onDemand: demand,
      kept: this.kept,
    };
  }

  /** Закрепление, которому принадлежит кривая с номером `index`. */
  #pinOf(index: number): Pin | null {
    let rest = index - (this.runner.answer?.data.meta.diagrams[0]?.curves.length ?? 0);
    for (const pin of this.pins) {
      if (rest < pin.diagram.curves.length) return pin;
      rest -= pin.diagram.curves.length;
    }
    return null;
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
      const known = code === 'border' || code === 'degenerate' || code === 'best' || code === 'doubtful';
      const hint = reason ? why(reason) : known ? words.t(`table.${code}Hint`) : '';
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

function storedText(core: SyncCore, draft: string, spec: ViewSpec['settings'][number]): string | null {
  if (!spec.rule) return draft;
  const answer = core.ask({ kind: 'checkField', draft: draft.replace('\u2212', '-'), rule: spec.rule });
  return answer.ok ? answer.reply.value.stored : null;
}
