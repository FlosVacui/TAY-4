import { describe, expect, it } from 'vitest';
import { createStand } from '../../dev/stand';
import { STATES } from '../../dev/states';
import type { Variant } from '../../session';

import { richText } from '../../view';
import { UC03, cells, core, open as start, read } from './real';
import { FakeClock } from './tools';

function open(variant: Variant = UC03) {
  const p = start(variant, 'minimum');
  p.model().input.resize(560, 440);
  p.session.run({ t: 'params.set', patch: { minimumA: { from: '1', to: '4', step: '1' }, step: '0.1' } });
  return p;
}

describe('поиск минимума на настоящем ядре', () => {
  it('сам не запускается; F9 — лучшие, таблица и причины словами', async () => {
    const p = open();
    await p.live();
    expect(p.model()).toMatchObject({ status: 'empty', onDemand: true, actions: [] });
    p.view.recalc();
    await p.live();
    const { status, legend, plot, notes, actions } = p.model();
    expect([status, actions]).toEqual(['ready', ['calc.acceptBest']]);
    // Фон — без легенды и маркеров, лучшие — первыми цветами
    const quiet = plot?.curves.filter((c) => c.quiet) ?? [];
    expect(legend.length + quiet.length).toBe(plot?.curves.length);
    expect(legend.map((l) => richText(l.text)).join('; ')).toMatch(/лучший по .*I1.*: A = \d/);
    expect(legend.map((l) => l.style.index)).toEqual(legend.map((_, i) => i));
    expect(quiet.every((c) => c.markers.length === 0 && c.lines.length > 0)).toBe(true);
    expect(notes).toContain('Просчитано вариантов: 4 из 4.');
    expect(notes.find((n) => n.includes('на отрезке'))).toMatch(/Другой отрезок — задайте tрег\. Вариант: A = 4\.$/);
    p.view.selectView('minimum', 'minimumTable');
    await p.live();
    expect(p.model().status).toBe('ready');
    const rows = cells(p.model());
    expect(rows.map((row) => row[0])).toEqual(['1', '2', '3']);
    // Критерий и номер варианта — разные столбцы; номер — тот, что ждёт поле «Вариант №»
    expect(p.model().table?.columns.slice(0, 2).map((c) => richText(c.label))).toEqual(['Критерий', 'Вариант №']);
    const field = p.model().settings.find((f) => f.id === 'minimumVariant');
    field?.commit(rows[0]?.[1] ?? '');
    await p.live();
    expect(p.model().notes.at(-1)).toContain(`Вариант: A = ${rows[0]?.[2]}.`);
    field?.commit('');
    await p.live();
    expect(p.model().table?.rows[0]?.cells.filter((c) => c.code === 'best')).toHaveLength(1);
    // Полоса ±5 % — у процесса, здесь tр по корням
    const [section] = read(p.view.indicators).sections;
    expect(section?.columns.map((c) => richText(c.label))).toEqual(['I1', 'I2']);
  });

  it('«Принять лучший» — одна отменяемая правка, и итог от неё не устаревает', async () => {
    const p = open();
    p.view.recalc();
    await p.live();
    const [best] = p.view.tab.best ?? [];
    expect(best?.letter).toBe('A');
    read(p.view.commands)['calc.acceptBest'].run();
    await p.live();
    expect(p.session.snapshot.variant.letters.A).toBe(best?.text);
    expect(p.model().status).toBe('ready');
    p.view.run('edit.undo');
    await p.live();
    expect([p.session.snapshot.variant.letters.A, p.model().status]).toEqual(['1', 'ready']);
    // Под защитой команда недоступна
    p.view.run('scheme.lock');
    expect(read(p.view.commands)['calc.acceptBest'].enabled).toBe(false);
  });

  it('правка схемы и диапазона: итог помечен, сам не пересчитывается', async () => {
    const p = open();
    p.view.recalc();
    await p.live();
    const stale = () => [p.model().status, read(p.view.indicators).sections[0]?.stale];
    p.session.run({ t: 'edit.param', position: 'R', type: 10, index: 0, text: '1' });
    await p.live();
    expect(stale()).toEqual(['stale', true]);
    p.view.run('edit.undo');
    await p.live();
    expect(stale()).toEqual(['ready', false]);
    p.session.run({ t: 'params.set', patch: { minimumA: { from: '1', to: '5', step: '1' } } });
    await p.live();
    expect(stale()).toEqual(['stale', true]);
    expect(p.model().actions).toEqual([]);
  });

  it('чего нет в схеме и число знаков итога не старят; C в схеме — старит', async () => {
    const p = open();
    p.view.recalc();
    await p.live();
    const letter = async (name: 'C' | 'D', text: string) => {
      p.session.run({ t: 'letters.set', letter: name, text });
      await p.live();
      return p.model().status;
    };
    expect(await letter('C', '0.5')).toBe('ready');
    p.session.run({ t: 'params.set', patch: { digits: 7 } });
    await p.live();
    expect(p.model().status).toBe('ready');
    // И числа — уже с новыми знаками
    p.view.selectView('minimum', 'minimumTable');
    await p.live();
    expect(cells(p.model())[0]?.[3]).toMatch(/^\d,\d{6}$/);
    // C стоит в f: перебор берёт её значение
    p.session.run({ t: 'edit.param', position: 'f', type: 1, index: 0, text: 'C' });
    p.view.recalc();
    await p.live();
    const half = cells(p.model());
    expect(await letter('C', '1.17')).toBe('stale');
    p.view.recalc();
    await p.live();
    expect(p.model().status).toBe('ready');
    expect(cells(p.model())).not.toEqual(half);
    expect(await letter('D', '3')).toBe('ready');
  });

  it('медленный вариант не назван неустойчивым', async () => {
    const slow: Variant = {
      ...UC03,
      elements: UC03.elements.map((e) => {
        if (e.position === 'W') return { ...e, type: 21, params: [], formula: '1/(p+A)' };
        if (e.position === 'H') return { ...e, type: 1, params: ['0'] };
        return e.position === 'R' ? { ...e, type: 1, params: ['1'] } : e;
      }),
    };
    const p = open(slow);
    p.session.run({ t: 'params.set', patch: { minimumA: { from: '0.02', to: '0.1', step: '0.02' } } });
    p.view.recalc();
    await p.live();
    const notes = () => p.model().notes.join(' ');
    expect(notes()).toContain('Пропущено 1: неустойчивы или затухают слишком медленно — 1.');
    expect(notes()).toMatch(/на отрезке \[0; 50\] с, длиннее не бывает\..*Вариант: A = 0,04\./);
    p.model().settings.find((f) => f.id === 'minimumVariant')?.commit('0');
    await p.live();
    expect(notes()).toContain('Вариант № 0 неустойчив или затухает слишком медленно, кривой нет.');
    p.session.run({ t: 'settings.set', patch: { lang: 'en' } });
    await p.live();
    expect(notes()).toContain('unstable or decaying too slowly — 1.');
    expect(notes()).toContain('Variant No. 0 is unstable or decays too slowly, no curve.');
  });

  it('кривая любого варианта — сразу, без F9; номера вне сетки названы', async () => {
    const p = open();
    const ask = async (text: string) => {
      const field = p.model().settings.find((f) => f.id === 'minimumVariant');
      field?.commit(text);
      await p.live();
    };
    await ask('1');
    // Перебора ещё не было: просьба о кривой его не запускает
    expect(p.model().status).toBe('empty');
    await ask('');
    p.view.recalc();
    await p.live();
    const best = p.model().legend.length;
    await ask('3');
    expect(p.model().status).toBe('ready');
    expect(p.model().legend).toHaveLength(best);
    expect(p.model().notes.join(' ')).toMatch(/Вариант № 3: I₁ = \d,\d+/);
    await ask('99');
    expect(p.model().notes.join(' ')).toContain('Варианта № 99 нет: номера — от 0 до 3.');
  });

  it('отказы: нет букв, N без tрег', async () => {
    const plain = open({ ...UC03, elements: UC03.elements.map((e) => (e.position === 'W' ? { ...e, params: ['1', '0', '1', '1'] } : e)) });
    plain.view.recalc();
    await plain.live();
    expect(plain.model().problem?.problem.msg).toBe('MSG-006');
    const relay = { type: 2, params: ['2.1', '1.8', '1.8', '0'] };
    const p = open({ ...UC03, elements: UC03.elements.map((e) => (e.position === 'N' ? { ...e, ...relay } : e)) });
    p.view.recalc();
    await p.live();
    expect(p.model().problem?.text.text).toContain('Задайте tрег');
  });
});

