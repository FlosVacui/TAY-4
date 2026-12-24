// CI: байты contract/tay4.wasm — из этих исходников. Ветки файл не коммитят, его
// пересобирает оркестратор при слиянии (dev-setup, раздел 4), поэтому сверка идёт
// только в main и в запросах, где сам файл менялся.
//   node scripts/check-wasm.mjs <из репозитория> <свежий>
import { execFileSync } from 'node:child_process';
import { readFileSync } from 'node:fs';
import { pathToFileURL } from 'node:url';

/** `changed` вызывается только для запроса на слияние. */
export const shouldCompare = ({ ref, event }, changed) =>
  ref === 'refs/heads/main' || (event === 'pull_request' && changed());

function changedInRequest(base) {
  const git = (...args) => execFileSync('git', args, { encoding: 'utf8' });
  git('fetch', '--depth=1', 'origin', base);
  // Checkout запроса — это слияние с основой: разница с ней и есть запрос
  return git('diff', '--name-only', 'FETCH_HEAD', 'HEAD').split('\n').includes('app/contract/tay4.wasm');
}

if (import.meta.url === pathToFileURL(process.argv[1] ?? '').href) {
  const { GITHUB_REF: ref = '', GITHUB_EVENT_NAME: event = '', GITHUB_BASE_REF: base = '' } = process.env;
  const [stored, fresh] = process.argv.slice(2);
  if (!shouldCompare({ ref, event }, () => changedInRequest(base))) {
    console.log('Ветка WASM не коммитит: сверки нет');
  } else if (readFileSync(stored).equals(readFileSync(fresh))) console.log('WASM в репозитории свежий');
  else {
    console.error('contract/tay4.wasm собран не из этих исходников: npm run core:wasm');
    process.exit(1);
  }
}
