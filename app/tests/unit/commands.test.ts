// Меню и клавиши 3.2 (разделы 5 и 6): один реестр команд, причины, меню macOS.
import { readFileSync } from 'node:fs';
import { describe, expect, it } from 'vitest';
import { CoreClient, problem } from '../../contract';
import { NORMAL } from '../../dev/fake-core';
import { createStand } from '../../dev/stand';
import { Dictionary } from '../../i18n';
import type { SystemItem } from '../../session';
import { DirectClient, Session, parseCommand } from '../../session';
import { menuTemplate } from '../../shell/menu';
import type { Area, CommandId, KeyPress } from '../../view';
import { AppView, richText } from '../../view';
import { NOTICES } from '../../view/app-view';
import { NOTICE_LEAST, NOTICE_TIME } from '../../view/notice-line';
import { commandSpecs } from '../../view/command-specs';
import { UC03, core, read, timed } from './real';
import { FakeClock } from './tools';

/** Окно без ядра: реестру оно не нужно. */
function windowFor(mac: boolean) {
  const session = new Session(1, core, { variant: UC03 });
  const deps = { session: new DirectClient(session, () => ({ ok: true, version: 1 })), core, client: new CoreClient(), clock: new FakeClock(), mac, version: '' };
  const view = new AppView(deps);
  view.onFocus(() => undefined);
  view.resize(1280, 640);
  return { view, session, clock: deps.clock, specs: commandSpecs(view, deps) };
}
const pressOf = (chord: string): KeyPress => {
  const parts = chord.split('+');
  const has = (name: string) => parts.includes(name);
  return { code: parts.at(-1) ?? '', mod: has('Mod'), ctrl: has('Ctrl'), shift: has('Shift'), alt: has('Alt'), repeat: false };
};

