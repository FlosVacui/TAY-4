import type { Chunk, Clock, ElementInput, Envelope, JobRequest, Problem, StepGrid, Study, StudyResult, SyncCore } from '../contract';
import { CONTRACT_HASH, envelope, problem } from '../contract';
import type { Engine, EngineEvent } from '../core-host';
import type { SampleAnswer, Scenario } from './samples';

/** Как ведёт себя подставное ядро. */
export interface Behaviour {
  /** Сколько «считает» обычная задача, мс. */
  delay: number;
  /** Отдавать ответ кусками, как долгий счёт: столько частей. */
  parts: number;
  /** Остановиться после стольких частей и ждать отмены: состояние «идёт счёт». */
  pauseAt: number | null;
  /** Отвечать этим отказом на всё, кроме сводки. */
  failure: Problem | null;
  /** Не отвечать и не слушать отмену: зависшее ядро. */
  deaf: boolean;
}

export const NORMAL: Behaviour = { delay: 30, parts: 0, pauseAt: null, failure: null, deaf: false };

const notReady = problem('MSG-034', 'notReady');

const ALIEN = 1e6;

/** Сетка по полям: их порядок у образца и у сеанса разный. */
const gridOf = (grid: unknown): string => {
  const { from = '', to = '', step = '' } = (grid ?? {}) as Partial<StepGrid>;
  return [from, to, step].join();
};

/** Узлов в окне процесса: 20/S интервалов при S = 0,01. */
const WINDOW = 2001;

/** Какое по счёту окно процесса просят: прерванное досчитывают, готовое сдвигают. */
const windowOf = (study: Study): number =>
  study.kind === 'process' && study.resume ? study.resume.shifts + (study.resume.nodes >= WINDOW ? 1 : 0) : 0;

/** Насколько образец подходит запросу; `null` — не о том. */
function distance(scenario: Scenario, answer: SampleAnswer, request: JobRequest): number | null {
  const [mine, wanted] = [answer.study, request.study] as unknown as Record<string, unknown>[];
  if (!mine || !wanted || mine.kind !== wanted.kind) return null;
  // Другая точка размыкания или ось — другой ответ, подменять его нельзя
  for (const field of ['open', 'of', 'log', 'popov']) if (mine[field] !== wanted[field]) return null;
  // Отметки частот — только тому, кто их просил; без них ответ есть всегда
  if (mine.marks && !wanted.marks) return null;
  let far = wanted.marks && !mine.marks ? ALIEN : 0;
  if ((mine.second ?? null) !== (wanted.second ?? null)) far += ALIEN;
  if ((mine.show ?? null) !== (wanted.show ?? null)) far += 1;
  if ((mine.band ?? null) !== (wanted.band ?? null)) far += 1;
  // Другое окно процесса — другой ответ: «Продолжить» без образца честно не готово
  if (windowOf(request.study) !== (answer.result?.meta.path?.shifts ?? 0)) return null;
  // Годограф на другой сетке A — другой рисунок: сетку сверяют прежде буквы
  if (gridOf(mine.a) !== gridOf(wanted.a)) far += 1000;
  // Другое звено важнее другой буквы
  for (const element of request.system.elements) {
    const same = (e: ElementInput) => e.position === element.position;
    const own = answer.elements.find(same) ?? scenario.system.elements.find(same);
    if (JSON.stringify(own?.params) !== JSON.stringify(element.params)) far += ALIEN;
  }
  return (['A', 'B'] as const).reduce((sum, letter) => {
    const [a, b] = [answer.letters[letter], request.system.letters[letter]];
    return sum + Math.abs(Number(a ?? 0) - Number(b ?? 0));
  }, far);
}

/** Ближайший образец сценария. */
export function pick(scenario: Scenario, request: JobRequest): SampleAnswer | null {
  let best: { answer: SampleAnswer; far: number } | null = null;
  for (const answer of scenario.answers) {
    const far = distance(scenario, answer, request);
    if (far !== null && (!best || far < best.far)) best = { answer, far };
  }
  return best?.answer ?? null;
}

/** Ответ без точек и строк: то, что ядро шлёт в `begin`. */
function frameOf({ meta }: Envelope<StudyResult>): Envelope<StudyResult> {
  const columns: Float64Array[] = [];
  const empty = () => columns.push(new Float64Array()) - 1;
  const diagrams = meta.diagrams.map((d) => ({
    ...d,
    marks: [],
    curves: d.curves.map((c) => ({
      ...c,
      x: empty(),
      y: empty(),
      ...(c.param && { param: { ...c.param, col: empty() } }),
      runs: [],
      jumps: [],
    })),
  }));
  const tables = meta.tables.map((t) => ({ ...t, rows: [] }));
  return envelope({ ...meta, diagrams, tables, indicators: [], complete: false }, columns);
}

