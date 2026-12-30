// Рисунок в файл: числа на нём — числа ответа, места — те же, что у окна, ничего не
// наложено и не обрезано. Всё проверяется по готовому SVG.
import { describe, expect, it, vi } from 'vitest';
import type { DiagramKind } from '../../contract';
import { SCENARIOS } from '../../dev/samples';
import type { Plotted } from '../../plot';
import { PlotController, defaultSize, plotted } from '../../plot';
import type { Output } from '../../view';
import { richText } from '../../view';
import type { Box } from './figure-tools';
import { filesOf, jobOf, made, of, overlap, parse, requestOf, words } from './figure-tools';
import { UC03, core, example, open, read } from './real';

const MM = 25.4 / 96;
/** Срок рисунка, мс; на занятой машине CI — с запасом. */
const SOON = process.env.CI ? 5000 : 1000;
/** Округление координат файла до 0,001 мм — у точки и у краёв поля. */
const ROUND = 0.002;

/** По одному ответу каждого вида из каждого сценария. */
const SHOWN = SCENARIOS.flatMap(({ id, answers }) => {
  const seen = new Set<DiagramKind>();
  return answers.flatMap(({ result }): [string, Plotted][] => {
    const shown = result && plotted(result);
    if (!shown || seen.has(shown.diagram.kind)) return [];
    seen.add(shown.diagram.kind);
    return [[`${id}: ${shown.diagram.kind}`, shown]];
  });
});

/** Квадрат расстояния от точки до отрезка. */
function far2([x, y]: [number, number], [ax, ay]: [number, number], [bx, by]: [number, number]): number {
  const [dx, dy] = [bx - ax, by - ay];
  const length = dx * dx + dy * dy;
  const t = length === 0 ? 0 : Math.min(1, Math.max(0, ((x - ax) * dx + (y - ay) * dy) / length));
  return (x - ax - t * dx) ** 2 + (y - ay - t * dy) ** 2;
}

type Request = ReturnType<typeof requestOf>;
type File = ReturnType<typeof parse>;

/** Точки ответа на листе, мм; без значения — `null`. Перевод — свой, не тот, что в `plot`. */
function onSheet({ diagram, columns }: Plotted, [request, , plot]: Request, { field }: File, index: number) {
  const twin = plot.twin();
  twin.resize(request.layout.field.width, request.layout.field.height);
  const [curve, area] = [diagram.curves[index], twin.viewport];
  if (!curve || !area) throw new Error('нет кривой');
  const at = (v: number, { from, to }: { from: number; to: number }, scale: string) => {
    const lg = (n: number) => (scale === 'log10' ? Math.log10(n) : n);
    return (lg(v) - lg(from)) / (lg(to) - lg(from));
  };
  const [xs, ys] = [columns[curve.x] ?? new Float64Array(), columns[curve.y] ?? new Float64Array()];
  const [width, height] = [field.right - field.left, field.bottom - field.top];
  const range = area.y[curve.axis] ?? { from: 0, to: 1 };
  return Array.from(xs, (x, i): [number, number] | null => {
    const px = field.left + at(x, area.x, diagram.x.scale) * width;
    const py = field.bottom - at(ys[i] ?? NaN, range, diagram.y[curve.axis]?.scale ?? '') * height;
    return Number.isFinite(px) && Number.isFinite(py) ? [px, py] : null;
  });
}

const inside = ([x, y]: [number, number], { left, right, top, bottom }: Box) =>
  x >= left && x <= right && y >= top && y <= bottom;

