import type { FieldRule, Problem, StepGrid, SyncCore, Viewport } from '../contract';
import { problem } from '../contract';
import { parseRich } from '../i18n';
import type { PlotController } from '../plot';
import type { SessionClient } from '../session';
import { NUMBER_RULES } from '../session';
import { checked, choiceField, numberField } from './fields';
import type { DialogModel, FieldModel, ProblemModel } from './models';
import type { Words } from './words';

export interface FormContext {
  words: Words;
  core: SyncCore;
  session: SessionClient;
  explain(problem: Problem): ProblemModel;
  show(dialog: DialogModel | null): void;
}

const NUMBER: FieldRule = { letters: 'none', number: { kind: 'any' }, empty: false };

/**
 * Форма: черновик держит сама, наружу уходит только целиком. `apply` возвращает
 * причину отказа или `null`.
 */
function form(
  context: FormContext,
  title: string,
  start: Record<string, string>,
  fields: (draft: Record<string, string>, set: (id: string, text: string) => void) => FieldModel[],
  apply: (draft: Record<string, string>) => Problem | null,
): void {
  const draft = { ...start };
  let refused: Problem | null = null;
  const show = () => {
    context.show({
      kind: 'form',
      title,
      fields: fields(draft, (id, text) => {
        draft[id] = text;
        refused = null;
        show();
      }),
      ...(refused && { problem: context.explain(refused) }),
      ok: () => {
        refused = apply(draft);
        if (refused) show();
        else context.show(null);
      },
      cancel: () => context.show(null),
    });
  };
  show();
}

/** Поле, которое хранит в черновике проверенную запись. */
function draftField(
  { words, core }: FormContext,
  field: { id: string; label: string; hint: string; rule?: FieldRule },
  draft: Record<string, string>,
  set: (id: string, text: string) => void,
): FieldModel {
  const model: FieldModel = numberField(words, core, {
    id: field.id,
    label: parseRich(field.label),
    hint: field.hint,
    text: draft[field.id] ?? '',
    rule: field.rule ?? NUMBER,
    commit: (text) => {
      const result = checked(model, text);
      if ('text' in result) set(field.id, result.text);
    },
  });
  return model;
}

/** «Параметры счёта». */
export function calcForm(context: FormContext): void {
  const { words, session } = context;
  const { params } = session.snapshot;
  const orders = params.mode === 'main' ? [2, 4, 6, 8, 10] : [2, 4];
  form(
    context,
    words.t('dlg.calc'),
    { pade: String(params.pade), step: params.step, digits: String(params.digits) },
    (draft, set) => [
      choiceField({
        id: 'pade',
        label: words.rich('set.pade'),
        hint: words.t('set.pade.hint'),
        text: draft.pade ?? '',
        choices: orders.map((n) => ({ value: String(n), label: String(n) })),
        commit: (text) => set('pade', text),
      }),
      draftField(
        context,
        {
          id: 'step',
          label: words.t('set.calcStep'),
          hint: words.t('set.calcStep.hint'),
          rule: NUMBER_RULES.step,
        },
        draft,
        set,
      ),
      draftField(
        context,
        {
          id: 'digits',
          label: words.t('set.digits'),
          hint: words.t('set.digits.hint'),
          rule: NUMBER_RULES.digits,
        },
        draft,
        set,
      ),
    ],
    ({ pade, step = '', digits }) => {
      const patch = { pade: Number(pade), step, digits: Number(digits) };
      void session.send({ t: 'params.set', patch });
      return null;
    },
  );
}

/**
 * «Семейство по A»: значения проверяет и считает ядро. Кривых, которые можно
 * построить семейством, пока нет (5.5, 5.6), и форма говорит это сама.
 */
export function familyForm(context: FormContext, start: StepGrid): void {
  const { words, core } = context;
  form(
    context,
    words.t('dlg.family'),
    { ...start },
    (draft, set) =>
      (['from', 'to', 'step'] as const).map((id) =>
        draftField(
          context,
          { id, label: words.t(`set.${id}`, { name: 'A' }), hint: words.t('set.range.hint') },
          draft,
          set,
        ),
      ),
    ({ from = '', to = '', step = '' }) => {
      const answer = core.ask({ kind: 'familyValues', a: { from, to, step } });
      return answer.ok ? problem('MSG-034', 'notReady', { severity: 'info' }) : answer.problem;
    },
  );
}

/** «Выбор области» (М-H-011). */
export function limitsForm(context: FormContext, plot: PlotController): void {
  const { words, core } = context;
  const view = plot.viewport;
  const [y] = view?.y ?? [];
  if (!view || !y) return;
  // Начальный текст — кратчайшая запись границ: её даёт ядро, с точкой
  const answer = core.ask({
    kind: 'formatNumber',
    values: [view.x.from, view.x.to, y.from, y.to].map((n) => ({
      n,
      unit: 'none',
      format: { kind: 'significant', digits: 6 },
    })),
    lang: 'en',
  });
  const texts = answer.ok ? answer.reply.texts.map((t) => t.replace('\u2212', '-')) : [];
  const ids = ['xmin', 'xmax', 'ymin', 'ymax'] as const;
  const start = Object.fromEntries(ids.map((id, i) => [id, texts[i] ?? '']));
  form(
    context,
    words.t('dlg.limits'),
    start,
    (draft, set) =>
      ids.map((id) =>
        draftField(
          context,
          { id, label: words.t(`set.${id}`), hint: words.t('set.limits.hint') },
          draft,
          set,
        ),
      ),
    (draft) => {
      // Неизменённая граница остаётся точной (М-H-011, диалог, п. 5)
      const exact = [view.x.from, view.x.to, y.from, y.to];
      const [a = 0, b = 0, c = 0, d = 0] = ids.map((id, i) =>
        draft[id] === start[id] ? (exact[i] ?? 0) : Number(draft[id]),
      );
      const next: Viewport = {
        x: { from: a, to: b },
        y: [{ from: c, to: d }, ...view.y.slice(1)],
      };
      const same = exact.every((v, i) => v === [a, b, c, d][i]);
      return same || plot.limits(next)
        ? null
        : { reason: 'emptyRange', args: {}, severity: 'error' };
    },
  );
}
