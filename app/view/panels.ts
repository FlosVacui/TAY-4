// Схема, «Свойства звена», «Значения».
import type { Letter, Position, Summary, SyncCore } from '../contract';
import { parseRich } from '../i18n';
import type { SessionCommand, SliderTarget, Snapshot } from '../session';
import { LETTER_RULE, POSITIONS, orderOf, paramRule, selected } from '../session';
import { typeInfo, typesOf } from './elements';
import { numberField } from './fields';
import type { ProblemModel, PropertiesModel, SchemeModel, SliderModel, ValuesModel } from './models';
import { letterOf, paramOf } from './params';
import { usedLetters } from './studies';
import type { Words } from './words';

export interface PanelContext {
  snapshot: Snapshot;
  /** Правка варианта; отказ сеанса показывает вид, молча он не пропадает. */
  session: { send(command: SessionCommand): void };
  core: SyncCore;
  words: Words;
  summary: Summary | null;
  selected: Position | null;
  select(position: Position | null): void;
  explain(problem: Summary['problems'][number]): ProblemModel;
  slider(target: SliderTarget, value: string): SliderModel;
}

const latexOf = (core: SyncCore, words: Words, position: Position, type: number): string => {
  const { formula } = typeInfo(position, type);
  const answer = core.ask({ kind: 'formulaText', node: formula, style: 'latex', lang: words.lang });
  return answer.ok ? answer.reply.text : '';
};

export function schemeModel(c: PanelContext): SchemeModel {
  const { snapshot, summary, words } = c;
  const { variant, params } = snapshot;
  return {
    order: orderOf(variant),
    selected: c.selected,
    locked: params.locked,
    label: words.t('scheme.label', { order: summary?.order ?? 0 }),
    blocks: POSITIONS.map((position) => {
      const element = selected(variant, position);
      const letters = element.params.filter((p): p is Letter => 'ABCD'.includes(p) && p !== '');
      const problem = summary?.problems.find((p) => p.at?.position === position);
      return {
        position,
        role: words.t(`role.${position}`),
        type: element.type,
        latex: latexOf(c.core, words, position, element.type),
        caption: words.t('scheme.type', { type: element.type }),
        letters: [...new Set(letters)],
        params: typeInfo(position, element.type).params.map((_, i) =>
          paramOf(words, position, element.type, i, element.params[i] ?? ''),
        ),
        delay: summary?.delayed.includes(position) ?? false,
        ...(problem && { problem: c.explain(problem) }),
      };
    }),
    flags: { NL: summary?.nonlinear ?? false, NG: summary?.negative ?? false },
    select: c.select,
  };
}