describe('рисунок показывает числа ответа', () => {
  it.each(SHOWN)('%s: каждая вершина — точка ответа, каждая точка — на линии', (_, shown) => {
    const made_ = requestOf(shown);
    const file = parse(filesOf(made_[0], made_[1])[0] ?? new Uint8Array());
    // Снизу вверх: первая кривая — последней. Без линии — узлы и полюсы
    const drawn = of(file, 'curve').reverse();
    const lined = made_[0].curves.flatMap(({ line }, i) => ((made_[1][line]?.length ?? 0) > 0 ? [i] : []));
    expect(drawn).toHaveLength(lined.length);
    let checked = 0;
    drawn.forEach(({ lines }, k) => {
      const index = lined[k] ?? 0;
      const points = onSheet(shown, made_, file, index);
      const known = points.flatMap((p) => (p ? [p] : []));
      const vertices = lines.flat().filter((p) => inside(p, file.field));
      const step = Math.max(1, Math.floor(vertices.length / 200));
      for (let i = 0; i < vertices.length; i += step) {
        const vertex = vertices[i] as [number, number];
        const best = Math.min(...known.map(([x, y]) => Math.hypot(x - vertex[0], y - vertex[1])));
        expect(best, `кривая ${index}, вершина ${i}`).toBeLessThan(ROUND);
      }
      // И наоборот: пропущенная при прореживании точка от линии не отходит
      const every = Math.max(1, Math.floor(known.length / 300));
      for (let i = 0; i < known.length; i += every) {
        const p = known[i] as [number, number];
        if (!inside(p, file.field)) continue;
        let best = Infinity;
        for (const line of lines) {
          for (let n = 0; n < line.length; n += 1) {
            best = Math.min(best, far2(p, line[n] as [number, number], line[n + 1] ?? (line[n] as [number, number])));
          }
        }
        expect(Math.sqrt(best), `кривая ${index}, точка ${i}`).toBeLessThan(0.05);
        checked += 1;
      }
      // Разрывы те же: линий не меньше, чем кусков из точек со значением
      const parts = points.filter((p, i) => p && !points[i - 1]).length;
      expect(lines).toHaveLength(parts);
    });
    expect(checked).toBeGreaterThan(lined.length > 0 ? 10 : -1);
  });

  it('отметки и подписи — на тех же местах, что у окна такого же размера', () => {
    for (const [name, shown] of SHOWN) {
      const [request, columns, plot] = requestOf(shown);
      const { field } = request.layout;
      plot.metrics({ markerStep: (20 * 96) / 25.4, fontSize: request.layout.font, leastScript: 0, detail: 3 });
      plot.resize(field.width, field.height);
      const window = plot.model();
      const file = parse(filesOf(request, columns)[0] ?? new Uint8Array());
      const centers = (boxes: Box[]) => boxes.map((box) => [(box.left + box.right) / 2, (box.top + box.bottom) / 2]);
      const marks = centers(of(file, 'mark').map(({ box }) => box));
      // Корни годографа — среди маркеров своей ветви
      const isRoot = ({ kind, current }: { kind: string; current?: boolean }) =>
        kind === 'root' && !current && shown.diagram.kind !== 'poleZero';
      const [roots, others] = [window?.marks.filter(isRoot) ?? [], window?.marks.filter((m) => !isRoot(m)) ?? []];
      const spots = centers(of(file, 'marker').flatMap(({ lines }) => lines.map((l) => ({
        left: Math.min(...l.map(([x]) => x)),
        right: Math.max(...l.map(([x]) => x)),
        top: Math.min(...l.map(([, y]) => y)),
        bottom: Math.max(...l.map(([, y]) => y)),
      }))));
      for (const { x, y } of roots) {
        const far = spots.map(([sx = NaN, sy = NaN]) => Math.hypot(sx - file.field.left - x * MM, sy - file.field.top - y * MM));
        expect(Math.min(...far), name).toBeLessThan(0.02);
      }
      expect(marks, name).toHaveLength(others.length);
      others.forEach(({ x, y }, i) => {
        // У маркеров серий центр рамки чуть смещён: треугольник не симметричен
        expect(Math.abs((marks[i]?.[0] ?? NaN) - file.field.left - x * MM), name).toBeLessThan(0.02);
        expect(Math.abs((marks[i]?.[1] ?? NaN) - file.field.top - y * MM), name).toBeLessThan(0.2);
      });
      expect(of(file, 'label').map(({ text }) => text), name).toEqual(window?.labels.map((l) => richText(l.text)));
    }
  });
});

/** Весь текст листа. */
const texts = (file: File) => ['tick', 'name', 'label', 'legend'].flatMap((kind) => of(file, kind)).filter((s) => s.lines.length > 0);

/** Подписи не накладываются друг на друга и не выходят за край; подписи поля — внутри поля. */
function tidy(file: File, name: string): void {
  const all = texts(file);
  const sheet = { left: 0, top: 0, right: file.width, bottom: file.height };
  for (const [i, one] of all.entries()) {
    const edge = one.kind === 'label' ? file.field : sheet;
    const out = Math.max(edge.left - one.box.left, edge.top - one.box.top, one.box.right - edge.right, one.box.bottom - edge.bottom);
    expect(out, `${name}: «${one.text}» за краем`).toBeLessThanOrEqual(0);
    for (const other of all.slice(i + 1)) {
      expect(overlap(one.box, other.box), `${name}: «${one.text}» и «${other.text}»`).toBeLessThanOrEqual(0);
    }
    // Числа, названия и легенда — вне поля
    if (one.kind !== 'label') expect(overlap(one.box, file.field), `${name}: «${one.text}» на поле`).toBeLessThanOrEqual(0);
  }
  for (const sample of of(file, 'sample')) {
    for (const text of all) expect(overlap(sample.box, text.box), `${name}: образец и «${text.text}»`).toBeLessThanOrEqual(0);
  }
}

