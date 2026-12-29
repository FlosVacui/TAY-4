import type { Problem } from '../contract';
import type { Key } from '../i18n';
import type { CommandId } from './command-ids';
import type { CommandModel, CommandsModel, MenuModel } from './models';
import type { Words } from './words';

/** Нажатие без DOM. `mod` — Ctrl, на macOS — Cmd. */
export interface KeyPress {
  code: string;
  mod: boolean;
  /** Ctrl на macOS, где `mod` — Cmd. На других системах не нужен. */
  ctrl?: boolean;
  shift: boolean;
  alt: boolean;
  repeat: boolean;
}

/** Область в фокусе: сообщает компонент. */
export type Area =
  | 'scheme'
  | 'properties'
  | 'values'
  | 'tabs'
  | 'settings'
  | 'plot'
  | 'table'
  | 'indicators'
  | 'menu'
  | 'dialog'
  | 'other';

/** Порядок обхода по Ctrl+F6: сверху вниз, слева направо (3.2, раздел 6). */
export const AREAS: readonly Area[] = [
  'scheme',
  'properties',
  'values',
  'tabs',
  'settings',
  'plot',
  'table',
  'indicators',
];

export interface CommandSpec {
  id: CommandId;
  label: Key;
  /** Подстановки подписи: имя вкладки. */
  args?: (words: Words) => Record<string, string>;
  /** Добавка к подписи: «Отменить: K в W». */
  tail?: () => string;
  /** Сочетания: `Mod+Shift+KeyS`. Первое показывается. */
  keys?: string[];
  /** Клавиша действует только в этих областях (3.2, раздел 6, правило 7). */
  areas?: Area[];
  enabled?: () => boolean;
  /** Почему недоступна: скажет подсказка, а нажавшему клавишу — уведомление. */
  refusal?: () => Problem | null;
  checked?: () => boolean;
  /** Команда есть только у вида, который умеет её выполнить: иначе её клавиша свободна. */
  offered?: () => boolean;
  /** `area` — область, где нажали клавишу; из меню и кнопкой — `other`. */
  run(area: Area): void;
}

const NAMES: Record<string, string> = {
  Backspace: 'Backspace',
  PageDown: 'PgDn',
  PageUp: 'PgUp',
  Escape: 'Esc',
};

/** Сочетание для показа. */
export function keyName(chord: string, mac: boolean): string {
  return chord
    .split('+')
    .map((part) => {
      if (part === 'Mod') return mac ? 'Cmd' : 'Ctrl';
      return NAMES[part] ?? part.replace(/^(Key|Digit)/, '');
    })
    .join('+');
}

const chordOf = ({ code, mod, ctrl, shift, alt }: KeyPress): string =>
  [mod && 'Mod', ctrl && 'Ctrl', shift && 'Shift', alt && 'Alt', code].filter(Boolean).join('+');

/** Меню: имена команд по разделам (3.2, раздел 5). */
const MENU: [Key, CommandId[][]][] = [
  [
    'menu.file',
    [
      ['file.new', 'file.open', 'file.openWindow', 'file.save', 'file.saveAs', 'file.saveControl2'],
      ['output.picture', 'output.export', 'output.print', 'output.csv', 'output.table'],
      ['file.quit'],
    ],
  ],
  [
    'menu.edit',
    [
      ['edit.undo', 'edit.redo'],
      ['edit.copyPicture', 'edit.copyText', 'edit.copyLatex'],
      ['curves.hold', 'curves.clear'],
    ],
  ],
  ['menu.scheme', [['scheme.swap', 'scheme.tf', 'scheme.lock']]],
  [
    'menu.study',
    [
      ['tab.system', 'tab.roots', 'tab.routh', 'tab.freq', 'tab.process', 'tab.minimum', 'tab.analysis'],
      ['study.rootTable', 'study.family', 'study.limits'],
    ],
  ],
  [
    'menu.calc',
    [
      ['calc.recalc', 'calc.continue', 'calc.stop', 'calc.stopAll', 'calc.restart'],
      ['calc.acceptBest'],
      ['calc.auto', 'calc.params', 'calc.compat'],
    ],
  ],
  [
    'menu.view',
    [
      ['plot.back', 'plot.home', 'plot.crossover'],
      ['show.keep', 'show.grid', 'show.thick', 'show.marks'],
      ['theme.light', 'theme.dark', 'theme.hc', 'theme.system'],
      ['lang.ru', 'lang.en'],
    ],
  ],
  ['menu.help', [['help.keys', 'help.log', 'help.about']]],
];

