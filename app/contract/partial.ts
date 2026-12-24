import type { Chunk, Envelope, StudyResult } from './generated';

const streams = new WeakMap<Float64Array, object>();

/**
 * Один ли это столбец в двух снимках: пока он только растёт, метка та же, и
 * обработанные точки можно не перебирать снова. Готовый столбец — сам себе метка.
 */
export const streamOf = (column: Float64Array): object => streams.get(column) ?? column;

/** Столбец, который растёт без копирования на каждом куске. */
class Column {
  #data: Float64Array;
  #stream = {};
  #view: Float64Array | null = null;
  length: number;

  constructor(start: Float64Array) {
    this.#data = start;
    this.length = start.length;
  }

  append(from: number, more: Float64Array): void {
    const length = from + more.length;
    // Столбец x общий у нескольких кривых: его точки приходят с каждой из них.
    if (length <= this.length && more.every((v, i) => Object.is(v, this.#data[from + i]))) return;
    // Прежние снимки смотрят в тот же буфер: перезаписывать показанное нельзя.
    // Прежние точки заменены: это уже другой столбец
    if (from < this.length) this.#stream = {};
    this.#view = null;
    if (length > this.#data.length || from < this.length) {
      // Запас — от нужной длины: от прежнего буфера он рос бы с каждым повтором.
      const next = new Float64Array(Math.max(2 * length, 256));
      next.set(this.#data.subarray(0, from));
      this.#data = next;
    }
    this.#data.set(more, from);
    this.length = length;
  }

  view(): Float64Array {
    if (!this.#view) {
      this.#view = this.#data.subarray(0, this.length);
      streams.set(this.#view, this.#stream);
    }
    return this.#view;
  }
}

/**
 * Готовая часть долгого счёта: `begin` и куски. Она же остаётся на экране, если
 * ядро упало (ADR-0004, раздел 1).
 */
export class PartialResult {
  #meta: StudyResult;
  #columns: Column[];

  constructor(frame: Envelope<StudyResult>) {
    this.#meta = { ...frame.meta, complete: false };
    this.#columns = frame.columns.map((c) => new Column(c));
  }

  add(part: Envelope<Chunk>): void {
    const { curves = [], points = [], rows = [], home } = part.meta;
    const take = (i: number) => part.columns[i] ?? new Float64Array();
    const [first, ...rest] = this.#meta.diagrams;
    if (first) {
      const added = curves.map((curve) => {
        const place = (col: number) => this.#columns.push(new Column(take(col))) - 1;
        const { param } = curve;
        return {
          ...curve,
          x: place(curve.x),
          y: place(curve.y),
          ...(param && { param: { ...param, col: place(param.col) } }),
        };
      });
      const grown = [...first.curves, ...added].map((curve) => {
        const mine = points.filter((p) => p.curve === curve.id);
        for (const p of mine) {
          const x = this.#columns[curve.x];
          // Пропуск в номерах — ошибка программы: такой кусок не рисуем.
          if (!x || p.from > x.length) continue;
          x.append(p.from, take(p.x));
          this.#columns[curve.y]?.append(p.from, take(p.y));
          if (curve.param && p.param !== undefined) {
            this.#columns[curve.param.col]?.append(p.from, take(p.param));
          }
        }
        if (mine.length === 0) return curve;
        return {
          ...curve,
          runs: [...curve.runs, ...mine.flatMap((p) => p.runs ?? [])],
          jumps: [...curve.jumps, ...mine.flatMap((p) => p.jumps ?? [])],
        };
      });
      this.#meta = {
        ...this.#meta,
        diagrams: [{ ...first, curves: grown, home: home ?? first.home }, ...rest],
      };
    }
    if (rows.length > 0) {
      this.#meta = {
        ...this.#meta,
        tables: this.#meta.tables.map((table) => {
          const more = rows.filter((r) => r.table === table.kind);
          const all = more.reduce((kept, r) => [...kept.slice(0, r.from), ...r.rows], table.rows);
          return { ...table, rows: all };
        }),
      };
    }
  }

  /** Нынешнее состояние. Полученный снимок потом не меняется. */
  snapshot(): Envelope<StudyResult> {
    return { meta: this.#meta, columns: this.#columns.map((c) => c.view()), blobs: [] };
  }
}
