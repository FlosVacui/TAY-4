import { readFileSync, readdirSync } from 'node:fs';
import { describe, expect, it } from 'vitest';
import type { MsgCode } from '../../contract';
import { problem } from '../../contract';
import { Dictionary, parseRich } from '../../i18n';
import catalog from '../../i18n/catalog.json';
import en from '../../i18n/en.json';
import msgEn from '../../i18n/msg.en.json';
import msgRu from '../../i18n/msg.ru.json';
import ru from '../../i18n/ru.json';
import { Words } from '../../view/words';
import { loadWasm } from './wasm';

const root = (path: string) => readFileSync(new URL(`../../../${path}`, import.meta.url), 'utf8');
const slots = (text: string) => [...new Set([...text.matchAll(/(?<![_^])\{(\w+)[,}]/g)].map((m) => m[1]))].sort();

describe('словари (ADR-0005, раздел 6)', () => {
  it('ключи и подстановки одинаковы в двух языках', () => {
    expect(Object.keys(en)).toEqual(Object.keys(ru));
    for (const key of Object.keys(ru) as (keyof typeof ru)[]) {
      expect(slots(en[key]), key).toEqual(slots(ru[key]));
      expect(ru[key].trim() && en[key].trim(), key).not.toBe('');
    }
  });

  it('индексы и подстановки в одной строке не смешаны', () => {
    // Фигурные скобки индекса ICU принял бы за подстановку.
    for (const [key, text] of [...Object.entries(ru), ...Object.entries(en)]) {
      if (/[_^]\{/.test(text)) expect(slots(text), key).toEqual([]);
    }
  });

  it('у каждого MSG есть текст, каталог совпадает с требованиями и с Rust', () => {
    const codes = Object.keys(catalog);
    const required = [...root('docs/requirements/fr/output-shell.md').matchAll(/^\| (MSG-\d{3}) \|/gm)];
    expect(codes).toEqual(required.map((m) => m[1]));
    const rust = [...root('crates/api/src/problem.rs').matchAll(/M\d{3} = "(MSG-\d{3})"/g)];
    expect(codes).toEqual(rust.map((m) => m[1]));
    for (const book of [msgRu, msgEn]) expect(Object.keys(book.messages)).toEqual(codes);
    for (const [code, entry] of Object.entries(catalog)) {
      for (const book of [msgRu, msgEn]) {
        const m = book.messages[code as MsgCode];
        expect(m.title, code).not.toBe('');
        expect(slots(m.title + m.text + m.todo), code).toEqual([...entry.args].sort());
      }
      for (const button of entry.buttons) expect(ru, code).toHaveProperty([button]);
    }
  });

  it('у каждой причины есть текст на двух языках', () => {
    const rust = [...root('crates/api/src/problem.rs').matchAll(/^ {4}\w+ = "([a-z]\w+)",$/gm)];
    const reasons = rust.map((m) => m[1] ?? '').sort();
    expect(reasons.length).toBeGreaterThan(30);
    expect(Object.keys(msgRu.reasons).sort()).toEqual(reasons);
    expect(Object.keys(msgEn.reasons).sort()).toEqual(reasons);
    for (const [reason, text] of Object.entries(msgRu.reasons)) {
      expect(slots(msgEn.reasons[reason as keyof typeof msgEn.reasons]), reason).toEqual(slots(text));
    }
  });

  it('неиспользуемых ключей нет', () => {
    const app = new URL('../../', import.meta.url);
    const layers = ['view', 'ui', 'dev', 'i18n', 'plot', 'shell'].flatMap((layer) =>
      readdirSync(new URL(layer, app), { recursive: true, encoding: 'utf8' })
        .filter((name) => /\.(ts|svelte|json)$/.test(name) && !/^(ru|en)\.json$/.test(name))
        .map((name) => readFileSync(new URL(`${layer}/${name.replaceAll('\\', '/')}`, app), 'utf8')),
    );
    const source = layers.join('\n');
    // `ind.${id}` и `${kind}.${n}`: ключ собирается из частей
    const heads = [...source.matchAll(/`([a-zA-Z]+(?:\.[a-zA-Z]+)*\.)\$\{/g)].map((m) => m[1] ?? '');
    const built = [...heads, 'link.', 'nonlinear.', 'signal.'];
    const unused = Object.keys(ru).filter(
      (key) => !source.includes(`'${key}'`) && !source.includes(`"${key}"`) && !built.some((h) => key.startsWith(h)),
    );
    expect(unused).toEqual([]);
  });

  it('в строках нет разметки HTML', () => {
    const all = JSON.stringify([ru, en, msgRu, msgEn]);
    expect(all).not.toMatch(/<\/?[a-z]/i);
  });
});

describe('подстановка', () => {
  it('склонение по правилам языка', () => {
    const [r, e] = [new Dictionary('ru'), new Dictionary('en')];
    const say = (n: number) => r.t('status.unstable', { right: n });
    expect([1, 2, 5, 21].map(say)).toEqual([
      'неустойчива, 1 корень справа',
      'неустойчива, 2 корня справа',
      'неустойчива, 5 корней справа',
      'неустойчива, 21 корень справа',
    ]);
    expect(e.t('status.unstable', { right: 1 })).toBe('unstable, 1 root on the right');
  });

  it('чужой текст остаётся текстом', () => {
    const name = '<img src=x onerror=alert(1)> {x}';
    const d = new Dictionary('ru');
    expect(d.message(problem('MSG-027', undefined, { args: { name } })).text).toContain(name);
  });

  it('без подстановки, которую ждёт текст, остаётся заголовок', () => {
    const d = new Dictionary('ru');
    expect(d.message(problem('MSG-007'))).toMatchObject({ title: 'Неверно задан элемент системы', text: '' });
  });

  it('индексы', () => {
    expect(parseRich('φ(ω_{с}), *x*^{2}')).toEqual([
      { text: 'φ(ω', style: 'normal' },
      { text: 'с', style: 'sub' },
      { text: '), ', style: 'normal' },
      { text: 'x', style: 'italic' },
      { text: '2', style: 'sup' },
    ]);
    expect(parseRich('a_b {x}')).toEqual([{ text: 'a_b {x}', style: 'normal' }]);
  });
});

describe('числа замечаний', () => {
  it('минус — U+2212 и у числа, и у показателя степени (R-4.3c-21)', () => {
    const words = (lang: 'ru' | 'en') => new Words(new Dictionary(lang), loadWasm());
    const args = { name: 'A', value: '-6.16298E-33', omega: '1E-5', next: 'same', right: 1 };
    const note = { reason: 'axisHeld' as const, args, severity: 'info' as const };
    expect(words('ru').problem(note).title).toContain('A = \u22126,16298E\u221233');
    expect(words('ru').problem(note).title).toContain('ω = 1E\u22125 рад/с');
    expect(words('en').problem(note).title).toContain('A = \u22126.16298E\u221233');
  });

  it('поиск не по всем узлам назван: сколько из скольких, отказ — с причиной', () => {
    const words = new Words(new Dictionary('ru'), loadWasm());
    const note = (reason: 'searchThinned' | 'searchTooCostly') =>
      words.problem({ reason, args: { name: 'A', count: 330, total: 10001 }, severity: 'info' }).title;
    expect(note('searchThinned')).toMatch(/^Пересечения искались не по всем значениям A: по 330 из 10\s?001\./);
    expect(note('searchTooCostly')).toMatch(/^Пересечения не определены: .* 330 шагах из 10\s?001/);
    // Совет «увеличьте шаг» терял бы пересечения молча (R-4.3c-23, R-4.3c-25)
    expect(note('searchTooCostly')).toMatch(/Уменьшите диапазон A\.$/);
  });
});
