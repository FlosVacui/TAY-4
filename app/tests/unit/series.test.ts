// Серия: снимок — вариант системы. Ядро настоящее, сеанс — тот же, что в программе.
import { describe, expect, it } from 'vitest';
import type { Envelope, JobRequest, SyncCore, SyncReply } from '../../contract';
import { CoreClient } from '../../contract';
import { createStand } from '../../dev/stand';
import { STATES } from '../../dev/states';
import { Dispatcher } from '../../core-host';
import type { SessionParams, Variant } from '../../session';
import { DEFAULT_VARIANT, POSITIONS, DirectClient, Session, parseCommand } from '../../session';
import type { ParamModel, SeriesModel, TabId } from '../../view';
import { AppView, CURRENT, richText } from '../../view';
import { HELD_BYTES } from '../../view/app-view';
import { typeInfo } from '../../view/elements';
import { paramOf } from '../../view/params';
import { PINS_AT_ONCE } from '../../view/pin-runner';
import { COMPARED } from '../../view/series';
import { TABS } from '../../view/studies';
import { UC03, core, engine, open, read } from './real';
import { EXAMPLES } from './schemas';
import { FakeClock, channel } from './tools';

type Page = ReturnType<typeof open>;

function example(name: string): Variant {
  const answer = core.ask({ kind: 'parseVariant', name }, [], [EXAMPLES.get(name) ?? new Uint8Array()]);
  const reply = (answer.ok ? answer.reply : null) as SyncReply | null;
  if (reply?.kind !== 'parseVariant') throw new Error(`пример ${name} не прочитан`);
  return reply.variant as unknown as Variant;
}

const letter = async (p: Page, text: string) => {
  p.session.run({ t: 'letters.set', letter: 'A', text });
  await p.live();
};
const RANGE = { from: '1', to: '2', step: '1' };
const hold = async (p: Page) => {
  p.view.run('curves.hold');
  await p.live();
};
const show = async (p: Page, tab: TabId, view: string, patch: Partial<SessionParams> = {}) => {
  p.view.selectTab(tab);
  p.view.selectView(tab, view);
  p.model(tab).input.resize(600, 500);
  if (Object.keys(patch).length > 0) p.session.run({ t: 'params.set', patch });
  await p.live();
  return p.model(tab);
};
const names = (p: Page, tab: TabId = 'freq') => p.model(tab).series.map((s) => richText(s.title));
const get = (p: Page, id: string, tab: TabId = 'freq') => p.model(tab).series.find((s) => s.id === id) as SeriesModel;
const words = ({ position, symbol, name, value, unit }: ParamModel) =>
  [position ?? '', richText(symbol) || name, value, unit].filter(Boolean).join(' ');
/** Клетка показателя серии. */
const value = (p: Page, series: string, id: string) => {
  const [section] = read(p.view.indicators).sections;
  const at = section?.columns.findIndex((c) => c.id === id) ?? -1;
  const cell = section?.rows.find((r) => r.series === series)?.cells[at];
  return cell?.text ?? cell?.reason;
};

describe('снимок — вариант системы', () => {
  it('виден во всех исследованиях, у каждого — свои числа', async () => {
    const p = open(example('uc-04.json'), 'freq');
    await letter(p, '0.1755');
    await show(p, 'freq', 'nyquist');
    await hold(p);
    await letter(p, '0.702');
    expect(p.model().series.map((s) => s.id)).toEqual([CURRENT, 'pin-1']);
    expect(names(p)).toEqual(['τ = 0,702', 'τ = 0,1755']);
    expect([value(p, 'pin-1', 'phaseMargin'), value(p, CURRENT, 'phaseMargin')]).toEqual(['17,9°', '\u221232,5°']);
    // Снимок закреплён в «Найквисте», а в «Процессе» и «Корнях» — свои кривая и показатели
    const process = await show(p, 'process', 'process');
    expect(process.plot?.curves.map((c) => c.series)).toEqual([CURRENT, 'pin-1']);
    expect(value(p, 'pin-1', 'overshoot')).toMatch(/^\d/);
    expect(value(p, CURRENT, 'overshoot')).toMatch(/неустойчива/i);
    const roots = await show(p, 'roots', 'rootTable');
    expect(roots.table).toBeDefined();
    expect(value(p, 'pin-1', 'stabilityDegree')).not.toBe(value(p, CURRENT, 'stabilityDegree'));
    expect(p.model('roots').series.map((s) => s.stability?.state)).toEqual(['unstable', 'stable']);
    expect(get(p, CURRENT, 'roots').stability?.text).toMatch(/^неустойчива, 2 корня справа/);
  });

  it('считается, когда исследование открыли, и после текущей; не больше двух сразу', async () => {
    const p = timed(example('uc-04.json'), 100);
    for (const a of ['0', '0.1', '0.2', '0.3']) {
      p.session.run({ t: 'letters.set', letter: 'A', text: a });
      p.view.run('curves.hold');
    }
    p.session.run({ t: 'letters.set', letter: 'A', text: '0.4' });
    p.view.selectTab('process');
    await p.live(60);
    // Текущая ещё считается: снимки ждут, и это видно
    expect(p.asked('process')).toEqual(['0.4']);
    expect(p.model('process').series.map((s) => s.pending)).toEqual([true, true, true, true, true]);
    await p.live(60);
    expect(p.asked('process')).toHaveLength(1 + PINS_AT_ONCE);
    // Правка текущей не ждёт снимков и их не отменяет
    p.session.run({ t: 'letters.set', letter: 'A', text: '0.5' });
    await p.live(120);
    expect(p.model('process').series[0]).toMatchObject({ pending: false, stale: false });
    await p.live(600);
    expect(p.model('process').series.some((s) => s.pending)).toBe(false);
    expect(p.asked('process').sort()).toEqual(['0', '0.1', '0.2', '0.3', '0.4', '0.5']);
    // «Корни» не открывали: там не считалось ничего
    expect(p.asked('rootLocus')).toEqual([]);
  });

  it('снимок, равный текущему, второй раз не считается', async () => {
    const p = timed(example('uc-04.json'), 50);
    p.view.selectView('freq', 'nyquist');
    await p.live(300);
    const before = p.asked('nyquist').length;
    p.view.run('curves.hold');
    await p.live(300);
    expect(p.asked('nyquist')).toHaveLength(before);
    expect(p.model('freq').series[1]).toMatchObject({ same: true, pending: false, differences: [] });
  });

  it('два снимка с одним вопросом к виду считаются раз', async () => {
    const p = timed(example('uc-04.json'), 50);
    // Точка размыкания ЛАЧХ на годограф не влияет
    p.view.run('curves.hold');
    p.session.run({ t: 'params.set', patch: { openBode: 'x' } });
    p.view.run('curves.hold');
    p.session.run({ t: 'letters.set', letter: 'A', text: '0.4' });
    p.view.selectView('freq', 'nyquist');
    await p.live(300);
    expect(p.model('freq').series.map((s) => s.pending)).toEqual([false, false, false]);
    // Сама текущая, пока она была при этом A, и один раз — на оба снимка
    expect(p.asked('nyquist').filter((a) => a !== '0.4')).toHaveLength(2);
  });

  it('все отличия — без сокращений, по частям', async () => {
    const p = open(example('uc-04.json'), 'freq');
    await letter(p, '0.1755');
    await show(p, 'freq', 'nyquist', { mode: 'compat11', pade: 2 });
    await hold(p);
    p.session.run({ t: 'params.set', patch: { mode: 'main', pade: 4, openNyquist: 'x' } });
    p.session.run({ t: 'edit.param', position: 'R', type: 3, index: 0, text: '2' });
    p.session.run({ t: 'edit.param', position: 'W', type: 5, index: 0, text: '3' });
    p.session.run({ t: 'edit.type', position: 'H', type: 3 });
    p.session.run({ t: 'edit.swap' });
    await letter(p, '0.3');
    expect(get(p, 'pin-1').differences.map(words)).toEqual([
      expect.stringMatching(/ τ 0,1755 с$/),
      expect.stringMatching(/^W K /),
      'R K 4,07396',
      'H Тип звена Безынерционное',
      'H K 1',
      'Порядок блоков R → N',
      'Режим Совместимость 1.1',
      'Порядок Паде 2',
      'Размыкание h',
    ]);
    // Обозначение, название, значение и единица — порознь
    expect(get(p, 'pin-1').differences[0]).toMatchObject({ value: '0,1755', unit: 'с' });
  });

  it('буква в одном параметре названа его именем, в нескольких — своим', async () => {
    const p = open(UC03, 'freq');
    expect(names(p)).toEqual(['K = 1']);
    p.session.run({ t: 'edit.param', position: 'R', type: 10, index: 0, text: 'A' });
    expect(names(p)).toEqual(['A = 1']);
    const { param } = read(p.view.values).letters[0] ?? {};
    expect(param).toMatchObject({ name: 'A', value: '1', unit: '' });
    expect(read(p.view.scheme).blocks.find((b) => b.position === 'R')?.params.map(words)).toEqual(['R T A']);
  });

  it('подпись коротка, пока букв хватает; одинаковые буквы — первое отличие', async () => {
    const p = open(UC03, 'freq');
    await letter(p, '2');
    await hold(p);
    p.session.run({ t: 'edit.param', position: 'R', type: 10, index: 0, text: '3' });
    await p.live();
    expect(names(p)).toEqual(['K = 2', 'K = 2, R: T = 1,17']);
    p.session.run({ t: 'edit.param', position: 'W', type: 5, index: 2, text: '0.5' });
    await p.live();
    expect(names(p)[1]).toMatch(/^K = 2, W: T1 = 0,73…$/);
    await letter(p, '4');
    expect(names(p)).toEqual(['K = 4', 'K = 2']);
    // Без букв в схеме — первое отличие, а его нет — номер
    const q = open(example('uc-01.json'), 'freq');
    await hold(q);
    expect(names(q)).toEqual(['текущий', 'снимок 1']);
  });
});

