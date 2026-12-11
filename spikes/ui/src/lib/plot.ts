// Диаграмма на Canvas 2D: ЛАЧХ/ЛФЧХ (две панели, ось lg ω) и Найквист.
// Зум колесом вокруг точки (М-H-012: k = 0,8 / 1,25), сдвиг левой кнопкой,
// «Назад» (Backspace) и «Исходный» (Home), курсор с прилипанием к кривой.
// Два режима рисования: «все точки» (каждая точка — lineTo) и «прореживание»
// (по столбцу пикселя первая/мин/макс/последняя — для ЛАЧХ; пропуск точек
// ближе 0,5 пикселя — для Найквиста).

export type Kind = 'bode' | 'nyquist';

export interface View {
  xmin: number;
  xmax: number;
  y: [number, number][];
}

interface Pane {
  x: number;
  y: number;
  w: number;
  h: number;
}

// М-H-002 NiceTicks: шаг ряда 1–2–5 и деления без накопления
export function niceTicks(a: number, b: number, maxTicks: number): { step: number; ticks: number[] } {
  if (!(b > a)) b = a + Math.max(1, Math.abs(a) * 2 ** -40);
  const raw = (b - a) / Math.max(1, maxTicks);
  const mag = 10 ** Math.floor(Math.log10(raw));
  const f = raw / mag;
  const step = f <= 1 ? mag : f <= 2 ? 2 * mag : f <= 5 ? 5 * mag : 10 * mag;
  const eps = 1e-9 + (2 ** -50 * Math.max(Math.abs(a), Math.abs(b))) / step;
  const i0 = Math.ceil(a / step - eps);
  const i1 = Math.floor(b / step + eps);
  const ticks: number[] = [];
  for (let i = i0; i <= i1 && ticks.length < 200; i++) ticks.push(i * step);
  return { step, ticks };
}

function fmt(v: number, step: number): string {
  const d = step >= 1 ? 0 : Math.min(12, Math.ceil(-Math.log10(step) - 1e-9));
  let s = v.toFixed(d);
  if (/^-0(\.0*)?$/.test(s)) s = s.slice(1);
  return s.replace('-', '−');
}

function fmtPow10(t: number): string {
  const v = 10 ** t;
  if (Number.isInteger(Math.round(t * 1e9) / 1e9)) {
    return v >= 1 ? v.toFixed(0) : v.toFixed(Math.round(-t));
  }
  return v.toPrecision(2);
}

export class Plot {
  canvas: HTMLCanvasElement;
  ctx: CanvasRenderingContext2D;
  kind: Kind = 'bode';
  dpr = 1;
  cssW = 600;
  cssH = 400;
  xs = new Float64Array(0);
  ys: Float64Array[] = [];
  omega = new Float64Array(0);
  view: View = { xmin: 0, xmax: 1, y: [[0, 1]] };
  home: View = { xmin: 0, xmax: 1, y: [[0, 1]] };
  history: View[] = [];
  decimate = true;
  cursor: number | null = null;
  onCursor: (i: number | null) => void = () => {};
  colors = ['#1f4e9c', '#b03a2e'];
  names: string[] = [];
  /** Сколько сегментов ушло в последний кадр (для отчёта). */
  lastSegments = 0;

  constructor(canvas: HTMLCanvasElement) {
    this.canvas = canvas;
    const ctx = canvas.getContext('2d', { alpha: false });
    if (!ctx) throw new Error('нет Canvas 2D');
    this.ctx = ctx;
    this.attach();
  }

  setData(kind: Kind, omega: Float64Array, xs: Float64Array, ys: Float64Array[], names: string[]) {
    this.kind = kind;
    this.omega = omega;
    this.xs = xs;
    this.ys = ys;
    this.names = names;
    this.cursor = null;
    this.fit();
  }

  fit() {
    const bounds = (a: Float64Array) => {
      let lo = Infinity;
      let hi = -Infinity;
      for (let i = 0; i < a.length; i++) {
        const v = a[i];
        if (v < lo) lo = v;
        if (v > hi) hi = v;
      }
      if (!(hi > lo)) {
        lo -= 1;
        hi += 1;
      }
      const d = (hi - lo) * 0.05;
      return [lo - d, hi + d] as [number, number];
    };
    let [xmin, xmax] = bounds(this.xs);
    const y = this.ys.map(bounds);
    if (this.kind === 'nyquist') {
      // точка (−1; j0) всегда в поле
      xmin = Math.min(xmin, -1.1);
      xmax = Math.max(xmax, 0.1);
      y[0] = [Math.min(y[0][0], -0.1), Math.max(y[0][1], 0.1)];
    } else {
      xmin = this.xs[0];
      xmax = this.xs[this.xs.length - 1];
    }
    this.view = { xmin, xmax, y };
    this.home = structuredClone(this.view);
    this.history = [];
  }