describe('поиск минимума в витрине', () => {
  it('сотни кривых по ходу счёта: показ — раз в секунду, итог — сразу', async () => {
    const clock = new FakeClock();
    const stand = createStand(core, clock, { scenario: 'search', tab: 'minimum' });
    const pass = async (ms: number) => {
      for (let left = ms; left > 0; left -= 10) {
        for (let i = 0; i < 20; i += 1) await Promise.resolve();
        clock.tick(10);
      }
    };
    await pass(100);
    stand.engine.behaviour = { ...stand.engine.behaviour, delay: 200, parts: 10 };
    stand.view.recalc();
    const seen = new Set<unknown>();
    for (let i = 0; i < 19; i += 1) {
      await pass(100);
      seen.add(stand.view.tab.runner.answer?.data);
    }
    // Девять кусков за 1,9 с: показаны первый и один через секунду
    seen.delete(undefined);
    expect(seen.size).toBe(2);
    await pass(600);
    expect(stand.view.tab.status).toBe('ready');
    expect(stand.view.tab.runner.answer?.data.meta.complete).toBe(true);
  });

  it('прервано — досчитывает F9: «Продолжить» есть только у процесса; часть вариантов не посчитана — названо', async () => {
    const clock = new FakeClock();
    const pass = async (ms: number) => {
      for (let left = ms; left > 0; left -= 10) {
        for (let i = 0; i < 20; i += 1) await Promise.resolve();
        clock.tick(10);
      }
    };
    const show = async (id: string) => {
      const spec = STATES.find((s) => s.id === id);
      if (!spec) throw new Error(id);
      const stand = createStand(core, clock, spec.options);
      read(stand.view.model('minimum')).input.resize(560, 440);
      await spec.prepare?.(stand, pass);
      await pass(300);
      return { stand, model: () => read(stand.view.model('minimum')) };
    };
    const stopped = await show('minimum-partial');
    expect(stopped.model().status).toBe('partial');
    expect(stopped.model()).toMatchObject({ resumable: false, actions: ['calc.acceptBest'] });
    stopped.stand.engine.behaviour = { ...stopped.stand.engine.behaviour, parts: 0 };
    stopped.stand.view.recalc();
    await pass(300);
    expect(stopped.model().status).toBe('ready');
    const skipped = await show('special-search-skipped');
    expect(skipped.model().notes.join(' ')).toMatch(/Пропущено 5: не посчитаны — 5\..*скользящий режим.*среди посчитанных/s);
    const chosen = await show('special-search-chosen');
    expect(chosen.model().legend.map((l) => richText(l.text)).join(';')).toContain('выбранный');
  });
});