describe('клавиши (3.2, раздел 6)', () => {
  it.each([false, true])('сочетания не спорят: macOS — %s', (mac) => {
    const { specs } = windowFor(mac);
    const all = specs.flatMap(({ id, keys = [], areas }) => keys.map((chord) => ({ id, chord, areas })));
    const clash = all.flatMap((a, i) =>
      all.slice(i + 1).filter((b) => a.chord === b.chord && (!a.areas || !b.areas || a.areas.some((area) => b.areas?.includes(area)))).map((b) => `${a.chord}: ${a.id}, ${b.id}`),
    );
    expect(clash).toEqual([]);
    // Свободна, как в 1.1
    expect(all.filter(({ chord }) => /(^|\+)F8$/.test(chord))).toEqual([]);
    // Без Ctrl и Alt действуют только F-клавиши и Shift+Esc: иначе их отняли бы у полей ввода
    const bare = all.filter(({ chord, areas }) => !areas && !/Mod|Ctrl|Alt|(^|\+)F\d+$/.test(chord));
    expect(bare.map(({ chord }) => chord)).toEqual(['Shift+Escape']);
  });

  it('таблица 3.2 — вся: Windows и Linux, macOS', () => {
    const TABLE: [CommandId, string, string][] = [
      ['help.context', 'F1', 'F1'],
      ['help.keys', 'F2', 'F2'],
      ['help.contents', 'F3', 'F3'],
      ['layout.presentation', 'F4', 'F4'],
      ['output.screenshot', 'F5', 'F5'],
      ['output.windowshot', 'F6', 'F6'],
      ['output.picture', 'F7', 'F7'],
      ['output.export', 'Shift+F7', 'Shift+F7'],
      ['calc.recalc', 'F9', 'F9'],
      ['calc.recalc', 'Mod+KeyR', 'Mod+KeyR'],
      ['file.quit', 'F10', 'F10'],
      ['calc.stop', 'Escape', 'Escape'],
      ['calc.stopAll', 'Shift+Escape', 'Shift+Escape'],
      ['file.new', 'Mod+KeyN', 'Mod+KeyN'],
      ['file.open', 'Mod+KeyO', 'Mod+KeyO'],
      ['file.save', 'Mod+KeyS', 'Mod+KeyS'],
      ['file.saveAs', 'Mod+Shift+KeyS', 'Mod+Shift+KeyS'],
      ['edit.undo', 'Mod+KeyZ', 'Mod+KeyZ'],
      ['edit.redo', 'Mod+KeyY', 'Mod+Shift+KeyZ'],
      ['edit.redo', 'Mod+Shift+KeyZ', 'Mod+Shift+KeyZ'],
      ['edit.copy', 'Mod+KeyC', 'Mod+KeyC'],
      ['edit.copyPicture', 'Mod+KeyC', 'Mod+KeyC'],
      ['output.print', 'Mod+KeyP', 'Mod+KeyP'],
      ['curves.hold', 'Mod+Shift+KeyP', 'Mod+Shift+KeyP'],
      ...(['system', 'roots', 'routh', 'freq', 'process', 'minimum', 'analysis'] as const).map(
        (id, i): [CommandId, string, string] => [`tab.${id}`, `Mod+Digit${i + 1}`, `Mod+Digit${i + 1}`],
      ),
      ['tab.next', 'Mod+Tab', 'Ctrl+Tab'],
      ['tab.prev', 'Mod+Shift+Tab', 'Ctrl+Shift+Tab'],
      ['view.next', 'Mod+PageDown', 'Ctrl+PageDown'],
      ['view.prev', 'Mod+PageUp', 'Ctrl+PageUp'],
      ['focus.scheme', 'Alt+Digit1', 'Ctrl+Digit1'],
      ['focus.properties', 'Alt+Digit2', 'Ctrl+Digit2'],
      ['focus.values', 'Alt+Digit3', 'Ctrl+Digit3'],
      ['focus.next', 'Mod+F6', 'Ctrl+F6'],
      ...[...'WRHGNFVZ'].map((letter): [CommandId, string, string] => [
        `position.${'WRHGN'.includes(letter) ? letter : letter.toLowerCase()}` as CommandId, `Key${letter}`, `Key${letter}`,
      ]),
      ['position.g', 'KeyQ', 'KeyQ'],
      ['plot.back', 'Backspace', 'Backspace'],
      ['plot.home', 'Home', 'Home'],
      ['plot.crossover', 'KeyC', 'KeyC'],
      ['scale.in', 'Mod+Equal', 'Mod+Equal'],
      ['scale.out', 'Mod+Minus', 'Mod+Minus'],
      ['scale.reset', 'Mod+Digit0', 'Mod+Digit0'],
    ];
    for (const mac of [false, true]) {
      const { specs } = windowFor(mac);
      for (const [id, other, own] of TABLE) {
        const chord = mac ? own : other;
        expect(specs.find((spec) => spec.id === id)?.keys, `${id} ${chord}`).toContain(chord);
      }
    }
  });

  it('macOS: пересчёт — F9 и Cmd+R, а Ctrl+R свободна; на других — F9 и Ctrl+R', () => {
    const taken = (mac: boolean, more: object) => windowFor(mac).view.press({ ...pressOf('KeyR'), ...more }, 'plot');
    expect([taken(true, { mod: true }), taken(true, { mod: false, ctrl: true })]).toEqual([true, false]);
    expect(taken(false, { mod: true })).toBe(true);
    for (const mac of [true, false]) expect(windowFor(mac).view.press(pressOf('F9'), 'plot')).toBe(true);
  });

  it('буква выбирает звено только в схеме, C ставит курсор только на диаграмме', () => {
    const { view } = windowFor(false);
    const chosen = () => read(view.scheme).selected;
    const press = (chord: string, area: Area) => view.press(pressOf(chord), area);
    expect(press('KeyR', 'values')).toBe(false);
    expect(chosen()).toBe('W');
    expect(press('KeyR', 'scheme')).toBe(true);
    expect(chosen()).toBe('R');
    expect(press('KeyQ', 'scheme')).toBe(true);
    expect(chosen()).toBe('g');
    expect(press('KeyC', 'scheme')).toBe(false);
    // Ctrl+C в поле и в таблице — выделенному тексту
    expect([press('Mod+KeyC', 'values'), press('Mod+KeyC', 'table'), press('Mod+KeyC', 'indicators')]).toEqual([false, false, true]);
  });
});

