// Замеры в странице (2.4): цена передачи точек из ядра и кадры в секунду
// при сдвиге и зуме. Запускаются кнопкой «Замер» или ключом ?bench=1.

import type { Backend, Spec } from './backend';
import type { Kind, Plot } from './plot';

export function stats(a: number[]) {
  const s = [...a].sort((x, y) => x - y);
  const q = (p: number) => (s.length ? s[Math.min(s.length - 1, Math.floor(p * (s.length - 1)))] : NaN);
  return { med: q(0.5), p05: q(0.05), p95: q(0.95), min: s[0], max: s[s.length - 1], count: s.length };
}

const round = (x: number, d = 3) => Math.round(x * 10 ** d) / 10 ** d;

export interface TransferRow {
  variant: string;
  n: number;
  core_ms: number;
  total_ms: number;
  transfer_ms: number;
  total_min_ms: number;
  mb: number;
}

export async function transferBench(b: Backend, spec: Spec, sizes = [1000, 10000, 100000], runs = 9): Promise<TransferRow[]> {
  const rows: TransferRow[] = [];
  for (const variant of b.variants) {
    for (const n of sizes) {
      await b.freq(spec, n, 0.01, 100, variant); // прогрев
      const core: number[] = [];
      const total: number[] = [];
      const tr: number[] = [];
      for (let i = 0; i < runs; i++) {
        const r = await b.freq(spec, n, 0.01, 100, variant);
        core.push(r.coreMs);
        total.push(r.totalMs);
        tr.push(r.totalMs - r.coreMs);
      }
      rows.push({
        variant,
        n,
        core_ms: round(stats(core).med),
        total_ms: round(stats(total).med),
        transfer_ms: round(stats(tr).med),
        total_min_ms: round(stats(total).min),
        mb: round((5 * n * 8) / 1e6, 2),
      });
    }
  }
  return rows;
}

export interface FpsRow {
  kind: Kind;
  mode: 'all' | 'decimated';
  action: 'pan' | 'zoom';
  points: number;
  frames: number;
  fps_med: number;
  fps_p05: number;
  frame_ms_p95: number;
  draw_ms_med: number;
  draw_ms_p95: number;
  segments: number;
}

function frames(plot: Plot, count: number, apply: (f: number) => void): Promise<{ iv: number[]; dr: number[] }> {
  return new Promise((res) => {
    const ts: number[] = [];
    const dr: number[] = [];
    let f = 0;
    const step = (t: number) => {
      ts.push(t);
      apply(f);
      dr.push(plot.draw());
      f++;
      if (f < count) requestAnimationFrame(step);
      else {
        const iv: number[] = [];
        for (let i = 1; i < ts.length; i++) iv.push(ts[i] - ts[i - 1]);
        res({ iv, dr });
      }
    };
    requestAnimationFrame(step);
  });
}

/** Кадры при сдвиге и зуме: show(kind) должен поставить данные в plot. */
export async function fpsBench(plot: Plot, show: (k: Kind) => Promise<void>, count = 240): Promise<FpsRow[]> {
  const rows: FpsRow[] = [];
  for (const kind of ['bode', 'nyquist'] as Kind[]) {
    await show(kind);
    for (const decimate of [false, true]) {
      plot.decimate = decimate;
      for (const action of ['pan', 'zoom'] as const) {
        plot.reset();
        const cx = plot.cssW / 2;
        const cy = plot.panes()[0].y + plot.panes()[0].h / 2;
        // сначала зум в 2 раза, чтобы сдвиг двигал кривую, а не пустое поле
        if (action === 'pan') plot.zoomAt(cx, cy, 0.5, false);
        const half = count / 2;
        const r = await frames(plot, count, (f) => {
          if (action === 'pan') plot.panBy(f < half ? 4 : -4, f < half ? 1 : -1, 0);
          else {
            const k = f < half ? 0.97 : 1 / 0.97;
            plot.zoomAt(cx, cy, k, false);
          }
        });
        const iv = stats(r.iv);
        const dr = stats(r.dr);
        rows.push({
          kind,
          mode: decimate ? 'decimated' : 'all',
          action,
          points: plot.xs.length,
          frames: count,
          fps_med: round(1000 / iv.med, 1),
          fps_p05: round(1000 / iv.p95, 1),
          frame_ms_p95: round(iv.p95, 2),
          draw_ms_med: round(dr.med, 2),
          draw_ms_p95: round(dr.p95, 2),
          segments: plot.lastSegments,
        });
      }
    }
    plot.reset();
  }
  plot.decimate = true;
  return rows;
}
