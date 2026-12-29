import type { DecimalSign } from '../contract';

/** Десятичный знак региона (FR-OUT-020): разделителя списка Windows программе не даёт. */
export function decimalOf(locale: string): DecimalSign {
  try {
    const sign = new Intl.NumberFormat(locale).formatToParts(1.5).find(({ type }) => type === 'decimal')?.value;
    return sign === '.' ? 'dot' : 'comma';
  } catch {
    // Такого региона нет
    return 'comma';
  }
}
