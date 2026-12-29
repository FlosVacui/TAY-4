import type { Problem, SyncCore } from '../contract';
import { problem } from '../contract';
import type { SessionClient, SliderTarget } from '../session';
import { blocksOf, systemOf } from '../session';
import { numberField } from './fields';
import type { ProblemModel, SliderModel } from './models';
import type { Words } from './words';

/** Делений ползунка (М-K-130). */
const STEPS = 200;
const RULE = { letters: 'none', number: { kind: 'any' }, empty: false } as const;
const keyOf = (target: SliderTarget) =>
  target.by === 'letter' ? target.letter : `${target.position}.${target.type}.${target.index}`;

interface State {
  open: boolean;
  from: string;
  to: string;
  /** Положение движка, пока его тянут. */
  position: number;
  /** Значение, когда ползунок открыли: «Вернуть» (FR-INP-022). */
  before: string;
  /** Последний отказ или сообщение; значение, к которому оно относится. */
  said: { problem: Problem; value: string } | null;
}

/**
 * Ползунки «Свойств» и «Значений». Отрезок, положение и запись значения считает
 * ядро (М-K-130…133), собирается ли с ним система — проверяет сеанс.
 */
export class Sliders {
  readonly #session: SessionClient;
  readonly #core: SyncCore;
  readonly #changed: () => void;
  readonly #states = new Map<string, State>();
  #gesture = 0;
  #moving: string | null = null;
  /** Последняя отправленная строка: та же строка — не движение (М-K-136). */
  #sent: string | null = null;

  constructor(session: SessionClient, core: SyncCore, changed: () => void) {
    this.#session = session;
    this.#core = core;
    this.#changed = changed;
  }

  /** Другой вариант: отрезки и «Вернуть» — от прежнего. */
  reset(): void {
    this.#states.clear();
    this.#moving = null;
    this.#sent = null;
  }

  #set(key: string, patch: Partial<State>): void {
    const state = this.#states.get(key);
    if (!state) return;
    this.#states.set(key, { ...state, ...patch });
    this.#changed();
  }

  /** Открыть: отрезок по умолчанию — от половины значения до полутора (М-K-131). */
  #open(key: string, target: SliderTarget, value: string): void {
    const range = this.#core.ask({ kind: 'sliderRange', value });
    const { from, to } = range.ok ? range.reply : { from: '0', to: '1' };
    this.#states.set(key, { open: true, from, to, position: 0, before: value, said: this.#broken(target, value) });
    this.#changed();
  }

  /** Система и сейчас не собирается: сказать сразу, до движения (MSG-053). */
  #broken(target: SliderTarget, value: string): State['said'] {
    const { variant, params } = this.#session.snapshot;
    const answer = this.#core.ask({
      kind: 'trialBuild',
      system: systemOf(variant),
      pade: params.pade,
      blocks: blocksOf(variant, target),
    });
    const refused = answer.ok ? answer.reply.problem : answer.problem;
    if (!refused) return null;
    const { reason = 'notAssembled', at, args } = refused;
    return { problem: problem('MSG-053', reason, { args, ...(at && { at }) }), value };
  }

  model(
    target: SliderTarget,
    value: string,
    words: Words,
    explain: (problem: Problem) => ProblemModel,
  ): SliderModel {
    const key = keyOf(target);
    const state = this.#states.get(key);
    const { from = '', to = '' } = state ?? {};
    const moving = this.#moving === key;
    // Закрытый ползунок ничего не спрашивает: их в окне десятки
    const at = state?.open
      ? this.#core.ask({ kind: 'slider', from, to, at: { by: 'value', text: value } })
      : null;
    const limit = (part: 'from' | 'to') =>
      numberField(words, this.#core, {
        id: `slider.${key}.${part}`,
        label: words.rich(`slider.${part}`),
        hint: words.t('set.range.hint'),
        text: state?.[part] ?? '',
        rule: RULE,
        commit: (draft) => {
          const answer = this.#core.ask({ kind: 'checkField', draft, rule: RULE });
          if (!answer.ok) return;
          const ends = { from, to, [part]: answer.reply.value.stored };
          const range = this.#core.ask({ kind: 'slider', ...ends, at: { by: 'position', position: 0 } });
          // «Границы отрезка — два разных числа»: прежние остаются (FR-INP-028)
          if (range.ok) this.#set(key, { ...ends, said: null });
          else this.#set(key, { said: { problem: range.problem, value } });
        },
      });
    const send = (text: string) => {
      this.#sent = text;
      void this.#session.send({ t: 'slider.move', gesture: this.#gesture, text }).then((reply) => {
        const now = this.#states.get(key);
        if (!now) return;
        // Значение варианта могло уже смениться: отказ относится к нынешнему
        if (reply.ok) this.#set(key, { said: null });
        else this.#set(key, { said: { problem: reply.problem, value: this.#valueOf(target) } });
      });
    };
    const said = state?.said?.value === value ? state.said.problem : null;
    const outside = at?.ok && at.reply.outside && !moving ? problem('MSG-055', undefined, { severity: 'info' }) : null;
    const shown = said ?? (at && !at.ok ? at.problem : outside);
    return {
      open: state?.open ?? false,
      toggle: () => {
        if (state?.open) this.#set(key, { open: false });
        else this.#open(key, target, value);
      },
      from: limit('from'),
      to: limit('to'),
      position: moving ? (state?.position ?? 0) : at?.ok ? at.reply.position : 0,
      steps: STEPS,
      start: () => {
        this.#gesture += 1;
        this.#moving = key;
        this.#sent = value;
        this.#set(key, { position: at?.ok ? at.reply.position : 0 });
        void this.#session.send({ t: 'slider.start', gesture: this.#gesture, target });
      },
      move: (position) => {
        if (this.#moving !== key) return;
        const answer = this.#core.ask({ kind: 'slider', from, to, at: { by: 'position', position } });
        if (!answer.ok) return this.#set(key, { position, said: { problem: answer.problem, value } });
        this.#set(key, { position });
        if (answer.reply.text !== this.#sent) send(answer.reply.text);
      },
      end: () => {
        if (this.#moving !== key) return;
        this.#moving = null;
        void this.#session.send({ t: 'slider.end', gesture: this.#gesture });
        this.#changed();
      },
      revert: () => {
        const before = state?.before;
        if (before === undefined || before === value) return;
        const command =
          target.by === 'letter'
            ? ({ t: 'letters.set', letter: target.letter, text: before } as const)
            : ({
                t: 'edit.param',
                position: target.position,
                type: target.type,
                index: target.index,
                text: before,
              } as const);
        void this.#session.send(command).then((reply) => {
          const now = this.#valueOf(target);
          const args = { value: before || '0' };
          const answer = reply.ok ? problem('MSG-056', undefined, { args, severity: 'info' }) : reply.problem;
          this.#set(key, { said: { problem: answer, value: now } });
        });
      },
      ...(shown && { problem: explain(this.#local(shown, words)) }),
    };
  }

  /** Числа в тексте сообщения — со знаком языка. */
  #local(reason: Problem, words: Words): Problem {
    const args = { ...reason.args };
    for (const name of ['value', 'old']) {
      const text = args[name];
      if (typeof text === 'string') args[name] = words.stored(text);
    }
    return { ...reason, args };
  }

  #valueOf(target: SliderTarget): string {
    const { variant } = this.#session.snapshot;
    if (target.by === 'letter') return variant.letters[target.letter] ?? '';
    const element = variant.elements.find((e) => e.position === target.position && e.selected);
    return element?.params[target.index] ?? '';
  }
}