describe('числа снимка', () => {
  const VIEWS: [TabId, string][] = [
    ['freq', 'nyquist'],
    ['freq', 'magnitude'],
    ['freq', 'freqTable'],
    ['process', 'process'],
    ['roots', 'rootTable'],
    ['roots', 'rootLocus'],
    ['analysis', 'harmonic'],
  ];
  for (const name of [...EXAMPLES.keys()].filter((n) => n.startsWith('uc-')).sort()) {
    it(`${name}: равны тем, что были у варианта, пока он был текущим`, async () => {
      const p = open(example(name), 'freq');
      p.session.run({ t: 'params.set', patch: { timeTo: '20' } });
      await p.live();
      /** Показатели серии во всех видах: число, а нет его — причина. */
      const all = async (series: string) => {
        const out: Record<string, string[]> = {};
        for (const [tab, view] of VIEWS) {
          await show(p, tab, view);
          const [section] = read(p.view.indicators).sections;
          const rows = section?.rows.filter((r) => r.series === series) ?? [];
          // Столбцы у текущей и снимка бывают разные: пустые — не о нём
          // И стоят они в другом порядке
          out[view] = rows.flatMap((r) =>
            r.cells.flatMap((c, i) => (c.text ?? c.reason ? [`${section?.columns[i]?.id}: ${c.text ?? c.reason}`] : [])).sort(),
          );
        }
        return out;
      };
      const own = await all(CURRENT);
      expect(Object.values(own).flat().length).toBeGreaterThan(5);
      p.view.run('curves.hold');
      // Другая система: другое усиление R и другая буква
      p.session.run({ t: 'edit.type', position: 'R', type: 3 });
      p.session.run({ t: 'edit.param', position: 'R', type: 3, index: 0, text: '0.37' });
      p.session.run({ t: 'edit.param', position: 'R', type: 3, index: 1, text: '0.11' });
      p.session.run({ t: 'letters.set', letter: 'A', text: '0.123' });
      await p.live();
      expect(await all('pin-1')).toEqual(own);
      expect(await all(CURRENT)).not.toEqual(own);
    });
  }
});

describe('выбор серии', () => {
  it('показывает отметки и дугу запаса выбранной, ничего не считая', async () => {
    const p = timed(example('uc-04.json'), 20);
    p.session.run({ t: 'letters.set', letter: 'A', text: '0.1755' });
    p.view.selectView('freq', 'nyquist');
    p.model('freq').input.resize(600, 500);
    p.session.run({ t: 'params.set', patch: { marginArc: true } });
    p.view.run('curves.hold');
    p.session.run({ t: 'letters.set', letter: 'A', text: '0' });
    await p.live(400);
    const arc = () => [...(p.model('freq').plot?.guides.find((g) => g.kind === 'marginArc')?.line ?? [])].slice(-2);
    const owners = () => new Set(p.model('freq').plot?.marks.map((m) => m.series));
    const [was, asked] = [arc(), p.count()];
    expect([p.model('freq').selected, [...owners()]]).toEqual([CURRENT, [CURRENT]]);
    p.view.selectSeries('freq', 'pin-1');
    await p.live(100);
    expect([p.model('freq').selected, [...owners()]]).toEqual(['pin-1', ['pin-1']]);
    expect(arc()).not.toEqual(was);
    expect(p.count()).toBe(asked);
    // Полоса, сетка, отметки — вид, а не правка
    p.session.run({ t: 'settings.set', patch: { grid: false } });
    p.session.run({ t: 'params.set', patch: { band: 'two' } });
    await p.live(200);
    expect(p.model('freq').selected).toBe('pin-1');
  });

  it('любая правка, снятие и другой файл возвращают его на текущую; у вкладок выбор свой', async () => {
    const p = open(example('uc-04.json'), 'freq');
    await letter(p, '0.1755');
    await hold(p);
    await letter(p, '0.3');
    const pick = () => p.view.selectSeries('freq', 'pin-1');
    const chosen = (tab: TabId = 'freq') => p.model(tab).selected;
    for (const edit of [
      () => p.session.run({ t: 'letters.set', letter: 'A', text: '0.4' }),
      () => p.session.run({ t: 'edit.param', position: 'R', type: 3, index: 0, text: '2' }),
      () => p.session.run({ t: 'history.undo' }),
      () => p.session.run({ t: 'params.set', patch: { pade: 6 } }),
    ]) {
      pick();
      p.view.selectSeries('process', 'pin-1');
      expect([chosen(), chosen('process')]).toEqual(['pin-1', 'pin-1']);
      edit();
      expect([chosen(), chosen('process')]).toEqual([CURRENT, CURRENT]);
    }
    pick();
    p.view.selectTab('process');
    expect([chosen(), chosen('process')]).toEqual(['pin-1', CURRENT]);
    get(p, 'pin-1').remove?.();
    expect(chosen()).toBe(CURRENT);
    // Чужое имя выбор не меняет
    p.view.selectSeries('freq', 'pin-99');
    expect(chosen()).toBe(CURRENT);
    p.view.run('curves.hold');
    p.view.selectSeries('freq', 'pin-2');
    p.session.load({ variant: UC03, file: { name: 'x.json' } });
    await p.live();
    expect(p.model('freq')).toMatchObject({ selected: CURRENT, series: [{ id: CURRENT }] });
  });

  it('щелчок и стрелки называют серию под указателем', async () => {
    const p = open(example('uc-04.json'), 'freq');
    await letter(p, '0.1755');
    await show(p, 'freq', 'nyquist');
    await hold(p);
    await letter(p, '0.702');
    const { plot, input } = p.model();
    const line = plot?.curves.find((c) => c.series === 'pin-1')?.lines[0] ?? new Float32Array();
    const at = 2 * Math.floor(line.length / 4);
    expect(input.click(line[at] ?? 0, line[at + 1] ?? 0, false)).toBe('pin-1');
    expect(p.model().plot?.cursors[0]?.series).toBe('pin-1');
    expect(input.key('up', false)).toBe(CURRENT);
    expect(input.click(599, 1, false)).toBeNull();
    // Число снимка ставит курсор на его кривую, даже когда она лежит под текущей
    get(p, 'pin-1').restore?.();
    await p.live();
    const [section] = read(p.view.indicators).sections;
    section?.rows.find((r) => r.series === 'pin-1')?.cells[0]?.goTo?.();
    expect(p.model().plot?.cursors[0]?.series).toBe('pin-1');
  });
});

