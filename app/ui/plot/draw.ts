// Рисование диаграммы на канве по готовой геометрии. Чисел и расчётов здесь нет:
// координаты и подписи приходят из `plot`, стиль — из токенов.
import type { PlotModel, Rich } from '../../view';

/** Поля вокруг диаграммы, логических точек: подписи делений и осей. */
export const MARGINS = { left: 60, right: 18, rightAxis: 60, top: 26, bottom: 38 } as const;

export interface PlotStyle {
  value(token: string): string;
  number(token: string): number;
}

/** Токены элемента. */
export function styleOf(element: Element): PlotStyle {
  const css = getComputedStyle(element);
  const value = (token: string) => css.getPropertyValue(token).trim();
  return { value, number: (token) => Number.parseFloat(value(token)) || 0 };
}

export interface DrawOptions {
  grid: boolean;
  thick: boolean;
  /** Прежний ответ: рисуется бледно. */
  faded: boolean;
}

/** Подпись с индексами; возвращает ширину. */
function text(
  c: CanvasRenderingContext2D,
  rich: Rich,
  x: number,
  y: number,
  size: number,
  family: string,
): void {
  let at = x;
  c.textAlign = 'left';
  for (const part of rich) {
    const small = part.style === 'sub' || part.style === 'sup';
    const italic = part.style === 'italic' ? 'italic ' : '';
    c.font = `${italic}${small ? size * 0.75 : size}px ${family}`;
    const shift = part.style === 'sub' ? size * 0.25 : part.style === 'sup' ? -size * 0.35 : 0;
    c.fillText(part.text, at, y + shift);
    at += c.measureText(part.text).width;
  }
}

function path(c: CanvasRenderingContext2D, line: Float32Array, closed = false): void {
  c.beginPath();
  for (let i = 0; i + 1 < line.length; i += 2) c.lineTo(line[i] ?? 0, line[i + 1] ?? 0);
  if (closed) c.closePath();
}

/** Маркеры токенов `curve-marker-N`: точки в долях радиуса. */
const SHAPES: Record<string, [number, number][]> = {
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

/** Нарисовать диаграмму. Размер канвы уже учитывает плотность экрана. */
export function draw(
  c: CanvasRenderingContext2D,
  model: PlotModel,
  style: PlotStyle,
  { grid, thick, faded }: DrawOptions,
): void {
  const { width, height } = model.frame;
  const size = style.number('--plot-font') || 12;
  const family = style.value('--font-family-figure') || 'sans-serif';
  const color = (token: string) => style.value(token);
  c.save();
  c.translate(MARGINS.left, MARGINS.top);

  // Сетка и подписи делений
  c.strokeStyle = color('--plot-grid');
  c.lineWidth = style.number('--plot-lw-grid');
  if (grid) {
    c.beginPath();
    for (const { at } of model.xTicks) {
      c.moveTo(at, 0);
      c.lineTo(at, height);
    }
    for (const { at } of model.yTicks[0] ?? []) {
      c.moveTo(0, at);
      c.lineTo(width, at);
    }
    c.stroke();
  }
  c.fillStyle = color('--plot-text');
  c.font = `${size}px ${family}`;
  c.textBaseline = 'top';
  c.textAlign = 'center';
  for (const { at, label } of model.xTicks) c.fillText(label, at, height + 5);
  c.textBaseline = 'middle';
  model.yTicks.forEach((ticks, axis) => {
    c.textAlign = axis === 0 ? 'right' : 'left';
    for (const { at, label } of ticks) c.fillText(label, axis === 0 ? -6 : width + 6, at);
  });
  c.textBaseline = 'alphabetic';
  const [xName = [], leftName = [], rightName] = model.axisNames;
  text(c, xName, width - 40, height + 32, size, family);
  text(c, leftName, 0, -9, size, family);
  if (rightName) text(c, rightName, width - 12, -9, size, family);

  c.strokeStyle = color('--plot-frame');
  c.strokeRect(0, 0, width, height);

  c.beginPath();
  c.rect(0, 0, width, height);
  c.save();
  c.clip();
  c.globalAlpha = faded ? 0.4 : 1;

  for (const { kind, line, closed } of model.guides) {
    if (kind === 'criticalPoint') continue;
    c.strokeStyle = color(kind === 'marginArc' ? '--plot-accent' : '--plot-unit');
    c.lineWidth = kind === 'marginArc' ? 2 : 1;
    c.setLineDash(kind === 'marginArc' ? [] : dashOf(color('--plot-unit-dash')));
    path(c, line, closed);
    if (kind === 'band') {
      c.fillStyle = color('--plot-grid-minor');
      c.fill();
    } else c.stroke();
  }

  // Закреплённые — под текущей
  for (const { style: own, held, lines, markers } of model.curves.toReversed()) {
    const line = color(`--curve-${own.index}`);
    c.strokeStyle = line;
    c.lineWidth = style.number(held ? '--plot-lw' : '--plot-lw-current') * (thick ? 1.6 : 1);
    c.lineJoin = 'round';
    // Вторая кривая того же расчёта — своим штрихом
    const dash = dashOf(color(`--curve-dash-${own.index}`));
    c.setLineDash(own.role === 'second' && dash.length === 0 ? [6, 4] : dash);
    for (const part of lines) {
      path(c, part);
      c.stroke();
    }
    c.setLineDash([]);
    c.lineWidth = 1.2;
    c.fillStyle = color('--plot-bg');
    const kind = color(`--curve-marker-${own.index}`);
    const r = style.number('--plot-marker-r-small');
    for (let i = 0; i + 1 < markers.length; i += 2) marker(c, kind, markers[i] ?? 0, markers[i + 1] ?? 0, r);
  }

  const r = style.number('--plot-marker-r');
  for (const { kind, x, y, style: own } of model.marks) {
    c.strokeStyle = color(kind === 'critical' || kind === 'unstableCycle' ? '--plot-crit' : `--curve-${own.index}`);
    c.fillStyle = kind === 'pole' || kind === 'root' ? c.strokeStyle : color('--plot-bg');
    c.lineWidth = 1.5;
    marker(c, kind === 'pole' ? 'cross' : 'circle', x, y, kind === 'root' ? r * 0.6 : r);
  }
  // Критическая точка — поверх кривых и отметок: закрывать её нельзя
  c.fillStyle = color('--plot-crit');
  for (const { kind, line } of model.guides) {
    if (kind !== 'criticalPoint') continue;
    c.beginPath();
    c.arc(line[0] ?? 0, line[1] ?? 0, style.number('--plot-crit-r'), 0, 2 * Math.PI);
    c.fill();
  }
  c.fillStyle = color('--plot-text');
  for (const label of model.labels) text(c, label.text, label.x, label.y, size, family);

  c.globalAlpha = 1;
  c.strokeStyle = color('--plot-cursor');
  c.lineWidth = style.number('--plot-lw-cursor');
  for (const { x, y } of model.cursors) {
    c.setLineDash(dashOf(color('--plot-cursor-dash')));
    path(c, Float32Array.of(x, 0, x, height));
    c.stroke();
    c.setLineDash([]);
    c.beginPath();
    c.arc(x, y, r + 1, 0, 2 * Math.PI);
    c.stroke();
  }
  c.restore();
  c.restore();
}
