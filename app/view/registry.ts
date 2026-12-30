import type { Problem } from '../contract';
import type { Key } from '../i18n';
import { richText } from '../i18n';
import { EXAMPLE_IDS, POSITIONS } from '../session';
import type { SystemItem, SystemMenu } from '../session';
import type { CommandId } from './command-ids';
import { ANALYSIS_VIEWS, FREQ_VIEWS, RECENT_SLOTS } from './command-ids';
import type { CommandModel, CommandsModel, MenuModel, SubmenuModel } from './models';
import { TAB_IDS } from './studies';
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
  /**
   * Почему сейчас недоступна; `null` — доступна. Ключ словаря видно в подсказке, причину
   * с кодом нажавший клавишу получает ещё и уведомлением.
   */
  why?: () => Key | Problem | null;
  /** В программе этого ещё нет: команда стоит в меню, но не работает и в списке клавиш её нет. */
  soon?: true;
  checked?: () => boolean;
  /** Пункта сейчас нет и в меню: место в списке последних пусто. */
  gone?: () => boolean;
  /** Команда есть только у вида, который умеет её выполнить: иначе её клавиша свободна. */
  offered?: () => boolean;
  /** `area` — область, где нажали клавишу; из меню и кнопкой — `other`. */
  run?(area: Area): void;
}

