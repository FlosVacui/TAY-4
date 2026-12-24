import type { FieldRule, Problem, SyncCore } from '../contract';
import type { Rich } from '../i18n';
import type { FieldCheck, FieldModel } from './models';
import type { SettingSpec } from './studies';
import type { Words } from './words';

/** Проверка черновика ядром: то же правило, что в сеансе. */
export function checker(core: SyncCore, rule: FieldRule): (draft: string) => FieldCheck {
  return (draft) => {
    const answer = core.ask({ kind: 'checkField', draft: draft.replace('\u2212', '-'), rule });
    if (answer.ok) return { ok: true, stored: answer.reply.value.stored };
    const char = answer.problem.at?.char;
    return { ok: false, problem: answer.problem, ...(char !== undefined && { char }) };
  };
}

export const accept = (): FieldCheck => ({ ok: true, stored: '' });

export interface NumberField {
  id: string;
  label: Rich;
  hint: string;
  unit?: string;
  text: string;
  rule: FieldRule;
  /** «Защита от правки»: видно, но не правится. */
  readonly?: boolean;
  commit(draft: string): void;
}

/** Поле числа. Показывает хранимую запись со знаком языка. */
export function numberField(words: Words, core: SyncCore, spec: NumberField): FieldModel {
  const { id, label, hint, unit = '', text, rule, readonly = false, commit } = spec;
  return {
    id,
    label,
    hint,
    unit,
    kind: rule.letters === 'none' ? 'number' : 'letterOrNumber',
    text: words.stored(text),
    check: checker(core, rule),
    commit: (draft) => commit(draft.replace('\u2212', '-')),
    disabled: readonly,
    readonly,
  };
}

export function choiceField(
  spec: Omit<NumberField, 'rule'> & { choices: { value: string; label: string }[] },
): FieldModel {
  const { id, label, hint, text, choices, readonly = false, commit } = spec;
  const locked = { disabled: readonly, readonly };
  return { id, label, hint, unit: '', kind: 'choice', text, choices, check: accept, commit, ...locked };
}

export function switchField(spec: Omit<NumberField, 'rule'>): FieldModel {
  const { id, label, hint, text, readonly = false, commit } = spec;
  return { id, label, hint, unit: '', kind: 'switch', text, check: accept, commit, disabled: readonly, readonly };
}

/** Поле по описанию из `studies.ts`. */
export function settingField(
  words: Words,
  core: SyncCore,
  spec: SettingSpec,
  text: string,
  commit: (draft: string) => void,
): FieldModel {
  const common = {
    id: spec.id,
    label: words.rich(spec.label, spec.args),
    hint: words.t(spec.hint),
    text,
    commit,
  };
  if (spec.kind === 'switch') return switchField(common);
  if (spec.kind === 'choice') {
    const choices = (spec.choices ?? []).map((c) => ({ value: c.value, label: words.t(c.label) }));
    return choiceField({ ...common, choices });
  }
  return numberField(words, core, {
    ...common,
    ...(spec.unit && { unit: words.t(spec.unit) }),
    rule: spec.rule as FieldRule,
  });
}

/** Хранимая запись после проверки или причина отказа. */
export const checked = (field: FieldModel, draft: string): { text: string } | { problem: Problem } => {
  const result = field.check(draft);
  return result.ok ? { text: result.stored } : { problem: result.problem };
};