describe('предел, семейство, «Сделать текущим»', () => {
  it('восемь вручную; девятый и повтор — с причиной', async () => {
    const p = open(UC03, 'freq');
    const command = () => read(p.view.commands)['curves.hold'];
    for (let i = 1; i <= 8; i += 1) {
      await letter(p, String(i));
      expect(command().enabled).toBe(true);
      p.view.run('curves.hold');
      expect(command()).toMatchObject({ enabled: false, reason: i < 8 ? 'Этот вариант уже закреплён.' : expect.any(String) });
    }
    await letter(p, '9');
    expect(command()).toMatchObject({ enabled: false, reason: 'Закреплено 8 вариантов — это предел. Снимите один из них.' });
    p.view.run('curves.hold');
    expect(p.session.snapshot.pins).toHaveLength(8);
    expect(p.session.run({ t: 'letters.set', letter: 'A', text: '8' }).ok).toBe(true);
    expect(p.session.run({ t: 'pins.hold', resume: null })).toMatchObject({ ok: false, problem: { reason: 'pinRepeated' } });
    p.view.run('edit.undo');
    expect(read(p.view.notices).at(-1)?.text.title).toContain('предел');
    // Сеанс держит предел сам: второе окно могло успеть раньше
    expect(p.session.run({ t: 'pins.hold', resume: null })).toMatchObject({ ok: false, problem: { reason: 'pinLimit' } });
    // Имя и стиль не переиспользуются и не съезжают
    get(p, 'pin-3').remove?.();
    p.view.run('curves.hold');
    await p.live();
    const all = p.model().series;
    expect(all.map((s) => s.id).slice(-2)).toEqual(['pin-8', 'pin-9']);
    expect(all.map((s) => s.style.index)).toEqual([0, 1, 2, 4, 5, 6, 7, 8, 3]);
  });

  it('семейство до двенадцати — одна группа вне предела, снимается целиком', async () => {
    const p = open(UC03, 'freq');
    for (const a of ['0.5', '0.6']) {
      await letter(p, a);
      p.view.run('curves.hold');
    }
    p.view.tab.family(Array.from({ length: 12 }, (_, i) => String(i + 1)));
    await p.live();
    const { series } = p.model();
    expect(series).toHaveLength(1 + 2 + 11);
    expect(new Set(series.slice(3).map((s) => s.group)).size).toBe(1);
    expect(p.session.snapshot.variant.letters.A).toBe('12');
    expect(series.every((s) => s.style.index > 0 || s.current)).toBe(true);
    for (const a of ['20', '21', '22', '23', '24', '25']) {
      await letter(p, a);
      expect(read(p.view.commands)['curves.hold'].enabled).toBe(true);
      p.view.run('curves.hold');
    }
    expect(p.session.snapshot.pins).toHaveLength(8 + 11);
    // Стилей у снимков восемь: семейство их не занимает
    const own = p.model().series.filter((s) => !s.group).map((s) => s.style.index);
    expect(own).toEqual([0, 1, 2, 3, 4, 5, 6, 7, 8]);
    series[5]?.remove?.();
    await p.live();
    expect(p.model().series.filter((s) => s.group)).toEqual([]);
    expect(p.model().series).toHaveLength(1 + 8);
    // Снятие — правка: одна отмена возвращает всю группу на место
    p.view.run('edit.undo');
    expect(p.session.snapshot.pins).toHaveLength(8 + 11);
    expect(p.model().series.map((s) => s.id)).toEqual(series.concat(p.model().series.slice(series.length)).map((s) => s.id));
    p.view.run('edit.redo');
    expect(p.session.snapshot.pins).toHaveLength(8);
    expect(p.session.run({ t: 'pins.family', texts: Array(13).fill('1'), range: RANGE })).toMatchObject({ ok: false });
  });

  it('«Сделать текущим» — одна отменяемая правка вместе с режимом; снимок остаётся', async () => {
    const p = open(example('uc-04.json'), 'freq');
    await letter(p, '0.1755');
    await show(p, 'freq', 'nyquist', { mode: 'compat11', pade: 2 });
    p.session.run({ t: 'edit.title', text: 'Моя схема' });
    await hold(p);
    const kept = value(p, 'pin-1', 'phaseMargin');
    p.session.run({ t: 'params.set', patch: { mode: 'main', pade: 4 } });
    p.session.run({ t: 'edit.param', position: 'R', type: 3, index: 0, text: '2' });
    p.session.run({ t: 'edit.title', text: 'Другое имя' });
    await letter(p, '0.5');
    const before = p.session.snapshot;
    p.view.selectSeries('freq', 'pin-1');
    get(p, 'pin-1').restore?.();
    await p.live();
    const now = p.session.snapshot;
    expect(now.variant).toMatchObject({ title: 'Другое имя', letters: { A: '0.1755' } });
    expect(now.params).toMatchObject({ mode: 'compat11', pade: 2 });
    expect(now.pins).toHaveLength(1);
    expect(now.undo).toEqual({ t: 'restore' });
    expect(p.model()).toMatchObject({ selected: CURRENT, series: [{}, { same: true, differences: [] }] });
    expect(value(p, CURRENT, 'phaseMargin')).toBe(kept);
    // Второй раз — уже нечего: ни записи, ни правки
    const { undo } = p.session.snapshot;
    get(p, 'pin-1').restore?.();
    expect(p.session.snapshot).toMatchObject({ variant: now.variant, params: now.params, undo });
    p.view.run('edit.undo');
    expect(p.session.snapshot.variant).toEqual(before.variant);
    expect(p.session.snapshot.params).toEqual(before.params);
    p.view.run('edit.redo');
    expect(p.session.snapshot.params).toMatchObject({ mode: 'compat11', pade: 2 });
    // Режим сменили уже после: отмена схемы его не трогает
    p.session.run({ t: 'params.set', patch: { mode: 'main', pade: 8 } });
    p.view.run('edit.undo');
    expect(p.session.snapshot.params).toMatchObject({ mode: 'main', pade: 8 });
  });

  it('под защитой от правки закрепить можно, вернуть — нельзя', async () => {
    const p = open(UC03, 'freq');
    p.view.run('scheme.lock');
    p.view.run('curves.hold');
    await p.live();
    expect(get(p, 'pin-1').restore).toBeUndefined();
    expect(get(p, 'pin-1').remove).toBeDefined();
    expect(p.session.run({ t: 'pins.restore', id: 'pin-1', resume: null })).toMatchObject({ ok: false, problem: { reason: 'locked' } });
    expect(p.session.run({ t: 'pins.family', texts: ['1', '2'], range: RANGE })).toMatchObject({ ok: false });
  });

  it('закрепить и снять — с отменой, но файла они не меняют', async () => {
    const p = open(UC03, 'freq');
    p.view.run('curves.hold');
    await letter(p, '2');
    p.view.run('curves.hold');
    p.session.setFile({ dirty: false });
    const ids = () => p.session.snapshot.pins.map((pin) => pin.id);
    get(p, 'pin-1').remove?.();
    expect([ids(), p.session.snapshot.undo]).toEqual([['pin-2'], { t: 'unhold' }]);
    p.view.run('curves.clear');
    expect(ids()).toEqual([]);
    p.view.run('edit.undo');
    expect(ids()).toEqual(['pin-2']);
    p.view.run('edit.undo');
    // Имя, место и стиль — прежние
    expect(p.session.snapshot.pins.map((pin) => [pin.id, pin.slot])).toEqual([['pin-1', 1], ['pin-2', 2]]);
    p.view.run('edit.undo');
    expect(ids()).toEqual(['pin-1']);
    expect(p.session.snapshot.file.dirty).toBe(false);
    p.view.run('edit.undo');
    expect(p.session.snapshot).toMatchObject({ variant: { letters: { A: '1' } }, file: { dirty: true } });
    await p.live();
    expect(p.model().series).toHaveLength(2);
  });

  it('семейство: заголовок группы, сколько готово, одна отмена на всё', async () => {
    const p = timed(UC03, 100);
    p.session.run({ t: 'letters.set', letter: 'A', text: '9' });
    p.view.selectView('freq', 'nyquist');
    p.model('freq').input.resize(800, 500);
    await p.live(150);
    p.view.tab.family(['1', '1.5', '2', '2.5'], { from: '1', to: '2.6', step: '0.5' });
    const group = () => p.model('freq').families[0];
    expect(richText(group()?.title ?? [])).toBe('Семейство A = 1…2,5 · 4 кривые');
    expect(group()).toMatchObject({ range: { from: '1', to: '2,6', step: '0,5' }, curves: 4, current: true, ready: 0, total: 3 });
    expect(p.model('freq').series.slice(1).every((s) => s.group === group()?.id)).toBe(true);
    await p.live(260);
    expect(group()?.ready).toBe(2);
    await p.live(200);
    expect(group()?.ready).toBe(3);
    // Стиль один на группу и не совпадает ни с одним снимком; значения — у концов кривых
    const styles = p.model('freq').series.map((s) => s.style.role);
    expect(styles).toEqual(['main', 'family', 'family', 'family']);
    const words = [...(p.model('freq').plot?.labels ?? []), ...(p.model('freq').plot?.missed ?? [])].map((l) => richText(l.text));
    expect(words).toEqual(expect.arrayContaining(['A = 1', 'A = 1,5', 'A = 2']));
    // Текущую изменили — она уже не из семейства
    p.session.run({ t: 'letters.set', letter: 'A', text: '7' });
    expect(richText(group()?.title ?? [])).toBe('Семейство A = 1…2 · 3 кривые');
    expect(group()).toMatchObject({ curves: 3, current: false });
    p.view.run('edit.undo');
    expect(group()?.curves).toBe(4);
    p.view.run('edit.undo');
    expect(p.session.snapshot).toMatchObject({ pins: [], variant: { letters: { A: '9' } } });
    p.view.run('edit.redo');
    group()?.remove();
    expect(p.model('freq').families).toEqual([]);
    expect(p.session.snapshot.variant.letters.A).toBe('2.5');
  });

  it('у разных систем стили разные: восемь снимков и семейство', async () => {
    const p = open(UC03, 'freq');
    for (let i = 1; i <= 8; i += 1) {
      await letter(p, String(i));
      p.view.run('curves.hold');
    }
    p.view.tab.family(['10', '11', '12']);
    await p.live();
    // Снимок после семейства берёт свободный стиль снимков; новое семейство — вместо прежнего
    get(p, 'pin-4').remove?.();
    p.view.run('curves.hold');
    p.view.tab.family(['20', '21', '22']);
    await p.live();
    expect(p.model().families).toHaveLength(1);
    const styles = p.model().series.map((s) => (s.style.role === 'family' ? 'family' : String(s.style.index)));
    expect(new Set(styles).size).toBe(1 + 8 + 1);
    // И на поле: семейство рисуется своим стилем, снимки — своими
    await show(p, 'freq', 'bode');
    const drawn = p.model().plot?.curves.filter((c) => c.style.role === 'family') ?? [];
    expect(drawn.map((c) => c.style.second ?? false)).toEqual([false, true, false, true]);
  });
});