const TOOLBAR: CommandId[][] = [
  ['file.new', 'file.open', 'file.save'],
  ['edit.undo', 'edit.redo'],
  ['calc.recalc', 'calc.stop'],
  ['curves.hold', 'output.picture'],
];

/** Реестр команд: один список для меню, панели, клавиш и меню macOS. */
export class Registry {
  readonly #all: Map<CommandId, CommandSpec>;
  readonly #mac: boolean;
  readonly #refused: (problem: Problem) => void;

  constructor(specs: CommandSpec[], mac: boolean, refused: (problem: Problem) => void) {
    this.#refused = refused;
    this.#all = new Map(specs.map((spec) => [spec.id, spec]));
    this.#mac = mac;
  }

  run(id: CommandId, area: Area = 'other'): void {
    const spec = this.#all.get(id);
    if (!spec || !(spec.offered?.() ?? true) || !(spec.enabled?.() ?? true)) return;
    const refusal = spec.refusal?.();
    if (refusal) this.#refused(refusal);
    else spec.run(area);
  }

  /** Обработать нажатие: `true` — клавиша занята программой. */
  press(press: KeyPress, area: Area): boolean {
    const chord = chordOf(press);
    for (const spec of this.#all.values()) {
      if (!spec.keys?.includes(chord)) continue;
      if (spec.areas && !spec.areas.includes(area)) continue;
      if (spec.offered && !spec.offered()) continue;
      // F-клавиши — без автоповтора (FR-UI-012)
      if (!press.repeat || !/^F\d/.test(press.code)) this.run(spec.id, area);
      return true;
    }
    return false;
  }

  model(id: CommandId, words: Words): CommandModel {
    const spec = this.#all.get(id) as CommandSpec;
    const { label, args, tail, keys, enabled, checked, offered } = spec;
    const refusal = spec.refusal?.() ?? null;
    const why = refusal && words.problem(refusal);
    const more = tail?.() ?? '';
    return {
      id,
      label: [
        ...words.rich(label, args?.(words)),
        ...(more ? [{ text: `: ${more}`, style: 'normal' as const }] : []),
      ],
      key: keys?.[0] ? keyName(keys[0], this.#mac) : '',
      enabled: (offered?.() ?? true) && (enabled?.() ?? true) && !refusal,
      ...(why && { reason: [why.title, why.text].filter(Boolean).join('. ') }),
      ...(checked && { checked: checked() }),
      run: () => this.run(id),
    };
  }

  /** Все команды по имени: их берут и меню, и действия сообщений. */
  commands(words: Words): CommandsModel {
    return Object.fromEntries(this.ids.map((id) => [id, this.model(id, words)])) as CommandsModel;
  }

  menu(words: Words, all: CommandsModel): MenuModel {
    const models = (ids: CommandId[]) => ids.map((id) => all[id]);
    return {
      sections: MENU.map(([title, groups]) => ({ title: words.t(title), groups: groups.map(models) })),
      toolbar: TOOLBAR.map(models),
    };
  }

  /** Для окна «Клавиши». */
  keys(words: Words) {
    return [...this.#all.values()]
      .filter((spec) => spec.offered?.() ?? true)
      .map((spec) => this.model(spec.id, words))
      .filter((command) => command.key !== '')
      .map(({ key, label }) => ({ key, label }));
  }

  get ids(): CommandId[] {
    return [...this.#all.keys()];
  }
}