const NAMES: Record<string, string> = {
  PageDown: 'PgDn',
  PageUp: 'PgUp',
  Escape: 'Esc',
  Equal: '+',
  Minus: '\u2212',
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

/** Сочетание для меню macOS: там клавиши названы по-своему. */
const accelerator = (chord: string): string =>
  chord.replace('Mod', 'Cmd').replace('Equal', 'Plus').replace('Minus', '-').replace(/(Key|Digit)(?=.$)/, '');

const chordOf = ({ code, mod, ctrl, shift, alt }: KeyPress): string =>
  [mod && 'Mod', ctrl && 'Ctrl', shift && 'Shift', alt && 'Alt', code].filter(Boolean).join('+');

type Entry = CommandId | { title: Key; items: CommandId[] };

const RECENT: Entry = { title: 'cmd.recent', items: ['file.recent', ...RECENT_SLOTS.map((slot): CommandId => `recent.${slot}`)] };
const EXAMPLES: Entry = { title: 'cmd.examples', items: EXAMPLE_IDS.map((id): CommandId => `example.${id}`) };
/** Есть только у прежнего вида: в А2 «Держать на виду» нет (3.2, решение 24.12.2026). */
const FORMER: Entry = 'show.keep';

/** Меню 3.2, раздел 5: имена команд по разделам. */
const MENU: [Key, Entry[][]][] = [
  [
    'menu.file',
    [
      ['file.new', 'file.open', 'file.openWindow', 'window.new', RECENT, EXAMPLES, 'file.start'],
      ['file.save', 'file.saveAs'],
      ['file.saveControl2', 'output.csv', { title: 'menu.csvSign', items: ['csv.comma', 'csv.dot'] }, 'output.table'],
      ['output.picture', 'output.export', 'output.screenshot', 'output.windowshot', 'output.print'],
      ['file.quit'],
    ],
  ],
  [
    'menu.edit',
    [
      ['edit.undo', 'edit.redo'],
      ['edit.copy', 'edit.copyPicture', { title: 'menu.copyFormulas', items: ['edit.copyText', 'edit.copyLatex', 'edit.copyMathcad'] }],
      ['curves.hold', 'curves.clear'],
    ],
  ],
  [
    'menu.scheme',
    [
      ['scheme.swap', 'scheme.tf', 'scheme.slider', 'scheme.lock'],
      [{ title: 'menu.position', items: POSITIONS.map((id): CommandId => `position.${id}`) }],
    ],
  ],
  [
    'menu.study',
    [
      TAB_IDS.map((id): CommandId => `tab.${id}`),
      FREQ_VIEWS.map((id): CommandId => `view.${id}`),
      ['study.rootTable', 'study.family', 'study.limits'],
    ],
  ],
  ['tab.analysis', [ANALYSIS_VIEWS.map((id): CommandId => `view.${id}`)]],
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
      [{ title: 'menu.pair', items: TAB_IDS.map((id): CommandId => `pair.${id}`) }, 'layout.pair', 'window.detach', 'window.restore'],
      ['layout.left', 'layout.right', 'layout.presentation', 'layout.reset'],
      ['focus.indicators', 'focus.values'],
      ['show.keep', 'show.grid', 'show.thick', 'show.marks'],
      ['plot.back', 'plot.home', 'plot.crossover'],
      [
        { title: 'menu.theme', items: ['theme.light', 'theme.dark', 'theme.hc', 'theme.system'] },
        { title: 'menu.language', items: ['lang.ru', 'lang.en'] },
        { title: 'menu.scale', items: ['scale.in', 'scale.out', 'scale.reset'] },
      ],
    ],
  ],
  ['menu.help', [['help.context', 'help.keys', 'help.contents', 'help.cli', 'help.log', 'help.about']]],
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
  readonly #refused: (why: Key | Problem) => void;

  constructor(specs: CommandSpec[], mac: boolean, refused: (why: Key | Problem) => void) {
    this.#refused = refused;
    this.#all = new Map(specs.map((spec) => [spec.id, spec]));
    this.#mac = mac;
  }

  #why({ soon, offered, why }: CommandSpec): Key | Problem | null {
    if (soon) return 'why.soon';
    if (offered && !offered()) return 'why.notHere';
    return why?.() ?? null;
  }

  run(id: CommandId, area: Area = 'other'): void {
    const spec = this.#all.get(id);
    if (!spec) return;
    const why = this.#why(spec);
    if (why === null) spec.run?.(area);
    else if (spec.soon || typeof why !== 'string') this.#refused(why);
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
    const { label, args, tail, keys, checked } = spec;
    const why = this.#why(spec);
    const more = tail?.() ?? '';
    return {
      id,
      label: [
        ...words.rich(label, args?.(words)),
        ...(more ? [{ text: `: ${more}`, style: 'normal' as const }] : []),
      ],
      key: keys?.[0] ? keyName(keys[0], this.#mac) : '',
      enabled: why === null,
      ...(why !== null && { reason: words.why(why) }),
      ...(checked && { checked: checked() }),
      run: () => this.run(id),
    };
  }

  /** Все команды по имени: их берут и меню, и действия сообщений. */
  commands(words: Words): CommandsModel {
    return Object.fromEntries(this.ids.map((id) => [id, this.model(id, words)])) as CommandsModel;
  }

  menu(words: Words, all: CommandsModel, main: CommandId): MenuModel {
    const here = (id: CommandId) => !this.#all.get(id)?.gone?.();
    const shown = (id: CommandId) => {
      const { soon, offered } = this.#all.get(id) as CommandSpec;
      return !soon && (offered?.() ?? true) && here(id);
    };
    const entry = (item: Entry): CommandModel | SubmenuModel =>
      typeof item === 'string' ? all[item] : { title: words.t(item.title), items: item.items.filter(here).map((id) => all[id]) };
    return {
      sections: MENU.map(([title, groups]) => ({
        title: words.t(title),
        items: groups.map((group) => group.filter((item) => item !== FORMER).map(entry)),
        groups: groups
          .map((group) => group.flatMap((item) => (typeof item === 'string' ? item : item.items)))
          .map((group) => group.filter(shown).map((id) => all[id]))
          .filter((group) => group.length > 0),
      })),
      toolbar: TOOLBAR.map((ids) => ids.map((id) => all[id])),
      main: all[main],
    };
  }

  /** Меню для macOS: его рисует система, индексов в нём нет. Клавиши областей она отняла бы у полей ввода. */
  system(menu: MenuModel): SystemMenu {
    const item = ({ id, label, enabled, checked }: CommandModel): SystemItem => {
      const { keys, areas } = this.#all.get(id) as CommandSpec;
      return { id, label: richText(label), key: keys?.[0] && !areas ? accelerator(keys[0]) : '', enabled, checked: checked ?? null };
    };
    return menu.sections.map(({ title, items }) => ({
      title,
      items: items.flatMap((group, i) => [
        ...(i > 0 ? [null] : []),
        ...group.map((entry) => ('items' in entry ? { title: entry.title, items: entry.items.map(item) } : item(entry))),
      ]),
    }));
  }

  /** Для окна «Клавиши». */
  keys(words: Words) {
    return [...this.#all.values()]
      .filter((spec) => !spec.soon && (spec.offered?.() ?? true))
      .map((spec) => this.model(spec.id, words))
      .filter((command) => command.key !== '')
      .map(({ key, label }) => ({ key, label }));
  }

  get ids(): CommandId[] {
    return [...this.#all.keys()];
  }
}