describe('подписи', () => {
  const draw = (...args: Parameters<typeof requestOf>) => {
    const [request, columns] = requestOf(...args);
    return parse(filesOf(request, columns)[0] ?? new Uint8Array());
  };

  it.each(['ru', 'en'] as const)('ни одна не наложена и не обрезана: все виды, %s', (lang) => {
    for (const [name, shown] of SHOWN) tidy(draw(shown, { lang }), name);
  });

  it('индекс — три четверти кегля, и меряют его таким же, каким рисуют', () => {
    let checked = 0;
    for (const [name, shown] of SHOWN) {
      const ask = vi.spyOn(core, 'ask');
      const [request, columns] = requestOf(shown);
      const asked = ask.mock.calls.flatMap(([one]) => (one.kind === 'placeLabels' ? [one.request] : [])).at(-1);
      ask.mockRestore();
      if (!asked) continue;
      expect(asked.font.script, name).toBe(0.75 * request.layout.font);
      const answer = core.ask({ kind: 'placeLabels', request: { ...asked, lines: [], markers: [] } }, []);
      if (!answer.ok) throw new Error(answer.problem.reason);
      const file = parse(filesOf(request, columns)[0] ?? new Uint8Array());
      for (const { id, rect } of answer.reply.placement.placed) {
        const text = asked.labels.find((l) => l.id === id)?.text ?? [];
        const drawn = of(file, 'label').find((l) => l.text === text.map((part) => part.text).join(''));
        if (!drawn || !text.some(({ style }) => style === 'sub')) continue;
        checked += 1;
        // Подложка — по 4 точки с боков, у крайних букв свои просветы
        const width = (drawn.box.right - drawn.box.left) / MM;
        expect(Math.abs(rect.width - 8 - width), `${name}: ${drawn.text}`).toBeLessThan(3);
      }
    }
    expect(checked).toBeGreaterThan(5);
  });

  it('ни одна не лежит на кривой', () => {
    for (const [name, shown] of SHOWN) {
      const [request, columns] = requestOf(shown);
      const file = parse(filesOf(request, columns)[0] ?? new Uint8Array());
      const curves = of(file, 'curve').flatMap(({ lines }) => lines);
      for (const { text, box } of of(file, 'label')) {
        const center: [number, number] = [(box.left + box.right) / 2, (box.top + box.bottom) / 2];
        for (const line of curves) {
          for (let i = 0; i + 1 < line.length; i += 1) {
            const [a, b] = [line[i] as [number, number], line[i + 1] as [number, number]];
            // Далёкие отрезки перебирать незачем
            if (far2(center, a, b) > (box.right - box.left) ** 2 + 1) continue;
            const steps = Math.ceil(10 * Math.hypot(b[0] - a[0], b[1] - a[1])) || 1;
            for (let k = 0; k <= steps; k += 1) {
              const dot: [number, number] = [a[0] + ((b[0] - a[0]) * k) / steps, a[1] + ((b[1] - a[1]) * k) / steps];
              if (inside(dot, box)) expect.fail(`${name}: «${text}» на кривой`);
            }
          }
        }
      }
    }
  });

  it('то же у половины ширины и у самого узкого рисунка', () => {
    for (const [name, shown] of SHOWN) {
      for (const size of [{ widthMm: 80, heightMm: 80 }, { widthMm: 45, heightMm: 100 }]) {
        tidy(draw(shown, { size }), `${name}, ${size.widthMm} мм`);
      }
    }
  });

  it('огромные, крошечные и близкие числа, одна точка, пустая диаграмма', () => {
    const wave = Array.from({ length: 200 }, (_, i) => i / 20);
    const cases: [string, Plotted][] = [
      ['1e300', made(wave, wave.map((t) => 1e300 * Math.sin(t)))],
      ['1e-300', made(wave.map((t) => 1e-300 * t), wave.map((t) => 1e-300 * Math.cos(t)))],
      ['1e6 + доли', made(wave.map((t) => 1e6 + t), wave.map((t) => -1e6 - t))],
      ['1 + 1e-9', made(wave, wave.map((t) => 1 + 1e-9 * t))],
      ['одна точка', made([3], [5])],
      ['пусто', made([], [], { home: { x: { from: 0, to: 10 }, y: [{ from: 0, to: 1 }] } })],
      ['без значений', made([1, 2], [NaN, NaN], { home: { x: { from: 0, to: 10 }, y: [{ from: 0, to: 1 }] } })],
      ['1e-12…1e12, логарифм', made([1e-12, 1, 1e12], [1, 2, 3], { x: { quantity: 'omega', unit: 'radPerS', scale: 'log10', ticks: 'decades' } })],
    ];
    for (const [name, shown] of cases) {
      const file = draw(shown);
      tidy(file, name);
      expect(of(file, 'frame'), name).toHaveLength(1);
      expect(of(file, 'tick').length, name).toBeGreaterThanOrEqual(4);
    }
    // Одна точка видна: линия нулевой длины и маркер там, где ей место
    const one = draw(made([3], [5]));
    const [x = NaN, y = NaN] = of(one, 'curve')[0]?.lines[0]?.[0] ?? [];
    expect(x).toBeCloseTo((one.field.left + one.field.right) / 2, 2);
    expect(y).toBeCloseTo((one.field.top + one.field.bottom) / 2, 2);
    const box = of(one, 'marker')[0]?.box;
    expect(((box?.left ?? NaN) + (box?.right ?? NaN)) / 2).toBeCloseTo(x, 2);
  });

  it('полюсы и нули — знаками, в легенде те же знаки и без линий', () => {
    const shown = SHOWN.find(([name]) => name === 'uc-01: poleZero')?.[1] as Plotted;
    const file = draw(shown);
    // Полюсы и корни — отметками, своих маркеров под ними нет; нулей нет вовсе
    expect(of(file, 'mark')).toHaveLength(4);
    expect(of(file, 'marker')).toEqual([]);
    expect(of(file, 'sample')).toHaveLength(3);
    const crosses = (list: ReturnType<typeof of>) => list.map((s) => s.lines.length === 2);
    expect(crosses(of(file, 'mark'))).toEqual([true, true, false, false]);
    expect(crosses(of(file, 'sample'))).toEqual([true, false, false]);
  });

  it('оси через ноль и −180° проведены; метки кривой не липнут к отметкам частот', () => {
    const find = (name: string) => SHOWN.find(([own]) => own === name)?.[1] as Plotted;
    const [bode, nyquist] = [draw(find('uc-04: bode')), draw(find('uc-04: nyquist'))];
    // ЛАЧХ: 0 дБ и −180° лежат там же, где числа «0» слева и «−180» справа; ω — логарифм
    const levels = of(bode, 'axis').map(({ box }) => box.top);
    const numbers = of(bode, 'tick');
    const zero = numbers.find(({ text, box }) => text === '0' && box.right < bode.field.left);
    const turn = numbers.find(({ text }) => text === '\u2212180');
    expect(levels).toHaveLength(2);
    [zero, turn].forEach((number, i) => {
      expect(((number?.box.top ?? NaN) + (number?.box.bottom ?? NaN)) / 2).toBeCloseTo(levels[i] ?? NaN, 0);
    });
    expect(of(nyquist, 'axis')).toHaveLength(2);

    const center = ({ box }: { box: Box }): [number, number] => [(box.left + box.right) / 2, (box.top + box.bottom) / 2];
    const marks = of(nyquist, 'mark').map(center);
    const small = of(nyquist, 'marker')[0]?.lines ?? [];
    expect(small.length).toBeGreaterThan(3);
    for (const line of small) {
      const xs = line.map(([x]) => x);
      const ys = line.map(([, y]) => y);
      const [x, y] = [(Math.min(...xs) + Math.max(...xs)) / 2, (Math.min(...ys) + Math.max(...ys)) / 2];
      for (const [mx, my] of marks) expect(Math.hypot(x - mx, y - my)).toBeGreaterThan(20 / 3 - 0.01);
    }
  });

  it('Найквист: по обеим осям один масштаб', () => {
    const shown = SHOWN.find(([name]) => name === 'uc-04: nyquist')?.[1] as Plotted;
    const [request, , plot] = requestOf(shown, { size: { widthMm: 165, heightMm: 100 } });
    const twin = plot.twin();
    twin.resize(request.layout.field.width, request.layout.field.height);
    const area = twin.viewport;
    const { width, height } = request.layout.field;
    const [x, y] = [area?.x, area?.y[0]].map((r) => (r ? r.to - r.from : NaN)) as [number, number];
    expect(x / width).toBeCloseTo(y / height, 12);
  });
});

