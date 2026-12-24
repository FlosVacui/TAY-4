/** Отрезок подписи. Индексы и степени — стилем, а не разметкой HTML. */
export interface RichPart {
  text: string;
  style: 'normal' | 'sub' | 'sup' | 'italic';
}
/** Подпись с индексами: `ω_{с}`, `10^{6}`, `*x*` — курсив. */
export type Rich = RichPart[];

const PART = /([_^])\{([^{}]*)\}|\*([^*]+)\*/g;

/** Разобрать строку словаря. Неизвестная разметка остаётся текстом. */
export function parseRich(source: string): Rich {
  const out: Rich = [];
  const push = (text: string, style: RichPart['style']) => {
    if (text !== '') out.push({ text, style });
  };
  let at = 0;
  for (const found of source.matchAll(PART)) {
    push(source.slice(at, found.index), 'normal');
    if (found[3] !== undefined) push(found[3], 'italic');
    else push(found[2] ?? '', found[1] === '_' ? 'sub' : 'sup');
    at = found.index + found[0].length;
  }
  push(source.slice(at), 'normal');
  return out;
}

/** Чужой текст — без разметки. */
export const plain = (text: string): Rich => (text === '' ? [] : [{ text, style: 'normal' }]);

/** Подпись одной строкой: для озвучивания и копирования. */
export const richText = (rich: Rich): string => rich.map((part) => part.text).join('');
