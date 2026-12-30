import { CURRENT, type CurveStyle, type PlotModel, type Rich } from '../../view';

type Pen = CanvasRenderingContext2D;

export function styleOf(element: Element) {
  const css = getComputedStyle(element);
  const value = (token: string) => css.getPropertyValue(token).trim();
  return { value, number: (token: string) => Number.parseFloat(value(token)) || 0 };
}
type PlotStyle = ReturnType<typeof styleOf>;

export function margins(style: PlotStyle) {
  return {
    left: style.number('--plot-margin-left'),
    right: style.number('--plot-margin-right'),
    top: style.number('--plot-margin-top'),
    bottom: style.number('--plot-margin-bottom'),
  };
}

interface DrawOptions {
  grid: boolean;
  thick: boolean;
  selected?: string;
  /** Прежний ответ выбранной серии. */
  faded: boolean;
}

export function labelSize(style: PlotStyle, width: number) {
  return style.number(width < style.number('--plot-wide-field') ? '--plot-compact-font' : '--plot-font');
}

function writer(c: Pen, style: PlotStyle, width: number) {
  const size = labelSize(style, width);
  const family = style.value('--font-family-figure');
  // Тот же размер для измерения и вывода, что в запросе placeLabels.
  const sub = Math.min(size, Math.max(style.number('--plot-sub-min'), size * style.number('--plot-sub-scale')));
  const down = size * style.number('--plot-sub-down');
  const up = size * style.number('--plot-sup-up');
  function font(part: Rich[number]) {
    const italic = part.style === 'italic' ? 'italic ' : '';
    const index = part.style === 'sub' || part.style === 'sup';
    return `${italic}${index ? sub : size}px ${family}`;
  }
  return (rich: Rich, x: number, y: number, right = false) => {
    c.textAlign = 'left';
    c.textBaseline = 'alphabetic';
    if (right) {
      for (const part of rich) {
        c.font = font(part);
        x -= c.measureText(part.text).width;
      }
    }
    for (const part of rich) {
      c.font = font(part);
      const shift = part.style === 'sub' ? down : part.style === 'sup' ? -up : 0;
      c.fillText(part.text, x, y + shift);
      x += c.measureText(part.text).width;
    }
  };
}

// Новая ломаная всегда начинается с moveTo, в том числе в общем контуре перебора.
function trace(c: Pen, line: Float32Array, closed = false) {
  if (line.length < 2) return;
  c.moveTo(line[0] ?? 0, line[1] ?? 0);
  for (let i = 2; i + 1 < line.length; i += 2) c.lineTo(line[i] ?? 0, line[i + 1] ?? 0);
  if (closed) c.closePath();
}

/** Маркеры токенов `curve-marker-N`: точки в долях радиуса. */
const SHAPES: Record<string, [number, number][]> = {
  star: Array.from({length: 10}, (_, i): [number, number] => {
    const angle = Math.PI * i / 5 - Math.PI / 2;
    const distance = i % 2 ? 0.53 : 1.25;
    return [Math.cos(angle) * distance, Math.sin(angle) * distance];
  }),
  square: [[-0.85, -0.85], [0.85, -0.85], [0.85, 0.85], [-0.85, 0.85]],
  triangle: [[0, -1.1], [1, 0.75], [-1, 0.75]],
  'triangle-down': [[0, 1.1], [1, -0.75], [-1, -0.75]],
  diamond: [[0, -1.2], [1.05, 0], [0, 1.2], [-1.05, 0]],
  bowtie: [[-1, -0.9], [1, 0.9], [1, -0.9], [-1, 0.9]],
};

function marker(c: CanvasRenderingContext2D, kind: string, x: number, y: number, r: number): void {
  c.beginPath();
  const shape = SHAPES[kind];
  if (shape) {
    for (const [a, b] of shape) c.lineTo(x + a * r, y + b * r);
    c.closePath();
  } else if (kind === 'circle') c.arc(x, y, r, 0, 2 * Math.PI);
  else {
    const d = kind === 'plus' ? [r, 0, 0, r] : [r * 0.8, r * 0.8, r * 0.8, -r * 0.8];
    const [ax = 0, ay = 0, bx = 0, by = 0] = d;
    c.moveTo(x - ax, y - ay);
    c.lineTo(x + ax, y + ay);
    c.moveTo(x - bx, y - by);
    c.lineTo(x + bx, y + by);
  }
  c.fill();
  c.stroke();
}


const dashOf = (text: string) => (/^[\d.\s]+$/.test(text) ? text.split(/\s+/).map(Number) : []);

function ink(style: PlotStyle, own: CurveStyle) {
  return style.value(own.role === 'family' ? '--plot-family-line' : `--curve-${own.index}`);
}

