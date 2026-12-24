import type { Envelope, IndicatorGroup, IndicatorId, IndicatorSource, StudyResult } from '../contract';
import type { Key } from '../i18n';
import { parseRich, richText } from '../i18n';
import type { IndicatorsModel } from './models';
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

/** Строка на кривую: текущая и закреплённые (3.2, раздел 3.6). */
function section(tab: Tab, held: boolean, words: Words): Section {
  const { answer } = tab.runner;
  const sources: { data: Envelope<StudyResult>; caption: string; current: boolean }[] = [
    ...(answer ? [{ data: answer.data, caption: '', current: true }] : []),
    ...tab.named.map((pin) => ({ data: pin.data, caption: richText(pin.caption), current: false })),
  ];
  const lines = sources.flatMap(({ data, caption, current }, index) =>
    data.meta.indicators.map((group: IndicatorGroup) => ({
      group,
      current,
      index,
      // Строка гармонической линеаризации названа своим словом: «устойчивое», «процесс»
      caption:
        [captionOf(caption, words.subject(group.subject)), group.cycle ? words.t(`cycle.${group.cycle}`) : '']
          .filter(Boolean)
          .join(' — ') || words.t('ind.current'),
    })),
  );
  const ids = [...new Set(lines.flatMap((line) => line.group.items.map((item) => item.id)))];
  const numbers = words.numbers(
    lines.flatMap((line) => line.group.items.flatMap((item) => item.value ?? [])),
  );
  const next = () => numbers.shift() ?? null;
  const rows = lines.map(({ group, caption, current, index }) => {
    // Числа берутся в том же порядке, в каком заказаны
    const texts = new Map<IndicatorId, string | null>(
      group.items.map((item) => [item.id, item.value ? next() : null]),
    );
    return {
      style: { role: 'main' as const, index },
      caption: parseRich(caption),
      current,
      cells: ids.map((id) => {
        const item = group.items.find((i) => i.id === id);
        const text = texts.get(id) ?? null;
        const { value, reason, source, at } = item ?? {};
        const why = reason ? words.problem(reason) : null;
        return {
          text: text !== null && value ? `${text}${words.unit(value.unit)}` : null,
          ...(why && { reason: [why.title, why.text].filter(Boolean).join('. ') }),
          ...(source && { source, sourceText: words.t(SOURCES[source]) }),
          ...(at && current && { goTo: () => tab.plot.point(at.x, at.y) }),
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

export function indicatorsModel(active: Tab, kept: Tab[], words: Words): IndicatorsModel {
  const sections = [
    section(active, false, words),
    ...kept.filter((tab) => tab !== active).map((tab) => section(tab, true, words)),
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