export function propertiesModel(c: PanelContext): PropertiesModel | null {
  const { snapshot, session, core, words } = c;
  const position = c.selected;
  if (!position) return null;
  const { locked } = snapshot.params;
  const element = selected(snapshot.variant, position);
  const { type } = element;
  const latex = (n: number) => latexOf(core, words, position, n);
  const known = typeInfo(position, type);
  const params = known.params.map((info, index) => {
    const text = element.params[index] ?? '';
    const target: SliderTarget = { by: 'param', position, type, index };
    // Пустое поле — ноль: ползунок ему тоже нужен (М-K-131)
    const numeric = !/^[A-D]$/.test(text);
    return {
      ...numberField(words, core, {
        id: `${position}.${type}.${index}`,
        label: parseRich(info.name),
        hint: words.t(info.hint),
        unit: info.unit ? words.t(info.unit) : '',
        text,
        rule: paramRule(position),
        readonly: locked,
        commit: (draft) => session.send({ t: 'edit.param', position, type, index, text: draft }),
      }),
      param: paramOf(words, position, type, index, text),
      ...(info.group && { group: info.group }),
      ...(numeric && !locked && { slider: c.slider(target, text) }),
    };
  });
  if (type === 21) {
    params.push({
      id: `${position}.formula`,
      label: words.rich('prop.formula'),
      hint: words.t('prop.formula.hint'),
      unit: '',
      param: { position, symbol: [], name: words.t('param.formula'), value: element.formula ?? '', unit: '' },
      kind: 'formula',
      text: element.formula ?? '',
      // Кнопка «Принять» и сеанс проверяют одинаково: FR-SCH-017
      check: (draft) => {
        const letters = { ...snapshot.variant.letters };
        const answer = core.ask({ kind: 'checkFormula', text: draft, letters });
        if (answer.ok) return { ok: true, stored: draft };
        const char = answer.problem.at?.char;
        return { ok: false, problem: answer.problem, ...(char !== undefined && { char }) };
      },
      commit: (text) => session.send({ t: 'edit.formula', position, text }),
      disabled: locked,
      readonly: locked,
    });
  }
  return {
    position,
    role: words.t(`role.${position}`),
    locked,
    type,
    types: typesOf(position).map((info) => ({
      type: info.type,
      name: words.t(info.name),
      latex: latex(info.type),
      icon: info.icon,
    })),
    chooseType: (next) => session.send({ t: 'edit.type', position, type: next }),
    latex: latex(type),
    params,
    ...(type === 21 && { reduced: reducedForm(c, position) }),
  };
}

function reducedForm(c: PanelContext, position: Position): NonNullable<PropertiesModel['reduced']> {
  const { snapshot, core, words } = c;
  const { type, params, formula = '' } = selected(snapshot.variant, position);
  const answer = core.ask({
    kind: 'reducedForm',
    element: { position, type, params: [...params], formula },
    letters: { ...snapshot.variant.letters },
  });
  if (!answer.ok) {
    const char = answer.problem.at?.char;
    return { problem: answer.problem, ...(char !== undefined && { char }) };
  }
  const { node, num, den, delay, refusal } = answer.reply;
  const text = core.ask({ kind: 'formulaText', node, style: 'latex', lang: words.lang });
  return {
    latex: text.ok ? text.reply.text : '',
    num,
    den,
    delay: delay ? (words.numbers([delay])[0] ?? null) : null,
    letters: words.subject(
      (['A', 'B'] as const)
        .filter((letter) => formula.includes(letter))
        .map((letter) => ({ letter, text: snapshot.variant.letters[letter] || '0' })),
    ),
    ...(refusal && { warning: [words.problem(refusal).title, words.problem(refusal).text].filter(Boolean).join('. ') }),
  };
}

export function valuesModel(c: PanelContext): ValuesModel {
  const { snapshot, session, core, words } = c;
  const { variant, params, accepted } = snapshot;
  return {
    letters: usedLetters(variant).map((letter) => {
      const places = POSITIONS.flatMap((position) => {
        const { type, params: own, formula = '' } = selected(variant, position);
        const inFormula = type === 21 && formula.includes(letter) ? [`${position}(p)`] : [];
        return own
          .flatMap((text, i) =>
            text === letter ? [`${position}: ${typeInfo(position, type).params[i]?.name ?? '?'}`] : [],
          )
          .concat(inFormula);
      });
      const text = variant.letters[letter] ?? '';
      return {
        letter,
        field: numberField(words, core, {
          id: `letter.${letter}`,
          label: parseRich(letter),
          hint: words.t('value.hint'),
          text,
          rule: LETTER_RULE,
          readonly: params.locked,
          commit: (draft) => session.send({ t: 'letters.set', letter, text: draft }),
        }),
        usedIn: parseRich(places.join('; ')),
        param: letterOf(words, variant, letter),
        scope: letter === 'C' || letter === 'D' ? ('process' as const) : ('all' as const),
        ...(!params.locked && { slider: c.slider({ by: 'letter', letter }, text) }),
        accepted: accepted?.letters.includes(letter) ?? false,
      };
    }),
  };
}