describe('F4 (ОВ-В-11)', () => {
  it('включает и выключает презентацию, и из поля A тоже; удержание не мигает', () => {
    const { view } = windowFor(false);
    const on = () => read(view.layout).presentation;
    view.press(pressOf('F4'), 'values');
    expect(on()).toBe(true);
    view.press({ ...pressOf('F4'), repeat: true }, 'values');
    expect(on()).toBe(true);
    // Esc в поле — о тексте поля
    view.press(pressOf('Escape'), 'values');
    expect(on()).toBe(true);
    view.press(pressOf('F4'), 'values');
    expect(on()).toBe(false);
  });
});

describe('меню (3.2, раздел 5)', () => {
  it('недоступная команда называет причину, доступная — нет; на двух языках', async () => {
    const p = timed(UC03, 10);
    const check = (when: string) => {
      for (const lang of ['lang.ru', 'lang.en'] as const) {
        p.view.run(lang);
        for (const { id, enabled, reason } of Object.values(read(p.view.commands))) {
          expect(Boolean(reason), `${when}: ${id}`).toBe(!enabled);
          if (lang === 'lang.en') expect(reason ?? '', id).not.toMatch(/[а-яё]/i);
        }
      }
    };
    check('до счёта, прежний вид');
    p.view.onFocus(() => undefined);
    p.view.resize(1280, 640);
    await p.live(100);
    check('готово');
    p.view.run('scheme.lock');
    check('защита');
    p.view.resize(500, 300);
    check('тесно');
    for (const id of ['system', 'roots', 'routh', 'process', 'minimum', 'analysis'] as const) {
      p.view.selectTab(id);
      await p.live(50);
      check(id);
    }
  });

  it('чего ещё нет, работающим не выглядит: в меню недоступно, в списке клавиш его нет', () => {
    const { view } = windowFor(false);
    const soon: CommandId[] = [
      'file.recent', 'file.examples', 'output.print', 'output.table',
      'output.screenshot', 'output.windowshot', 'edit.copyMathcad', 'window.detach', 'window.restore',
      'scale.in', 'scale.out', 'scale.reset', 'help.context', 'help.contents', 'help.cli',
    ];
    const all = read(view.commands);
    const why = 'Этого в программе ещё нет: появится в одной из следующих версий.';
    expect(Object.values(all).filter((c) => c.reason === why).map((c) => c.id).sort()).toEqual([...soon].sort());
    view.open('keys');
    const dialog = read(view.dialog);
    const keys = dialog?.kind === 'keys' ? dialog.list.map((k) => k.key) : [];
    view.show(null);
    expect(keys).toEqual(expect.arrayContaining(['F2', 'F9', 'Ctrl+S']));
    for (const key of ['F1', 'F5', 'F6', 'Ctrl+P']) expect(keys).not.toContain(key);
    // Нажатие занято программой и отвечает уведомлением, а не молчит
    expect(view.press(pressOf('F5'), 'plot')).toBe(true);
    expect(read(view.notices).map((n) => [n.kind, n.text.title])).toEqual([['info', why]]);
    // Удержание второй раз не срабатывает (FR-UI-012)
    view.closeNotices();
    expect(view.press({ ...pressOf('F5'), repeat: true }, 'plot')).toBe(true);
    expect(read(view.notices)).toEqual([]);
  });

  it('«Держать на виду» — только в меню прежнего вида; у «Стоп» показан Esc', () => {
    const { view } = windowFor(false);
    const { sections } = read(view.menu);
    const ids = (part: 'items' | 'groups') => sections.flatMap((s) => (s[part] as object[][]).flat()).flatMap((e) => ('id' in e ? [e.id] : []));
    expect([ids('items').includes('show.keep'), ids('groups').includes('show.keep')]).toEqual([false, true]);
    expect(read(view.commands)['calc.stop'].key).toBe('Esc');
  });

  it('подменю «Рядом с…», «Выбрать позицию», «Тема» — из того же реестра', () => {
    const { view } = windowFor(false);
    const entries = read(view.menu).sections.flatMap((s) => s.items.flat());
    const sub = (title: string) => entries.flatMap((e) => ('items' in e && e.title === title ? [e.items] : []))[0] ?? [];
    expect(sub('Рядом с…').map((c) => [c.id, c.checked, c.enabled]).slice(3, 5)).toEqual([
      ['pair.freq', false, false],
      ['pair.process', false, true],
    ]);
    sub('Рядом с…')[4]?.run();
    expect(read(view.layout).pair).toBe('process');
    expect(sub('Выбрать позицию').map((c) => richText(c.label)[0]).join('')).toBe('WRHGNfgvz');
    expect(sub('Тема')).toHaveLength(4);
    expect(read(view.menu).sections.map((s) => s.title)).toEqual([
      'Файл', 'Правка', 'Схема', 'Исследование', 'Анализ', 'Расчёт', 'Вид', 'Справка',
    ]);
  });

  it('пункты «Анализа» и частотных открывают свой вид', () => {
    const { view } = windowFor(false);
    view.run('view.nichols');
    expect([view.active, view.tab.view.id]).toEqual(['analysis', 'nichols']);
    view.run('view.magnitude');
    expect([view.active, view.tab.view.id]).toEqual(['freq', 'magnitude']);
  });

  it('все виды «Анализа» и «Частотных» есть в меню', () => {
    const { view } = windowFor(false);
    for (const tab of ['freq', 'analysis'] as const) {
      for (const { id } of read(view.model(tab)).views) expect(view.commandIds).toContain(`view.${id}`);
    }
  });

  it('«Ползунок по параметру» открывает ползунок буквы, показатели копируются', async () => {
    const p = timed(UC03, 10);
    await p.live(100);
    // Прежний вид: Ctrl+C остаётся выделенному тексту
    expect(p.view.press(pressOf('Mod+KeyC'), 'indicators')).toBe(false);
    p.view.resize(1280, 640);
    p.view.run('scheme.slider');
    expect(read(p.view.values).letters[0]?.slider?.open).toBe(true);
    const copied: string[] = [];
    p.view.outputs.deliver = (output) => copied.push('text' in output ? output.text : '');
    p.view.run('edit.copy');
    expect(copied).toEqual([read(p.view.indicators).copyText]);
    expect(copied[0]).toContain('γ');
  });

  it('главная кнопка: пересчитать, остановить, продолжить — последнее только у процесса', async () => {
    const clock = new FakeClock();
    const { view, engine } = createStand(core, clock, { scenario: 'uc-05', tab: 'process' });
    const live = async () => {
      for (let i = 0; i < 30; i += 1) {
        for (let n = 0; n < 20; n += 1) await Promise.resolve();
        clock.tick(10);
      }
    };
    const main = () => read(view.menu).main.id;
    await live();
    // Готовый процесс продолжить можно, но главное — пересчитать
    expect([read(view.model('process')).resumable, main()]).toEqual([true, 'calc.recalc']);
    engine.behaviour = { ...NORMAL, parts: 10, pauseAt: 4 };
    for (const [tab, after] of [['process', 'calc.continue'], ['freq', 'calc.recalc']] as const) {
      view.selectTab(tab);
      view.recalc();
      await live();
      expect(main()).toBe('calc.stop');
      read(view.menu).main.run();
      await live();
      expect([read(view.model(tab)).status, main()]).toEqual(['partial', after]);
    }
  });
});

