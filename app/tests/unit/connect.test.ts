// Окно целиком на настоящем ядре: вид, сеанс, диспетчер и WASM. Подставного
// здесь нет ничего, кроме часов.
import { describe, expect, it } from 'vitest';
import { CoreClient, problem } from '../../contract';
import type { Problem, WasmCore } from '../../contract';
import type { Engine, EngineEvent } from '../../core-host';
import { Dispatcher } from '../../core-host';
import type { Variant } from '../../session';
import { DEFAULT_VARIANT, DirectClient, Session } from '../../session';
import type { Readable, SliderModel, TabId, TabModel } from '../../view';
import { AppView, richText } from '../../view';
import { FakeClock, WORKING, channel } from './tools';
import { loadWasm } from './wasm';

const core = loadWasm();

const engine = (wasm: WasmCore): Engine => ({
  version: () => wasm.version(),
  lane: () => 'fast',
  start(request, emit) {
    const { meta, columns, blobs } = wasm.run(request);
    const end = { ...meta, coreMs: 1, ...('result' in meta && meta.result && { result: { meta: meta.result, columns, blobs } }) };
    queueMicrotask(() => emit(end as unknown as EngineEvent));
    return { cancel: () => undefined };
  },
});

/** UC-03, схема А. */
const UC03: Variant = {
  ...DEFAULT_VARIANT,
  letters: { A: '1' },
  elements: DEFAULT_VARIANT.elements.map((e) => {
    if (e.position === 'W') return { ...e, type: 5, params: ['A', '0', '0.73', '0.37'] };
    return e.position === 'R' ? { ...e, type: 10, params: ['1.17'] } : e;
  }),
};

const read = <T>(store: Readable<T>): T => {
  let value: T | undefined;
  store.subscribe((v) => (value = v))();
  return value as T;
};

function open(variant: Variant, tab: TabId) {
  const clock = new FakeClock();
  const session = new Session(1, core, { variant });
  const client = new CoreClient();
  const [near, far] = channel();
  new Dispatcher(engine(core), clock, () => undefined).connect(far);
  client.connect(near);
  const refuse = () => ({ ok: false as const, problem: problem('MSG-034', 'notReady') });
  const view = new AppView({ session: new DirectClient(session, refuse), core, client, clock, mac: false, version: '' });
  view.setCore({ t: 'ready' });
  view.selectTab(tab);
  const live = async (ms = 200) => {
    for (let left = ms; left > 0; left -= 20) {
      for (let i = 0; i < 10; i += 1) await Promise.resolve();
      clock.tick(20);
    }
    for (let i = 0; i < 10; i += 1) await Promise.resolve();
  };
  const model = (id = tab): TabModel => read(view.model(id));
  const slider = (at = 0) => read(view.values).letters[at]?.slider as SliderModel;
  return { session, view, live, model, slider };
}
const cells = ({ table }: TabModel) => (table?.rows ?? []).map((r) => r.cells.map((c) => c.text));

