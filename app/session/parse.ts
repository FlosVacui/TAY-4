import type { Letter, Position } from '../contract';
import type { AnyCommand } from './commands';
import { EXAMPLE_IDS } from './examples';
import type { Settings } from './snapshot';
import { COLUMN, DEFAULT_PARAMS, DEFAULT_SETTINGS, FAMILY_LIMIT, LETTERS, POSITIONS } from './snapshot';

type Check = (value: unknown) => boolean;
type Shape = Record<string, Check>;

const text =
  (limit: number): Check =>
  (v) =>
    typeof v === 'string' && v.length <= limit;
const whole: Check = (v) => Number.isInteger(v) && (v as number) >= 0 && (v as number) <= 0xffff_ffff;
const oneOf =
  (...list: readonly unknown[]): Check =>
  (v) =>
    list.includes(v);

const isRecord = (v: unknown): v is Record<string, unknown> =>
  typeof v === 'object' && v !== null && !Array.isArray(v);
/** Ровно эти поля: лишнее — отказ. */
const shaped = (v: unknown, shape: Shape): boolean =>
  isRecord(v) &&
  Object.keys(v).length === Object.keys(shape).length &&
  Object.entries(shape).every(([name, check]) => Object.hasOwn(v, name) && check(v[name]));

const position: Check = (v) => POSITIONS.includes(v as Position);
const letter: Check = (v) => LETTERS.includes(v as Letter);
const field = text(64);
const grid: Check = (v) => shaped(v, { from: field, to: field, step: field });
/** Ширина колонки: в пределах или ноль — по размеру окна. */
const width =
  ({ min, max }: { min: number; max: number }): Check =>
  (v) =>
    v === 0 || (whole(v) && (v as number) >= min && (v as number) <= max);

/** Допустимые значения там, где тип — перечисление. */
const CHOICES: Record<string, Check> = {
  mode: oneOf('main', 'compat11'),
  openNyquist: oneOf('h', 'x'),
  openBode: oneOf('h', 'x'),
  openSystem: oneOf('h', 'x'),
  bodeShift: oneOf('auto', '1', '2', '3'),
  rootsOf: oneOf('closed', 'openH', 'openX'),
  second: oneOf('none', 'y', 'f', 'g', 'h', 'u', 'v', 'x', 'z'),
  band: oneOf('five', 'two'),
  partitionLetter: letter,
  cycleBy: oneOf('K', 'A', 'B'),
  lang: oneOf('ru', 'en'),
  theme: oneOf('light', 'dark', 'hc', 'system'),
  csvSign: oneOf('comma', 'dot'),
  leftColumn: oneOf('full', 'icons'),
  rightColumn: oneOf('open', 'closed'),
  leftWidth: width(COLUMN.left),
  rightWidth: width(COLUMN.right),
};

/** Часть параметров: имена известны, типы — как у значений по умолчанию. */
const patchOf =
  (defaults: object): Check =>
  (v) =>
    isRecord(v) &&
    Object.entries(v).every(([name, value]) => {
      if (!Object.hasOwn(defaults, name)) return false;
      const sample = (defaults as Record<string, unknown>)[name];
      if (CHOICES[name]) return CHOICES[name](value);
      if (isRecord(sample)) return grid(value);
      if (typeof sample === 'number') return whole(value);
      return typeof sample === 'boolean' ? typeof value === 'boolean' : field(value);
    });

const settingsPatch = patchOf(DEFAULT_SETTINGS);

/**
 * Настройки из файла: чего нет или что негодно, берётся из `defaults`. Поэтому и старый, и
 * испорченный файл запуску не мешает (FR-UI-003).
 */
export function readSettings(value: unknown, defaults: Settings): Settings {
  if (!isRecord(value)) return defaults;
  const known = Object.keys(DEFAULT_SETTINGS).filter((name) => settingsPatch({ [name]: value[name] }));
  return { ...defaults, ...Object.fromEntries(known.map((name) => [name, value[name]])) };
}

const target: Check = (v) =>
  shaped(v, { by: oneOf('letter'), letter }) ||
  shaped(v, { by: oneOf('param'), position, type: whole, index: whole });
