import type { Envelope, Indicator, IndicatorGroup, IndicatorId, IndicatorSource, StudyResult } from '../contract';
import type { Key } from '../i18n';
import { parseRich, richText } from '../i18n';
import type { IndicatorsModel } from './models';
import { CURRENT } from './series';
import type { Tab } from './tab';
import type { Words } from './words';

/** Откуда число: у точного предела и у хвоста кривой доверие разное (FR-QLT-001). */
const SOURCES: Record<IndicatorSource, Key> = {
  exactLimit: 'ind.sourceExact',
  tail: 'ind.sourceTail',
  states: 'ind.sourceStates',
  archive: 'ind.sourceArchive',
};

type Section = IndicatorsModel['sections'][number];

/** У годографа группы — разные A одной кривой: значение буквы добавляется к подписи. */
const captionOf = (pin: string, letters: string): string =>
  pin === letters || pin.startsWith(`${letters}, `) ? pin : [pin, letters].filter(Boolean).join(' — ');

/**
 * Показатели выбранной точки годографа вместо показателей нынешней системы: те же
 * числа, что дала бы таблица корней при этом A. Точки нет — группа как есть. FR-ROO-009.
 */
function atPoint(group: IndicatorGroup, { meta, columns }: Envelope<StudyResult>, at: number | null): IndicatorGroup {
  const { nodes } = meta;
  const values = nodes && columns[nodes.at];
  const k = at !== null && values ? values.indexOf(at) : -1;
  if (!nodes || k < 0) return group;
  const items = group.items.map((item): Indicator => {
    const column = nodes.items.find(({ id }) => id === item.id);
    const n = column && columns[column.col]?.[k];
    if (!column || n === undefined) return item;
    const reason = column.notes?.find(({ from, to }) => from <= k && k <= to)?.reason;
    const value = Number.isNaN(n) ? null : { n, unit: column.unit, format: column.format };
    return { id: item.id, value, ...(reason && { reason }) };
  });
  const letter = nodes.quantity === 'letterA' ? [{ letter: 'A' as const, text: String(at) }] : [];
  const rest = letter.length > 0 ? group.subject.filter((own) => own.letter !== 'A') : group.subject;
  return { ...group, items, subject: [...letter, ...rest] };
}

/** Строка на кривую: текущая и закреплённые (3.2, раздел 3.6). */
function section(tab: Tab, held: boolean, words: Words): Section {
  const { answer } = tab.runner;
  const { pointed } = tab;
  const lines = tab.lines.flatMap(({ id, data, caption, style, blank }) =>
    data.meta.indicators.map((own: IndicatorGroup) => {
      const at = pointed?.series === id ? pointed.at : null;
      const group = atPoint(own, data, at);
      // У усиления K буквы нет: значение точки названо словом
      const gain = at !== null && data.meta.nodes?.quantity === 'gain' ? `K = ${words.stored(String(at))}` : '';
      const letters = words.subject(group.subject);
      return {
        id,
        group,
        current: id === CURRENT,
        style,
        blank,
        // Строка гармонической линеаризации названа своим словом: «устойчивое», «процесс».
        // У точки — её A, а не то, при котором построена текущая
        caption:
          [
            at !== null && id === CURRENT ? letters : captionOf(caption, letters),
            gain,
            group.cycle ? words.t(`cycle.${group.cycle}`) : '',
          ]
            .filter(Boolean)
            .join(' — ') || words.t('ind.current'),
      };
    }),
  );
  const ids = [...new Set(lines.flatMap((line) => line.group.items.map((item) => item.id)))];
  const numbers = words.numbers(
    lines.flatMap((line) => line.group.items.flatMap((item) => item.value ?? [])),
  );
  const next = () => numbers.shift() ?? null;
  const rows = lines.map(({ id: series, group, caption, current, style, blank }) => {
    // Числа берутся в том же порядке, в каком заказаны
    const texts = new Map<IndicatorId, string | null>(
      group.items.map((item) => [item.id, item.value ? next() : null]),
    );
    return {
      series,
      style,
      caption: parseRich(caption),
      current,
      cells: ids.map((id) => {
        // Число ответило бы на прежний вопрос: другую полосу, другой многочлен
        if (blank) return { text: null, reason: blank };
        const item = group.items.find((i) => i.id === id);
        const text = texts.get(id) ?? null;
        const { value, reason, source, at } = item ?? {};
        const why = reason ? words.problem(reason) : null;
        return {
          text: text !== null && value ? `${text}${words.unit(value.unit)}` : null,
          ...(why && { reason: [why.title, why.text].filter(Boolean).join('. ') }),
          ...(source && { source, sourceText: words.t(SOURCES[source]) }),
          ...(at && { goTo: () => tab.plot.point(at.x, at.y, series) }),
        };
      }),
    };
  });
  return {
    tab: tab.spec.id,
    title: words.t(tab.spec.label),
    held,
    // И пока новый запрос считается или отклонён: прежние числа недействительны
    stale: tab.outdated || tab.banding,
    // Посчитано, но показателей у этого вида нет — не то же, что «не посчитано»
    empty: rows.length > 0 ? '' : words.t(answer ? 'ind.none' : 'ind.notYet'),
    columns: ids.map((id) => ({
      id,
      label: id === 'settlingTime' && tab.spec.id === 'process' ? [...words.rich(`ind.${id}`), ...parseRich(` (${tab.band})`)] : words.rich(`ind.${id}`),
      info: words.t(`ind.${id}.info`),
    })),
    rows,
  };
}

/** Раздел на каждое исследование с экрана, текущее — первым, и на закреплённые «на виду». */
export function indicatorsModel(shown: Tab[], kept: Tab[], words: Words): IndicatorsModel {
  const sections = [
    ...shown.map((tab) => section(tab, false, words)),
    ...kept.filter((tab) => !shown.includes(tab)).map((tab) => section(tab, true, words)),
  ];
  // Для Word и Mathcad: таблица с табуляциями
  const copyText = sections
    .filter((s) => s.rows.length > 0)
    .map((s) =>
      [
        [s.title, ...s.columns.map((c) => richText(c.label))].join('\t'),
        ...s.rows.map((r) => [richText(r.caption), ...r.cells.map((c) => c.text ?? '—')].join('\t')),
      ].join('\n'),
    )
    .join('\n\n');
  return { sections, copyText };
}
