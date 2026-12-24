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
import { crowd } from './labels-cases';
import { loadWasm } from './wasm';

const wasm = loadWasm();
/** Последний запрос и ответ `placeLabels`. */
let last: { request: LabelRequest; columns: Float64Array[]; placement: LabelPlacement };
const core: SyncCore = {
  ask(request, columns, blobs) {
    const answer = wasm.ask(request, columns, blobs);
    const reply = answer.ok ? (answer.reply as SyncReply) : null;
    if (request.kind === 'placeLabels' && reply?.kind === 'placeLabels') {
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

const GRID = ['0,2786', '0,5571', '0,8357', '1,114', '1,393', '1,671'].map((n) => `ω = ${n}`);
const CUTS = ['1,3186', '1,6714'].map((n) => `ω = ${n}`);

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