describe('большой рисунок', () => {
  // Один прогон — 0,75 с, но соседние проверки занимают процессор. Растр, который
  // считает каждое наложение, не укладывался и в минуту
  it('шум на всю высоту поля рисуется за то же время', () => {
    const t = Array.from({ length: 100_000 }, (_, i) => i / 10_000);
    const [request, columns] = requestOf(made(t, t.map((_, i) => ((i * 7919) % 1000) / 1000)), { formats: ['svg', 'pdf', 'png'] });
    const from = performance.now();
    filesOf(request, columns);
    expect(performance.now() - from).toBeLessThan(3 * SOON);
  });

  it('100 000 точек: не дольше секунды, а от линии точки не отходят', () => {
    const n = 100_000;
    const t = Array.from({ length: n }, (_, i) => (10 * i) / n);
    const shown = made(t, t.map((v) => Math.sin(8 * v) * Math.exp(-v / 5)));
    const from = performance.now();
    const all = requestOf(shown, { formats: ['svg', 'pdf', 'png'] });
    const files = filesOf(all[0], all[1]);
    expect(performance.now() - from).toBeLessThan(SOON);
    const file = parse(files[0] ?? new Uint8Array());
    const [line = []] = of(file, 'curve')[0]?.lines ?? [];
    expect(line.length).toBeLessThan(12 * all[0].layout.field.width + 10);
    let worst = 0;
    for (const p of onSheet(shown, all, file, 0).filter((_, i) => i % 97 === 0)) {
      if (!p) continue;
      let best = Infinity;
      for (let i = 0; i + 1 < line.length; i += 1) best = Math.min(best, far2(p, line[i] as [number, number], line[i + 1] as [number, number]));
      worst = Math.max(worst, best);
    }
    // Десятая доля толщины линии
    expect(Math.sqrt(worst)).toBeLessThan(0.05);
  });
});

