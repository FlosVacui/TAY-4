// Рисунки всех видов — в папку, чтобы посмотреть глазами:
//   TAY4_FIGURES=папка npx --no-install vitest run tests/unit/figure-look.test.ts
import { mkdirSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { it } from 'vitest';
import { SCENARIOS } from '../../dev/samples';
import { filesOf, requestOf, shownOf } from './figure-tools';

const folder = process.env.TAY4_FIGURES ?? '';

it.skipIf(folder === '')('рисунок каждого вида каждого сценария', { timeout: 300_000 }, () => {
  mkdirSync(folder, { recursive: true });
  for (const { id, answers } of SCENARIOS) {
    const seen = new Map<string, number>();
    for (const { result } of answers) {
      if (!result?.meta.diagrams[0]) continue;
      const { kind } = result.meta.diagrams[0];
      const n = (seen.get(kind) ?? 0) + 1;
      seen.set(kind, n);
      if (n > 2) continue;
      const [request, columns] = requestOf(shownOf(result), { formats: ['png', 'svg', 'pdf'] });
      filesOf(request, columns).forEach((bytes, i) =>
        writeFileSync(join(folder, `${id}-${kind}-${n}.${request.formats[i]}`), bytes),
      );
    }
  }
});
