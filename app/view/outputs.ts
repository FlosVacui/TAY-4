import type { FigureFormat, FigureLabel, Problem, Study, Unit } from '../contract';
import { richText } from '../i18n';
import type { ViewDeps } from './app-view';
import type { Tab } from './tab';
import { jobRequest } from './tab';
import type { Words } from './words';

/** Готовые файлы: имя главному процессу не диктуется, он выбирает его сам. */
export interface OutputFile {
  kind: 'figure' | 'csv' | 'table';
  format: string;
  bytes: Uint8Array;
}

/**
 * Рисунки, кривые и таблицы в файл: байты делает ядро задачей `queue`, пишет
 * главный процесс. До `tay4-figure` ядро отвечает `notReady`.
 */
export class Outputs {
  readonly #deps: ViewDeps;
  readonly #words: () => Words;
  readonly #refused: (reason: Problem) => void;
  /** Куда отдать готовое: назначает владелец окна. */
  deliver: (file: OutputFile) => void = () => undefined;

  constructor(deps: ViewDeps, words: () => Words, refused: (reason: Problem) => void) {
    this.#deps = deps;
    this.#words = words;
    this.#refused = refused;
  }

  #run(tab: Tab, kind: OutputFile['kind'], formats: string[], study: Study, columns: Float64Array[]): void {
    const { client } = this.#deps;
    const request = { ...jobRequest(tab.subject, study), columns };
    client.start({
      place: `output.${kind}`,
      priority: 'active',
      replace: 'queue',
      request,
      on: (event) => {
        if (event.t === 'failed') this.#refused(event.problem);
        if (event.t !== 'done') return;
        event.result.blobs.forEach((bytes, i) => {
          this.deliver({ kind, format: formats[i] ?? '', bytes });
        });
      },
    });
  }

  /**
   * F7: рисунок выбранной серии. Размер по умолчанию — 3.4, раздел 10. Остальные серии
   * (`held`) ядро примет вместе с самим выводом, 6.x.
   */
  figure(tab: Tab, formats: FigureFormat[] = ['png', 'svg']): void {
    const words = this.#words();
    const { chosen: source, viewport } = tab.plot;
    if (!source || !viewport) return;
    const { diagram, columns } = source;
    const label = (key: string, text: string, unit: Unit = 'none'): FigureLabel => ({ key, text, unit });
    const labels = [
      label('x', richText(words.quantity(diagram.x.quantity)), diagram.x.unit),
      ...diagram.y.map((a, i) => label(`y${i}`, richText(words.quantity(a.quantity)), a.unit)),
      ...diagram.curves.map((c) => label(`curve:${c.id}`, richText(words.curve(diagram, c)))),
    ];
    const square = diagram.frame === 'equal';
    this.#run(
      tab,
      'figure',
      formats,
      {
        kind: 'figure',
        diagram,
        held: [],
        view: viewport,
        widthMm: square ? 120 : 165,
        heightMm: square ? 120 : 100,
        formats,
        lang: words.lang,
        labels,
      },
      columns,
    );
  }

  csv(tab: Tab): void {
    const { chosen: source } = tab.plot;
    if (!source) return;
    const decimal = this.#deps.session.snapshot.settings.csvSign;
    this.#run(tab, 'csv', ['csv'], { kind: 'curvesCsv', diagrams: [source.diagram], decimal }, source.columns);
  }

  table(tab: Tab): void {
    const table = tab.chosen?.meta.tables[0];
    if (!table) return;
    this.#run(tab, 'table', ['tab'], { kind: 'tableText', table, lang: this.#words().lang }, []);
  }
}