describe('дуга запаса (R-4.6-7)', () => {
  it('фаза за оборотом: дуга кончается там же, но круг не обходит', () => {
    const w = new PlotController(core, words().plot, () => undefined);
    const own = SHOWN.find(([name]) => name === 'uc-05: nyquist')?.[1] as Plotted;
    w.setOptions({ marginArc: true, indicatorMarks: true });
    w.resize(600, 500);
    const arc = (phase: number) => {
      const guides = own.diagram.guides.map((g) => (g.kind === 'marginArc' ? { ...g, phase } : g));
      w.show({ ...own, diagram: { ...own.diagram, guides } });
      return [...(w.model()?.guides.find((g) => g.kind === 'marginArc')?.line ?? [])];
    };
    const near = arc(-116);
    expect(near.length).toBeGreaterThan(20);
    for (const turns of [-720, -360, 360]) {
      arc(-116 + turns).forEach((v, i) => expect(v).toBeCloseTo(near[i] ?? NaN, 2));
    }
    expect(arc(0).slice(-2)[0]).toBeGreaterThan(near.slice(-2)[0] ?? NaN);
  });
});

it('критерии в легенде «Минимума» — с индексами', () => {
  const styles = SHOWN.filter(([, { diagram }]) => diagram.kind === 'minimumError').flatMap(([, { diagram }]) =>
    diagram.curves.filter(({ id }) => id.startsWith('best')).map((curve) => words().curve(diagram, curve)),
  );
  expect(styles.length).toBeGreaterThan(1);
  const subs = new Set(styles.flat().filter(({ style }) => style === 'sub').map(({ text }) => text));
  expect(subs).toEqual(new Set(['1', '2', 'р']));
});

