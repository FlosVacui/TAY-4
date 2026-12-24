// Примеры и порченые файлы вариантов: `schemas/` в корне репозитория.
import { readFileSync, readdirSync } from 'node:fs';

const schemas = new URL('../../../schemas/', import.meta.url);

interface Case {
  name: string;
  file: string;
  code: string;
  /** Текст причины по таблице variant-v3, раздел 7. */
  reason: string;
  text?: string;
  /** Байты вне UTF-8: знаками latin-1. */
  latin1?: string;
}

export const BAD_FILES = (
  JSON.parse(readFileSync(new URL('invalid-cases.json', schemas), 'utf8')) as Case[]
).map((c) => ({ ...c, bytes: new Uint8Array(Buffer.from(c.latin1 ?? c.text ?? '', c.latin1 === undefined ? 'utf8' : 'latin1')) }));

/** Имя → байты: 54 верных варианта v3. */
export const EXAMPLES = new Map(
  readdirSync(new URL('examples/', schemas)).map((name): [string, Uint8Array] => [
    name,
    new Uint8Array(readFileSync(new URL(`examples/${name}`, schemas))),
  ]),
);
