import type { FieldRule, Position, Problem, ReasonCode, StepGrid, SyncCore, SystemInput, VariantData } from '../contract';
import { problem } from '../contract';
import type { CommandReply, Load, SessionCommand } from './commands';
import { History } from './history';
import type {
  ElementRecord,
  FileState,
  HistoryLabel,
  SessionParams,
  Settings,
  SliderTarget,
  Snapshot,
  Variant,
} from './snapshot';
import {
  DEFAULT_PARAMS,
  DEFAULT_SETTINGS,
  DEFAULT_VARIANT,
  GRID_RULES,
  LETTER_RULE,
  LETTERS,
  NUMBER_RULES,
  POSITIONS,
  orderOf,
  paramRule,
  selected,
} from './snapshot';

/** Предел формулы типа 21 (FR-SCH-015). */
const FORMULA_LIMIT = 400;
const PARAM_LIMIT = 20;
/** Больше записей файл не держит (variant-v3, раздел 11). */
const RECORD_LIMIT = 500;

/** Система для запроса: девять выбранных звеньев. */
export function systemOf(variant: Variant): SystemInput {
  return {
    order: orderOf(variant),
    randomSeed: variant.randomSeed ?? 0,
    letters: { ...variant.letters },
    elements: POSITIONS.map((position) => {
      const { type, params, formula } = selected(variant, position);
      return { position, type, params: [...params], ...(formula !== undefined && { formula }) };
    }),
  };
}

/** N и воздействия, значения которых меняет ползунок: корней они не касаются, и
 * негодное значение видит только сборка для процесса (М-K-137). */
export function blocksOf(variant: Variant, target: SliderTarget): Position[] {
  const blocks = POSITIONS.slice(4);
  return target.by === 'param'
    ? blocks.filter((position) => position === target.position)
    : blocks.filter((position) => selected(variant, position).params.includes(target.letter));
}

/** Вариант для записи в файл: те же поля, только без запрета на правку. */
export const dataOf = (variant: Variant): VariantData => variant as unknown as VariantData;

interface Gesture {
  /** Номер окна: по нему узнаются движения того же жеста. */
  id: number;
  /** Номер сеанса. Окно после падения считает свои с начала, поэтому правки
   * склеивает он, а не номер окна. */
  serial: number;
  target: SliderTarget;
}

/** Команда отклонена: причина уходит окну ответом. */
class Refusal extends Error {
  readonly problem: Problem;
  constructor(reason: Problem) {
    super(reason.msg ?? reason.reason);
    this.problem = reason;
  }
}

/**
 * Сеанс: вариант, параметры, история. Живёт в главном процессе, в вебе — на
 * странице. Ни Electron, ни диска не знает: файлами занимается владелец.
 */
export class Session {
  readonly id: number;
  readonly #core: SyncCore;
  readonly #history = new History();
  readonly #listeners = new Set<(snapshot: Snapshot) => void>();
  #gesture: Gesture | null = null;
  #serial = 0;
  #snapshot: Snapshot;