// Для списка и диаграммы используется один и тот же образец.
function lineStyle(c: Pen, style: PlotStyle, own: CurveStyle, selected: boolean, thick: boolean) {
  const family = own.role === 'family';
  const second = own.role === 'second' || own.second;
  const weight = second ? (selected ? '--plot-lw-selected-secondary' : '--plot-lw-secondary') :
    selected ? '--plot-lw-selected' :
    family ? '--plot-lw-family' : own.index === 0 ? '--plot-lw-current' : '--plot-lw';
  const dash = family ? [] : dashOf(style.value(`--curve-dash-${own.index}`));
  c.setLineDash(second && !dash.length ? dashOf(style.value('--plot-unit-dash')) : dash);
  c.strokeStyle = ink(style, own);
  c.lineWidth = style.number(weight) * (thick ? style.number('--plot-thick-factor') : 1);
  c.lineJoin = 'round';
  return family || (second && !selected) ? '' : style.value(`--curve-marker-${own.index}`);
}

export type Sample = 'line' | 'poles' | 'points';

export function sampleKind(plot: PlotModel | undefined, id: string): Sample {
  if (!plot || plot.curves.some((curve) => curve.series === id && !curve.quiet && curve.lines.length)) return 'line';
  const dots = plot.curves.filter((curve) => curve.series === id && curve.dots && !curve.quiet);
  const marks = plot.marks.filter((mark) => mark.series === id);
  if (dots.some(({ mark }) => mark === 'pole' || mark === 'zero') ||
      marks.some(({ kind }) => kind === 'pole' || kind === 'zero')) return 'poles';
  if (dots.length) return 'points';
  return marks.length || plot.curves.some((curve) => curve.series === id && curve.markers.length) ? 'points' : 'line';
}

export function sample(c: Pen, style: PlotStyle, own: CurveStyle, selected: boolean, kind: Sample, w: number, h: number) {
  const type = lineStyle(c, style, own, selected, false);
  const r = style.number('--plot-marker-r');
  const pad = style.number('--plot-swatch-inset');
  const y = h / 2;
  if (kind === 'line') {
    c.beginPath();
    c.moveTo(pad, y);
    c.lineTo(w - pad, y);
    c.stroke();
  }
  c.setLineDash([]);
  c.lineWidth = style.number('--plot-lw-mark');
  c.fillStyle = style.value('--plot-bg');
  if (kind === 'poles') {
    marker(c, 'cross', pad + r, y, r);
    marker(c, 'circle', w - pad - r, y, r);
  } else if (kind === 'points') {
    c.fillStyle = c.strokeStyle;
    marker(c, 'circle', w / 2, y, style.number('--plot-dot-r'));
  } else if (own.role === 'family') {
    c.beginPath();
    c.moveTo(w - pad - r, y - r);
    c.lineTo(w - pad, y);
    c.lineTo(w - pad - r, y + r);
    c.stroke();
  } else if (type) {
    if (own.index === 0) c.fillStyle = c.strokeStyle;
    marker(c, type, w / 2, y, style.number('--plot-marker-r-small'));
  }
}

function axes(c: Pen, model: PlotModel, style: PlotStyle, grid: boolean) {
  const {width, height} = model.frame;
  const m = margins(style);
  const gap = style.number('--plot-tick-gap');
  const size = style.number('--plot-tick-font');
  const text = writer(c, style, width);
  const [xName = [], leftName = [], rightName] = model.axisNames;
  const gridLines = (major: boolean) => {
    c.strokeStyle = style.value(major ? '--plot-grid' : '--plot-grid-minor');
    c.lineWidth = style.number(major ? '--plot-lw-grid' : '--plot-lw-grid-minor');
    c.beginPath();
    for (const {at, label} of model.xTicks) {
      if (Boolean(label) !== major) continue;
      c.moveTo(at, 0);
      c.lineTo(at, height);
    }
    for (const {at, label} of model.yTicks[0] ?? []) {
      if (Boolean(label) !== major) continue;
      c.moveTo(0, at);
      c.lineTo(width, at);
    }
    c.stroke();
  };
  if (grid) {
    gridLines(false);
    gridLines(true);
  }
  c.fillStyle = style.value('--plot-text');
  c.font = `${size}px ${style.value('--font-family-figure')}`;
  c.textBaseline = 'top';
  c.textAlign = 'center';
  for (const {at, label} of model.xTicks) {
    const half = c.measureText(label).width / 2;
    const edge = rightName ? m.left : m.right;
    c.fillText(label, Math.min(at, width + edge - half - gap), height + gap);
  }
  c.textBaseline = 'middle';
  model.yTicks.forEach((ticks, axis) => {
    c.textAlign = axis === 0 ? 'right' : 'left';
    for (const {at, label} of ticks) c.fillText(label, axis === 0 ? -gap : width + gap, at);
  });
  text(xName, width, height + m.bottom - gap, true);
  text(leftName, 0, -gap);
  if (rightName) text(rightName, width, -gap, true);
  c.lineWidth = style.number('--plot-lw-axis');
  c.strokeStyle = style.value('--plot-frame');
  c.strokeRect(0, 0, width, height);
}

