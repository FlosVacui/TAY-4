import type { DiagramKind, FigureFormat, Problem, Study } from '../contract';
import { problem } from '../contract';
import { richText } from '../i18n';
import { defaultSize, figureRequest } from '../plot';
import type { ViewDeps } from './app-view';
import type { Tab } from './tab';
import { jobRequest } from './tab';
import type { Words } from './words';

/** Готовый файл. */
export interface OutputFile {
  format: string;
  bytes: Uint8Array;
}

/** Куда уходит готовое. Папку и имя выбирает пользователь в главном процессе: `name` — подсказка. */
export type Output =
  | { to: 'file'; kind: 'figure' | 'curves' | 'table'; name: string; files: OutputFile[] }
  | { to: 'clipboard'; text: string }
  | { to: 'clipboard'; png: Uint8Array };

/** Короткие имена видов: у первых пяти — те же, что в CONTROL 2 (FR-OUT-019). */
const NAMES: Record<DiagramKind, string> = {
  rootLocus: 'god',
  magnitude: 'ach',
  process: 'cls',
  bode: 'lah',
  nyquist: 'nyq',
  minimumError: 'min',
  poleZero: 'zeros',
  rootLocusK: 'godk',
  nichols: 'nichols',
  describingFunction: 'na',
  harmonic: 'harmonic',
  phasePortrait: 'portrait',
  dPartition2: 'dpart2',
  dPartition1: 'dpart1',
  closedBode: 'lahz',
  sensitivity: 'sens',
  weight: 'weight',
  stepByRoots: 'step',
};

/**
 * Рисунки, кривые и таблицы: байты делает ядро задачей `queue`, пишет главный
 * процесс.
 */
export class Outputs {
  readonly #deps: ViewDeps;
  readonly #words: () => Words;
  readonly #refused: (reason: Problem) => void;
  /** Куда отдать готовое: назначает владелец окна. */
  deliver: (output: Output) => void = () => undefined;

  constructor(deps: ViewDeps, words: () => Words, refused: (reason: Problem) => void) {
    this.#deps = deps;
    this.#words = words;
    this.#refused = refused;
  }

  /** Почему выводить нечего: кривые ещё считаются, устарели или их нет. */
  refusal(tab: Tab): Problem | null {
    const old = tab.status === 'stale' || tab.status === 'error' || tab.status === 'computing';
    return old || tab.busy || !tab.plot.chosen ? problem('MSG-033', undefined, { severity: 'info' }) : null;
  }

  #run(tab: Tab, kind: string, study: Study, columns: Float64Array[], done: (blobs: Uint8Array[]) => void): void {
    const { client } = this.#deps;
    const request = { ...jobRequest(tab.subject, study), columns };
    client.start({
      place: `output.${kind}`,
      priority: 'active',
      replace: 'queue',
      request,
      on: (event) => {
        if (event.t === 'failed') this.#refused(event.problem);
        if (event.t === 'done') done(event.result.blobs);
      },
    });
  }

  /** Рисунок того, что на поле: текущая кривая, снимки и семейство; показатели — выбранной серии. */
  #figure(tab: Tab, formats: FigureFormat[], done: (blobs: Uint8Array[], kind: DiagramKind) => void): void {
    const { core, session } = this.#deps;
    const { plot } = tab;
    const diagram = plot.source?.diagram;
    if (!diagram || this.refusal(tab)) return;
    const { legend } = tab.model.value;
    const size = defaultSize(core, diagram.frame === 'equal', legend);
    const { grid } = session.snapshot.settings;
    const made = figureRequest(core, plot, size, { formats, grid, legend });
    if (!made) return;
    if ('severity' in made) {
      this.#refused(made);
      return;
    }
    const [figure, columns] = made;
    this.#run(tab, 'figure', { kind: 'figure', ...figure }, columns, (blobs) => done(blobs, diagram.kind));
  }

  /** Рисунок в файл: первый формат предложит диалог, остальные — на выбор там же. */
  figure(tab: Tab, formats: FigureFormat[]): void {
    this.#figure(tab, formats, (blobs, kind) =>
      this.deliver({
        to: 'file',
        kind: 'figure',
        name: NAMES[kind],
        files: blobs.map((bytes, i) => ({ format: formats[i] ?? '', bytes })),
      }),
    );
  }

  /** Рисунок в буфер обмена (FR-OUT-018). */
  copy(tab: Tab): void {
    this.#figure(tab, ['png'], ([png]) => png && this.deliver({ to: 'clipboard', png }));
  }

  /** Точки кривых выбранной серии (FR-OUT-020). */
  csv(tab: Tab): void {
    const { chosen: source } = tab.plot;
    if (!source || this.refusal(tab)) return;
    const words = this.#words();
    const { diagram, columns } = source;
    const study: Study = {
      kind: 'curvesCsv',
      diagrams: [diagram],
      names: [diagram.curves.map((curve) => richText(words.curve(diagram, curve)))],
      header: [words.t('csv.curve'), words.t('csv.param'), 'x', 'y', words.t('csv.code')],
      decimal: this.#deps.session.snapshot.settings.csvSign,
    };
    this.#run(tab, 'csv', study, columns, ([bytes]) => {
      if (!bytes) return;
      const files = [{ format: 'csv', bytes }];
      this.deliver({ to: 'file', kind: 'curves', name: NAMES[diagram.kind], files });
    });
  }

  table(tab: Tab): void {
    const table = tab.chosen?.meta.tables[0];
    if (!table) return;
    const study: Study = { kind: 'tableText', table, lang: this.#words().lang };
    this.#run(tab, 'table', study, [], ([bytes]) => {
      if (bytes) this.deliver({ to: 'file', kind: 'table', name: 'Control', files: [{ format: 'tab', bytes }] });
    });
  }
}
