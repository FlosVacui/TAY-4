import type { Rule } from 'eslint';

export function badValue(property: string, value: string): string | null;
export function badStyles(css: string): { index: number; message: string }[];
export function badTokens(text: string, own?: string): { index: number; message: string }[];
export function badMarkup(markup: string): { index: number; message: string }[];
export const tokensOnly: Rule.RuleModule;