describe('UC-03 на настоящем ядре', () => {
  it('Раус и Гурвиц называют одну границу, «Принять» меняет A', async () => {
    const p = open(UC03, 'routh');
    p.session.run({ t: 'params.set', patch: { routhA: { from: '0', to: '12', step: '1' } } });
    await p.live();
    const m = p.model();
    expect(m.status).toBe('ready');
    expect(cells(m)).toHaveLength(13);
    expect(cells(m).slice(10)).toEqual([['10', '0'], ['11', '2'], ['12', '2']]);
    // Корни далеко от оси: пометок у клеток нет
    expect(m.table?.rows[3]?.cells[1]?.near).toBeUndefined();
    expect(m.notes).toEqual([]);
    expect(m.table?.rows[1]?.current).toBe(true);
    m.table?.rows[11]?.accept?.();
    await p.live();
    expect(p.session.snapshot.variant.letters.A).toBe('11');
    expect(read(p.view.status).stability?.text).toBe('Порядок 3: неустойчива, 2 корня справа');
    p.view.selectView('routh', 'hurwitz');
    await p.live();
    const hurwitz = p.model();
    expect(hurwitz.subject).toBe('A = 11');
    expect(cells(hurwitz).map((r) => r[1]?.startsWith('\u2212'))).toEqual([false, true, true]);
    expect(richText(hurwitz.table?.columns[1]?.label ?? [])).toBe('Δk');
  });

  it('передаточные функции и текст для копирования', async () => {
    const p = open(UC03, 'system');
    await p.live();
    const m = p.model();
    const of = (name: string) => m.formulas?.find((f) => richText(f.name) === name)?.text;
    expect(of('W(p)')).toBe('1/(0,2701·p^2 + 1,1·p + 1)');
    expect(of('D(p)')).toBe('0,316017·p^3 + 1,5571·p^2 + 2,27·p + 2');
    expect(m.notes).toEqual(['A = 1']);
    let copied = '';
    p.view.outputs.deliver = ({ bytes }) => (copied = new TextDecoder().decode(bytes));
    p.view.run('edit.copyLatex');
    expect(copied).toContain('W_{\\text{раз}}(p) = \\frac{');
  });

  it('D-разбиение: кривая η, граница — Kкр; отрезок — по значению буквы', async () => {
    const p = open(UC03, 'analysis');
    p.view.selectView('analysis', 'dPartition1');
    p.model().input.resize(560, 440);
    const field = () => p.model().settings.find((f) => f.id === 'partitionATo');
    // Поле пусто: 0…2·|A| подставляет ядро (FR-ANL-008)
    expect(field()?.text).toBe('');
    p.view.recalc();
    await p.live();
    expect(p.model().plot?.xTicks.at(-1)?.label).toBe('2,0');
    field()?.commit('12');
    p.view.recalc();
    await p.live();
    const m = p.model();
    expect(m.status).toBe('ready');
    expect(m.notes).toEqual(['Узлов: 200, устойчивых: 169.']);
    expect(m.plot?.curves[0]?.lines).toHaveLength(1);
    // Узлы у самого края поля тоже видны: 169 устойчивых точек
    expect(m.plot?.curves[1]?.markers).toHaveLength(2 * 169);
    expect(m.plot?.labels.map((l) => richText(l.text))).toEqual(['A = 10,185']);
    // По A и B строить нечего: B в звеньях нет
    p.view.selectView('analysis', 'dPartition2');
    await p.live();
    expect(p.model().problem?.problem.msg).toBe('MSG-036');
  });

  it('запаздывание: порядок и числа названы вместе с дробью Паде', async () => {
    const delayed = {
      ...UC03,
      elements: UC03.elements.map((e) => (e.position === 'W' ? { ...e, params: ['A', '0.3', '0.73', '0.37'] } : e)),
    };
    const p = open(delayed, 'routh');
    await p.live();
    expect(read(p.view.status).stability?.text).toBe('Порядок 7 (Паде 4): устойчива');
    expect(p.model().notes.join()).toContain('дробью Паде порядка 4');
  });

  it('отказ узла сетки: назван узел', async () => {
    const formula = {
      ...UC03,
      elements: UC03.elements.map((e) => (e.position === 'W' ? { ...e, type: 21, params: [], formula: '1/(A*(p+1))' } : e)),
    };
    const p = open(formula, 'routh');
    await p.live();
    expect(p.model().problem?.text.text).toMatch(/Отказ — в узле сетки A = 0\.$/);
  });

  it('что не подключено — так и говорит', async () => {
    const p = open(UC03, 'freq');
    await p.live();
    expect(p.model()).toMatchObject({ status: 'error', problem: { problem: { reason: 'notReady' } } });
    p.view.open('family');
    const form = read(p.view.dialog);
    if (form?.kind !== 'form') throw new Error('нет формы');
    form.ok();
    const after = read(p.view.dialog);
    expect(after?.kind === 'form' && after.problem?.problem.reason).toBe('notReady');
  });

  it('вариант по умолчанию: ошибка названа на схеме, устойчивость — «не собрана»', async () => {
    const p = open(DEFAULT_VARIANT, 'routh');
    await p.live();
    const w = read(p.view.scheme).blocks.find((b) => b.position === 'W');
    expect(w?.problem?.text).toMatchObject({ title: 'Неверно задан элемент системы', text: 'Звено: W.' });
    expect(read(p.view.status).stability?.state).toBe('unknown');
    expect(p.model().problem?.problem.msg).toBe('MSG-007');
  });
});