  constructor(id: number, core: SyncCore, start: Partial<Load> & { settings?: Settings } = {}) {
    this.id = id;
    this.#core = core;
    this.#snapshot = {
      session: id,
      version: 1,
      opened: 1,
      variant: start.variant ?? DEFAULT_VARIANT,
      params: DEFAULT_PARAMS,
      settings: start.settings ?? DEFAULT_SETTINGS,
      file: { name: null, dirty: false, ...start.file },
      undo: null,
      redo: null,
      sliding: null,
      accepted: null,
    };
  }

  get snapshot(): Snapshot {
    return this.#snapshot;
  }

  subscribe(run: (snapshot: Snapshot) => void): () => void {
    this.#listeners.add(run);
    run(this.#snapshot);
    return () => this.#listeners.delete(run);
  }

  /** Другой вариант в том же окне: история очищается, параметры остаются. */
  load({ variant, file }: Load): void {
    this.#history.clear();
    this.#gesture = null;
    const opened = this.#snapshot.opened + 1;
    this.#publish({ variant, file: { ...file, dirty: false }, opened, sliding: null, accepted: null });
  }

  /** «Новый вариант»: вариант по умолчанию в том же окне (FR-SCH-008). */
  reset(file: Load['file']): void {
    this.load({ variant: DEFAULT_VARIANT, file });
  }

  /** Записано, не записано, переименовано: сообщает владелец. */
  setFile(patch: Partial<Omit<FileState, 'problem'>> & { problem?: Problem | undefined }): void {
    const { problem: reason, ...rest } = { ...this.#snapshot.file, ...patch };
    this.#publish({ file: { ...rest, ...(reason && { problem: reason }) } });
  }

  /** Окна больше нет: ползунок отпускать некому. Сообщает владелец окна. */
  endGesture(): void {
    if (!this.#gesture) return;
    this.#gesture = null;
    this.#publish({ sliding: null });
  }

  /** Настройки меняет один сеанс, получают все. */
  setSettings(settings: Settings): void {
    this.#publish({ settings });
  }

  run(command: SessionCommand): CommandReply {
    try {
      this.#run(command);
      return { ok: true, version: this.#snapshot.version };
    } catch (error) {
      if (error instanceof Refusal) return { ok: false, problem: error.problem };
      throw error;
    }
  }

  #run(command: SessionCommand): void {
    const { variant, params } = this.#snapshot;
    const edits = /^(edit|letters|slider|history)\./.test(command.t);
    if (edits && params.locked) throw new Refusal(because('locked'));
    switch (command.t) {
      case 'edit.param': {
        const { position, type, index } = command;
        if (index < 0 || index >= PARAM_LIMIT || !Number.isInteger(index)) throw badRequest();
        const text = this.#field(command.text, paramRule(position), { position, type, param: index });
        this.#edit(setParam(variant, command, text), { t: 'param', position, type, index });
        break;
      }
      case 'edit.formula': {
        const { position, text } = command;
        const now = selected(variant, position);
        if (now.type !== 21) throw typeChanged();
        const next = [...text].slice(0, FORMULA_LIMIT).join('');
        if (next === (now.formula ?? '')) break;
        this.#checkFormula(next, { position, type: 21 });
        this.#edit(replace(variant, { ...now, formula: next }), { t: 'formula', position });
        break;
      }
      case 'edit.type': {
        const { position, type } = command;
        const most = position === 'N' ? 12 : 'fgvz'.includes(position) ? 10 : 21;
        if (!Number.isInteger(type) || type < 1 || type > most) throw badRequest();
        this.#edit(setType(variant, position, type), { t: 'type', position });
        break;
      }
      case 'edit.swap':
        this.#edit({ ...variant, order: orderOf(variant) === 'R' ? 'N' : 'R' }, { t: 'order' });
        break;
      case 'edit.title':
        {
          const title = cleanTitle(command.text);
          if (title !== variant.title) this.#edit({ ...variant, title }, { t: 'title' });
        }
        break;
      case 'edit.seed': {
        const { seed } = command;
        if (!Number.isInteger(seed) || seed < 0 || seed > 0xffff_ffff) throw badRequest();
        if (seed !== variant.randomSeed) this.#edit({ ...variant, randomSeed: seed }, { t: 'seed' });
        break;
      }
      case 'letters.set': {
        const { letter } = command;
        const text = this.#field(command.text, LETTER_RULE, { field: letter });
        this.#edit(setLetters(variant, [{ letter, text }]), { t: 'letter', letter });
        break;
      }
      case 'letters.accept': {
        const values = command.values.map(({ letter, text }) => ({
          letter,
          text: this.#field(text, LETTER_RULE, { field: letter }),
        }));
        const letters = LETTERS.filter((l) => values.some((v) => v.letter === l));
        this.#edit(setLetters(variant, values), { t: 'accept', letters });
        this.#publish({ accepted: { version: this.#snapshot.version, letters } });
        break;
      }
      case 'slider.start':
        this.#serial += 1;
        this.#gesture = { id: command.gesture, serial: this.#serial, target: command.target };
        this.#publish({ sliding: this.#serial });
        break;
      case 'slider.move':
        this.#slide(command.gesture, command.text);
        break;
      case 'slider.end':
        if (this.#gesture?.id === command.gesture) this.endGesture();
        break;
      case 'slider.rollback': {
        const before = this.#history.drop(command.sliding);
        if (before) this.#publish({ variant: before, file: this.#dirty() });
        break;
      }
      case 'params.set':
        this.#publish({ params: this.#checkParams(params, command.patch) });
        break;
      case 'settings.set':
        this.#publish({ settings: { ...this.#snapshot.settings, ...command.patch } });
        break;
      case 'history.undo':
        this.#restore(this.#history.undo());
        break;
      case 'history.redo':
        this.#restore(this.#history.redo());
        break;
      default:
        // Команда приходит из окна через IPC: лишнее имя — отказ.
        command satisfies never;
        throw badRequest();
    }
  }

  #slide(gesture: number, draft: string): void {
    const { variant } = this.#snapshot;
    // Запоздалое движение прошлого жеста ничего не меняет.
    if (this.#gesture?.id !== gesture) return;
    const { target, serial } = this.#gesture;
    let next: Variant;
    if (target.by === 'letter') {
      const text = this.#field(draft, LETTER_RULE, { field: target.letter });
      next = setLetters(variant, [{ letter: target.letter, text }]);
    } else {
      const { position, type, index } = target;
      const text = this.#field(draft, paramRule(position), { position, type, param: index });
      next = setParam(variant, target, text);
    }
    // Та же строка — тот же вариант: ни сборки, ни записи (М-K-136, п. 1)
    if (next === variant) return;
    // Значение записывается, только если система с ним собирается (М-K-137).
    const { pade } = this.#snapshot.params;
    const blocks = blocksOf(next, target);
    const trial = this.#core.ask({ kind: 'trialBuild', system: systemOf(next), pade, blocks });
    const refused = trial.ok ? trial.reply.problem : trial.problem;
    if (refused) {
      const text = (v: Variant) => valueOf(v, target);
      const { reason = 'notAssembled', at, args } = refused;
      const values = { ...args, value: text(next), old: text(variant) || '0' };
      throw new Refusal(problem('MSG-057', reason, { ...(at && { at }), args: values }));
    }
    this.#edit(next, { t: 'slider', target }, serial);
  }

  /** Формула, неверная только при текущих A и B, принимается (FR-SCH-017). */
  #checkFormula(text: string, at: NonNullable<Problem['at']>): void {
    const { letters } = this.#snapshot.variant;
    const answer = this.#core.ask({ kind: 'checkFormula', text, letters: { ...letters } });
    if (!answer.ok) throw new Refusal({ ...answer.problem, at: { ...answer.problem.at, ...at } });
  }

  /** Проверить поле тем же правилом, что в окне (М-V-003, М-V-004). */
  #field(draft: string, rule: FieldRule, at: Problem['at']): string {
    const answer = this.#core.ask({ kind: 'checkField', draft, rule });
    if (answer.ok) return answer.reply.value.stored;
    const { problem: reason } = answer;
    throw new Refusal(at ? { ...reason, at: { ...reason.at, ...at } } : reason);
  }

  /** Те же правила, что у полей окна: негодное не хранится, откуда бы ни пришло. */
  #checkParams(now: SessionParams, patch: Partial<SessionParams>): SessionParams {
    const params: SessionParams = { ...now, ...patch, ...this.#storedParams(patch) };
    if (![2, 4, 6, 8, 10].includes(params.pade)) throw new Refusal(problem('MSG-042', 'padeOrder'));
    // Режим 1.1 знает только порядки 2 и 4 (М-B-021).
    return params.mode === 'compat11' && params.pade > 4 ? { ...params, pade: 4 } : params;
  }

  #storedParams(patch: Partial<SessionParams>): Partial<SessionParams> {
    const stored: Record<string, unknown> = {};
    for (const name of Object.keys(patch) as (keyof SessionParams)[]) {
      const value = patch[name];
      if (name in NUMBER_RULES) {
        const text = this.#field(String(value), NUMBER_RULES[name as keyof typeof NUMBER_RULES], undefined);
        stored[name] = typeof value === 'number' ? Number(text) : text;
      } else if (name in GRID_RULES) {
        const rules = GRID_RULES[name as keyof typeof GRID_RULES];
        const { from, to, step } = value as StepGrid;
        stored[name] = {
          from: this.#field(from, rules.from, undefined),
          to: this.#field(to, rules.to, undefined),
          step: this.#field(step, rules.step, undefined),
        };
      }
    }
    return stored;
  }

  #edit(next: Variant, label: HistoryLabel, gesture: number | null = null): void {
    const { variant } = this.#snapshot;
    // Прежнее значение — не правка: ни отмены, ни записи (М-V-004, п. 7).
    if (next === variant) return;
    this.#history.push(variant, next, label, gesture);
    this.#publish({ variant: next, file: this.#dirty() });
  }

  #restore(variant: Variant | null): void {
    if (variant) this.#publish({ variant, file: this.#dirty() });
  }

  #dirty(): FileState {
    return { ...this.#snapshot.file, dirty: true };
  }

  #publish(patch: Partial<Snapshot>): void {
    this.#snapshot = {
      ...this.#snapshot,
      ...patch,
      version: this.#snapshot.version + 1,
      undo: this.#history.undoLabel,
      redo: this.#history.redoLabel,
    };
    for (const run of [...this.#listeners]) run(this.#snapshot);
  }
}

