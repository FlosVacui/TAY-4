// Цвет и размер числом в файлах CSS слоя `ui`: ESLint их не читает.
import { readFileSync, readdirSync } from 'node:fs';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { badStyles } from './styles.mjs';

const ui = fileURLToPath(new URL('../ui', import.meta.url));
let count = 0;
for (const name of readdirSync(ui, { recursive: true }).filter((f) => f.endsWith('.css'))) {
  const text = readFileSync(join(ui, name), 'utf8');
  for (const { index, message } of badStyles(text)) {
    count += 1;
    console.error(`ui/${name}:${text.slice(0, index).split('\n').length} ${message}`);
  }
}
if (count) process.exit(1);