function curves(c: Pen, model: PlotModel, style: PlotStyle, options: DrawOptions) {
  const quiet = model.curves.filter((curve) => curve.quiet);
  const fade = style.number('--plot-stale-alpha');
  if (quiet.length) {
    c.strokeStyle = style.value('--plot-quiet');
    c.lineWidth = style.number('--plot-lw-quiet');
    c.globalAlpha = options.faded ? fade : 1;
    c.beginPath();
    for (const curve of quiet) for (const line of curve.lines) trace(c, line);
    c.stroke();
  }
  // Выбранный вариант поверх остальных, текущий поверх совпадающих снимков.
  const visible = model.curves.filter((curve) => !curve.quiet).reverse();
  for (const front of [false, true]) {
    for (const curve of visible) {
      if ((curve.series === (options.selected ?? CURRENT)) !== front) continue;
      c.globalAlpha = curve.stale ? fade : 1;
      const type = lineStyle(c, style, curve.style, front, options.thick);
      c.beginPath();
      for (const part of curve.lines) trace(c, part);
      c.stroke();
      c.setLineDash([]);
      c.lineWidth = style.number('--plot-lw-mark');
      c.fillStyle = curve.held ? style.value('--plot-bg') : c.strokeStyle;
      const dots = curve.markers;
      const r = style.number('--plot-marker-r-small');
      if (!curve.lines.length && dots.length) {
        // У облака корней точки и есть данные. Нельзя скрывать их вместе с метками семейства.
        const dot = style.number('--plot-dot-r');
        c.beginPath();
        for (let i = 0; i + 1 < dots.length; i += 2) {
          const x = dots[i] ?? 0;
          const y = dots[i + 1] ?? 0;
          c.moveTo(x + dot, y);
          c.arc(x, y, dot, 0, 2 * Math.PI);
        }
        c.fillStyle = c.strokeStyle;
        c.fill();
      } else if (type) {
        for (let i = 0; i + 1 < dots.length; i += 2) marker(c, type, dots[i] ?? 0, dots[i + 1] ?? 0, r);
      }
      for (const part of curve.lines) {
        if (part.length !== 2) continue;
        c.fillStyle = c.strokeStyle;
        marker(c, 'circle', part[0] ?? 0, part[1] ?? 0, style.number('--plot-dot-r'));
      }
    }
  }
}

// Особыми отметками остаются все корни без ветвей. На непрерывной ветви
// прореживаем только одинаковые кружки, сохраняя исходную ломаную и курсор.
function spaced(step: number) {
  const cells = new Map<number, Map<number, [number, number]>>();
  return (x: number, y: number) => {
    const col = Math.floor(x / step);
    const row = Math.floor(y / step);
    for (let i = col - 1; i <= col + 1; i++) {
      const strip = cells.get(i);
      if (!strip) continue;
      for (let j = row - 1; j <= row + 1; j++) {
        const near = strip.get(j);
        if (near && Math.hypot(x - near[0], y - near[1]) < step) return false;
      }
    }
    const strip = cells.get(col) ?? new Map<number, [number, number]>();
    strip.set(row, [x, y]);
    cells.set(col, strip);
    return true;
  };
}

function marks(c: Pen, model: PlotModel, style: PlotStyle, options: DrawOptions) {
  const r = style.number('--plot-marker-r');
  const dot = style.number('--plot-dot-r');
  const cycle = style.number('--plot-cycle-r');
  const onBranch = new Set(model.curves.filter((curve) =>
    curve.style.role === 'branch' && curve.lines.length).map((curve) => curve.series));
  const spacedRoot = spaced(style.number('--plot-branch-step'));
  const root = style.number('--plot-branch-r');
  const currentA = style.number('--plot-current-a-r');
  const fade = style.number('--plot-stale-alpha');
  const stale = new Set(model.curves.filter((curve) => curve.stale).map((curve) => curve.series));
  c.lineWidth = style.number('--plot-lw-mark');
  c.font = `${style.number('--plot-tick-font')}px ${style.value('--font-family-figure')}`;
  c.textBaseline = 'middle';
  c.textAlign = 'center';
  // Координаты текущего A и место подписи A поставляет ядро.
  const current = model.marks.filter((m) => m.kind === 'current');
  const ordered = current.length ? [...model.marks.filter((m) => m.kind !== 'current'), ...current] : model.marks;
  for (const {kind, x, y, style: own, series} of ordered) {
    const branch = kind === 'root' && onBranch.has(series);
    if (branch && !spacedRoot(x, y)) continue;
    const isCycle = kind === 'stableCycle' || kind === 'unstableCycle' || kind === 'doubtfulCycle';
    c.globalAlpha = stale.has(series) || (options.faded && series === (options.selected ?? CURRENT)) ? fade : 1;
    c.strokeStyle = kind === 'critical' || kind === 'unstableCycle' ? style.value('--plot-crit') : ink(style, own);
    c.fillStyle = (kind === 'frequency' && series === CURRENT) || kind === 'stableCycle' || kind === 'root' || kind === 'start' ? c.strokeStyle : style.value('--plot-bg');
    marker(c, kind === 'pole' ? 'cross' : kind === 'start' ? 'triangle' : 'circle',
      x, y, kind === 'current' ? currentA : isCycle ? cycle : branch ? root : kind === 'root' ? dot : r);
    if (kind === 'doubtfulCycle') {
      c.fillStyle = c.strokeStyle;
      c.fillText('?', x, y);
    }
  }
}