describe('чьи данные', () => {
  it('готовый текст есть у всех исследований', async () => {
    const p = open(example('uc-04.json'), 'freq');
    await letter(p, '0.1755');
    await hold(p);
    await letter(p, '0.3');
    const whose = (tab: TabId) => richText(p.model(tab).whose);
    expect(whose('freq')).toBe('Текущий · τ = 0,3');
    p.view.selectSeries('freq', 'pin-1');
    expect(whose('freq')).toBe('Снимок · τ = 0,1755');
    await show(p, 'system', 'tf');
    expect(whose('system')).toBe('Текущий · τ = 0,3');
    // Перебор: букву, которую он меняет сам, не называет
    await show(p, 'routh', 'routhGrid');
    p.view.selectSeries('routh', 'pin-1');
    expect(whose('routh')).toBe('Текущий');
    expect(whose('minimum')).toBe('Текущий');
    p.view.tab.family(['0.1', '0.2']);
    await p.live();
    p.view.selectSeries('roots', 'pin-2');
    expect(whose('roots')).toBe('Семейство · τ = 0,1');
    // Букв нет — и называть нечего
    const q = open(example('uc-01.json'), 'freq');
    expect(richText(q.model().whose)).toBe('Текущий');
  });

  it('таблица и формулы — выбранной серии', async () => {
    const p = open(UC03, 'roots');
    await show(p, 'roots', 'rootTable');
    const rows = (tab: TabId = 'roots') => p.model(tab).table?.rows.map((r) => r.cells.map((c) => c.text));
    const own = rows();
    await hold(p);
    await letter(p, '5');
    expect(rows()).not.toEqual(own);
    p.view.selectSeries('roots', 'pin-1');
    expect(rows()).toEqual(own);
    expect(p.model('roots').subject).toBe('A = 1');
    const gain = () => p.model('system').formulas?.find((f) => f.name.map((t) => t.text).join('').startsWith('W'))?.text;
    await show(p, 'system', 'tf');
    const now = gain();
    p.view.selectSeries('system', 'pin-1');
    expect(gain()).not.toBe(now);
  });
});

describe('клавиши', () => {
  it('Esc в поле ввода счёта не останавливает; команда с клавиши фокус не двигает', async () => {
    const p = timed(UC03, 200);
    const wishes: unknown[] = [];
    p.view.onFocus((wish) => wishes.push(wish));
    await p.live(300);
    p.model('freq').input.resize(600, 500);
    p.model('freq').input.key('right', false);
    p.view.recalc();
    await p.live(50);
    const press = (code: string, area: 'values' | 'settings' | 'properties' | 'plot', mod = false, shift = false) =>
      p.view.press({ code, mod, shift, alt: false, repeat: false }, area);
    for (const area of ['values', 'properties', 'settings'] as const) press('Escape', area);
    expect(p.view.tab.busy).toBe(true);
    // И курсор остаётся: он не этого поля
    expect(p.model('freq').plot?.cursors).toHaveLength(1);
    press('F9', 'values');
    press('KeyP', 'values', true, true);
    press('KeyZ', 'values', true);
    expect(wishes).toEqual([]);
    press('Escape', 'plot');
    expect(p.view.tab.busy).toBe(false);
  });
});

describe('состояния снимка', () => {
  it('в одном исследовании отказ, в другом — кривая; место причины — не на текущей схеме', async () => {
    const p = open(UC03, 'freq');
    p.session.run({ t: 'edit.type', position: 'N', type: 3 });
    p.session.run({ t: 'edit.param', position: 'N', type: 3, index: 0, text: '1' });
    p.session.run({ t: 'edit.param', position: 'N', type: 3, index: 1, text: '0.1' });
    await letter(p, '5');
    await hold(p);
    p.session.run({ t: 'edit.type', position: 'N', type: 1 });
    await letter(p, '1');
    // Переходная по корням у нелинейной системы не строится: это ответ ядра
    await show(p, 'analysis', 'stepByRoots');
    expect(p.model('analysis').status).toBe('ready');
    const refused = get(p, 'pin-1', 'analysis');
    expect(refused.pending).toBe(false);
    expect(refused.problem?.text.text).toContain('только у линейной системы');
    expect(refused.problem?.goTo).toBeUndefined();
    // Причина с местом: запаздывание в W снимка, а выбрать можно только своё W
    const late = open(example('uc-04.json'), 'analysis');
    await hold(late);
    await letter(late, '0');
    await show(late, 'analysis', 'stepByRoots');
    const { problem: why } = get(late, 'pin-1', 'analysis');
    expect([why?.problem.at?.position, why?.goTo]).toEqual(['W', undefined]);
    // Наоборот: текущая не линеаризуется, а снимок — да, и кривая его есть
    const harmonic = await show(p, 'analysis', 'harmonic');
    expect(harmonic.status).toBe('empty');
    expect(harmonic.plot?.curves.every((c) => c.series === 'pin-1')).toBe(true);
    expect(get(p, 'pin-1', 'analysis').problem).toBeUndefined();
    // Не строится по смыслу — без уведомления: это не ошибка
    p.view.run('curves.clear');
    await letter(p, '2');
    await hold(p);
    p.session.run({ t: 'edit.type', position: 'N', type: 3 });
    const count = read(p.view.notices).length;
    await p.live();
    expect(get(p, 'pin-2', 'analysis').problem?.problem.reason).toBe('harmonicNotIncluded');
    expect(read(p.view.notices)).toHaveLength(count);
  });

  it('Esc прерывает и снимки; прерванные досчитывает F9, готовые — нет', async () => {
    const p = timed(example('uc-04.json'), 100);
    for (const a of ['0', '0.1', '0.2']) {
      p.session.run({ t: 'letters.set', letter: 'A', text: a });
      p.view.run('curves.hold');
    }
    p.session.run({ t: 'letters.set', letter: 'A', text: '0.4' });
    p.view.selectView('freq', 'nyquist');
    await p.live(260);
    expect(p.model('freq').series.map((s) => s.pending)).toEqual([false, false, false, true]);
    expect(read(p.view.status).busy).toBe(true);
    p.view.escape('plot');
    await p.live(300);
    const [, first, , last] = p.model('freq').series;
    expect(last).toMatchObject({ pending: false, problem: { problem: { reason: 'interrupted' } } });
    expect(first?.problem).toBeUndefined();
    expect(p.view.tab.busy).toBe(false);
    const before = p.asked('nyquist').length;
    p.view.recalc();
    await p.live(400);
    expect(p.model('freq').series.every((s) => !s.pending && !s.problem)).toBe(true);
    // Текущая — по просьбе, и один прерванный снимок
    expect(p.asked('nyquist')).toHaveLength(before + 2);
  });

  it('правка без автопересчёта прерывает текущую, а снимки считаются дальше', async () => {
    const p = timed(example('uc-04.json'), 100);
    p.view.selectView('freq', 'nyquist');
    await p.live(150);
    p.view.run('calc.auto');
    p.session.run({ t: 'letters.set', letter: 'A', text: '0.4' });
    p.view.run('curves.hold');
    await p.live(50);
    expect(p.model('freq').series[1]?.pending).toBe(true);
    // Текущую посчитали по F9 и тут же изменили
    p.view.recalc();
    p.session.run({ t: 'letters.set', letter: 'A', text: '0.5' });
    await p.live(200);
    expect(p.model('freq').status).toBe('stale');
    expect(p.model('freq').series[1]?.pending).toBe(false);
    expect(p.model('freq').series[1]?.problem).toBeUndefined();
  });

  it('долгое место одно: снимок уступает его текущей и считается заново', async () => {
    const p = timed(example('uc-04.json'), 100, 0, true);
    p.view.selectView('freq', 'nyquist');
    await p.live(150);
    // Два снимка с готовым ответом и третий, которого ещё не считали
    for (const text of ['0.4', '0.5']) {
      p.view.run('curves.hold');
      p.session.run({ t: 'letters.set', letter: 'A', text });
      if (text === '0.4') await p.live(130);
    }
    p.view.run('curves.hold');
    p.session.run({ t: 'letters.set', letter: 'A', text: '0.7' });
    await p.live(130);
    expect(p.model('freq').series.map((s) => s.pending)).toEqual([false, false, false, true]);
    expect(p.load()).toEqual({ waiting: 0, running: 1 });
    p.session.run({ t: 'letters.set', letter: 'A', text: '0.6' });
    await p.live(20);
    // Место сразу у текущей, снимок ждёт
    expect(p.asked('nyquist').at(-1)).toBe('0.6');
    expect(p.load()).toEqual({ waiting: 0, running: 1 });
    await p.live(300);
    expect(p.model('freq').series.some((s) => s.pending || s.problem)).toBe(false);
  });

  it('снятый в пути снимок не возвращается, его счёт отменён', async () => {
    const p = timed(example('uc-04.json'), 100);
    p.view.selectView('freq', 'nyquist');
    p.model('freq').input.resize(600, 500);
    p.view.run('curves.hold');
    p.session.run({ t: 'letters.set', letter: 'A', text: '0.4' });
    await p.live(130);
    expect(p.load().running).toBe(1);
    p.view.run('curves.clear');
    expect(p.load().running).toBe(0);
    await p.live(200);
    expect(p.model('freq').series).toHaveLength(1);
    expect(p.model('freq').legend).toHaveLength(1);
  });

  it('виды без сравнения: снимки в списке есть, причина названа, счёта нет', async () => {
    const p = timed(UC03, 10);
    p.view.run('curves.hold');
    p.session.run({ t: 'letters.set', letter: 'A', text: '3' });
    p.view.selectTab('routh');
    await p.live(200);
    const { series, noCompare, summary } = p.model('routh');
    expect(series).toHaveLength(2);
    expect(series[1]).toMatchObject({ pending: false });
    expect([noCompare, summary]).toEqual(['Этот вид варианты не сравнивает: он сам перебирает значения. Показан текущий.', []]);
    expect(p.asked('routhGrid')).toHaveLength(1);
    expect(p.model('freq').noCompare).toBe('');
  });

  it('два главных показателя есть у каждого вида, который сравнивает', async () => {
    const relay: Variant = example('uc-07.json');
    for (const { id: tab, views } of TABS) {
      for (const { id } of views) {
        const wanted = COMPARED[id];
        if (!wanted) continue;
        const p = open(id === 'harmonic' || id === 'describingFunction' ? relay : { ...UC03, letters: { A: '2' } }, tab);
        const m = await show(p, tab, id);
        expect(m.summary).toEqual([...wanted]);
        const columns = read(p.view.indicators).sections[0]?.columns.map((c) => c.id) ?? [];
        expect(wanted.filter((name) => !columns.includes(name)), id).toEqual([]);
      }
    }
  });

  it('процесс: своё окно и сдвиг «Продолжить», полоса — общая', async () => {
    const p = open({ ...UC03, letters: { A: '2.0370' } }, 'process');
    await show(p, 'process', 'process', { timeTo: '10' });
    p.view.run('calc.continue');
    await p.live();
    await hold(p);
    expect(get(p, 'pin-1', 'process').same).toBe(true);
    p.session.run({ t: 'params.set', patch: { timeTo: '5' } });
    await p.live();
    expect(get(p, 'pin-1', 'process').differences.map(words)).toEqual(['Окно процесса 10…20 с']);
    const points = p.model('process').plot?.curves.find((c) => c.series === 'pin-1');
    expect(points?.lines.length).toBeGreaterThan(0);
  });
});