describe('меню macOS', () => {
  const template = () => {
    const { view } = windowFor(true);
    const ran: string[] = [];
    return { view, ran, menu: menuTemplate(view.systemMenu, new Dictionary('ru'), (id) => ran.push(id)) };
  };
  const labels = (menu: { submenu?: unknown } | undefined) => ((menu?.submenu ?? []) as { label?: string }[]).map((i) => i.label);

  it('«О программе» и «Выход» — в меню приложения, остальное — по разделам', () => {
    const { menu, ran } = template();
    expect(menu.map((m) => m.label)).toEqual([
      'ТАУ-4: CONTROL', 'Файл', 'Правка', 'Схема', 'Исследование', 'Анализ', 'Расчёт', 'Вид', 'Справка',
    ]);
    expect(labels(menu[0])).toEqual(expect.arrayContaining(['О программе', 'Скрыть ТАУ-4', 'Выход']));
    expect(labels(menu[1])).not.toContain('Выход');
    expect(labels(menu[8])).not.toContain('О программе');
    // Поля ввода живут пунктами системы
    expect(((menu[2]?.submenu ?? []) as { role?: string }[]).flatMap((i) => i.role ?? [])).toEqual(['cut', 'copy', 'paste', 'selectAll']);
    const items = (menu[4]?.submenu ?? []) as { label?: string; accelerator?: string; click?: () => void }[];
    const roots = items.find((i) => i.label?.includes('Корни'));
    expect(roots?.accelerator).toBe('Cmd+2');
    roots?.click?.();
    expect(ran).toEqual(['tab.roots']);
  });

  it('клавиши областей системе не отдаются, остальные названы по её правилам', () => {
    const { view } = template();
    const flat = view.systemMenu.flatMap((s) => s.items).flatMap((i): SystemItem[] => (i === null ? [] : 'id' in i ? [i] : i.items));
    const key = (id: string) => flat.find((i) => i.id === id)?.key;
    expect(['position.W', 'plot.home', 'plot.back', 'plot.crossover', 'edit.copy'].map(key)).toEqual(['', '', '', '', '']);
    expect(['edit.redo', 'file.quit', 'scale.in', 'scale.out', 'focus.values', 'calc.recalc'].map(key)).toEqual([
      'Cmd+Shift+Z', 'Cmd+Q', 'Cmd+Plus', 'Cmd+-', 'Ctrl+3', 'F9',
    ]);
  });

  it('меню из окна проверяется: своё проходит, чужое — нет', () => {
    const { view } = template();
    const sections = view.systemMenu;
    expect(parseCommand({ t: 'shell.menu', sections })).not.toBeNull();
    const item = { id: 'file.new', label: 'Новый', key: '', enabled: true, checked: null };
    const ok = (items: unknown) => parseCommand({ t: 'shell.menu', sections: [{ title: 'Файл', items }] }) !== null;
    expect(ok([item, null, { title: 'Тема', items: [item] }])).toBe(true);
    for (const bad of [
      'x',
      [{ ...item, role: 'quit' }],
      [{ ...item, enabled: 1 }],
      [{ ...item, checked: 'да' }],
      [{ ...item, label: 'x'.repeat(301) }],
      [{ title: 'Тема', items: [{ title: 'глубже', items: [] }] }],
      Array(81).fill(item),
    ])
      expect(ok(bad), JSON.stringify(bad).slice(0, 80)).toBe(false);
    expect(parseCommand({ t: 'shell.menu' })).toBeNull();
  });
});