/** Причина без сообщения каталога: это правило, а не ошибка программы. */
const because = (reason: ReasonCode): Problem => ({ reason, args: {}, severity: 'info' });
const badRequest = () => new Refusal(problem('MSG-067', 'badRequest'));
const typeChanged = () => new Refusal(problem('MSG-054', 'typeChanged', { severity: 'info' }));

/** До 200 знаков без управляющих (variant-v3, раздел 3). */
function cleanTitle(text: string): string {
  // eslint-disable-next-line no-control-regex
  return [...text.replace(/[\u0000-\u001f\u007f]/g, ' ')].slice(0, 200).join('').trim();
}

/**
 * Номер записи пары «позиция, тип»: выбранная, а если её нет — первая. В старых
 * файлах пара бывает записана несколько раз (FR-SCH-007).
 */
function indexOf(variant: Variant, { position, type }: Pick<ElementRecord, 'position' | 'type'>): number {
  const same = (e: ElementRecord) => e.position === position && e.type === type;
  const at = variant.elements.findIndex((e) => same(e) && e.selected);
  return at >= 0 ? at : variant.elements.findIndex(same);
}

function replace(variant: Variant, record: ElementRecord): Variant {
  const at = indexOf(variant, record);
  const elements = [...variant.elements];
  if (at >= 0) elements[at] = record;
  else if (elements.length < RECORD_LIMIT) elements.push(record);
  // Иначе такой вариант потом не записать
  else throw new Refusal({ reason: 'too_many_records', args: { record: RECORD_LIMIT + 1 }, severity: 'error' });
  return { ...variant, elements };
}

