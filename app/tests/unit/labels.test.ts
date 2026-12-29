// Подписи на поле: места даёт ядро, `plot` только собирает запрос и слова.
import { existsSync, mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { dirname } from 'node:path';
import { fileURLToPath } from 'node:url';
import { beforeAll, describe, expect, it } from 'vitest';
import type { FieldRect, LabelPlacement, LabelRequest, SyncCore, SyncReply } from '../../contract';
import { scenario } from '../../dev/samples';
import { richText } from '../../i18n';
import type { PlotTexts, Plotted } from '../../plot';
import { PlotController, plotted } from '../../plot';
import { labelRequest } from '../../plot/labels';
import { draw } from '../../ui/plot/draw';
import { crowd } from './labels-cases';
import { loadWasm } from './wasm';

const wasm = loadWasm();
/** Последний запрос и ответ `placeLabels`; сколько их было. */
let asked = 0;
let last: { request: LabelRequest; columns: Float64Array[]; placement: LabelPlacement };
const core: SyncCore = {
  ask(request, columns, blobs) {
    const answer = wasm.ask(request, columns, blobs);
    const reply = answer.ok ? (answer.reply as SyncReply) : null;
    if (request.kind === 'placeLabels' && reply?.kind === 'placeLabels') {
      asked += 1;
      last = { request: request.request, columns: columns ?? [], placement: reply.placement };
    }
    return answer;
  },
};
const texts: PlotTexts = {
  lang: 'ru',
  axis: () => [],
  curve: () => [],
  value: () => '',
  point: (code) => (code === 'pole' ? 'полюс' : code === 'undetermined' ? 'не определено' : ''),
  mark: (_, text) => [
    { text: 'ω', style: 'italic' },
    { text: ` = ${text}`, style: 'normal' },
  ],
};

/** Годографы UC-04 с отметками частот: первый — текущий. */
function family(...values: string[]): Plotted[] {
  const { answers } = scenario('uc-04');
  return values.map((a) => {
    const found = answers.find(
      ({ study, letters }) => study.kind === 'nyquist' && 'marks' in study && study.marks && letters.A === a,
    );
    const own = found?.result && plotted(found.result);
    if (!own) throw new Error(`нет годографа при A = ${a}`);
    return own;
  });
}
function five(width: number, height: number) {
  const plot = new PlotController(core, texts, () => undefined);
  const [current, ...held] = family('0.702', '0', '0.1755', '0.351', '0.5265');
  plot.resize(width, height);
  plot.show(current ?? null, held);
  return plot;
}
const names = (plot: PlotController) => (plot.model()?.labels ?? []).map((l) => richText(l.text)).sort();
const apart = (a: FieldRect, b: FieldRect) =>
  a.x + a.width <= b.x || b.x + b.width <= a.x || a.y + a.height <= b.y || b.y + b.height <= a.y;

// Узел 1,671 — это срез 1,6714: он подписан один раз
const GRID = ['0,2786', '0,5571', '0,8357', '1,114', '1,393'].map((n) => `ω = ${n}`);
/** Обязательные: срез, ω180 и критическая точка. */
const CUTS = [...['1,3186', '1,6714'].map((n) => `ω = ${n}`), '\u22121'];

describe('Найквист UC-04, пять кривых по шесть отметок', () => {
  // Поле вкладки при 1280×640 и при 1920×1080
  for (const [width, height] of [[622, 285], [1262, 750]] as const) {
    it(`${width}×${height}: каждая частота подписана один раз, наложений нет`, () => {
      const plot = five(width, height);
      expect(names(plot)).toEqual([...GRID, ...CUTS].sort());
      const model = plot.model();
      expect(model?.missed).toEqual([]);
      expect(model?.marks.filter((m) => m.kind === 'frequency')).toHaveLength(30);
      const rects = last.placement.placed.map((p) => p.rect);
      rects.forEach((a, i) => {
        for (const b of rects.slice(i + 1)) expect(apart(a, b)).toBe(true);
      });
      // Вид подписи для `ui` прежний: место, текст и ничего больше
      for (const label of model?.labels ?? []) expect(Object.keys(label).sort()).toEqual(['text', 'x', 'y']);
      const leaders = last.placement.placed.filter((p) => p.leader.length > 0);
      expect(model?.guides.filter((g) => g.kind === 'leader')).toHaveLength(leaders.length);
    });
  }

  it('поле двигают — обязательные вплотную, отпустили — все', () => {
    const plot = five(622, 285);
    const full = names(plot);
    plot.drag('start', 300, 100, 'pan');
    plot.drag('move', 303, 100, 'pan');
    expect(names(plot).filter((n) => !CUTS.includes(n))).toEqual([]);
    expect(last.request.moving).toBe(true);
    expect(plot.model()?.guides.some((g) => g.kind === 'leader')).toBe(false);
    expect(plot.model()?.missed?.every((m) => m.reason === 'moving')).toBe(true);
    plot.drag('end', 300, 100, 'pan');
    expect(names(plot)).toEqual(full);
    expect(last.request.moving).toBe(false);
  });

  it('отмена сдвига и рамка: подписи на месте', () => {
    const plot = five(622, 285);
    const full = names(plot);
    plot.drag('start', 300, 100, 'pan');
    plot.drag('move', 340, 100, 'pan');
    plot.drag('cancel', 340, 100, 'pan');
    expect(names(plot)).toEqual(full);
    plot.drag('start', 300, 100, 'box');
    plot.drag('move', 340, 130, 'box');
    expect(names(plot)).toEqual(full);
  });

  it('ползунок тянут — то же правило', () => {
    const plot = five(622, 285);
    const options = { marginArc: false, indicatorMarks: true };
    plot.setOptions({ ...options, moving: true });
    expect(names(plot).some((n) => GRID.includes(n))).toBe(false);
    plot.setOptions(options);
    expect(names(plot)).toEqual([...GRID, ...CUTS].sort());
  });
});

const answer = (id: string, kind: string) => {
  const found = scenario(id).answers.find((a) => a.study.kind === kind && a.result)?.result;
  const own = found && plotted(found);
  if (!own) throw new Error(`нет образца ${id} ${kind}`);
  return own;
};

describe('запрос к ядру', () => {
  it('отказ ядра — подписи названы невошедшими, а не забыты', () => {
    const [current] = family('0.702');
    const refusing: SyncCore = {
      ask: (request, columns) =>
        request.kind === 'placeLabels' ? wasm.ask({ kind: 'sliderRange', value: 'x' }, []) as never : wasm.ask(request, columns),
    };
    const plot = new PlotController(refusing, texts, () => undefined);
    plot.resize(622, 285);
    plot.show(current ?? null);
    expect(plot.model()?.labels).toEqual([]);
    expect(plot.model()?.missed).toHaveLength(8);
    expect(plot.model()?.missed?.every((m) => m.reason === 'failed')).toBe(true);
    // У разрывов названа своя кривая
    const own = answer('special', 'bode');
    plot.show(own);
    const words = (plot.model()?.missed ?? []).filter((m) => !richText(m.text).startsWith('ω'));
    expect(words.length).toBeGreaterThan(0);
    const series = (plot.model()?.curves ?? []).map((c) => c.series);
    for (const m of words) expect(series).toContain(m.series);
  });

  it('поле без размера и участок без значения', () => {
    const plot = new PlotController(core, texts, () => undefined);
    const holes = scenario('special').answers.find((a) => a.study.kind === 'bode')?.result;
    if (!holes) throw new Error('нет образца с полюсом');
    plot.show(plotted(holes));
    plot.resize(0, 0);
    expect(plot.model()).toBeUndefined();
    plot.resize(500, 200);
    expect(names(plot)).toContain('полюс');
    expect(last.request.labels.filter((l) => l.priority === 1).length).toBeGreaterThan(0);
  });
});

describe('что уходит в ядро', () => {
  const drawn = (own: Plotted, options = {}, fontSize = 12) => {
    const plot = new PlotController(core, texts, () => undefined);
    plot.setOptions({ marginArc: false, indicatorMarks: true, ...options });
    plot.metrics({ markerStep: 90, fontSize });
    plot.resize(622, 285);
    plot.show(own);
    return plot.model();
  };
  const pairs = (col: number) => [...(last.columns[col] ?? [])];

  it('в столбцах отметок нет пустых точек: иначе в углу поля встала бы невидимая', () => {
    five(622, 285).model();
    for (const { col } of last.request.markers) expect(pairs(col).every(Number.isFinite)).toBe(true);
    // У кривых разрыв нужен
    expect(last.request.lines.every(({ col }) => Number.isNaN(pairs(col).at(-1)))).toBe(true);
  });

  it('экстремум: максимум подписан сверху, минимум — снизу', () => {
    const own = answer('uc-05', 'process');
    drawn(own);
    expect(last.request.labels.map((l) => l.free)).toEqual(['above', undefined]);
    const marks = own.diagram.marks.map((m) => (m.kind === 'peak' ? { ...m, y: -m.y } : m));
    const home = { x: own.diagram.home.x, y: [{ from: -1, to: 1 }] };
    drawn({ ...own, diagram: { ...own.diagram, marks, home } });
    expect(last.request.labels.map((l) => l.free)).toEqual(['below', undefined]);
    drawn(answer('uc-05', 'nyquist'));
    expect(last.request.labels.some((l) => l.free)).toBe(false);
  });

  it('полоса процесса замкнута: её левый край — тоже линия', () => {
    drawn(answer('uc-05', 'process'));
    const bands = last.request.lines.filter((l) => l.kind === 'guide').map(({ col }) => pairs(col));
    const band = bands.find((line) => line.length === 12);
    expect(band?.slice(8, 10)).toEqual(band?.slice(0, 2) ?? 'нет полосы');
  });

  it('выноска в широком поле длиннее; решает поле, а не кегль и не окно (R-uib-34)', () => {
    const plot = five(622, 285);
    const reach = () => {
      plot.model();
      return last.request.gaps.reach;
    };
    plot.metrics({ markerStep: 90, fontSize: 16 });
    expect(reach()).toBe(96);
    plot.resize(999, 700);
    expect(reach()).toBe(96);
    plot.resize(1000, 700);
    expect(reach()).toBe(160);
  });

  it('индекс на экране — три четверти кегля, но не мельче 12 точек; границу задаёт профиль', () => {
    const [own] = family('0.702');
    if (!own) throw new Error();
    const script = (size: number) => {
      drawn(own, {}, size);
      return last.request.font.script;
    };
    expect([10, 12, 13, 16, 20].map(script)).toEqual([10, 12, 12, 12, 15]);
    const plot = five(622, 285);
    plot.metrics({ markerStep: 90, fontSize: 12, leastScript: 0 });
    plot.model();
    expect(last.request.font.script).toBe(9);
  });

  it('единичная окружность и дуга запаса — линии данных, оси — нет', () => {
    const [own] = family('0.702');
    if (!own) throw new Error();
    drawn(own);
    const lines = (kind: 'data' | 'guide') => last.request.lines.filter((l) => l.kind === kind).length;
    const before = [lines('data'), lines('guide')];
    drawn(own, { marginArc: true });
    expect([lines('data'), lines('guide')]).toEqual([(before[0] ?? 0) + 2, before[1]]);
    // Re = 0 и Im = 0: окно их пока не рисует, но подписи обходят, как и в файле
    expect(before[1]).toBe(2);
  });

  it('«−1» подписана, пока критическая точка видна, и места не теряет (R-uib-33)', () => {
    const plot = five(622, 285);
    const critical = () => last.request.labels.find((l) => l.id === 'critical');
    plot.model();
    expect(critical()).toMatchObject({ priority: 1, radius: 4.5, text: [{ text: '\u22121' }] });
    for (const [width, height] of [[622, 285], [380, 370], [1262, 750], [300, 200]] as const) {
      plot.resize(width, height);
      expect(names(plot), `${width}×${height}`).toContain('\u22121');
    }
    plot.limits({ x: { from: 0, to: 4 }, y: [{ from: -2, to: 2 }] });
    plot.resize(400, 400);
    expect(names(plot)).not.toContain('\u22121');
    // И потерянной не названа: её нет на рисунке
    expect((plot.model()?.missed ?? []).map((m) => richText(m.text))).not.toContain('\u22121');
    // На других диаграммах такой точки нет
    drawn(answer('uc-05', 'bode'));
    expect(critical()).toBeUndefined();
  });

  it('невошедшая подпись называет свою серию', () => {
    const plot = five(120, 90);
    const missed = plot.model()?.missed ?? [];
    const own = missed.filter((m) => richText(m.text).startsWith('ω'));
    expect(own.length).toBeGreaterThan(0);
    for (const m of own) expect(['current', 'held-1', 'held-2', 'held-3', 'held-4']).toContain(m.series);
  });

  it('участков без значения больше четырёх — остальные названы', () => {
    const own = answer('special', 'bode');
    const [curve, ...rest] = own.diagram.curves;
    const [run] = curve?.runs.filter((r) => r.empty) ?? [];
    if (!curve || !run) throw new Error('нет участка');
    const runs = Array.from({ length: 6 }, (_, i) => ({ ...run, from: run.from - i }));
    const curves = [{ ...curve, runs }, ...rest.map((c) => ({ ...c, runs: [] }))];
    const model = drawn({ ...own, diagram: { ...own.diagram, curves } });
    expect(last.request.labels).toHaveLength(4);
    expect(model?.missed?.filter((m) => m.required && m.reason === 'noRoom').length).toBeGreaterThanOrEqual(2);
    expect((model?.labels.length ?? 0) + (model?.missed?.length ?? 0)).toBe(6);
    const series = (model?.curves ?? []).map((c) => c.series);
    for (const m of model?.missed ?? []) expect(series).toContain(m.series);
  });
});

describe('частая сетка частот (R-6.0b-3)', () => {
  /** Те же годографы, но отметок `count`: частоты — по порядку точек кривой. */
  const dense = (count: number, curves: number) =>
    family('0.702', '0', '0.1755', '0.351', '0.5265').slice(0, curves).map((own): Plotted => {
      const [curve] = own.diagram.curves;
      const [x, y] = [own.columns[curve?.x ?? 0], own.columns[curve?.y ?? 0]];
      if (!curve || !x || !y) throw new Error();
      const marks = Array.from({ length: count }, (_, i) => {
        const at = Math.floor((i * x.length) / count);
        const n = (i + 1) / 1000;
        return {
          kind: 'frequency' as const, axis: 0, curve: curve.id, x: x[at] ?? 0, y: y[at] ?? 0,
          value: { quantity: 'omega' as const, value: { n, unit: 'radPerS' as const, format: { kind: 'shortest' as const } } },
        };
      });
      const rest = own.diagram.marks.filter((m) => m.kind !== 'frequency');
      return { ...own, diagram: { ...own.diagram, marks: [...rest, ...marks] } };
    });
  const shown = (count: number, curves: number) => {
    const plot = new PlotController(core, texts, () => undefined);
    const [current, ...held] = dense(count, curves);
    plot.resize(622, 285);
    plot.show(current ?? null, held);
    return plot;
  };
  const lost = (plot: PlotController) => (plot.model()?.missed ?? []).reduce((n, m) => n + (m.count ?? 1), 0);

  it('в ядро уходит не больше 50 частот, остальные — в списке невошедших', () => {
    for (const [count, curves] of [[50, 1], [51, 1], [1000, 5], [10_000, 5]] as const) {
      const plot = shown(count, curves);
      const model = plot.model();
      const events = new Set(last.request.labels.flatMap((l) => l.event ?? []));
      expect(events.size, `${count}`).toBeLessThanOrEqual(50);
      const cuts = last.request.labels.length - last.request.labels.filter((l) => l.event).length;
      expect((model?.labels.length ?? 0) + lost(plot), `${count}`).toBe(count + cuts);
      expect(model?.missed?.some((m) => m.reason === 'thinned')).toBe(count > 50);
    }
  });

  it('шаг ровный и от начала сетки: сдвиг поля подписей не меняет', () => {
    const plot = shown(1000, 1);
    const values = () => {
      plot.model();
      return last.request.labels.filter((l) => l.event).map((l) => Number(l.event?.split(' ')[1]));
    };
    const step = (list: number[]) => list.every((n) => Math.round(n * 1000 - 1) % 20 === 0);
    expect(step(values())).toBe(true);
    plot.drag('start', 300, 100, 'pan');
    plot.drag('end', 340, 120, 'pan');
    expect(step(values())).toBe(true);
  });

  it('отметки рисуются, пока различимы: в одной точке экрана у кривой — одна', () => {
    const { marks = [] } = shown(10_000, 1).model() ?? {};
    const own = marks.filter((m) => m.kind === 'frequency');
    expect(own.length).toBeLessThan(2000);
    const spots = new Set(own.map(({ x, y }) => `${Math.floor(x)} ${Math.floor(y)}`));
    expect(own.length - spots.size).toBeLessThanOrEqual(50);
    // Редкая сетка не трогается
    expect(shown(50, 5).model()?.marks.filter((m) => m.kind === 'frequency')).toHaveLength(250);
  });

  it('курсор расстановку не вызывает, а места остаются', () => {
    const plot = shown(1000, 5);
    const before = plot.model();
    asked = 0;
    for (const key of ['right', 'right', 'up', 'left'] as const) {
      plot.key(key, false);
      expect(plot.model()?.cursors).toHaveLength(1);
    }
    plot.click(300, 100, false);
    plot.model();
    plot.clearCursor();
    expect(plot.model()?.cursors).toEqual([]);
    expect(asked).toBe(0);
    expect(plot.model()?.labels).toBe(before?.labels);
  });
});

describe('сколько не вошло', () => {
  it('частота, которой нет места ни у одной кривой, названа один раз', () => {
    const plot = five(150, 120);
    const lost = (plot.model()?.missed ?? []).map((m) => richText(m.text));
    expect(lost.length).toBeGreaterThan(0);
    expect(new Set(lost).size).toBe(lost.length);
  });

  it('на высоте без строки замечаний не вошло, со строкой вошло — число держится, окно не мигает', () => {
    const picky: SyncCore = {
      ask(request, columns, blobs) {
        const answer = wasm.ask(request, columns, blobs);
        if (request.kind !== 'placeLabels' || !answer.ok) return answer;
        const missed = request.request.height > 270 ? [{ id: 'mark-0-0', reason: 'noRoom', required: true }] : [];
        return { ok: true, reply: { kind: 'placeLabels', placement: { placed: [], missed } } } as unknown as typeof answer;
      },
    };
    const plot = new PlotController(picky, texts, () => undefined);
    const [current = null] = family('0.702');
    const at = (height: number) => {
      plot.resize(622, height);
      plot.model();
      return plot.unnamed;
    };
    plot.show(current);
    expect(at(285)).toBe(1);
    expect(at(265)).toBe(1);
    expect(at(285)).toBe(1);
    // Высоту убавил сам пользователь, намного
    expect(at(200)).toBe(0);
    expect(at(285)).toBe(1);
    expect(at(265)).toBe(1);
    // Новая картина на том же поле: прежнее число ни при чём
    plot.wheel(300, 100, -1);
    plot.model();
    expect(plot.unnamed).toBe(0);
  });

  it('строка замечаний забрала высоту — число держится, новая картина — считается заново', () => {
    const plot = five(622, 285);
    plot.model();
    expect(plot.unnamed).toBe(0);
    plot.resize(150, 120);
    plot.model();
    const lost = plot.unnamed;
    expect(lost).toBeGreaterThan(0);
    // Поле двигают — прежнее число
    plot.drag('start', 50, 50, 'pan');
    plot.drag('move', 55, 50, 'pan');
    plot.model();
    expect(plot.unnamed).toBe(lost);
    plot.drag('cancel', 55, 50, 'pan');
    // Поле выросло намного — всё вошло
    plot.resize(622, 285);
    plot.model();
    expect(plot.unnamed).toBe(0);
  });

  it('жест кончился, когда поле без размера: подписи потом все', () => {
    const plot = five(622, 285);
    const full = names(plot);
    plot.drag('start', 300, 100, 'pan');
    plot.drag('move', 303, 100, 'pan');
    plot.resize(0, 0);
    plot.drag('end', 303, 100, 'pan');
    plot.resize(622, 285);
    expect(names(plot)).toEqual(full);
  });
});

it('критическая точка рисуется поверх отметок', () => {
  const plot = five(622, 285);
  const model = plot.model();
  if (!model) throw new Error();
  const order: string[] = [];
  let color = '';
  const context = new Proxy({} as Record<string | symbol, unknown>, {
    get: (_, name) =>
      name === 'measureText' ? () => ({ width: 1 }) : name === 'fill' ? () => void order.push(color) : () => undefined,
    set: (_, name, value) => {
      if (name === 'fillStyle') color = String(value);
      return true;
    },
  });
  const style = { value: (token: string) => token, number: () => 4 };
  draw(context as unknown as CanvasRenderingContext2D, model, style, { grid: true, thick: false, faded: false });
  expect(order.filter((c) => c === '--plot-crit')).toHaveLength(1);
  expect(order.at(-1)).toBe('--plot-crit');
});

// ------------------------------------------------ образец для окна и файла SVG

interface Sample {
  title: string;
  about: string;
  columns: (number | null)[][];
  cases: { title: string; request: LabelRequest; placement: LabelPlacement }[];
}
const file = fileURLToPath(new URL('../../contract/samples/labels/place.json', import.meta.url));

/** Координаты образца — до сотой точки: глазу всё равно, а файл втрое меньше. */
const round = (v: number) => Math.round(v * 100) / 100;

function sample(): Sample {
  const columns: (number | null)[][] = [];
  const cases: Sample['cases'] = [];
  const add = (title: string, request: LabelRequest, own: Float64Array[]) => {
    const from = columns.length;
    columns.push(...own.map((c) => Array.from(c, (v) => (Number.isNaN(v) ? null : round(v)))));
    const shift = <T extends { col: number }>(list: T[]) => list.map((item) => ({ ...item, col: item.col + from }));
    const moved = { ...request, lines: shift(request.lines), markers: shift(request.markers) };
    const answer = wasm.ask({ kind: 'placeLabels', request: moved }, read(columns));
    if (!answer.ok) throw new Error(title);
    cases.push({ title, request: moved, placement: answer.reply.placement });
  };
  five(622, 285).model();
  add('Найквист UC-04, пять кривых по шесть отметок; поле окна 1280×640', last.request, last.columns);
  const [full] = cases;
  if (full) {
    const request = { ...full.request, moving: true };
    const answer = wasm.ask({ kind: 'placeLabels', request }, read(columns));
    if (answer.ok) cases.push({ title: 'то же поле во время жеста', request, placement: answer.reply.placement });
  }
  const { scene, labels } = crowd(2, 60, 14, 260, 280);
  const [request, own] = labelRequest(scene, labels.map((l) => ({ ...l, priority: 2 as const })));
  add('обязательным подписям тесно: полоса пояснений', { ...request, strip: { kind: 'auto' } }, own);
  return {
    title: 'Места подписей: запрос и ответ placeLabels',
    about: 'Создано tests/unit/labels.test.ts (TAY4_WRITE=1), руками не правится. columns — столбцы обёртки, null — NaN.',
    columns,
    cases,
  };
}
const read = (columns: (number | null)[][]) => columns.map((c) => Float64Array.from(c, (v) => v ?? NaN));

describe('образец contract/samples/labels', () => {
  beforeAll(() => {
    if (!process.env.TAY4_WRITE) return;
    const { columns, cases, ...head } = sample();
    const line = (list: unknown[]) => `[\n${list.map((v) => JSON.stringify(v)).join(',\n')}\n]`;
    const [title, about] = [JSON.stringify(head.title), JSON.stringify(head.about)];
    mkdirSync(dirname(file), { recursive: true });
    writeFileSync(file, `{\n"title": ${title},\n"about": ${about},\n"columns": ${line(columns)},\n"cases": ${line(cases)}\n}\n`);
  });

  it('файл свежий, ядро отвечает теми же координатами до бита', () => {
    expect(existsSync(file)).toBe(true);
    const stored = JSON.parse(readFileSync(file, 'utf8')) as Sample;
    for (const { title, request, placement } of stored.cases) {
      const answer = wasm.ask({ kind: 'placeLabels', request }, read(stored.columns));
      expect(answer.ok && JSON.stringify(answer.reply.placement), title).toBe(JSON.stringify(placement));
    }
    expect(JSON.stringify(stored)).toBe(JSON.stringify(sample()));
    expect(stored.cases[2]?.placement.strip?.entries.length).toBeGreaterThan(0);
  });
});