const values: Check = (v) =>
  Array.isArray(v) && v.length <= 4 && v.every((item) => shaped(item, { letter, text: field }));

const texts: Check = (v) => Array.isArray(v) && v.length <= FAMILY_LIMIT && v.every(field);
/** Какое окно процесса: см. `ProcessPath`. */
const resume: Check = (v) => v === null || shaped(v, { from: field, to: field, shifts: whole, nodes: whole });

/** Рисунок или кривые: 64 МБ — это миллион точек. */
const bytes: Check = (v) => v instanceof Uint8Array && v.length > 0 && v.length <= 64 * 1024 * 1024;
const FORMATS = { figure: ['svg', 'pdf', 'png'], curves: ['csv'] };
const files: Check = (v) =>
  Array.isArray(v) &&
  v.length > 0 &&
  Object.values(FORMATS).some((own) => v.length <= own.length && v.every((f) => shaped(f, { format: oneOf(...own), bytes })));

const id = text(200);
const listOf =
  (limit: number, item: Check): Check =>
  (v) =>
    Array.isArray(v) && v.length <= limit && v.every(item);
const flag: Check = (v) => typeof v === 'boolean';
/** Строка системного меню: команда, черта или подменю из команд. */
const menuCommand: Check = (v) =>
  shaped(v, {
    id: text(40),
    label: text(300),
    key: text(40),
    enabled: flag,
    checked: (mark) => mark === null || flag(mark),
  });
const menuEntry: Check = (v) =>
  v === null || menuCommand(v) || shaped(v, { title: text(100), items: listOf(20, menuCommand) });
const SHAPES: Record<AnyCommand['t'], Shape> = {
  'edit.param': { position, type: whole, index: whole, text: field },
  'edit.formula': { position, text: text(2000) },
  'edit.type': { position, type: whole },
  'edit.swap': {},
  'edit.title': { text: text(1000) },
  'edit.seed': { seed: whole },
  'letters.set': { letter, text: field },
  'letters.accept': { values },
  'slider.start': { gesture: whole, target },
  'slider.move': { gesture: whole, text: field },
  'slider.end': { gesture: whole },
  'slider.rollback': { sliding: whole },
  'params.set': { patch: patchOf(DEFAULT_PARAMS) },
  'settings.set': { patch: settingsPatch },
  'pins.hold': { resume },
  'pins.copy': { id },
  'pins.family': { texts, range: grid },
  'pins.remove': { id },
  'pins.clear': {},
  'pins.restore': { id, resume },
  'history.undo': {},
  'history.redo': {},
  'file.new': {},
  'file.open': { window: oneOf('same', 'new') },
  'file.save': {},
  'file.saveAs': {},
  'file.saveControl2': {},
  'file.recent': { id: whole },
  'file.forget': { id: whole },
  'file.example': { id: oneOf(...EXAMPLE_IDS) },
  'file.draft': { id, action: oneOf('open', 'remove') },
  'shell.quit': {},
  'shell.restartCore': {},
  'shell.saveLog': {},
  'shell.window': {},
  'shell.answer': { id: whole, button: (v) => v === null || text(40)(v) },
  'shell.copy': { text: text(1_000_000) },
  'shell.copyPicture': { png: bytes },
  // Имя — одно слово: папку окно не называет
  'shell.export': { kind: oneOf('figure', 'curves'), name: (v) => typeof v === 'string' && /^[a-z0-9]{1,20}$/.test(v), files },
  'shell.menu': { sections: listOf(12, (v) => shaped(v, { title: text(100), items: listOf(80, menuEntry) })) },
};

/**
 * Команда из окна. Окно могло быть захвачено (arc42, У-5), поэтому главный
 * процесс верит только тому, что прошло проверку полей.
 */
export function parseCommand(value: unknown): AnyCommand | null {
  if (!isRecord(value) || typeof value.t !== 'string' || !Object.hasOwn(SHAPES, value.t)) return null;
  const shape = SHAPES[value.t as AnyCommand['t']];
  return shaped(value, { t: () => true, ...shape }) ? (value as AnyCommand) : null;
}