describe('две буквы', () => {
  const PLANE: Variant = {
    ...DEFAULT_VARIANT,
    letters: { A: '2', B: '1' },
    elements: DEFAULT_VARIANT.elements.map((e) => {
      if (e.position === 'W') return { ...e, type: 5, params: ['A', '0', '1', 'B'] };
      return e.position === 'R' ? { ...e, type: 6, params: ['1', '0'] } : e;
    }),
  };

  it('клетка A × B принимается вместе, звёздочка — только у точных корней', async () => {
    const p = open(PLANE, 'routh');
    const patch = { routhA: { from: '1', to: '3', step: '0.5' }, routhB: { from: '0.5', to: '1.5', step: '0.5' } };
    p.session.run({ t: 'params.set', patch });
    await p.live();
    const { table } = p.model();
    expect(table?.columns.map((c) => richText(c.label))).toEqual(['B', 'A = 1', 'A = 1,5', 'A = 2', 'A = 2,5', 'A = 3']);
    expect(cells(p.model())).toEqual([
      ['0,5', '0', '0', '0', '0', '0*'],
      ['1', '0', '0', '0*', '2', '2'],
      ['1,5', '0', '0', '2', '2', '2'],
    ]);
    const row = table?.rows[1];
    expect(row?.accept).toBeUndefined();
    expect(row?.cells[3]).toMatchObject({ code: 'border', near: 'near', current: true });
    table?.rows[2]?.cells[2]?.accept?.();
    await p.live();
    expect(p.session.snapshot.variant.letters).toEqual({ A: '1.5', B: '1.5' });
    expect(p.session.snapshot.undo).toEqual({ t: 'accept', letters: ['A', 'B'] });
  });
});

describe('ползунок на настоящем ядре', () => {
  const text = (reason?: { text: { title: string; text: string } }) => `${reason?.text.title} ${reason?.text.text}`;

  it('отрезок по умолчанию, движение, пересчёт видимого и «устарело» у остальных', async () => {
    const p = open(UC03, 'system');
    p.session.run({ t: 'letters.set', letter: 'A', text: '4' });
    await p.live();
    p.view.selectTab('routh');
    p.view.selectView('routh', 'hurwitz');
    await p.live();
    p.slider().toggle();
    expect(p.slider()).toMatchObject({ open: true, position: 100 });
    expect([p.slider().from.text, p.slider().to.text]).toEqual(['2', '6']);
    p.slider().start();
    for (const position of [120, 140, 150]) {
      p.slider().move(position);
      await p.live(40);
      expect(p.slider().position).toBe(position);
      expect(p.model('routh').status).toBe('ready');
    }
    p.slider().end();
    await p.live();
    // V = 2 + 4·150/200
    expect(p.session.snapshot.variant.letters.A).toBe('5');
    expect(p.model('routh')).toMatchObject({ status: 'ready', subject: 'A = 5' });
    expect(p.model('system').status).toBe('stale');
    expect(read(p.view.tabs).items.find((t) => t.id === 'system')?.status).toBe('stale');
    p.session.run({ t: 'history.undo' });
    expect(p.session.snapshot.variant.letters.A).toBe('4');
    p.session.run({ t: 'history.redo' });
    p.slider().revert();
    await p.live();
    expect(p.session.snapshot.variant.letters.A).toBe('4');
    expect(text(p.slider().problem)).toContain('Возвращено исходное значение');
  });

  it('на вкладке, которая ещё не считается, ползунок тоже работает', async () => {
    const p = open(UC03, 'freq');
    await p.live();
    p.slider().toggle();
    p.slider().start();
    p.slider().move(200);
    p.slider().end();
    await p.live(400);
    expect(p.session.snapshot.variant.letters.A).toBe('1.5');
    expect(read(p.view.notices)).toEqual([]);
  });

  it('система с этим значением не собирается: прежнее остаётся, причина названа', async () => {
    const p = open({ ...WORKING, letters: { A: '1', B: '-0.5' } }, 'routh');
    await p.live();
    const b = () => p.slider(1);
    b().toggle();
    b().to.commit('-1,5');
    b().from.commit('-0,5');
    expect([b().from.text, b().to.text, b().position]).toEqual(['\u22120,5', '\u22121,5', 0]);
    b().start();
    b().move(100);
    await p.live();
    expect(p.session.snapshot.variant.letters.B).toBe('-0.5');
    expect(text(b().problem)).toMatch(/^Значение \u22121 недопустимо В схеме остаётся \u22120,5\. 1 \+ R·G/);
    // Движок остаётся там, куда его поставили; отпустили — возвращается
    expect(b().position).toBe(100);
    b().move(110);
    await p.live();
    expect(p.session.snapshot.variant.letters.B).toBe('-1.05');
    expect(b().problem).toBeUndefined();
    b().end();
    expect(b().position).toBe(110);
  });

  it('негодное значение N и воздействия не записывается (М-K-137)', async () => {
    const variant = {
      ...WORKING,
      letters: { A: '1', B: '0' },
      elements: WORKING.elements.map((e) => {
        if (e.position === 'N') return { ...e, type: 3, params: ['1', '1'] };
        return e.position === 'f' ? { ...e, type: 5, params: ['1', '1'] } : e;
      }),
    };
    const s = new Session(1, core, { variant });
    const target = { by: 'param', position: 'f', type: 5, index: 0 } as const;
    s.run({ t: 'slider.start', gesture: 1, target });
    expect(s.run({ t: 'slider.move', gesture: 1, text: '0.5' })).toMatchObject({ ok: true });
    expect(s.run({ t: 'slider.move', gesture: 1, text: '0' })).toMatchObject({
      ok: false,
      problem: { msg: 'MSG-057', at: { position: 'f' }, args: { value: '0', old: '0.5' } },
    });
    expect(s.snapshot.variant.elements.find((e) => e.position === 'f')?.params[0]).toBe('0.5');
  });

  it('границы равны, значение вне отрезка, система и так не собирается', async () => {
    const p = open(UC03, 'routh');
    p.slider().toggle();
    p.slider().to.commit('0,5');
    expect(p.slider().problem?.problem.msg).toBe('MSG-040');
    expect(p.slider().to.text).toBe('1,5');
    p.session.run({ t: 'letters.set', letter: 'A', text: '9' });
    await p.live();
    expect(p.slider()).toMatchObject({ position: 200, problem: { problem: { msg: 'MSG-055' } } });
    const bad = open({ ...WORKING, letters: { A: '1', B: '-1' } }, 'routh');
    bad.slider(1).toggle();
    expect(bad.slider(1).problem?.problem).toMatchObject({ msg: 'MSG-053', reason: 'loopDegenerate' });
  });
});

