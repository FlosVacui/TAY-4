// Диалоги, до которых программа пока не доходит: их данные появятся с figure и
// оболочкой (4.5, 4.6, 6.6). Модели — те же, что получит `ui`.
import type { Key } from '../i18n';
import type { AppView, DialogModel, FieldModel } from '../view';

type Form = { title: Key; fields: [id: string, label: Key, kind: FieldModel['kind'], text: string, choices?: Key[]][] };

const FORMS: Record<string, Form> = {
  export: {
    title: 'dlg.export',
    fields: [
      ['format', 'set.format', 'choice', 'png'],
      ['width', 'set.width', 'number', '165'],
      ['height', 'set.height', 'number', '100'],
    ],
  },
  csv: {
    title: 'dlg.csv',
    fields: [['sign', 'set.csvSign', 'choice', 'set.comma', ['set.comma', 'set.dot']]],
  },
  table: { title: 'dlg.tableOut', fields: [['append', 'set.append', 'switch', 'on']] },
  page: {
    title: 'dlg.page',
    fields: [
      ['width', 'set.width', 'number', '165'],
      ['height', 'set.height', 'number', '100'],
      ['landscape', 'set.landscape', 'switch', ''],
    ],
  },
};

export const FORM_NAMES = Object.keys(FORMS);

const SHEET = `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 210 297"><rect width="210" height="297" fill="#fff"/><rect x="25" y="30" width="165" height="100" fill="none" stroke="#000"/></svg>`;

export function sampleDialog(name: string, view: AppView, refused: boolean): DialogModel {
  const { title, fields } = FORMS[name] ?? (FORMS.export as Form);
  const close = () => view.show(null);
  const models = fields.map(([id, label, kind, text, choices]): FieldModel => {
    const values = choices?.map((key) => ({ value: key, label: view.t(key) }));
    return {
      id,
      label: view.rich(label),
      hint: view.t(label),
      unit: '',
      kind,
      text,
      choices: values ?? ['png', 'svg', 'pdf'].map((value) => ({ value, label: value.toUpperCase() })),
      check: () => ({ ok: true, stored: '' }),
      commit: () => undefined,
      disabled: false,
      readonly: false,
    };
  });
  const problem = refused && {
    problem: { problem: { msg: 'MSG-023', args: {}, severity: 'error' } as const, text: view.message({ msg: 'MSG-023', args: {}, severity: 'error' }), actions: [] },
  };
  const common = { fields: models, ...problem, ok: close, cancel: close };
  if (name !== 'page') return { kind: 'form', title: view.t(title), ...common };
  const preview = URL.createObjectURL(new Blob([SHEET], { type: 'image/svg+xml' }));
  return { kind: 'page', preview, ...common };
}
