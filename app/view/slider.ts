import type { Problem, SyncCore } from '../contract';
import type { SessionClient, SliderTarget } from '../session';
import { numberField } from './fields';
import type { ProblemModel, SliderModel } from './models';
import type { Words } from './words';

/** Делений ползунка (М-K-130). */
const STEPS = 200;
const keyOf = (target: SliderTarget) =>
  target.by === 'letter' ? target.letter : `${target.position}.${target.type}.${target.index}`;

interface State {
  open: boolean;
  from: string;
  to: string;
  position: number;
  /** Значение до жеста: «Вернуть». */
  before: string | null;
  problem: Problem | null;
}

/**
 * Ползунки «Свойств» и «Значений». Положение и значение связывает ядро
 * (`slider`): до 5.2 оно отвечает `notReady`, и полоса показывает причину.
 */
export class Sliders {
  readonly #session: SessionClient;
  readonly #core: SyncCore;
  readonly #changed: () => void;
  readonly #states = new Map<string, State>();
  #gesture = 0;
  #moving: string | null = null;

  constructor(session: SessionClient, core: SyncCore, changed: () => void) {
    this.#session = session;
    this.#core = core;
    this.#changed = changed;
  }

  model(
    target: SliderTarget,
    value: string,
    words: Words,
    explain: (problem: Problem) => ProblemModel,
  ): SliderModel {
    const key = keyOf(target);
    const state = this.#states.get(key) ?? {
      open: false,
      from: '',
      to: '',
      position: 0,
      before: null,
      problem: null,
    };
    const set = (patch: Partial<State>) => {
      this.#states.set(key, { ...(this.#states.get(key) ?? state), ...patch });
      this.#changed();
    };
    const limit = (part: 'from' | 'to') =>
      numberField(words, this.#core, {
        id: `slider.${key}.${part}`,
        label: words.rich(`slider.${part}`),
        hint: words.t('set.range.hint'),
        text: state[part],
        rule: { letters: 'none', number: { kind: 'any' }, empty: false },
        commit: (draft) => {
          const answer = this.#core.ask({
            kind: 'checkField',
            draft,
            rule: { letters: 'none', number: { kind: 'any' }, empty: false },
          });
          if (answer.ok) set({ [part]: answer.reply.value.stored, problem: null });
        },
      });
    const send = (text: string) =>
      void this.#session.send({ t: 'slider.move', gesture: this.#gesture, text }).then((reply) => {
        set({ problem: reply.ok ? null : reply.problem });
      });
    return {
      open: state.open,
      toggle: () => set({ open: !state.open }),
      from: limit('from'),
      to: limit('to'),
      position: state.position,
      steps: STEPS,
      start: () => {
        this.#gesture += 1;
        this.#moving = key;
        set({ before: value });
        void this.#session.send({ t: 'slider.start', gesture: this.#gesture, target });
      },
      move: (position) => {
        if (this.#moving !== key) return;
        const at = { by: 'position' as const, position };
        const answer = this.#core.ask({ kind: 'slider', from: state.from, to: state.to, at });
        if (!answer.ok) return set({ position, problem: answer.problem });
        set({ position });
        send(answer.reply.text);
      },
      end: () => {
        if (this.#moving !== key) return;
        this.#moving = null;
        void this.#session.send({ t: 'slider.end', gesture: this.#gesture });
      },
      revert: () => {
        const { before } = this.#states.get(key) ?? state;
        if (before === null) return;
        const command =
          target.by === 'letter'
            ? ({ t: 'letters.set', letter: target.letter, text: before } as const)
            : ({ t: 'edit.param', ...target, text: before } as const);
        void this.#session.send(command);
      },
      ...(state.problem && { problem: explain(state.problem) }),
    };
  }
}