describe('команды вывода', () => {
  type FileOutput = Extract<Output, { to: 'file' }>;
  const spied = (p: ReturnType<typeof open>) => {
    const got: Output[] = [];
    p.view.outputs.deliver = (output) => got.push(output);
    return got;
  };
  const start = async () => {
    const p = open(UC03, 'freq');
    p.view.selectView('freq', 'bode');
    p.model().input.resize(600, 400);
    await p.live();
    return p;
  };

  it('рисунок: имя вида, три формата, снимки и семейство на нём', async () => {
    const p = await start();
    const got = spied(p);
    p.view.run('curves.hold');
    p.session.run({ t: 'letters.set', letter: 'A', text: '3' });
    p.session.run({ t: 'pins.family', texts: ['4', '5'], range: { from: '4', to: '6', step: '1' } });
    await p.live(600);
    p.view.run('output.picture');
    await p.live();
    const [output] = got as FileOutput[];
    expect(output).toMatchObject({ to: 'file', kind: 'figure', name: 'lah' });
    expect(output?.files.map((f) => f.format)).toEqual(['png', 'svg', 'pdf']);
    const file = parse(output?.files[1]?.bytes ?? new Uint8Array());
    const window = p.model();
    expect(of(file, 'curve')).toHaveLength(window.plot?.curves.length ?? NaN);
    expect(of(file, 'curve')).toHaveLength(6);
    // Легенда — та же, что у окна, перенос строк слов не теряет
    expect(of(file, 'legend').map((s) => s.text).join('').replace(/\s/g, '')).toBe(
      window.legend.map((l) => richText(l.text)).join('').replace(/\s/g, ''),
    );
    tidy(file, 'снимки и семейство');
    // Снимок и кривая семейства — разными штрихами: цвета на бумаге нет
    expect(of(file, 'curve').map((s) => s.attributes['stroke-dasharray'])).toEqual([
      '0.3 0.6',
      '0.6 1.2',
      '1.5 0.75',
      '3 1.5',
      '2 1',
      undefined,
    ]);
    // Текущая — сплошной 0,5 мм и поверх остальных
    expect(of(file, 'curve').at(-1)?.attributes).toMatchObject({ 'stroke-width': '0.5' });
    expect(of(file, 'curve')[0]?.attributes['stroke-width']).toBe('0.35');

    p.view.run('output.export');
    await p.live();
    expect((got[1] as FileOutput | undefined)?.files.map((f) => f.format)).toEqual(['svg', 'pdf', 'png']);
  });

  it('на рисунке — область, которую выбрал пользователь, и показатели выбранной серии', async () => {
    const p = open(UC03, 'freq');
    p.view.selectView('freq', 'nyquist');
    p.model().input.resize(500, 500);
    await p.live();
    const got = spied(p);
    p.view.run('curves.hold');
    p.session.run({ t: 'letters.set', letter: 'A', text: '9' });
    await p.live();
    const draw = async () => {
      p.view.run('output.export');
      await p.live();
      const file = parse((got.at(-1) as FileOutput).files[0]?.bytes ?? new Uint8Array());
      return { file, labels: of(file, 'label').map((s) => s.text) };
    };
    const whole = await draw();
    // Выбранная — снимок: на рисунке его частоты, а не текущей кривой
    p.view.selectSeries('freq', 'pin-1');
    const held = await draw();
    expect(held.labels).toEqual(p.model().plot?.labels.map((l) => richText(l.text)));
    expect(held.labels).not.toEqual(whole.labels);
    p.view.tab.plot.limits({ x: { from: -1.5, to: 0.5 }, y: [{ from: -1, to: 1 }] });
    const { file } = await draw();
    // Поле шире, чем выше: по x область раздвинута вокруг середины, точка (−1; j0) — по расчёту
    const [box, { left, right, top, bottom }] = [of(file, 'critical')[0]?.box, file.field];
    const scale = Math.min(right - left, bottom - top) / 2;
    expect(((box?.left ?? NaN) + (box?.right ?? NaN)) / 2).toBeCloseTo((left + right) / 2 - 0.5 * scale, 2);
    expect(((box?.top ?? NaN) + (box?.bottom ?? NaN)) / 2).toBeCloseTo((top + bottom) / 2, 2);
  });

  it('длинная легенда удлиняет рисунок, а поле остаётся прежним', () => {
    const shown = SHOWN.find(([name]) => name === 'uc-05: process')?.[1] as Plotted;
    const held = Array.from({ length: 8 }, (_, i): Plotted => ({ ...shown, series: `pin-${i}`, style: { role: 'main', index: i + 1 } }));
    const [few] = requestOf(shown, { held: held.slice(0, 1) });
    const [many] = requestOf(shown, { held });
    expect([few.widthMm, few.heightMm]).toEqual([165, 100]);
    expect(many.heightMm).toBeGreaterThan(100);
    const rows = new Set(many.layout.legend.map((row) => row.at.y)).size;
    // Одна строка — в обычной высоте, две — тоже
    expect(few.layout.field.height - many.layout.field.height).toBeLessThan(19);
    expect(many.heightMm).toBeCloseTo(100 + (rows - 2) * 4.7625, 6);
  });

  it('годограф и восемь снимков: одна запись на серию, рисунок сохраняется (R-4.6-1)', async () => {
    const p = open(example('uc-04.json'), 'roots');
    p.model().input.resize(600, 400);
    p.session.run({ t: 'params.set', patch: { pade: 10 } });
    await p.live();
    const got = spied(p) as FileOutput[];
    const draw = async () => {
      p.view.run('output.export');
      await p.live(800);
      return parse(got.at(-1)?.files[0]?.bytes ?? new Uint8Array());
    };
    // Ветви в окне различает цвет, на бумаге — одна запись и выход на границу
    const branches = p.model().plot?.curves.length ?? 0;
    expect(branches).toBeGreaterThan(5);
    expect(p.model().legend).toHaveLength(branches);
    expect(of(await draw(), 'legend').map((s) => s.text)).toEqual(['ветви', 'корни при нынешних значениях', 'выход на мнимую ось']);
    for (let i = 0; i < 8; i += 1) {
      p.view.run('curves.hold');
      p.session.run({ t: 'params.set', patch: { locusA: { from: '0', to: String(i + 2), step: '0.5' } } });
      await p.live(800);
    }
    expect(p.model().held).toBe(8);
    // При снимках цвет у серии один и в окне
    expect(p.model().legend).toHaveLength(9);
    const file = await draw();
    expect(got).toHaveLength(2);
    expect(file.height).toBeLessThan(200);
    tidy(file, 'годограф со снимками');
    const samples = of(file, 'sample').filter((s) => s.attributes['stroke-width'] !== '0.3');
    expect(new Set(samples.map((s) => s.attributes['stroke-dasharray'])).size).toBe(9);
  });

  it('годограф по K: полюсы, нули и выход на границу названы в легенде своими знаками', async () => {
    const p = open(example('uc-09.json'), 'analysis');
    p.view.selectView('analysis', 'rootLocusK');
    p.model().input.resize(600, 400);
    await p.live(800);
    const got = spied(p) as FileOutput[];
    p.view.run('output.export');
    await p.live(800);
    const file = parse(got[0]?.files[0]?.bytes ?? new Uint8Array());
    expect(of(file, 'legend').map((s) => s.text)).toEqual(['ветви', 'полюсы', 'нули', 'корни при нынешних значениях', 'выход на мнимую ось']);
    // Знак образца — тот же, что у отметок на поле: форма, размер, заливка
    const look = ({ box, attributes, lines }: { box: Box; attributes: Record<string, string>; lines: unknown[] }) =>
      [lines.length, (box.right - box.left).toFixed(1), attributes.fill].join();
    const [, , pole, zero, current, critical] = of(file, 'sample').map(look);
    const signs = new Set([pole, zero, current, critical]);
    expect(signs.size).toBe(4);
    expect(new Set(of(file, 'mark').map(look))).toEqual(signs);
  });

  it('легенда не поместилась и на высокий лист — сказано о ней, а не о размерах', async () => {
    const p = await start();
    const got = spied(p);
    const ask = core.ask.bind(core);
    const spy = vi.spyOn(core, 'ask').mockImplementation((request, ...rest) =>
      request.kind === 'figureLayout' ? { ok: false, problem: { msg: 'MSG-023', args: {}, severity: 'error' } } : ask(request, ...rest),
    );
    p.view.run('output.picture');
    await p.live();
    spy.mockRestore();
    expect(got).toEqual([]);
    expect(read(p.view.notices).map((n) => n.text.title + n.text.text).join()).toContain('легенда не помещается');
  });

  it('легенда не выше листа', () => {
    const text = [{ text: 'слово '.repeat(20), style: 'normal' as const }];
    const legend = Array.from({ length: 46 }, () => ({ style: { role: 'main' as const, index: 0 }, held: false, text }));
    const size = defaultSize(core, false, legend);
    expect(size.heightMm).toBe(500);
    expect(core.ask({ kind: 'figureLayout', ...size, yLabels: [], legend: legend.map((l) => l.text) }).ok).toBe(true);
  });

  it('в легенде те же линия и знак, что на поле (R-4.6-2)', () => {
    const loci = SHOWN.filter(([, { diagram }]) => diagram.kind === 'rootLocus' || diagram.kind === 'rootLocusK');
    expect(loci.length).toBeGreaterThan(4);
    for (const [name, shown] of loci) {
      const [request, columns] = requestOf(shown);
      const file = parse(filesOf(request, columns)[0] ?? new Uint8Array());
      const looks = (kind: string) =>
        new Set(of(file, kind).map(({ attributes: a }) => [a['stroke-dasharray'], a['stroke-width'], a.fill].join()));
      const [line, sign] = of(file, 'sample');
      expect(looks('curve'), name).toEqual(new Set([[line?.attributes['stroke-dasharray'], line?.attributes['stroke-width'], 'none'].join()]));
      // Корни — маркеры ветви, того же размера и заливки, что в легенде
      expect(looks('marker'), name).toEqual(new Set([[undefined, '0.3', sign?.attributes.fill].join()]));
      const wide = (box?: Box) => (box ? box.right - box.left : NaN);
      const markers = of(file, 'marker').flatMap(({ lines }) => lines.map((l) => Math.max(...l.map(([x]) => x)) - Math.min(...l.map(([x]) => x))));
      const roots = shown.diagram.marks.filter((m) => m.kind === 'root').length;
      expect(markers.length, name).toBeGreaterThanOrEqual(Math.min(roots, 5));
      expect(Math.max(...markers), name).toBeCloseTo(wide(sign?.box), 2);
      // Отдельной отметкой — только корни самой системы, по одной на ветвь
      // (дальний корень бывает и за полем)
      const now = shown.diagram.marks.filter((m) => m.kind === 'current').length;
      const drawn = request.marks.filter((m) => m.kind === 'root').length;
      expect(drawn > 0, name).toBe(now > 0);
      expect(drawn, name).toBeLessThanOrEqual(now);
      expect(request.marks.some((m) => m.kind === 'current'), name).toBe(false);
    }
  });

  it('у снимка L и φ — разными штрихами, и в легенде тоже (R-4.6-10)', () => {
    const shown = SHOWN.find(([name]) => name === 'uc-04: bode')?.[1] as Plotted;
    const [request, columns] = requestOf(shown, { held: [{ ...shown, series: 'pin-1', style: { role: 'main', index: 1 } }] });
    const file = parse(filesOf(request, columns)[0] ?? new Uint8Array());
    const dashes = (kind: string) => of(file, kind).filter((s) => s.attributes['stroke-width'] !== '0.3').map((s) => s.attributes['stroke-dasharray']);
    expect(dashes('sample')).toEqual([undefined, '2 1', '3 1.5', '1.5 0.75']);
    expect(dashes('curve').reverse()).toEqual(dashes('sample'));
  });

  it('пока кривые считаются или устарели, команды недоступны, и причина названа', async () => {
    const p = await start();
    const got = spied(p);
    const all = ['output.picture', 'output.export', 'output.csv', 'edit.copyPicture'] as const;
    const states = () => all.map((id) => [read(p.view.commands)[id].enabled, read(p.view.commands)[id].reason]);
    expect(states()).toEqual(all.map(() => [true, undefined]));
    p.session.run({ t: 'settings.set', patch: { autoRecalc: false } });
    p.session.run({ t: 'letters.set', letter: 'A', text: '2' });
    await p.live();
    expect(p.model().status).toBe('stale');
    expect(states()).toEqual(all.map(() => [false, 'Кривые ещё не посчитаны']));
    p.view.run('output.picture');
    p.view.run('edit.copyPicture');
    p.view.outputs.csv(p.view.tab);
    await p.live();
    expect(got).toEqual([]);
    expect(read(p.view.notices).map((n) => n.text.title)).toContain('Кривые ещё не посчитаны');
    p.view.recalc();
    expect(states()[0]?.[0]).toBe(false);
    await p.live();
    expect(states()).toEqual(all.map(() => [true, undefined]));
    // У таблицы рисовать нечего
    p.view.selectView('freq', 'freqTable');
    await p.live();
    expect(states()[0]?.[0]).toBe(false);
  });

  it('копируется PNG, Ctrl+C — только на диаграмме', async () => {
    const p = await start();
    const got = spied(p);
    const press = { code: 'KeyC', mod: true, shift: false, alt: false, repeat: false };
    expect(p.view.press(press, 'properties')).toBe(false);
    expect(p.view.press(press, 'plot')).toBe(true);
    await p.live();
    expect(got).toHaveLength(1);
    const [output] = got;
    const png = output && 'png' in output ? output.png : new Uint8Array();
    expect([...png.slice(1, 4)]).toEqual([...'PNG'].map((c) => c.charCodeAt(0)));
  });

  it('кривые — всех серий на поле: серия в первой колонке, знак — из настроек (FR-OUT-020)', async () => {
    const p = await start();
    const got = spied(p) as FileOutput[];
    p.view.run('curves.hold');
    p.session.run({ t: 'letters.set', letter: 'A', text: '3' });
    await p.live();
    const lines = async (sign: 'comma' | 'dot') => {
      p.session.run({ t: 'settings.set', patch: { csvSign: sign } });
      p.view.run('output.csv');
      await p.live();
      const output = got.at(-1);
      expect(output).toMatchObject({ kind: 'curves', name: 'lah', files: [{ format: 'csv' }] });
      // TextDecoder знак BOM снимает сам
      return new TextDecoder().decode(output?.files[0]?.bytes).trimEnd().split('\n');
    };
    // Выбор серии состава не меняет
    p.view.selectSeries('freq', 'pin-1');
    const comma = await lines('comma');
    expect(comma[0]).toBe('серия;кривая;параметр;x;y;код');
    const [current, held] = p.model().series.map(({ title }) => richText(title));
    expect(current).not.toBe(held);
    const rows = comma.slice(1).map((line) => line.split(';'));
    expect([...new Set(rows.map(([series]) => series))]).toEqual([current, held]);
    expect([...new Set(rows.map(([, curve]) => curve))]).toEqual(['Lраз(ω), A = 3', 'φраз(ω), A = 3', 'Lраз(ω), A = 1', 'φраз(ω), A = 1']);
    // Числа каждой серии — её собственные, без потери цифр
    for (const { diagram, columns, series } of p.view.tab.plot.sources) {
      const own = rows.filter(([name]) => name === (series === 'pin-1' ? held : current)).map((row) => row.slice(3, 5).map((v) => Number(v.replace(',', '.'))));
      const want = diagram.curves.flatMap((c) => Array.from(columns[c.x] ?? [], (x, i) => [x, columns[c.y]?.[i]]));
      expect(own).toEqual(want);
    }
    expect((await lines('dot'))[0]).toBe('серия,кривая,параметр,x,y,код');
  });

  it('негодные размеры ядро отклоняет: MSG-023', () => {
    const shown = made([0, 1], [0, 1]);
    expect(() => requestOf(shown, { size: { widthMm: 39, heightMm: 60 } })).toThrow(/MSG-023/);
    const [request, columns] = requestOf(shown);
    const { meta } = core.run(jobOf({ kind: 'figure', ...request, widthMm: 39 }, columns));
    expect(meta).toMatchObject({ t: 'failed', problem: { msg: 'MSG-023' } });
  });
});