export function draw(c: Pen, model: PlotModel, style: PlotStyle, options: DrawOptions) {
  const {width, height} = model.frame;
  const m = margins(style);
  const faded = options.faded ? style.number('--plot-stale-alpha') : 1;
  const text = writer(c, style, width);
  c.save();
  c.translate(m.left, m.top);
  axes(c, model, style, options.grid);
  c.beginPath();
  c.rect(0, 0, width, height);
  c.clip();

  // Выделяем готовое нулевое деление годографа даже при выключенной сетке.
  // Не интерполируем пропущенные деления и не переводим текст в число.
  const locus = model.curves.some((curve) => curve.style.role === 'branch');
  const zero = locus && !model.guides.some((g) => g.kind === 'axis') && model.yTicks[0]?.find((tick) => tick.label === '0');
  if (zero) {
    c.strokeStyle = style.value('--plot-unit');
    c.lineWidth = style.number('--plot-lw-axis');
    c.beginPath();
    c.moveTo(0, zero.at);
    c.lineTo(width, zero.at);
    c.stroke();
  }
  for (const {kind, line, closed} of model.guides) {
    if (kind === 'criticalPoint' || kind === 'leader') continue;
    const axis = kind === 'axis';
    const arc = kind === 'marginArc';
    const boundary = locus && kind === 'vertical';
    c.globalAlpha = kind === 'unitCircle' || boundary || axis ? 1 : faded;
    c.strokeStyle = style.value(arc ? '--plot-accent' : boundary || axis ? '--plot-axis' : '--plot-unit');
    c.lineWidth = style.number(arc ? '--plot-lw-annotation' : boundary ? '--plot-lw-stability' : '--plot-lw-axis');
    c.setLineDash(arc || boundary || axis ? [] : dashOf(style.value('--plot-unit-dash')));
    c.beginPath();
    trace(c, line, closed);
    if (kind === 'band') {
      c.fillStyle = style.value('--plot-grid-minor');
      c.fill();
    } else c.stroke();
  }
  c.setLineDash([]);
  curves(c, model, style, options);
  c.globalAlpha = faded;
  c.beginPath();
  for (const guide of model.guides) if (guide.kind === 'leader') trace(c, guide.line);
  c.strokeStyle = style.value('--plot-bg');
  c.lineWidth = style.number('--plot-lw-halo');
  c.stroke();
  c.strokeStyle = style.value('--plot-text');
  c.lineWidth = style.number('--plot-lw-leader');
  c.stroke();
  marks(c, model, style, options);
  c.globalAlpha = faded;
  c.fillStyle = style.value('--plot-text');
  for (const label of model.labels) text(label.text, label.x, label.y);
  c.globalAlpha = 1;
  c.strokeStyle = style.value('--plot-cursor');
  c.lineWidth = style.number('--plot-lw-cursor');
  for (const {x, y} of model.cursors) {
    c.setLineDash(dashOf(style.value('--plot-cursor-dash')));
    c.beginPath();
    c.moveTo(x, 0);
    c.lineTo(x, height);
    c.moveTo(0, y);
    c.lineTo(width, y);
    c.stroke();
    c.setLineDash([]);
    c.beginPath();
    c.arc(x, y, style.number('--plot-cursor-r'), 0, 2 * Math.PI);
    c.stroke();
  }
  // Критическая точка остаётся видна даже под курсором.
  c.fillStyle = style.value('--plot-crit');
  for (const guide of model.guides) {
    if (guide.kind !== 'criticalPoint') continue;
    c.beginPath();
    c.arc(guide.line[0] ?? 0, guide.line[1] ?? 0, style.number('--plot-crit-r'), 0, 2 * Math.PI);
    c.fill();
  }
  c.restore();
}
