// Рисунки и кривые на диск: диалог, формат по расширению, замена, отказы, молчащий диск.
import { existsSync, mkdirSync, mkdtempSync, readFileSync, readdirSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import type { Problem } from '../../contract';
import type { ExportFile } from '../../session';
import type { Hush, Notice } from '../../shell/bridge';
import type { Hooks } from '../../shell/disk';
import { Exports } from '../../shell/exports';
import { SILENCE } from '../../shell/pulse';
import { disk } from './silent-disk';
import { FakeClock } from './tools';

vi.mock('node:fs/promises', async (load) => (await import('./silent-disk')).wrap(await load()));

let root: string;
const at = (...names: string[]) => join(root, ...names);
beforeEach(() => {
  root = mkdtempSync(join(tmpdir(), 'tay4-exports-'));
});
afterEach(async () => {
  await disk.revive('СЕТЬ');
  disk.clear();
  rmSync(root, { recursive: true, force: true });
});

const file = (format: ExportFile['format']): ExportFile => ({ format, bytes: new TextEncoder().encode(`<${format}>`) });
const FIGURE = { t: 'shell.export', kind: 'figure', name: 'lah', files: [file('png'), file('svg'), file('pdf')] } as const;
const command = { ...FIGURE, files: [...FIGURE.files] };

function program(picks: (string | null | Promise<string | null>)[], hooks?: Hooks, folder = at('данные')) {
  const clock = new FakeClock();
  const suggested: string[] = [];
  const asked: Problem[] = [];
  const notices: Notice[] = [];
  /** Всё, что видело окно, по порядку. */
  const said: string[] = [];
  const log: string[] = [];
  const formats: string[] = [];
  const outputs = new Exports(
    clock,
    {
      pick: (_, path, list) => {
        suggested.push(path);
        formats.push(list.join());
        return Promise.resolve(picks.shift() ?? null);
      },
      ask: (_, reason) => Promise.resolve(void asked.push(reason)),
      notify: (_, notice: Notice | Hush) => {
        if ('hush' in notice) return void said.push('-');
        const { reason, msg, args } = notice.problem;
        said.push(`${msg ?? reason} ${args.name} ${notice.topic}`);
        if (reason !== 'saving') notices.push(notice);
      },
      log: (_, code) => void log.push(code),
    },
    folder,
    hooks,
  );
  return { outputs, clock, suggested, asked, notices, said, log, formats };
}

it('имя вида в папке данных, формат — по расширению, следующий раз — та же папка', async () => {
  mkdirSync(at('отчёт'));
  const p = program([at('отчёт', 'рис 1.SVG'), at('отчёт', 'кривые.csv'), null]);
  await p.outputs.run(1, command);
  expect(readFileSync(at('отчёт', 'рис 1.SVG'), 'utf8')).toBe('<svg>');
  // Папки данных до первого вывода могло и не быть
  expect(existsSync(at('данные'))).toBe(true);
  await p.outputs.run(1, { t: 'shell.export', kind: 'curves', name: 'cls', files: [file('csv')] });
  await p.outputs.run(1, command);
  expect(p.suggested).toEqual([at('данные', 'lah.png'), at('отчёт', 'cls.csv'), at('отчёт', 'lah.png')]);
  expect(p.formats).toEqual(['png,svg,pdf', 'csv', 'png,svg,pdf']);
  expect(p.notices.map(({ problem: { msg, reason, args } }) => [msg ?? reason, args.name])).toEqual([
    ['MSG-021', 'рис 1.SVG'],
    ['curvesSaved', 'кривые.csv'],
  ]);
  expect(p.log).toEqual(['ok', 'ok']);
  // Итог заменяет «Записываю…»: тема одна
  expect(p.said.slice(0, 2)).toEqual(['saving рис 1.SVG saving', 'MSG-021 рис 1.SVG saving']);
  expect(readdirSync(at('отчёт')).sort()).toEqual(['кривые.csv', 'рис 1.SVG']);
});

it('расширение дописано, а такой файл есть: система спрашивает о замене сама, вторым диалогом', async () => {
  mkdirSync(at('данные'));
  writeFileSync(at('данные', 'рис.png'), 'чужой');
  const refused = program([at('данные', 'рис'), null]);
  await refused.outputs.run(1, command);
  expect(refused.said).toEqual(['saving рис.png saving', '-']);
  expect(refused.suggested[1]).toBe(at('данные', 'рис.png'));
  expect(readFileSync(at('данные', 'рис.png'), 'utf8')).toBe('чужой');
  // Во втором диалоге имя полное: замену подтвердил системный вопрос
  const agreed = program([at('данные', 'рис'), at('данные', 'рис.png')]);
  await agreed.outputs.run(1, command);
  expect(readFileSync(at('данные', 'рис.png'), 'utf8')).toBe('<png>');
  // Чужое расширение — тоже не формат рисунка
  const other = program([at('данные', 'рис 1.5')]);
  await other.outputs.run(1, command);
  expect(readFileSync(at('данные', 'рис 1.5.png'), 'utf8')).toBe('<png>');
});

it('не записалось: причина названа, прежний файл цел, команда снова работает (FR-OUT-014)', async () => {
  mkdirSync(at('данные'));
  writeFileSync(at('данные', 'lah.png'), 'прежний');
  const full: Hooks = {
    write: () => Promise.reject(Object.assign(new Error(), { code: 'ENOSPC' })),
    rename: () => Promise.reject(new Error('не дошло')),
  };
  const p = program([at('данные', 'lah.png'), at('нет такой', 'lah.png')], full);
  await p.outputs.run(1, command);
  expect(p.asked[0]).toMatchObject({ msg: 'MSG-025', reason: 'file_no_space', args: { name: 'lah.png' } });
  expect(readFileSync(at('данные', 'lah.png'), 'utf8')).toBe('прежний');
  expect(readdirSync(at('данные'))).toEqual(['lah.png']);
  await p.outputs.run(1, command);
  expect(p.asked[1]).toMatchObject({ msg: 'MSG-025', reason: 'file_not_found' });
  expect(p.notices).toEqual([]);
  expect(p.log).toEqual(['file_no_space', 'file_not_found']);
  expect(p.said).toEqual(['saving lah.png saving', '-', 'saving lah.png saving', '-']);
});

it('диск молчит: через срок — отказ, а поздний ответ файла не оставляет', async () => {
  mkdirSync(at('СЕТЬ'));
  const p = program([at('СЕТЬ', 'lah.png')]);
  // Папка отвечает на первые вопросы и замолкает посреди записи
  disk.hang('СЕТЬ', 2);
  const done = p.outputs.run(1, command);
  await vi.waitFor(() => expect(disk.stuck('СЕТЬ')).toHaveLength(1));
  // Пока диск думает, видно, чем занята программа
  expect(p.said).toEqual(['saving lah.png saving']);
  p.clock.tick(SILENCE);
  await done;
  expect(p.asked[0]).toMatchObject({ msg: 'MSG-025', reason: 'disk_silent' });
  await disk.revive('СЕТЬ');
  await vi.waitFor(() => expect(readdirSync(at('СЕТЬ'))).toEqual([]));
});

it('молчит папка данных: диалог её почти не ждёт (R-4.6-9)', async () => {
  mkdirSync(at('свой'));
  const p = program([at('свой', 'lah.pdf')], undefined, at('СЕТЬ'));
  disk.hang('СЕТЬ');
  const done = p.outputs.run(1, command);
  await vi.waitFor(() => expect(disk.stuck('СЕТЬ')).toHaveLength(1));
  expect(p.suggested).toEqual([]);
  p.clock.tick(200);
  await done;
  expect(readFileSync(at('свой', 'lah.pdf'), 'utf8')).toBe('<pdf>');
});

it('пока диалог открыт, второго в том же окне нет, а в другом есть', async () => {
  let close: (path: null) => void = () => undefined;
  const p = program([new Promise((answer) => (close = answer)), null, null]);
  const first = p.outputs.run(1, command);
  await vi.waitFor(() => expect(p.suggested).toHaveLength(1));
  await p.outputs.run(1, command);
  expect(p.suggested).toHaveLength(1);
  await p.outputs.run(2, command);
  expect(p.suggested).toHaveLength(2);
  close(null);
  await first;
  await p.outputs.run(1, command);
  expect(p.suggested).toHaveLength(3);
});