describe('второе окно и память', () => {
  it('список общий, выбор и счёт — свои', async () => {
    const session = new Session(1, core, { variant: example('uc-04.json') });
    const [a, b] = [windowOf(session), windowOf(session)];
    a.view.selectView('freq', 'nyquist');
    b.view.selectTab('process');
    a.view.run('curves.hold');
    session.run({ t: 'letters.set', letter: 'A', text: '0.4' });
    await a.live(300);
    await b.live(300);
    const ids = (w: typeof a, tab: TabId) => read(w.view.model(tab)).series.map((s) => s.id);
    expect([ids(a, 'freq'), ids(b, 'process')]).toEqual([[CURRENT, 'pin-1'], [CURRENT, 'pin-1']]);
    a.view.selectSeries('freq', 'pin-1');
    expect(read(b.view.model('freq')).selected).toBe(CURRENT);
    // Сняли в одном — нет и в другом
    b.view.run('curves.clear');
    expect(ids(a, 'freq')).toEqual([CURRENT]);
    expect(read(a.view.model('freq')).selected).toBe(CURRENT);
  });

  it('давно не открытые исследования забываются, когда ответы не помещаются', async () => {
    const p = timed(example('uc-04.json'), 5, HELD_BYTES / 2.5);
    p.view.run('curves.hold');
    p.session.run({ t: 'letters.set', letter: 'A', text: '0.4' });
    for (const view of ['nyquist', 'bode', 'magnitude']) {
      p.view.selectView('freq', view);
      await p.live(100);
    }
    const before = p.asked('nyquist').length;
    p.view.selectView('freq', 'nyquist');
    await p.live(100);
    // Первый вид забыт и посчитан снова, последний — нет
    expect(p.asked('nyquist').length).toBe(before + 1);
    const magnitude = p.asked('magnitude').length;
    p.view.selectView('freq', 'magnitude');
    await p.live(100);
    expect(p.asked('magnitude')).toHaveLength(magnitude);
  });
});