  resize() {
    const r = this.canvas.getBoundingClientRect();
    this.dpr = window.devicePixelRatio || 1;
    this.cssW = Math.max(100, r.width);
    this.cssH = Math.max(100, r.height);
    const w = Math.round(this.cssW * this.dpr);
    const h = Math.round(this.cssH * this.dpr);
    if (this.canvas.width !== w || this.canvas.height !== h) {
      this.canvas.width = w;
      this.canvas.height = h;
    }
  }

  panes(): Pane[] {
    const l = 64;
    const r = 14;
    const t = 22;
    const b = 30;
    const w = this.cssW - l - r;
    if (this.kind === 'bode') {
      const gap = 44;
      const h = (this.cssH - t - b - gap) / 2;
      return [
        { x: l, y: t, w, h },
        { x: l, y: t + h + gap, w, h },
      ];
    }
    return [{ x: l, y: t, w, h: this.cssH - t - b }];
  }

  paneAt(py: number): number {
    const ps = this.panes();
    for (let i = 0; i < ps.length; i++) if (py < ps[i].y + ps[i].h + 20) return i;
    return ps.length - 1;
  }

  // ---------------------------------------------------------------- рисование

  draw(): number {
    const t0 = performance.now();
    this.resize();
    const c = this.ctx;
    c.setTransform(this.dpr, 0, 0, this.dpr, 0, 0);
    c.fillStyle = '#fff';
    c.fillRect(0, 0, this.cssW, this.cssH);
    c.font = '12px system-ui, sans-serif';
    let segs = 0;
    const ps = this.panes();
    ps.forEach((p, k) => {
      this.grid(p, k);
      if (this.xs.length) segs += this.curve(p, k);
    });
    if (this.kind === 'nyquist' && ps.length) {
      const p = ps[0];
      const [ymin, ymax] = this.view.y[0];
      const px = p.x + ((-1 - this.view.xmin) / (this.view.xmax - this.view.xmin)) * p.w;
      const py = p.y + p.h - ((0 - ymin) / (ymax - ymin)) * p.h;
      if (px > p.x && px < p.x + p.w && py > p.y && py < p.y + p.h) {
        c.fillStyle = '#000';
        c.beginPath();
        c.arc(px, py, 3, 0, 2 * Math.PI);
        c.fill();
        c.fillText('−1', px - 8, py - 6);
      }
    }
    this.drawCursor(ps);
    this.lastSegments = segs;
    return performance.now() - t0;
  }

  private grid(p: Pane, k: number) {
    const c = this.ctx;
    const v = this.view;
    const [ymin, ymax] = v.y[k];
    const mx = Math.max(2, Math.floor(p.w / 80));
    const my = Math.max(2, Math.floor(p.h / 50));
    const tx = niceTicks(v.xmin, v.xmax, mx);
    const ty = niceTicks(ymin, ymax, my);
    c.strokeStyle = '#d0d0d0';
    c.lineWidth = 1;
    c.fillStyle = '#222';
    c.beginPath();
    c.textAlign = 'center';
    for (const t of tx.ticks) {
      const x = Math.round(p.x + ((t - v.xmin) / (v.xmax - v.xmin)) * p.w) + 0.5;
      c.moveTo(x, p.y);
      c.lineTo(x, p.y + p.h);
      const s = this.kind === 'bode' ? fmtPow10(t) : fmt(t, tx.step);
      c.fillText(s, x, p.y + p.h + 14);
    }
    c.textAlign = 'right';
    for (const t of ty.ticks) {
      const y = Math.round(p.y + p.h - ((t - ymin) / (ymax - ymin)) * p.h) + 0.5;
      c.moveTo(p.x, y);
      c.lineTo(p.x + p.w, y);
      c.fillText(fmt(t, ty.step), p.x - 5, y + 4);
    }
    c.stroke();
    c.strokeStyle = '#000';
    c.strokeRect(p.x + 0.5, p.y + 0.5, p.w, p.h);
    c.textAlign = 'left';
    c.fillText(this.names[k] ?? '', p.x, p.y - 6);
    if (k === this.panes().length - 1) {
      c.textAlign = 'right';
      c.fillText(this.kind === 'bode' ? 'ω, с⁻¹' : 'Re', p.x + p.w, p.y + p.h + 28);
      c.textAlign = 'left';
    }
  }