/** Текст значения, которое двигает ползунок. */
const valueOf = (variant: Variant, target: SliderTarget): string =>
  target.by === 'letter'
    ? (variant.letters[target.letter] ?? '')
    : (selected(variant, target.position).params[target.index] ?? '');

function setParam(
  variant: Variant,
  { position, type, index }: { position: ElementRecord['position']; type: number; index: number },
  text: string,
): Variant {
  const now = selected(variant, position);
  if (now.type !== type) throw typeChanged();
  if ((now.params[index] ?? '') === text) return variant;
  const params = Array.from({ length: Math.max(now.params.length, index + 1) }, (_, i) =>
    i === index ? text : (now.params[i] ?? ''),
  );
  return replace(variant, { ...now, params });
}

/** Параметры прежнего типа остаются в своей записи (FR-SCH-007). */
function setType(variant: Variant, position: ElementRecord['position'], type: number): Variant {
  if (selected(variant, position).type === type) return variant;
  const known = variant.elements[indexOf(variant, { position, type })];
  const others = variant.elements.map((e) =>
    e.position === position && e.selected ? { ...e, selected: false } : e,
  );
  return replace(
    { ...variant, elements: others },
    { ...(known ?? { position, type, params: [] }), selected: true },
  );
}

function setLetters(
  variant: Variant,
  values: readonly { letter: (typeof LETTERS)[number]; text: string }[],
): Variant {
  if (values.every(({ letter, text }) => (variant.letters[letter] ?? '') === text)) return variant;
  const letters = { ...variant.letters };
  for (const { letter, text } of values) letters[letter] = text;
  return { ...variant, letters };
}
