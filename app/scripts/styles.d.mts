import type { Rule } from 'eslint';

export function badValue(property: string, value: string): string | null;
export function badStyles(css: string): { index: number; message: string }[];
export const tokensOnly: Rule.RuleModule;