  private curve(p: Pane, k: number): number {
    const c = this.ctx;
    const v = this.view;
    const xs = this.xs;
    const ys = this.ys[k];
    const n = xs.length;
    const [ymin, ymax] = v.y[k];
    const sx = p.w / (v.xmax - v.xmin);
    const sy = p.h / (ymax - ymin);
    const ox = p.x - v.xmin * sx;
    const oy = p.y + p.h + ymin * sy;
    const LIM = 1e6;
    c.save();
    c.beginPath();
    c.rect(p.x, p.y, p.w, p.h);
    c.clip();
    c.strokeStyle = this.colors[k % this.colors.length];
    c.lineWidth = 1.5;
    c.lineJoin = 'round';
    c.beginPath();
    let segs = 0;
    if (!this.decimate) {
      let started = false;
      for (let i = 0; i < n; i++) {
        let px = ox + xs[i] * sx;
        let py = oy - ys[i] * sy;
        if (!(Math.abs(px) < LIM && Math.abs(py) < LIM)) {
          started = false;
          continue;
        }
        if (started) c.lineTo(px, py);
        else c.moveTo(px, py);
        started = true;
        segs++;
      }
    } else if (this.kind === 'bode') {
      // xs монотонны: только видимый отрезок и по столбцу пикселя
      // первая, наименьшая, наибольшая, последняя точки
      let i0 = lowerBound(xs, v.xmin) - 1;
      let i1 = lowerBound(xs, v.xmax) + 1;
      i0 = Math.max(0, i0);
      i1 = Math.min(n, i1);
      let col = NaN;
      let fy = 0;
      let lo = 0;
      let hi = 0;
      let ly = 0;
      let started = false;
      const flush = () => {
        if (Number.isNaN(col)) return;
        const x = col + 0.5;
        if (started) c.lineTo(x, fy);
        else c.moveTo(x, fy);
        started = true;
        if (hi > lo) {
          c.lineTo(x, lo);
          c.lineTo(x, hi);
        }
        c.lineTo(x, ly);
        segs += 4;
      };
      for (let i = i0; i < i1; i++) {
        const px = Math.floor(ox + xs[i] * sx);
        let py = oy - ys[i] * sy;
        if (!Number.isFinite(py)) continue;
        py = Math.max(-LIM, Math.min(LIM, py));
        if (px !== col) {
          flush();
          col = px;
          fy = lo = hi = ly = py;
        } else {
          if (py < lo) lo = py;
          if (py > hi) hi = py;
          ly = py;
        }
      }
      flush();
    } else {
      let lx = Infinity;
      let ly = Infinity;
      let started = false;
      for (let i = 0; i < n; i++) {
        const px = ox + xs[i] * sx;
        const py = oy - ys[i] * sy;
        if (!(Math.abs(px) < LIM && Math.abs(py) < LIM)) {
          started = false;
          continue;
        }
        if (started && Math.abs(px - lx) < 0.5 && Math.abs(py - ly) < 0.5 && i !== n - 1) continue;
        if (started) c.lineTo(px, py);
        else c.moveTo(px, py);
        started = true;
        lx = px;
        ly = py;
        segs++;
      }
    }
    c.stroke();
    c.restore();
    return segs;
  }

  private drawCursor(ps: Pane[]) {
    if (this.cursor === null || !this.xs.length) return;
    const c = this.ctx;
    const i = this.cursor;
    const v = this.view;
    ps.forEach((p, k) => {
      const [ymin, ymax] = v.y[k];
      const px = p.x + ((this.xs[i] - v.xmin) / (v.xmax - v.xmin)) * p.w;
      const py = p.y + p.h - ((this.ys[k][i] - ymin) / (ymax - ymin)) * p.h;
      c.strokeStyle = '#2a2a2a';
      c.setLineDash([4, 3]);
      c.beginPath();
      if (px >= p.x && px <= p.x + p.w) {
        c.moveTo(px, p.y);
        c.lineTo(px, p.y + p.h);
      }
      c.stroke();
      c.setLineDash([]);
      if (px >= p.x && px <= p.x + p.w && py >= p.y && py <= p.y + p.h) {
        c.fillStyle = '#000';
        c.fillRect(px - 3, py - 3, 7, 7);
      }
    });
  }

  // ---------------------------------------------------------------- масштаб

  private toData(px: number, py: number, k: number): [number, number] {
    const p = this.panes()[k];
    const v = this.view;
    const [ymin, ymax] = v.y[k];
    return [v.xmin + ((px - p.x) / p.w) * (v.xmax - v.xmin), ymin + ((p.y + p.h - py) / p.h) * (ymax - ymin)];
  }

  private push() {
    this.history.push(structuredClone(this.view));
    if (this.history.length > 200) this.history.shift();
  }

  /** М-H-012: новые оси вокруг точки под курсором, k = 0,8 (ближе) или 1,25. */
  zoomAt(px: number, py: number, k: number, record = true) {
    const pane = this.paneAt(py);
    const [xv, yv] = this.toData(px, py, pane);
    if (record) this.push();
    const v = this.view;
    v.xmin = xv - (xv - v.xmin) * k;
    v.xmax = xv + (v.xmax - xv) * k;
    const [a, b] = v.y[pane];
    v.y[pane] = [yv - (yv - a) * k, yv + (b - yv) * k];
    if (this.kind === 'nyquist') v.y[0] = v.y[pane];
  }

