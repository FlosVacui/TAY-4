// Место программы: её папки и замок экземпляра (ADR-0005, разделы 3 и 4). Решается до
// события ready и раньше всего остального: вторая программа здесь и заканчивается.
import { randomBytes } from 'node:crypto';
import { mkdtempSync } from 'node:fs';
import { join } from 'node:path';
import { app } from 'electron';
import { nodeClock } from './clock';
import { folders, programFolder } from './folders';
import type { Standing, Visit } from './instance';
import { ANSWER_WAIT, answer, answered, fileFrom, parseVisit, privateFolder, settle } from './instance';

/** Проверки без экрана: окна не показываются. В собранной программе не действует. */
export const hidden = !app.isPackaged && process.env.TAY4_HIDDEN === '1';

const real = folders(
  programFolder(app.getPath('exe'), process.env, process.platform),
  app.getPath('appData'),
  app.getPath('temp'),
  app.getPath('documents'),
);
// Проверка даёт свою папку и сама её удаляет. Настоящих папок пользователя она не трогает
const test = process.env.TAY4_PROFILE ?? `${real.chromium}-test-${process.pid}`;
export const place = hidden
  ? {
      portable: process.env.TAY4_PORTABLE === '1',
      chromium: test,
      journal: join(test, 'control.log'),
      settings: join(test, 'settings.json'),
      drafts: join(test, 'drafts'),
      mark: join(test, 'running'),
      variants: join(test, 'documents'),
    }
  : real;

let trusted = true;
if (process.platform === 'linux' && !hidden) {
  const uid = process.getuid?.() ?? -1;
  trusted = await privateFolder(place.chromium, uid, nodeClock);
}
// Папку с нашим именем завёл другой пользователь: работаем без замка и в своей
const chromium = trusted ? place.chromium : mkdtempSync(`${place.chromium}-`);
app.setPath('userData', chromium);
app.setPath('sessionData', chromium);

/** С чем запустили. */
export const own: Visit = {
  id: randomBytes(8).toString('hex'),
  file: fileFrom(process.argv, process.cwd()),
  until: Date.now() + ANSWER_WAIT,
};

type Open = (file: string | null) => boolean;
let open: Open | null = null;
const early: (() => void)[] = [];
/** Сейчас или когда программа сможет открывать окна. */
const later = (work: () => void): void => {
  if (open) work();
  else early.push(work);
};

app.on('second-instance', (_event, _argv, _folder, data) => {
  const visit = parseVisit(data);
  if (!visit) return;
  later(() => {
    // Срок вышел — просивший открылся сам
    if (Date.now() <= visit.until && open?.(visit.file)) void answer(chromium, visit.id, nodeClock);
  });
});
// macOS: файл из Finder приходит событием, а не аргументом, и раньше ready — тоже
app.on('open-file', (event, file) => {
  event.preventDefault();
  later(() => void open?.(file));
});

/** Кто открывает окна. `false` — программа заканчивается, и просившему не отвечают. */
export function onVisit(run: Open): void {
  open = run;
  for (const work of early.splice(0)) work();
}

export const standing: Standing = trusted
  ? await settle(
      () => app.requestSingleInstanceLock({ ...own }),
      () => answered(chromium, own),
    )
  : 'alone';
