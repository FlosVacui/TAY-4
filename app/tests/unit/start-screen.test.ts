// Стартовый экран, меню «Последние варианты» и файл над окном (6.1): то, что видит `ui`.
import { expect, it } from 'vitest';
import { CoreClient } from '../../contract';
import { richText } from '../../i18n';
import type { AnyCommand, FileLists } from '../../session';
import { DirectClient, Session } from '../../session';
import { AppView } from '../../view';
import type { SubmenuModel } from '../../view/models';
import type { Readable } from '../../view/store';
import { FakeClock } from './tools';
import { loadWasm } from './wasm';

const core = loadWasm();
const EMPTY: FileLists = { recent: [], drafts: [], crashed: false };
const FULL: FileLists = {
  recent: [
    { id: 7, name: 'ЛР 4.json', path: 'C:/ТАУ/ЛР 4.json' },
    { id: 3, name: 'b.vrt', path: 'E:/b.vrt', problem: { reason: 'file_not_found', args: {}, severity: 'info' } },
  ],
  drafts: [{ id: 'd1', name: null, at: new Date(2026, 11, 28, 18, 40).getTime() }],
  crashed: true,
};
const read = <T>(store: Readable<T>): T => {
  let value: T | undefined;
  store.subscribe((now) => (value = now))();
  return value as T;
};

function windowFor(lists: FileLists, start = true) {
  const session = new Session(1, core);
  const sent: AnyCommand[] = [];
  const outside = (command: AnyCommand) => {
    sent.push(command);
    return { ok: true as const, version: 1 };
  };
  const view = new AppView({
    session: new DirectClient(session, outside), core, client: new CoreClient(), clock: new FakeClock(), mac: false, version: '', lists, start,
  });
  const recent = () =>
    read(view.menu).sections[0]?.items.flat().find((item): item is SubmenuModel => 'items' in item)?.items ?? [];
  return { view, session, sent, recent, start: () => read(view.start) };
}

it('есть что показать — экран сам; пусто — нет, но список пришёл позже — появился', () => {
  expect(windowFor(EMPTY).start()).toBeNull();
  const p = windowFor(EMPTY);
  p.view.setLists(FULL);
  expect(p.start()).toMatchObject({ crashed: true, noRecent: null, unsaved: { title: 'Найдена несохранённая работа' } });
  expect(p.start()?.drafts[0]?.time).toMatch(/28\.12\.2026.*18:40/);
  // Окно с файлом его само не показывает, а команда — всегда, даже пустой
  const file = windowFor(EMPTY, false);
  file.view.setLists(FULL);
  expect(file.start()).toBeNull();
  file.view.setLists(EMPTY);
  file.view.run('file.start');
  expect(file.start()).toMatchObject({ recent: [], unsaved: null });
});

it('закрывают его правка, выбор исследования, другой вариант и кнопка — и сам он не возвращается', () => {
  const ways: ((p: ReturnType<typeof windowFor>) => void)[] = [
    (p) => void p.session.run({ t: 'letters.set', letter: 'A', text: '1' }),
    (p) => p.view.selectTab('roots'),
    (p) => p.session.reset({ name: 'a.json' }),
    (p) => p.view.closeStart(),
  ];
  for (const way of ways) {
    const p = windowFor(FULL);
    expect(p.start()).not.toBeNull();
    way(p);
    expect(p.start()).toBeNull();
    p.view.setLists({ ...FULL });
    expect(p.start()).toBeNull();
  }
});

it('последние: причина рядом, открыть и убрать — командами; файл не открылся — экран на месте', () => {
  const p = windowFor(FULL);
  const [a, b] = p.start()?.recent ?? [];
  expect([a?.reason, b?.reason]).toEqual([undefined, 'Файл или папка не найдены.']);
  p.start()?.open({ recent: 3 });
  b?.forget();
  p.start()?.open({ draft: 'd1' });
  p.start()?.removeDraft('d1');
  expect(p.sent).toEqual([
    { t: 'file.recent', id: 3 }, { t: 'file.forget', id: 3 },
    { t: 'file.draft', id: 'd1', action: 'open' }, { t: 'file.draft', id: 'd1', action: 'remove' },
  ]);
  expect(p.start()).not.toBeNull();
  p.session.run({ t: 'settings.set', patch: { lang: 'en' } });
  expect(p.start()?.recent[1]?.reason).toBe('The file or folder was not found.');
});

it('меню: файлы по порядку, с причиной; пусто или переносный режим — одна строка с объяснением', () => {
  const p = windowFor(FULL);
  expect(p.recent().map(({ label }) => richText(label))).toEqual(['ЛР 4.json', 'b.vrt: Файл или папка не найдены.']);
  p.recent()[0]?.run();
  expect(p.sent).toEqual([{ t: 'file.recent', id: 7 }]);
  p.view.setLists(EMPTY);
  expect(p.recent().map(({ enabled, reason }) => [enabled, reason])).toEqual([[false, 'Сохранённых и открытых файлов ещё не было.']]);
  p.view.setLists({ ...EMPTY, recent: null });
  expect(p.recent()[0]?.reason).toBe('В переносном режиме список последних не ведётся.');
  p.view.run('file.start');
  expect(p.start()?.noRecent).toBe('В переносном режиме список последних не ведётся.');
});

it('знак CSV: в `options`, командами и в меню; файл записан не весь — в строке состояния', () => {
  const p = windowFor(EMPTY);
  const items = () => read(p.view.menu).sections[0]?.items.flat().find((item): item is SubmenuModel => 'items' in item && item.title === 'Числа в CSV')?.items;
  expect(items()?.map(({ id, checked }) => [id, checked])).toEqual([['csv.comma', true], ['csv.dot', false]]);
  p.view.run('csv.dot');
  expect([read(p.view.options).csvSign, p.session.snapshot.settings.csvSign]).toEqual(['dot', 'dot']);
  expect(items()?.map(({ checked }) => checked)).toEqual([false, true]);
  expect(read(p.view.status).file.partial).toBeUndefined();
  p.session.setFile({ partial: { reason: 'snapshots_not_kept', args: { count: 2 }, severity: 'warning' } });
  expect(read(p.view.status).file.partial).toMatch(/^Снимков в файле нет: 2/);
});

it('файл над окном: текст, пока его держат', () => {
  const p = windowFor(EMPTY);
  expect(read(p.view.dropping)).toBeNull();
  p.view.setDropping(true);
  expect(read(p.view.dropping)).toBe('Отпустите, чтобы открыть вариант');
  p.view.setDropping(false);
  expect(read(p.view.dropping)).toBeNull();
});