  panBy(dx: number, dy: number, pane: number) {
    const p = this.panes()[pane];
    const v = this.view;
    const ddx = (dx / p.w) * (v.xmax - v.xmin);
    v.xmin -= ddx;
    v.xmax -= ddx;
    const [a, b] = v.y[pane];
    const ddy = (dy / p.h) * (b - a);
    v.y[pane] = [a + ddy, b + ddy];
  }

  back() {
    const h = this.history.pop();
    if (h) this.view = h;
  }

  reset() {
    this.view = structuredClone(this.home);
    this.history = [];
  }

  /** Прилипание к кривой (М-H-017, упрощённо): ЛАЧХ — по ω, Найквист — ближайшая точка. */
  pick(px: number, py: number): number | null {
    if (!this.xs.length) return null;
    const pane = this.paneAt(py);
    const [xv] = this.toData(px, py, pane);
    if (this.kind === 'bode') {
      const i = Math.min(this.xs.length - 1, Math.max(0, lowerBound(this.xs, xv)));
      return i;
    }
    const p = this.panes()[0];
    const v = this.view;
    const sx = p.w / (v.xmax - v.xmin);
    const [ymin, ymax] = v.y[0];
    const sy = p.h / (ymax - ymin);
    let best = -1;
    let bd = Infinity;
    const ys = this.ys[0];
    for (let i = 0; i < this.xs.length; i++) {
      const dx = (this.xs[i] - v.xmin) * sx + p.x - px;
      const dy = p.y + p.h - (ys[i] - ymin) * sy - py;
      const d = dx * dx + dy * dy;
      if (d < bd) {
        bd = d;
        best = i;
      }
    }
    return best < 0 ? null : best;
  }

  private attach() {
    const cv = this.canvas;
    let drag: { x: number; y: number; pane: number; moved: boolean } | null = null;
    const pos = (e: MouseEvent) => {
      const r = cv.getBoundingClientRect();
      return [e.clientX - r.left, e.clientY - r.top];
    };
    cv.addEventListener(
      'wheel',
      (e) => {
        e.preventDefault();
        const [x, y] = pos(e);
        this.zoomAt(x, y, e.deltaY < 0 ? 0.8 : 1.25);
        this.request();
      },
      { passive: false },
    );
    cv.addEventListener('mousedown', (e) => {
      if (e.button !== 0) return;
      const [x, y] = pos(e);
      drag = { x, y, pane: this.paneAt(y), moved: false };
      cv.focus();
    });
    window.addEventListener('mousemove', (e) => {
      if (!drag) return;
      const [x, y] = pos(e);
      if (!drag.moved && Math.hypot(x - drag.x, y - drag.y) > 3) {
        drag.moved = true;
        this.push();
      }
      if (drag.moved) {
        this.panBy(x - drag.x, y - drag.y, drag.pane);
        drag.x = x;
        drag.y = y;
        this.request();
      }
    });
    window.addEventListener('mouseup', (e) => {
      if (!drag) return;
      if (!drag.moved) {
        const [x, y] = pos(e);
        this.cursor = this.pick(x, y);
        this.onCursor(this.cursor);
        this.request();
      }
      drag = null;
    });
    cv.addEventListener('keydown', (e) => {
      const n = this.xs.length;
      let used = true;
      if (e.key === 'Backspace') this.back();
      else if (e.key === 'Home') this.reset();
      else if ((e.key === 'ArrowLeft' || e.key === 'ArrowRight') && n) {
        const step = e.shiftKey ? Math.max(1, Math.round(n / 500)) : 1;
        const d = e.key === 'ArrowLeft' ? -step : step;
        this.cursor = Math.max(0, Math.min(n - 1, (this.cursor ?? Math.floor(n / 2)) + d));
        this.onCursor(this.cursor);
      } else if (e.key === 'Escape') {
        this.cursor = null;
        this.onCursor(null);
      } else used = false;
      if (used) {
        e.preventDefault();
        e.stopPropagation();
        this.request();
      }
    });
    new ResizeObserver(() => this.request()).observe(cv);
  }

  private pending = false;
  request() {
    if (this.pending) return;
    this.pending = true;
    requestAnimationFrame(() => {
      this.pending = false;
      this.draw();
    });
  }
}

function lowerBound(a: Float64Array, x: number): number {
  let lo = 0;
  let hi = a.length;
  while (lo < hi) {
    const m = (lo + hi) >> 1;
    if (a[m] < x) lo = m + 1;
    else hi = m;
  }
  return lo;
}