describe('звено-формула', () => {
  it('поле проверяет ядро, вид показан при текущих буквах', async () => {
    const p = open({ ...UC03, letters: { A: '2' } }, 'system');
    p.session.run({ t: 'edit.type', position: 'W', type: 21 });
    const properties = () => read(p.view.properties);
    const field = () => properties()?.params.at(-1);
    expect(field()?.check('1/(p')).toMatchObject({ ok: false, char: 3, problem: { reason: 'formulaUnclosedParenthesis' } });
    expect(field()?.check('1/(p+A-2)').ok).toBe(true);
    field()?.commit('1/(p');
    await p.live();
    expect(read(p.view.notices)[0]?.text.title).toBe('Скобка не закрыта.');
    expect(properties()?.reduced).toMatchObject({ problem: { reason: 'formulaEmpty' } });
    field()?.commit('A/(p+1)*exp(-0.5*p)');
    await p.live();
    expect(properties()?.reduced).toMatchObject({ num: 0, den: 1, delay: '0,5', letters: 'A = 2' });
    p.session.run({ t: 'edit.formula', position: 'W', text: 'p+1' });
    await p.live();
    expect(properties()?.reduced).toMatchObject({ num: 1, den: 0, warning: expect.stringContaining('Звено: W') as string });
  });
});

describe('вопросы о файлах', () => {
  it('почему вариант не записан — одной строкой', () => {
    const p = open(UC03, 'routh');
    const args = { name: 'a.json' };
    p.session.setFile({ problem: problem('MSG-060', 'file_no_space', { args }) });
    expect(read(p.view.status).file.problem).toBe('Вариант не записан: На диске нет места.');
    p.session.setFile({ problem: problem('MSG-068', undefined, { args }) });
    expect(read(p.view.status).file.problem).toBe('Файл изменён другой программой. a.json: автозапись остановлена.');
  });

  it('ждут, пока открыт другой диалог; Esc — ответ «закрыли»', () => {
    const p = open(UC03, 'routh');
    const said: (string | null)[] = [];
    const ask = (reason: Problem) =>
      p.view.ask(reason, { 'dlg.replace': () => said.push('dlg.replace') }, () => said.push(null));
    p.view.open('calc');
    ask(problem('MSG-068', undefined, { args: { name: 'a.json' } }));
    ask(problem('MSG-027', 'not_json', { args: { name: 'b.json' } }));
    expect(read(p.view.dialog)?.kind).toBe('form');
    p.view.escape('dialog');
    const first = read(p.view.dialog);
    if (first?.kind !== 'message') throw new Error('нет вопроса');
    expect(first.buttons.map((b) => b.label)).toEqual(['Перечитать', 'Сохранить как…', 'Заменить']);
    first.buttons[2]?.run();
    expect(said).toEqual(['dlg.replace']);
    expect(read(p.view.dialog)).toMatchObject({ text: { title: 'Не удалось открыть вариант' } });
    p.view.escape('dialog');
    expect([said, read(p.view.dialog)]).toEqual([['dlg.replace', null], null]);
  });
});
