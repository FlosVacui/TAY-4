// Кого пускать к молчащему диску: по правилам путей обеих систем, на какой ни запусти.
import path from 'node:path';
import { describe, expect, it } from 'vitest';
import type { Call } from '../../shell/gate';
import { Gate, ROOM, SILENCE } from '../../shell/gate';

/** Диски одной системы и часы. */
function machine(api: typeof path.posix) {
  const gate = new Gate(api);
  let now = 0;
  const asker = (silent: boolean) => ({ silent, now: () => now });
  /** Начать вызовы разом, а потом все они замолчат. */
  const hang = (...files: string[]): void => {
    const who = asker(false);
    for (const file of files) if (!gate.enter(who, file)) throw new Error(`не пустили: ${file}`);
    who.silent = true;
  };
  return {
    gate,
    hang,
    wait: (ms: number) => void (now += ms),
    /** Дошёл ли вызов до системы. `alive` — ответил диск; иначе «сети нет». */
    reaches: (file: string, alive = false) => {
      const call = gate.enter(asker(false), file);
      if (call) gate.leave(call, alive);
      return call !== null;
    },
    /** Попробовать и повиснуть, если пустят. */
    tries: (file: string) => gate.enter(asker(true), file) !== null,
  };
}

/** Два мёртвых диска и живой, общий у них только корень. */
const SYSTEMS = [
  ['Linux и macOS', path.posix, '/один', '/два', '/живой'],
  ['Windows, диски', path.win32, 'X:', 'Y:', 'C:'],
  ['Windows, разные серверы', path.win32, '\\\\один\\общая', '\\\\два\\общая', '\\\\живой\\общая'],
  ['Windows, папки одного сервера', path.win32, '\\\\сервер\\один', '\\\\сервер\\два', '\\\\сервер\\живая'],
  ['Windows, длинная запись', path.win32, '\\\\?\\X:', '\\\\?\\Y:', '\\\\?\\C:'],
  ['Windows, длинная сетевая запись', path.win32, '\\\\?\\UNC\\с\\один', '\\\\?\\UNC\\с\\два', '\\\\?\\UNC\\с\\живая'],
] as const;

describe.each(SYSTEMS)('%s', (_, api, one, two, live) => {
  const at = (...parts: string[]) => parts.join(api.sep);

  it('общий корень — не диск: живой открыт всегда', () => {
    const { hang, reaches } = machine(api);
    hang(...[one, two].flatMap((disk) => ['1', '2', '3', '4'].map((name) => at(disk, name, 'a.json'))));
    expect([reaches(at(live, 'a.json')), reaches(at(live, 'п', 'a.json')), reaches(at(live, ''))]).toEqual([true, true, true]);
    expect([reaches(at(one, '5')), reaches(at(two, 'п', '5')), reaches(at(one, ''))]).toEqual([false, false, false]);
  });

  it('молчит папка, а не соседние', () => {
    const { hang, reaches } = machine(api);
    hang(...['1', '2', '3'].map((name) => at(one, 'а', name)));
    expect(reaches(at(one, 'а', '5'))).toBe(true);
    hang(at(one, 'а', '4'));
    expect([reaches(at(one, 'а', '5')), reaches(at(one, 'а'))]).toEqual([false, false]);
    expect(reaches(at(one, 'б', '1'))).toBe(true);
  });

  it('повисла сама папка: молчит всё, что в ней', () => {
    const { hang, reaches } = machine(api);
    for (let i = 0; i < 4; i += 1) hang(at(one, 'а'));
    expect([reaches(at(one, 'а', 'б', '1')), reaches(at(live, 'а'))]).toEqual([false, true]);
  });

  it('кто-то ответил позже: папка снова в деле, хотя остальные висят; «сети нет» — не ответ', () => {
    const { gate, hang, reaches } = machine(api);
    const early = gate.enter({ silent: false, now: () => 0 }, at(one, 'а', '0')) as Call;
    hang(...['1', '2', '3', '4'].map((name) => at(one, 'а', name)));
    expect(reaches(at(one, 'а', '6'))).toBe(false);
    gate.leave(early, false);
    expect(reaches(at(one, 'а', '6'))).toBe(false);
    const cleaning = gate.enter({ silent: false, now: () => 0 }, at(one, 'а', '0'), true) as Call;
    gate.leave(cleaning, true);
    expect(reaches(at(one, 'а', '6'))).toBe(true);
  });

  it('живая папка под закрытой: через срок пробный вызов её открывает, а мёртвые остаются закрыты', () => {
    const { hang, reaches, tries, wait } = machine(api);
    hang(...['м1', 'м2'].flatMap((dead) => ['1', '2', '3', '4'].map((name) => at(one, dead, name))));
    const free = at(one, 'живая', 'a.json');
    expect(reaches(free)).toBe(false);
    wait(2 * SILENCE - 1);
    expect(reaches(free, true)).toBe(false);
    wait(1);
    expect(reaches(free, true)).toBe(true);
    // Дальше — без срока
    expect([reaches(free), reaches(at(one, 'живая', 'б.json'))]).toEqual([true, true]);
    expect(tries(at(one, 'м1', '5'))).toBe(true);
    expect(reaches(at(one, 'м1', '6'))).toBe(false);
  });

  it('проба повисла: в ту же папку следующей нет, а в соседнюю, живую, — есть', () => {
    const { hang, reaches, tries, wait } = machine(api);
    hang(...['1', '2', '3', '4'].map((name) => at(one, `м${name}`, 'a.json')));
    wait(2 * SILENCE);
    expect(tries(at(one, 'м1', 'b.json'))).toBe(true);
    for (let i = 0; i < 100; i += 1) {
      wait(600_000);
      expect(tries(at(one, 'м1', `${i}.json`))).toBe(false);
    }
    expect(reaches(at(one, 'живая', 'a.json'), true)).toBe(true);
  });

  it('месяц молчания: пробы не занимают потоков живых дисков', () => {
    const { gate, hang, reaches, tries, wait } = machine(api);
    hang(...['1', '2', '3', '4'].map((name) => at(one, name, 'a.json')));
    let let_in = 0;
    // Каждую минуту — новый файл, каждый час — ещё и новая папка
    for (let i = 0; i < 30 * 24 * 60; i += 1) {
      wait(60_000);
      if (tries(at(one, `п${Math.floor(i / 60)}`, `${i}.json`))) let_in += 1;
    }
    expect([let_in, gate.size]).toEqual([ROOM - 4, ROOM]);
    expect(ROOM).toBeLessThan(16);
    expect(reaches(at(live, 'a.json'))).toBe(true);
  });
});