describe('доработка по RV-6.0a-1', () => {
  const texts = (p: Page, tab: TabId) => p.model(tab).plot?.labels.map((l) => richText(l.text)) ?? [];
  const owners = (p: Page, tab: TabId) => p.model(tab).plot?.marks.map((m) => `${m.series} ${m.kind}`) ?? [];
  const params = (p: Page) => p.session.snapshot.params;
  const ids = (p: Page) => p.session.snapshot.pins.map((pin) => pin.id);

  it('R-6.0a-1: закрепили — отметки и подписи текущей на месте; у равных снимков — выбранного', async () => {
    const p = open(example('uc-05.json'), 'process');
    await show(p, 'process', 'process', { timeTo: '40' });
    const [marks, labels] = [owners(p, 'process'), texts(p, 'process')];
    expect(marks.length).toBeGreaterThan(1);
    expect(labels.some((text) => text.startsWith('tр'))).toBe(true);
    await hold(p);
    expect([owners(p, 'process'), texts(p, 'process')]).toEqual([marks, labels]);
    p.view.selectSeries('process', 'pin-1');
    expect(owners(p, 'process')).toEqual(marks.map((m) => m.replace(CURRENT, 'pin-1')));
    expect(texts(p, 'process')).toEqual(labels);
    // И цвет у них — снимка, хотя ответ у обоих один
    expect(new Set(p.model('process').plot?.marks.map((m) => m.style.index))).toEqual(new Set([1]));
  });

  it('R-6.0a-2: закрепить и снять не стирают «Повторить»', async () => {
    const p = open(example('uc-04.json'), 'freq');
    const a = () => p.session.snapshot.variant.letters.A;
    await letter(p, '0.2');
    await letter(p, '0.3');
    p.view.run('edit.undo');
    p.view.run('curves.hold');
    expect([a(), p.session.snapshot.redo]).toEqual(['0.2', { t: 'letter', letter: 'A' }]);
    p.view.run('edit.redo');
    expect([a(), ids(p)]).toEqual(['0.3', ['pin-1']]);
    p.view.run('edit.undo');
    get(p, 'pin-1').remove?.();
    p.view.run('edit.redo');
    expect([a(), ids(p)]).toEqual(['0.3', []]);
    // Снятие отменили и сняли снова вручную: повторять его уже нечего
    p.view.run('edit.undo');
    p.view.run('edit.undo');
    expect(p.session.snapshot.redo).toEqual({ t: 'unhold' });
    get(p, 'pin-1').remove?.();
    expect(p.session.snapshot.redo).toEqual({ t: 'letter', letter: 'A' });
    p.view.run('edit.redo');
    expect([a(), ids(p)]).toEqual(['0.3', []]);
    // И обратно — тем же путём
    p.view.run('edit.undo');
    p.view.run('edit.undo');
    expect([a(), ids(p)]).toEqual(['0.2', ['pin-1']]);
  });

  it('повтор закрепления после другого закрепления не нарушает предела и стилей', async () => {
    const p = open(UC03, 'freq');
    for (let i = 1; i <= 8; i += 1) {
      await letter(p, String(i));
      p.view.run('curves.hold');
    }
    await letter(p, '9');
    p.view.run('edit.undo');
    p.view.run('edit.undo');
    expect(ids(p)).toHaveLength(7);
    p.session.run({ t: 'pins.hold', resume: null });
    expect(ids(p)).toHaveLength(8);
    // Прежнее закрепление не повторяется, а правка после него — да
    p.view.run('edit.redo');
    expect([ids(p).length, p.session.snapshot.variant.letters.A, p.session.snapshot.redo]).toEqual([8, '9', null]);
    expect(new Set(p.session.snapshot.pins.map((pin) => pin.slot)).size).toBe(8);
    // Семейство отменили, закрепили текущую, вернули семейство: снимок остался
    p.view.run('curves.clear');
    p.view.tab.family(['1', '2', '3']);
    p.view.run('edit.undo');
    p.view.run('curves.hold');
    const [mine] = ids(p);
    p.view.run('edit.redo');
    expect(p.session.snapshot.pins.map((pin) => (pin.group ? 'семейство' : pin.id))).toEqual([mine, 'семейство', 'семейство']);
    p.view.run('edit.undo');
    expect(ids(p)).toEqual([mine]);
  });

  it('R-6.0a-3: отмена не даёт режима 1.1 с Паде 10', async () => {
    const p = open(example('uc-04.json'), 'freq');
    await show(p, 'freq', 'nyquist', { pade: 2 });
    await hold(p);
    p.session.run({ t: 'params.set', patch: { pade: 10 } });
    get(p, 'pin-1').restore?.();
    p.session.run({ t: 'params.set', patch: { mode: 'compat11' } });
    p.view.run('edit.undo');
    await p.live();
    expect(params(p)).toMatchObject({ mode: 'compat11', pade: 2 });
    expect(p.model().status).toBe('ready');
    // Ни режим, ни Паде не трогали — возвращаются оба
    p.view.run('edit.redo');
    p.session.run({ t: 'params.set', patch: { mode: 'main' } });
    p.view.run('edit.undo');
    expect(params(p)).toMatchObject({ mode: 'main', pade: 10 });
  });

  it('R-6.0a-4: таблица снимка — только на нынешний вопрос; после «Стоп» её нет, и это названо', async () => {
    const p = open(example('uc-04.json'), 'roots');
    await letter(p, '0.1755');
    await show(p, 'roots', 'rootTable');
    await hold(p);
    await letter(p, '0.5');
    p.view.selectSeries('roots', 'pin-1');
    const rows = () => p.model('roots').table?.rows.map((r) => r.cells.map((c) => c.text));
    const closed = rows();
    expect(closed?.length).toBeGreaterThan(2);
    p.session.run({ t: 'params.set', patch: { rootsOf: 'openH' } });
    // Считается: прежних чисел уже нет
    expect(get(p, 'pin-1', 'roots')).toMatchObject({ pending: true, stale: true });
    expect([rows(), p.model('roots').notes, value(p, 'pin-1', 'stabilityDegree')]).toEqual([undefined, [], 'Идёт счёт']);
    p.view.run('calc.stop');
    expect(get(p, 'pin-1', 'roots')).toMatchObject({ pending: false, stale: true, problem: { problem: { reason: 'interrupted' } } });
    expect([rows(), value(p, 'pin-1', 'stabilityDegree')]).toEqual([undefined, expect.stringMatching(/прерван/i)]);
    // Вернули прежний вопрос — прежний ответ снова годится
    p.session.run({ t: 'params.set', patch: { rootsOf: 'closed' } });
    expect(get(p, 'pin-1', 'roots').stale).toBe(false);
    expect(rows()).toEqual(closed);
    p.session.run({ t: 'params.set', patch: { rootsOf: 'openH' } });
    await p.live();
    expect(rows()).not.toEqual(closed);
    expect(get(p, 'pin-1', 'roots')).toMatchObject({ pending: false, stale: false });
  });

  it('R-6.0a-4: полоса — прежняя кривая видна, пока считается новая, а чисел её нет', async () => {
    const p = timed(example('uc-05.json'), 100);
    p.session.run({ t: 'params.set', patch: { timeTo: '40' } });
    p.view.selectTab('process');
    p.model('process').input.resize(600, 500);
    p.view.run('curves.hold');
    p.session.run({ t: 'letters.set', letter: 'A', text: '1' });
    p.session.run({ t: 'edit.param', position: 'R', type: 10, index: 0, text: '0.5' });
    await p.live(400);
    p.view.selectSeries('process', 'pin-1');
    const field = () => {
      const { plot } = p.model('process');
      const own = plot?.curves.filter((c) => c.series === 'pin-1').map((c) => c.stale ?? false);
      return [own, plot?.marks.length, plot?.labels.length, plot?.guides.some((g) => g.kind === 'band')];
    };
    expect(field()).toEqual([[false], expect.any(Number), 2, true]);
    const row = () => read(p.view.indicators).sections[0]?.rows.find((r) => r.series === 'pin-1')?.cells.map((c) => c.text);
    p.session.run({ t: 'params.set', patch: { band: 'two' } });
    await p.live(40);
    expect(field()).toEqual([[true], 0, 0, false]);
    expect(row()?.every((text) => text === null)).toBe(true);
    p.view.escape('plot');
    await p.live(100);
    // Прервано: прежняя кривая ответом не притворяется
    expect(field()[0]).toEqual([]);
    expect(row()?.every((text) => text === null)).toBe(true);
    // Новый вопрос снимает «прервано»: снимок считается сам
    p.session.run({ t: 'params.set', patch: { second: 'u' } });
    await p.live(400);
    expect(p.model('process').series[1]).toMatchObject({ pending: false, stale: false });
    expect(p.model('process').series[1]?.problem).toBeUndefined();
    expect(row()?.some((text) => text !== null)).toBe(true);
  });

  it('R-6.0a-5: сменился только режим — файл не изменён', async () => {
    const p = open(example('uc-04.json'), 'freq');
    await hold(p);
    p.session.run({ t: 'params.set', patch: { mode: 'compat11' } });
    get(p, 'pin-1').restore?.();
    expect([params(p).mode, p.session.snapshot.file.dirty]).toEqual(['main', false]);
    p.view.run('edit.undo');
    expect([params(p).mode, p.session.snapshot.file.dirty]).toEqual(['compat11', false]);
    await letter(p, '0.4');
    p.session.setFile({ dirty: false });
    get(p, 'pin-1').restore?.();
    expect(p.session.snapshot.file.dirty).toBe(true);
  });

  it('R-6.0a-6: «Сделать текущим» возвращает и сдвинутое окно; «совпадает» — с учётом окна', async () => {
    const p = open(example('uc-04.json'), 'process');
    await letter(p, '0.1755');
    await show(p, 'process', 'process', { timeTo: '10' });
    const span = () => {
      const t = p.view.tab.runner.answer?.data.columns[0];
      return [t?.[0], t?.at(-1)];
    };
    p.view.run('calc.continue');
    await p.live();
    expect(span()).toEqual([10, 20]);
    // Сдвинутое окно — другой вариант процесса: оба закрепляются
    await hold(p);
    p.view.recalc();
    await p.live();
    expect(span()).toEqual([0, 10]);
    expect(get(p, 'pin-1', 'process').same).toBe(false);
    expect(read(p.view.commands)['curves.hold'].enabled).toBe(true);
    await letter(p, '0.4');
    get(p, 'pin-1', 'process').restore?.();
    await p.live();
    expect(span()).toEqual([10, 20]);
    expect(get(p, 'pin-1', 'process')).toMatchObject({ same: true, differences: [] });
    // Такой снимок уже есть: окно в счёт
    expect(read(p.view.commands)['curves.hold'].enabled).toBe(false);
    // Снимок с начальным окном возвращает и его
    p.view.recalc();
    await p.live();
    await hold(p);
    expect(read(p.view.commands)['curves.hold'].enabled).toBe(false);
    p.view.run('calc.continue');
    await p.live();
    // Окно сдвинули: такого снимка ещё нет — а есть pin-1
    expect(p.session.snapshot.pins).toHaveLength(2);
    get(p, 'pin-1', 'process').remove?.();
    expect(read(p.view.commands)['curves.hold'].enabled).toBe(true);
    get(p, 'pin-2', 'process').restore?.();
    await p.live();
    expect(span()).toEqual([0, 10]);
  });

  it('R-6.0a-7: окно названо и в линеаризации', async () => {
    const p = open(example('uc-08.json'), 'analysis');
    await show(p, 'analysis', 'harmonic', { timeTo: '50' });
    await hold(p);
    p.session.run({ t: 'params.set', patch: { timeTo: '15' } });
    await p.live();
    const pin = get(p, 'pin-1', 'analysis');
    expect(pin.differences.map(words)).toEqual(['Окно процесса 0…50 с']);
    expect(pin.same).toBe(false);
    const captions = read(p.view.indicators).sections[0]?.rows.filter((r) => r.series === 'pin-1').map((r) => richText(r.caption));
    expect(captions?.every((text) => text.includes('Окно процесса: 0…50 с'))).toBe(true);
    // Портрет от окна не зависит
    await show(p, 'analysis', 'phasePortrait');
    expect(get(p, 'pin-1', 'analysis')).toMatchObject({ same: true, differences: [] });
  });

  it('R-6.0a-8: таблица, кривые и рисунок в файл — выбранной серии', async () => {
    const p = timed(example('uc-04.json'), 0);
    p.session.run({ t: 'letters.set', letter: 'A', text: '0.1755' });
    p.view.selectView('freq', 'nyquist');
    p.model('freq').input.resize(600, 500);
    p.view.run('curves.hold');
    p.session.run({ t: 'letters.set', letter: 'A', text: '0.5' });
    await p.live(100);
    const last = async () => {
      await p.live(50);
      return p.seen.at(-1);
    };
    const own = p.view.tab.runner.answer?.data.meta.diagrams[0];
    p.view.outputs.csv(p.view.tab);
    expect(await last()).toMatchObject({ system: { letters: { A: '0.5' } }, study: { kind: 'curvesCsv', diagrams: [own] } });
    p.view.selectSeries('freq', 'pin-1');
    p.view.outputs.csv(p.view.tab);
    const csv = await last();
    expect(csv?.system.letters.A).toBe('0.1755');
    expect(csv?.study).not.toMatchObject({ diagrams: [own] });
    p.view.outputs.figure(p.view.tab, ['svg']);
    expect(await last()).toMatchObject({ system: { letters: { A: '0.1755' } }, study: { kind: 'figure' } });
    p.view.selectView('freq', 'freqTable');
    await p.live(100);
    const { study: held } = (p.view.outputs.table(p.view.tab), await last()) as JobRequest;
    p.view.selectSeries('freq', CURRENT);
    const { study: now } = (p.view.outputs.table(p.view.tab), await last()) as JobRequest;
    expect([held.kind, now.kind]).toEqual(['tableText', 'tableText']);
    expect(held).not.toEqual(now);
  });

  it('R-6.0a-9: единица — одна и только у числа', async () => {
    const p = open(example('uc-04.json'), 'freq');
    await hold(p);
    p.session.run({ t: 'edit.type', position: 'W', type: 3 });
    const list = get(p, 'pin-1').differences;
    expect(list.find((d) => richText(d.symbol) === 'τ')).toMatchObject({ name: 'Запаздывание', value: 'A', unit: '' });
    for (const position of POSITIONS) {
      for (let type = 1; type <= 21; type += 1) {
        typeInfo(position, type)?.params.forEach((_, i) => {
          const { name, unit } = paramOf(p.view.words, position, type, i, '2');
          expect(unit !== '' && name.endsWith(unit), `${position}${type}: ${name}`).toBe(false);
        });
      }
    }
  });

  it('R-6.0a-10: имя снимка одно и то же везде, номер — стиля', async () => {
    const p = open(example('uc-01.json'), 'freq');
    await show(p, 'freq', 'nyquist');
    await hold(p);
    get(p, 'pin-1').remove?.();
    await hold(p);
    expect(ids(p)).toEqual(['pin-2']);
    expect(names(p)[1]).toBe('снимок 1');
    const row = read(p.view.indicators).sections[0]?.rows.find((r) => r.series === 'pin-2');
    expect(richText(row?.caption ?? [])).toBe('снимок 1');
    expect(richText(p.model().legend[1]?.text ?? [])).toContain('снимок 1');
    // Буквы A в схеме нет: кривые семейства различает она сама
    p.view.tab.family(['1', '2']);
    await p.live();
    expect(names(p).slice(1)).toEqual(['снимок 1', 'A = 1']);
  });

  it('R-6.0a-11: выбранную кривую семейства можно закрепить, и новое семейство её не снимет', async () => {
    const p = open(UC03, 'freq');
    p.view.tab.family(['1', '2', '3']);
    await p.live();
    // Текущая — уже последняя кривая семейства, но это не снимок
    expect(read(p.view.commands)['curves.hold'].enabled).toBe(true);
    p.view.selectSeries('freq', 'pin-2');
    p.view.run('curves.hold');
    const held = () => p.session.snapshot.pins.filter((pin) => !pin.group).map((pin) => pin.variant.letters.A);
    expect(held()).toEqual(['2']);
    expect(read(p.view.commands)['curves.hold']).toMatchObject({ enabled: false, reason: 'Этот вариант уже закреплён.' });
    get(p, 'pin-1').hold?.();
    expect(held()).toEqual(['2', '1']);
    expect(get(p, 'pin-3').hold).toBeUndefined();
    p.view.tab.family(['7', '8']);
    expect(held()).toEqual(['2', '1']);
    expect(p.session.run({ t: 'pins.copy', id: 'pin-99' }).ok).toBe(true);
    expect(parseCommand({ t: 'pins.copy', id: 5 })).toBeNull();
  });

  it('R-6.0a-12: сколько закреплено и сколько можно', async () => {
    const p = open(UC03, 'freq');
    p.view.tab.family(['1', '2', '3']);
    await letter(p, '5');
    p.view.run('curves.hold');
    expect(p.model()).toMatchObject({ held: 1, limit: 8 });
    expect(p.model('minimum')).toMatchObject({ held: 1, limit: 8 });
  });

  it('R-6.0a-13: шаг счёта назван в отличиях', async () => {
    const p = open(UC03, 'process');
    await show(p, 'process', 'process', { step: '0.05' });
    await hold(p);
    p.session.run({ t: 'params.set', patch: { step: '0.01' } });
    expect(get(p, 'pin-1', 'process').differences.map((d) => d.value)).toEqual(['0,05']);
  });

  it('частота среза на узле сетки подписана один раз', async () => {
    const p = open(example('uc-04.json'), 'freq');
    await show(p, 'freq', 'nyquist', { marks: { from: '0.27857', to: '1.6714', step: '0.27857' } });
    const near = texts(p, 'freq').filter((text) => text.startsWith('ω = 1,67'));
    expect(near).toEqual(['ω = 1,6714']);
    // Отметки показателей сняты — частоту называет сетка
    p.session.run({ t: 'settings.set', patch: { indicatorMarks: false } });
    expect(texts(p, 'freq').filter((text) => text.startsWith('ω = 1,67'))).toEqual(['ω = 1,671']);
  });
});

