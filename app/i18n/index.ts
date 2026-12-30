// Словари и каталог сообщений (ADR-0005, раздел 6). В строках нет HTML.
import { IntlMessageFormat } from 'intl-messageformat';
import type { ArgValue, Lang, MsgCode, Problem } from '../contract';
import catalog from './catalog.json';
import en from './en.json';
import msgEn from './msg.en.json';
import msgRu from './msg.ru.json';
import ru from './ru.json';

export { parseRich, plain, richText } from './rich';
export type { Rich, RichPart } from './rich';

/** Ключ подписи. Опечатка — ошибка типов. */
export type Key = keyof typeof ru;
export type Args = Record<string, ArgValue>;

/** Где показывать сообщение. */
export type MsgKind = 'window' | 'inline' | 'notice';
export interface CatalogEntry {
  kind: MsgKind;
  buttons: Key[];
  /** Тема справки: наполняет 6.7. */
  help: string;
  /** Подстановки текста. */
  args: string[];
}

/** Готовое сообщение. */
export interface MessageText {
  title: string;
  text: string;
  /** Что делать; пусто — ничего. */
  todo: string;
}

const LABELS: Record<Lang, Record<Key, string>> = { ru, en };
const MESSAGES = { ru: msgRu, en: msgEn } as const;

export const entry = (code: MsgCode): CatalogEntry => (catalog as Record<MsgCode, CatalogEntry>)[code];

export class Dictionary {
  readonly lang: Lang;
  readonly #cache = new Map<string, IntlMessageFormat>();

  constructor(lang: Lang) {
    this.lang = lang;
  }

  #format(source: string, args: Args): string {
    // Большинство подписей — простой текст: разбор им не нужен.
    if (!/[{'<]/.test(source) || Object.keys(args).length === 0) return source;
    let format = this.#cache.get(source);
    if (!format) {
      // ignoreTag: «<» в подписи — это «меньше», а не разметка.
      format = new IntlMessageFormat(source, this.lang, undefined, { ignoreTag: true });
      this.#cache.set(source, format);
    }
    const text = format.format(args);
    return typeof text === 'string' ? text : String(text);
  }

  /** Подпись по ключу. */
  t = (key: Key, args: Args = {}): string => this.#format(LABELS[this.lang][key], args);

  /** Имя варианта для показа: файла нет — «без имени», а с названием — и оно. */
  variantName(name: string | null, title: string): string {
    return name ?? (title === '' ? this.t('status.unnamed') : this.t('status.unnamedOf', { title }));
  }

  /** Текст сообщения: заголовок, причина, совет. */
  message(problem: Pick<Problem, 'msg' | 'reason' | 'args' | 'at'>): MessageText {
    const book = MESSAGES[this.lang];
    const args = { ...problem.args };
    const { line, column, path = '', node } = problem.at ?? {};
    // Место в файле варианта: по нему файл исправляют в редакторе
    const place =
      line === undefined || column === undefined ? '' : ` ${this.t(path === '' ? 'file.place' : 'file.placePath', { line, column, path })}`;
    // Узел сетки, в котором отказала сборка
    const local = (text: string) => (this.lang === 'ru' ? text.replace('.', ',') : text).replace('-', '\u2212');
    const at = node && this.t('place.node', { at: node.map((s) => `${s.letter} = ${local(s.text)}`).join(', ') });
    const reason = problem.reason ? this.#format(book.reasons[problem.reason], args) + place : '';
    if (!problem.msg) {
      // У замечания узел — не место отказа, а вариант, о котором речь
      const own = node && this.t('place.variant', { at: node.map((s) => `${s.letter} = ${local(s.text)}`).join(', ') });
      return { title: [reason, own].filter(Boolean).join(' '), text: '', todo: '' };
    }
    const { title, text, todo } = book.messages[problem.msg];
    const missing = entry(problem.msg).args.filter((name) => !(name in args));
    const known = missing.length > 0 ? '' : this.#format(text, args);
    return {
      title: this.#format(title, args),
      text: [known, reason, at].filter(Boolean).join(' '),
      todo: this.#format(todo, args),
    };
  }
}
