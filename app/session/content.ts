// Содержимое файла варианта: система и снимки (variant-v3, раздел 3.1).
import type { SnapshotData, VariantData } from '../contract';
import type { Pin, Variant } from './snapshot';

/** То, что лежит в файле. Правка — всегда новый объект: по нему узнают, записано ли оно. */
export interface Content {
  readonly variant: Variant;
  readonly pins: readonly Pin[];
}

/** Содержимое для записи: те же поля, только без запрета на правку. */
export function dataOf({ variant, pins }: Content): VariantData {
  const snapshots = pins.map(({ slot, group, variant: own, params, resume }) => ({
    slot,
    ...(group && { family: { range: group.range, last: group.last } }),
    order: own.order,
    randomSeed: own.randomSeed,
    letters: own.letters,
    params,
    ...(resume && { resume }),
    elements: own.elements,
    ...(own.unknown && { unknown: own.unknown }),
  }));
  return { ...variant, ...(snapshots.length > 0 && { snapshots }) } as unknown as VariantData;
}

/** Прочитанное содержимое. Имена снимков здесь — на один раз: свои даёт сеанс. */
export function contentOf({ snapshots = [], ...variant }: VariantData): Content {
  // Семейство в сеансе одно, но в файле, правленном вручную, могло оказаться и два
  const families = [...new Set(snapshots.map(({ family }) => JSON.stringify(family)))];
  const pin = ({ slot, family, params, resume, ...own }: SnapshotData, i: number): Pin => ({
    id: `pin-${i + 1}`,
    variant: { title: '', ...own },
    params,
    resume: resume ?? null,
    group: family ? { id: `family-${families.indexOf(JSON.stringify(family)) + 1}`, ...family } : null,
    slot,
  });
  return { variant, pins: snapshots.map(pin) };
}