describe('доработка по RV-6.0a-2', () => {
  const ids = (p: Page) => p.session.snapshot.pins.map((pin) => pin.id);
  const span = (p: Page) => {
    const t = p.view.tab.runner.answer?.data.columns[0];
    return [t?.[0], t?.at(-1)];
  };
  const press = async (p: Page, command: 'edit.undo' | 'edit.redo' | 'calc.continue') => {
    p.view.run(command);
    await p.live();
  };

  it('R-6.0a-14: окно процесса — в записи истории: возвращают и отмена, и повтор', async () => {
    const p = open(example('uc-04.json'), 'process');
    await letter(p, '0.1755');
    await show(p, 'process', 'process', { timeTo: '10' });
    await press(p, 'calc.continue');
    await hold(p);
    // У текущей перед «Сделать текущим» — своё окно, сдвинутое дважды
    await letter(p, '0.4');
    await press(p, 'calc.continue');
    await press(p, 'calc.continue');
    expect(span(p)).toEqual([20, 30]);
    get(p, 'pin-1', 'process').restore?.();
    await p.live();
    expect(span(p)).toEqual([10, 20]);
    await press(p, 'edit.undo');
    expect([p.session.snapshot.variant.letters.A, span(p)]).toEqual(['0.4', [20, 30]]);
    await press(p, 'edit.redo');
    expect([p.session.snapshot.variant.letters.A, span(p)]).toEqual(['0.1755', [10, 20]]);
    expect(get(p, 'pin-1', 'process')).toMatchObject({ same: true, differences: [] });
    // Длительность сменили вручную: это другой процесс, и прежнее окно к нему не относится
    p.session.run({ t: 'params.set', patch: { timeTo: '5' } });
    await press(p, 'edit.undo');
    expect(span(p)).toEqual([0, 5]);
    // Обычная правка окна не помнит: вернулись к букве — процесс с начала
    await press(p, 'calc.continue');
    await letter(p, '0.7');
    await press(p, 'edit.undo');
    expect(span(p)).toEqual([0, 5]);
  });

  it('R-6.0a-14: сменилось только окно — это тоже одна отмена, файл не изменён', async () => {
    const p = open(example('uc-04.json'), 'process');
    await show(p, 'process', 'process', { timeTo: '10' });
    await hold(p);
    await press(p, 'calc.continue');
    get(p, 'pin-1', 'process').restore?.();
    await p.live();
    expect([span(p), p.session.snapshot.undo, p.session.snapshot.file.dirty]).toEqual([[0, 10], { t: 'restore' }, false]);
    await press(p, 'edit.undo');
    expect([span(p), p.session.snapshot.undo]).toEqual([[10, 20], { t: 'hold' }]);
  });

  it('R-6.0a-15: семейство, которое ничего не меняет, записи не оставляет', async () => {
    const p = open(UC03, 'freq');
    await letter(p, '2');
    const family = (...texts: string[]) =>
      p.session.run({ t: 'pins.family', texts, range: { from: texts[0] ?? '', to: texts.at(-1) ?? '', step: '1' } });
    const { undo } = p.session.snapshot;
    family('2');
    expect(p.session.snapshot.undo).toBe(undo);
    family('1', '2');
    const { pins } = p.session.snapshot;
    // То же семейство ещё раз: ни записи, ни новых имён
    family('1', '2');
    expect(p.session.snapshot.pins).toBe(pins);
    p.view.run('edit.undo');
    expect(p.session.snapshot).toMatchObject({ pins: [], undo });
    // А убрать прежнее семейство одним значением — правка
    p.view.run('edit.redo');
    family('2');
    expect(p.session.snapshot).toMatchObject({ pins: [], undo: { t: 'family' } });
    p.view.run('edit.undo');
    expect(ids(p)).toHaveLength(1);
  });

  it('R-6.0a-15: пустых повторов нет, как бы снимки ни сняли', async () => {
    const p = open(UC03, 'freq');
    const two = async () => {
      for (const a of ['1', '3']) {
        await letter(p, a);
        p.view.run('curves.hold');
      }
    };
    await two();
    // Снять всё, отменить, снять те же по одному
    p.view.run('curves.clear');
    p.view.run('edit.undo');
    for (const id of ids(p)) p.session.run({ t: 'pins.remove', id });
    expect(p.session.snapshot.redo).toBeNull();
    // Закрепление забыто — забыто и его снятие
    p.view.run('curves.hold');
    p.view.run('curves.clear');
    p.view.run('edit.undo');
    p.view.run('edit.undo');
    p.session.run({ t: 'letters.set', letter: 'A', text: '3' });
    p.view.run('curves.hold');
    expect(p.session.snapshot.redo).toBeNull();
    // Семейство убрали одним значением, отменили и сняли его сами
    p.view.run('curves.clear');
    p.view.tab.family(['2', '3']);
    p.view.tab.family(['3']);
    p.view.run('edit.undo');
    p.view.run('curves.clear');
    expect(p.session.snapshot.redo).toBeNull();
  });

  it('R-6.0a-16: устарела текущая — помечена и её кривая; `same` — только при свежей', async () => {
    const p = open(example('uc-04.json'), 'freq');
    await letter(p, '0.1755');
    await show(p, 'freq', 'nyquist');
    await hold(p);
    const stale = () => p.model().plot?.curves.map((c) => [c.series, c.stale ?? false]);
    expect([stale(), get(p, 'pin-1').same]).toEqual([[[CURRENT, false], ['pin-1', false]], true]);
    await letter(p, '0.4');
    p.session.run({ t: 'settings.set', patch: { autoRecalc: false } });
    await letter(p, '0.1755');
    // На поле две разные кривые: прежняя текущей и снимок
    expect(p.model().series.map((s) => [s.stale, s.differences.length])).toEqual([[true, 0], [false, 0]]);
    expect([stale(), get(p, 'pin-1').same]).toEqual([[[CURRENT, true], ['pin-1', false]], false]);
    expect(p.model().plot?.marks.some((m) => m.series === CURRENT)).toBe(true);
    const before = p.model().plot;
    p.view.refresh();
    expect(p.model().plot).toBe(before);
    p.view.recalc();
    await p.live();
    expect([stale(), get(p, 'pin-1').same]).toEqual([[[CURRENT, false], ['pin-1', false]], true]);
  });

  it('R-6.0a-16: текущая не строится — прежние кривые и числа остаются с пометкой', async () => {
    const p = open(example('uc-08.json'), 'analysis');
    await show(p, 'analysis', 'harmonic');
    p.session.run({ t: 'edit.type', position: 'N', type: 1 });
    await p.live();
    const m = p.model('analysis');
    expect(m.problem?.problem.reason).toBe('harmonicNotIncluded');
    expect(m.plot?.curves.length).toBeGreaterThan(0);
    expect(m.plot?.curves.every((c) => c.stale)).toBe(true);
    expect([m.series[0]?.stale, read(p.view.indicators).sections[0]?.stale]).toEqual([true, true]);
  });

  it('R-6.0a-17: имя снимка одно в списке, легенде и показателях', async () => {
    const p = open(example('uc-08.json'), 'analysis');
    await show(p, 'analysis', 'harmonic');
    await hold(p);
    const all = () => {
      const legend = p.model('analysis').legend.filter((l) => l.held).map((l) => richText(l.text));
      const rows = read(p.view.indicators).sections[0]?.rows.filter((r) => r.series === 'pin-1').map((r) => richText(r.caption));
      return [...legend, ...(rows ?? [])];
    };
    for (const [patch, name] of [
      [{}, 'снимок 1'],
      [{ step: '0.05' }, 'Шаг счёта S: 0,01'],
      [{ step: '0.01', timeTo: '15' }, 'Окно процесса: подбирается'],
    ] as const) {
      p.session.run({ t: 'params.set', patch });
      await p.live();
      expect(names(p, 'analysis')[1]).toBe(name);
      expect(all().length).toBeGreaterThan(1);
      expect(all().filter((text) => !text.includes(name)), name).toEqual([]);
    }
    p.session.run({ t: 'params.set', patch: { timeTo: '' } });
    p.view.selectSeries('analysis', 'pin-1');
    expect(richText(p.model('analysis').whose)).toBe('Снимок 1');
    // С буквами шаг тоже назван: иначе подпись не отличить от текущей
    const q = open(UC03, 'freq');
    await show(q, 'freq', 'nyquist', { step: '0.05' });
    await hold(q);
    q.session.run({ t: 'params.set', patch: { step: '0.01' } });
    await q.live();
    expect(richText(q.model().legend[1]?.text ?? [])).toContain('шаг счёта 0,05');
  });
});