/** Часть ответа с `from` по `to` из `parts`. */
function chunkOf(full: Envelope<StudyResult>, from: number, to: number, parts: number): Envelope<Chunk> {
  const columns: Float64Array[] = [];
  const at = (n: number, length: number) => Math.round((n * length) / parts);
  const points = (full.meta.diagrams[0]?.curves ?? []).map((curve) => {
    const cut = (col: number) => {
      const all = full.columns[col] ?? new Float64Array();
      return columns.push(all.slice(at(from, all.length), at(to, all.length))) - 1;
    };
    const length = full.columns[curve.x]?.length ?? 0;
    const [a, b] = [at(from, length), at(to, length)];
    return {
      curve: curve.id,
      from: a,
      x: cut(curve.x),
      y: cut(curve.y),
      ...(curve.param && { param: cut(curve.param.col) }),
      runs: curve.runs.filter((r) => r.to >= a && r.to < b),
      jumps: curve.jumps.filter((j) => j.at + 1 >= a && j.at + 1 < b),
    };
  });
  const rows = full.meta.tables.map((t) => ({
    table: t.kind,
    from: at(from, t.rows.length),
    rows: t.rows.slice(at(from, t.rows.length), at(to, t.rows.length)),
  }));
  return envelope({ points, rows }, columns);
}

/**
 * Подставное ядро: отвечает образцами через настоящий диспетчер. Чисел не
 * создаёт — только выбирает ближайший ответ и режет его на куски.
 */
export class FakeEngine implements Engine {
  scenario: Scenario;
  behaviour: Behaviour = NORMAL;
  /** Что ответило последним: показывает стенд. */
  onAnswer: (study: Study, answer: SampleAnswer | null) => void = () => undefined;
  readonly #core: SyncCore;
  readonly #clock: Clock;

  constructor(scenario: Scenario, core: SyncCore, clock: Clock) {
    this.scenario = scenario;
    this.#core = core;
    this.#clock = clock;
  }

  version() {
    return { hash: CONTRACT_HASH, core: 'образцы' };
  }

  lane({ meta }: Envelope<JobRequest>) {
    const answer = this.#core.ask({ kind: 'lane', request: meta });
    return answer.ok ? answer.reply.lane : 'fast';
  }

  start({ meta }: Envelope<JobRequest>, emit: (event: EngineEvent) => void) {
    const { delay, parts, pauseAt, failure, deaf } = this.behaviour;
    const timers: unknown[] = [];
    const later = (ms: number, run: () => void) => void timers.push(this.#clock.setTimeout(run, ms));
    if (deaf) return { cancel: () => undefined };

    const sample = pick(this.scenario, meta);
    this.onAnswer(meta.study, sample);
    const summary = meta.study.kind === 'summary';
    const refusal = failure && !summary ? failure : sample ? sample.problem : notReady;
    const full = sample?.result;
    let sent = 0;
    const part = (): Envelope<StudyResult> | undefined => {
      if (!full || sent === 0) return undefined;
      // Готовая часть целиком: тем же путём, что собирает её окно
      const chunk = chunkOf(full, 0, sent, parts);
      const { path } = full.meta;
      const frame = frameOf(full);
      const points = chunk.meta.points ?? [];
      const rows = chunk.meta.rows ?? [];
      const [first, ...rest] = frame.meta.diagrams;
      const curves = (first?.curves ?? []).map((c, i) => {
        const p = points[i];
        if (!p) return c;
        const param = c.param && p.param !== undefined ? { param: { ...c.param, col: p.param } } : {};
        return { ...c, x: p.x, y: p.y, ...param, runs: p.runs ?? [], jumps: p.jumps ?? [] };
      });
      return envelope(
        {
          ...frame.meta,
          // Прервано посреди окна: «Продолжить» досчитает его
          ...(path && { path: { ...path, nodes: Math.round((sent / parts) * (WINDOW - 1)) } }),
          diagrams: first ? [{ ...first, curves }, ...rest] : [],
          tables: frame.meta.tables.map((t, i) => ({ ...t, rows: rows[i]?.rows ?? [] })),
        },
        chunk.columns,
      );
    };
    const finish = () => {
      // Счёт остановился сам: готовая часть приходит вместе с отказом
      const own = refusal && refusal === sample?.problem && full ? { result: full } : {};
      if (refusal || !full) emit({ t: 'failed', problem: refusal ?? notReady, ...own });
      else emit({ t: 'done', coreMs: delay, result: full });
    };
    if (parts > 0 && full && !refusal && !summary) {
      const step = () => {
        if (sent === 0) emit({ t: 'begin', frame: frameOf(full) });
        emit({ t: 'chunk', part: chunkOf(full, sent, sent + 1, parts) });
        sent += 1;
        emit({ t: 'progress', done: sent, total: parts });
        if (pauseAt !== null && sent >= pauseAt) return;
        later(delay, sent < parts ? step : finish);
      };
      later(delay, step);
    } else later(delay, finish);

    return {
      cancel: () => {
        for (const timer of timers) this.#clock.clearTimeout(timer);
        const result = part();
        emit({ t: 'cancelled', ...(result && { result }) });
      },
    };
  }
}
