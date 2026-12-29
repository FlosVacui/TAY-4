// Рисунок в файл: числа на нём — числа ответа, места — те же, что у окна, ничего не
// наложено и не обрезано. Всё проверяется по готовому SVG.
import { describe, expect, it, vi } from 'vitest';
import type { DiagramKind } from '../../contract';
import { SCENARIOS } from '../../dev/samples';
import type { Plotted } from '../../plot';
import { plotted } from '../../plot';
import type { Output } from '../../view';
import { CURRENT, richText } from '../../view';
import type { Box } from './figure-tools';
import { filesOf, jobOf, made, of, overlap, parse, requestOf } from './figure-tools';
import { UC03, core, open, read } from './real';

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
      const marks = of(file, 'mark').map(({ box }) => [(box.left + box.right) / 2, (box.top + box.bottom) / 2]);
      expect(marks, name).toHaveLength(window?.marks.length ?? NaN);
      window?.marks.forEach(({ x, y }, i) => {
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
      '0.6 1.2',
      '0.6 1.2',
      '3 1.5',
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

  it('кривые — выбранной серии, со словами и знаком настроек', async () => {
    const p = await start();
    const got = spied(p) as FileOutput[];
    p.view.run('curves.hold');
    p.session.run({ t: 'letters.set', letter: 'A', text: '3' });
    await p.live();
    const lines = async (sign: 'comma' | 'dot', series: string) => {
      p.session.run({ t: 'settings.set', patch: { csvSign: sign } });
      p.view.selectSeries('freq', series);
      await p.live();
      p.view.run('output.csv');
      await p.live();
      const output = got.at(-1);
      expect(output).toMatchObject({ kind: 'curves', name: 'lah', files: [{ format: 'csv' }] });
      // TextDecoder знак BOM снимает сам
      return new TextDecoder().decode(output?.files[0]?.bytes).trimEnd().split('\n');
    };
    const own = await lines('comma', CURRENT);
    expect(own[0]).toBe('кривая;параметр;x;y;код');
    const answer = p.view.tab.runner.answer?.data;
    const points = answer?.meta.diagrams[0]?.curves.reduce((n, c) => n + (answer.columns[c.x]?.length ?? 0), 0);
    expect(own).toHaveLength(1 + (points ?? NaN));
    expect(own[1]).toMatch(/^Lраз\(ω\), A = 3;/);
    // Числа — без потери цифр
    const [, , x, y] = (own[5] ?? '').split(';').map((v) => Number(v.replace(',', '.')));
    expect([x, y]).toEqual([answer?.columns[0]?.[4], answer?.columns[1]?.[4]]);
    const held = await lines('dot', 'pin-1');
    expect(held[0]).toBe('кривая,параметр,x,y,код');
    expect(held[1]).toMatch(/^"Lраз\(ω\), A = 1",/);
  });

  it('негодные размеры ядро отклоняет: MSG-023', () => {
    const shown = made([0, 1], [0, 1]);
    expect(() => requestOf(shown, { size: { widthMm: 39, heightMm: 60 } })).toThrow(/MSG-023/);
    const [request, columns] = requestOf(shown);
    const { meta } = core.run(jobOf({ kind: 'figure', ...request, widthMm: 39 }, columns));
    expect(meta).toMatchObject({ t: 'failed', problem: { msg: 'MSG-023' } });
  });
});