describe('стенд: группа «Сравнение»', () => {
  const state = async (id: string, tab: TabId) => {
    const spec = STATES.find((s) => s.id === id);
    if (!spec) throw new Error(id);
    const clock = new FakeClock();
    const stand = createStand(core, clock, spec.options);
    const pause = async (ms: number) => {
      for (let left = ms; left > 0; left -= 10) {
        for (let i = 0; i < 20; i += 1) await Promise.resolve();
        clock.tick(10);
      }
    };
    await pause(100);
    await spec.prepare?.(stand, pause);
    await pause(300);
    return { view: stand.view, model: read(stand.view.model(tab)) };
  };

  it('восемь снимков, семейство, выбранный', async () => {
    const eight = await state('special-series-eight', 'process');
    expect(eight.model.series).toHaveLength(9);
    expect(eight.model.series.some((s) => s.pending || s.problem)).toBe(false);
    expect(read(eight.view.commands)['curves.hold'].reason).toContain('предел');
    const family = await state('special-series-family', 'process');
    expect(richText(family.model.families[0]?.title ?? [])).toMatch(/· 7 кривых$/);
    expect(family.model.series.filter((s) => !s.group)).toHaveLength(2);
    const selected = await state('special-series-selected', 'freq');
    expect([selected.model.selected, richText(selected.model.whose)]).toEqual(['pin-1', 'Снимок · τ = 0,1755']);
  });

  it('отказ у снимка и снимки в очереди: текущая при этом готова', async () => {
    const refused = await state('special-series-refused', 'analysis');
    expect(refused.model.status).toBe('ready');
    expect(refused.model.series.map((s) => s.problem?.problem.reason)).toEqual([undefined, 'harmonicNotIncluded', 'overflow']);
    const pending = await state('special-series-pending', 'process');
    expect(pending.model.status).toBe('ready');
    expect(pending.model.series.map((s) => s.pending)).toEqual([false, true, true, true]);
  });
});

describe('команды сеанса', () => {
  it('чужое и лишнее не проходит', () => {
    const ok = (command: object) => parseCommand(command) !== null;
    expect(ok({ t: 'pins.hold', resume: null })).toBe(true);
    expect(ok({ t: 'pins.hold', resume: { from: '0', to: '10', shifts: 1, nodes: 2001 } })).toBe(true);
    expect(ok({ t: 'pins.hold' })).toBe(false);
    expect(ok({ t: 'pins.hold', resume: { from: '0' } })).toBe(false);
    expect(ok({ t: 'pins.family', texts: ['1', '2'], range: RANGE })).toBe(true);
    expect(ok({ t: 'pins.family', texts: ['1', '2'] })).toBe(false);
    expect(ok({ t: 'pins.family', texts: Array(13).fill('1'), range: RANGE })).toBe(false);
    expect(ok({ t: 'pins.remove', id: 7 })).toBe(false);
  });
});

/** Окно на общем сеансе; `delay` — сколько «считает» каждая задача, `extra` — байт к ответу. */
function windowOf(session: Session, delay = 0, extra = 0, long = false) {
  // Всё, кроме сводки, — долгое: так отвечает ядро о тяжёлом годографе
  const slow: SyncCore = {
    ask: (request, ...rest) =>
      long && request.kind === 'lane' ? ({ ok: true, reply: { kind: 'lane', lane: 'long' } } as never) : core.ask(request, ...rest),
  };
  const clock = new FakeClock();
  const seen: JobRequest[] = [];
  const real = engine(core);
  const [near, far] = channel();
  const dispatcher = new Dispatcher(
    {
      ...real,
      lane: ({ meta }) => (long && meta.study.kind !== 'summary' ? 'long' : 'fast'),
      start(request: Envelope<JobRequest>, emit) {
        seen.push(request.meta);
        let timer: unknown = null;
        real.start(request, (event) => {
          if (extra > 0 && event.t === 'done') event.result.columns.push({ byteLength: extra } as Float64Array);
          // Сводка быстрая и в программе
          timer = clock.setTimeout(() => emit(event), request.meta.study.kind === 'summary' ? 0 : delay);
        });
        return {
          cancel: () => {
            clock.clearTimeout(timer);
            emit({ t: 'cancelled' });
          },
        };
      },
    },
    clock,
    () => undefined,
  );
  dispatcher.connect(far);
  const client = new CoreClient();
  client.connect(near);
  const refuse = () => ({ ok: true as const, version: 0 });
  const view = new AppView({ session: new DirectClient(session, refuse), core: slow, client, clock, mac: false, version: '' });
  view.setCore({ t: 'ready' });
  const live = async (ms: number) => {
    for (let left = ms; left > 0; left -= 10) {
      for (let i = 0; i < 10; i += 1) await Promise.resolve();
      clock.tick(10);
    }
    for (let i = 0; i < 10; i += 1) await Promise.resolve();
  };
  return {
    session,
    view,
    live,
    model: (id: TabId) => read(view.model(id)),
    /** При каких A спрашивали этот вид. */
    asked: (kind: JobRequest['study']['kind']) => seen.filter((r) => r.study.kind === kind).map((r) => r.system.letters.A ?? ''),
    seen,
    count: () => seen.length,
    load: () => dispatcher.load,
  };
}
function timed(variant: Variant = DEFAULT_VARIANT, delay = 0, extra = 0, long = false) {
  return windowOf(new Session(1, core, { variant }), delay, extra, long);
}