describe('уведомления (R-ui1-18)', () => {
  const say = (view: AppView, kind: 'info' | 'ok' | 'warn' | 'error', name: string) =>
    view.notify(problem('MSG-021', undefined, { args: { name } }), kind);
  const names = (list: { text: { text: string } }[]) => list.map((n) => /[a-z]\d*/.exec(n.text.text.replace(/page/g, ''))?.[0]);

  it('первым вытесняется успех, потом сведения, ошибка — последней; список помнит всех', () => {
    const { view } = windowFor(false);
    say(view, 'error', 'e1');
    say(view, 'ok', 'o1');
    say(view, 'warn', 'w1');
    say(view, 'info', 'i1');
    say(view, 'ok', 'o2');
    say(view, 'error', 'e2');
    expect(names(read(view.notices))).toEqual(['e1', 'w1', 'i1', 'o2', 'e2']);
    say(view, 'error', 'e3');
    say(view, 'error', 'e4');
    say(view, 'error', 'e5');
    expect(names(read(view.notices))).toEqual(['e1', 'e2', 'e3', 'e4', 'e5']);
    // Новое видно всегда: с экрана уходит давняя ошибка, в списке она есть (R-6.0c-7)
    say(view, 'info', 'i2');
    expect(names(read(view.notices))).toEqual(['e2', 'e3', 'e4', 'e5', 'i2']);
    // Следующим уйдёт уже это сведение
    say(view, 'error', 'e6');
    expect(names(read(view.notices))).toEqual(['e2', 'e3', 'e4', 'e5', 'e6']);
    expect(names(read(view.noticeLog))).toEqual(['e1', 'o1', 'w1', 'i1', 'o2', 'e2', 'e3', 'e4', 'e5', 'i2', 'e6']);
  });

  it('новое о том же заменяет прежнее на экране и в списке, а отменённое пропадает (R-4.6-9)', () => {
    const { view } = windowFor(false);
    const about = (name: string, topic?: string) => view.notify(problem('MSG-021', undefined, { args: { name } }), 'info', [], topic);
    const seen = () => [names(read(view.notices)), names(read(view.noticeLog))];
    about('a1');
    about('b1', 'saving');
    expect(seen()).toEqual([['a1', 'b1'], ['a1', 'b1']]);
    about('b2', 'saving');
    expect(seen()).toEqual([['a1', 'b2'], ['a1', 'b2']]);
    // Обычное уведомление чужой темы не трогает
    about('c1');
    view.hush('saving');
    expect(seen()).toEqual([['a1', 'c1'], ['a1', 'c1']]);
    view.hush('saving');
    expect(seen()).toEqual([['a1', 'c1'], ['a1', 'c1']]);
  });

  it('ошибка, о которой напомнили сведением, остаётся ошибкой — с действиями (R-6.0c-7)', () => {
    const { view } = windowFor(false);
    const same = problem('MSG-021', undefined, { args: { name: 'e1' } });
    const seen = () => read(view.notices).map((n) => [n.kind, n.actions]);
    view.notify(same, 'error', ['help.log']);
    view.notify(same, 'info');
    expect(seen()).toEqual([['error', ['help.log']]]);
    // И с экрана она уже ушла, а в списке ещё есть
    read(view.notices)[0]?.hide();
    view.notify(same, 'ok');
    expect(seen()).toEqual([['error', ['help.log']]]);
    // Важнее стать можно
    say(view, 'ok', 'o1');
    say(view, 'warn', 'o1');
    expect(seen().at(-1)).toEqual(['warn', []]);
  });

  it('ушло по времени — осталось в списке; закрыли — нет нигде', () => {
    const { view } = windowFor(false);
    say(view, 'ok', 'o1');
    say(view, 'warn', 'w1');
    read(view.notices)[0]?.hide();
    expect([names(read(view.notices)), names(read(view.noticeLog))]).toEqual([['w1'], ['o1', 'w1']]);
    read(view.noticeLog)[1]?.close();
    expect([names(read(view.notices)), names(read(view.noticeLog))]).toEqual([[], ['o1']]);
    // То же сообщение ещё раз — одна запись, снова на экране
    say(view, 'ok', 'o1');
    expect([names(read(view.notices)), names(read(view.noticeLog))]).toEqual([['o1'], ['o1']]);
  });

  it('«Закрыть все» — команда: чистит оба списка и гаснет', () => {
    const { view } = windowFor(false);
    const command = () => read(view.commands)['notice.closeAll'];
    expect(command()).toMatchObject({ enabled: false, reason: 'Уведомлений нет.' });
    for (let i = 0; i < NOTICES.listed + 3; i += 1) say(view, 'warn', `w${i}`);
    expect(read(view.noticeLog)).toHaveLength(NOTICES.listed);
    expect(command().enabled).toBe(true);
    command().run();
    expect([read(view.notices), read(view.noticeLog), command().enabled]).toEqual([[], [], false]);
  });

  /** Строка А2: имя того, что видно, и сколько ещё незакрытых. */
  const lined = () => {
    const own = windowFor(false);
    const line = () => {
      const { notice, others } = read(own.view.noticeLine);
      return [notice && names([notice])[0], others];
    };
    return { ...own, line, notice: () => read(own.view.noticeLine).notice, hold: read(own.view.noticeLine).hold };
  };

  it('R-3.6-13. Новое видно свои 8 секунд, потом — самое важное из незакрытых', () => {
    const { view, clock, line, notice } = lined();
    const tokens = JSON.parse(readFileSync(new URL('../../../docs/design/tokens/tokens.json', import.meta.url), 'utf8'));
    expect(tokens.notice.timeout.$value).toEqual({ value: NOTICE_TIME, unit: 'ms' });
    expect(line()).toEqual([null, 0]);
    say(view, 'error', 'e1');
    say(view, 'warn', 'w1');
    expect(line()).toEqual(['w1', 1]);
    clock.tick(NOTICE_TIME - 1);
    expect(line()).toEqual(['w1', 1]);
    clock.tick(1);
    expect(line()).toEqual(['e1', 1]);
    // Успех своё отбыл: он в списке, а в строку не вернётся
    say(view, 'ok', 'o1');
    clock.tick(NOTICE_TIME);
    expect(line()).toEqual(['e1', 2]);
    notice()?.close();
    expect(line()).toEqual(['w1', 1]);
    notice()?.close();
    expect(line()).toEqual([null, 1]);
    // Прежние поля живут по своим правилам: их время ведёт нынешний вид
    expect(names(read(view.notices))).toEqual(['o1']);
  });

  it('R-3.6-13. Среди равных — последнее; с кнопками само не уходит', () => {
    const { view, clock, line } = lined();
    say(view, 'warn', 'w1');
    say(view, 'warn', 'w2');
    view.notify(problem('MSG-021', undefined, { args: { name: 'o1' } }), 'ok', ['help.log']);
    clock.tick(NOTICE_TIME);
    expect(line()).toEqual(['w2', 2]);
    view.closeNotices();
    expect(line()).toEqual([null, 0]);
    view.notify(problem('MSG-021', undefined, { args: { name: 'o1' } }), 'ok', ['help.log']);
    clock.tick(3 * NOTICE_TIME);
    expect(line()).toEqual(['o1', 0]);
  });

  it('R-3.6-13. Ошибка не прячется за успехами дольше 8 секунд, сколько бы их ни было', () => {
    const { view, clock, line } = lined();
    say(view, 'error', 'e1');
    say(view, 'ok', 'o1');
    clock.tick(5000);
    say(view, 'ok', 'o2');
    expect(line()).toEqual(['o2', 2]);
    clock.tick(3000);
    expect(line()).toEqual(['e1', 2]);
    // Ошибку увидели: у следующего успеха снова свои 8 секунд
    say(view, 'ok', 'o3');
    clock.tick(NOTICE_TIME - 1);
    expect(line()).toEqual(['o3', 3]);
    // А новая ошибка видна сразу и весь срок
    say(view, 'error', 'e2');
    clock.tick(NOTICE_TIME - 1);
    expect(line()).toEqual(['e2', 4]);
    // Без ошибки у каждого нового срок полный
    view.closeNotices();
    say(view, 'ok', 'o1');
    clock.tick(5000);
    say(view, 'ok', 'o2');
    clock.tick(NOTICE_TIME - 1);
    expect(line()).toEqual(['o2', 1]);
  });

  it('R-a11y-6. Пока ждёт ошибка, новое видно не меньше двух секунд, а она скрыта не дольше десяти', () => {
    const { view, clock, line } = lined();
    say(view, 'error', 'e1');
    say(view, 'ok', 'o1');
    clock.tick(NOTICE_TIME - 100);
    say(view, 'ok', 'o2');
    clock.tick(NOTICE_LEAST - 1);
    expect(line()).toEqual(['o2', 2]);
    clock.tick(1);
    expect(line()).toEqual(['e1', 2]);
    // Частые успехи десяти секунд не продлят
    for (let i = 0; i < 9; i += 1) {
      say(view, 'ok', `o${i + 3}`);
      clock.tick(1100);
      expect(line()[0]).toBe(`o${i + 3}`);
    }
    say(view, 'ok', 'o20');
    clock.tick(99);
    expect(line()[0]).toBe('o20');
    clock.tick(1);
    expect(line()[0]).toBe('e1');
  });

  it('R-a11y-5. Кнопки уведомления исчезли — фокус в исследование', () => {
    const { view, clock, line, notice, hold } = lined();
    const wishes: { line: unknown; lost: boolean; areas: readonly Area[] }[] = [];
    view.onFocus(({ areas, lost }) => wishes.push({ line: line()[0], lost, areas }));
    const wish = { lost: true, areas: ['plot', 'table', 'tabs'] };
    say(view, 'ok', 'o1');
    notice()?.close();
    expect(wishes.splice(0)).toEqual([{ line: null, ...wish }]);
    // Новое сменило то, которое читали. Время пошло: «фокус ушёл» от прежних кнопок не придёт
    say(view, 'ok', 'o1');
    hold('focus', true);
    say(view, 'ok', 'o2');
    expect(wishes.splice(0)).toEqual([{ line: 'o2', ...wish }]);
    clock.tick(NOTICE_TIME);
    expect(line()).toEqual([null, 2]);
    // Никто не читал — и просить не о чем
    say(view, 'ok', 'o3');
    say(view, 'ok', 'o4');
    expect(wishes).toEqual([]);
    view.closeNotices();
    expect(wishes).toEqual([{ line: null, ...wish }]);
  });

  it('R-3.6-13. Наведение, фокус и диалог останавливают время, остаток не теряется', () => {
    const { view, clock, line, hold } = lined();
    say(view, 'ok', 'o1');
    clock.tick(5000);
    hold('pointer', true);
    hold('focus', true);
    clock.tick(60_000);
    // Указатель ушёл, фокус остался
    hold('pointer', false);
    clock.tick(60_000);
    expect(line()).toEqual(['o1', 0]);
    hold('focus', false);
    clock.tick(1000);
    view.run('help.keys');
    expect(read(view.dialog)).not.toBeNull();
    clock.tick(60_000);
    expect(line()).toEqual(['o1', 0]);
    view.escape('other');
    clock.tick(1999);
    expect(line()).toEqual(['o1', 0]);
    clock.tick(1);
    expect(line()).toEqual([null, 1]);
  });

  it('R-3.6-13. Строку закрыли под указателем — у следующего время идёт', () => {
    const { view, clock, line, notice, hold } = lined();
    say(view, 'ok', 'o1');
    hold('pointer', true);
    notice()?.close();
    expect(line()).toEqual([null, 0]);
    say(view, 'ok', 'o2');
    clock.tick(NOTICE_TIME);
    expect(line()).toEqual([null, 1]);
    // Закрытое окно таймеров не оставляет
    say(view, 'ok', 'o3');
    view.dispose();
    expect(clock.pending).toBe(0);
  });
});
