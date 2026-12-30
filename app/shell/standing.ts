// Место программы: её папки и замок экземпляра (ADR-0005, разделы 3 и 4). Решается до
// события ready и раньше всего остального: вторая программа здесь и заканчивается.
import { randomBytes } from 'node:crypto';
import { mkdtempSync } from 'node:fs';
import { join } from 'node:path';
import { app } from 'electron';
import { nodeClock } from './clock';
import { folders, programFolder } from './folders';
import type { Standing, Visit } from './instance';
import { accept, begin, begun, filesFrom, handed, lockFree, parseVisit, privateFolder, settle } from './instance';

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
  files: filesFrom(process.argv, process.cwd(), app.isPackaged ? null : app.getAppPath()),
};

type Open = (files: readonly string[]) => void;
let open: Open | null = null;
const early: (readonly string[])[] = [];
let closed = false;
/** Просьбы, о которых уже решено: не дождавшись, вторая пробует замок ещё раз и просит снова. */
const seen = new Set<string>();
const receive = (files: readonly string[]): void => {
  if (open) open(files);
  else early.push(files);
};

// Отклик — сразу, до ядра и окна: на холодном ПК они грузятся дольше, чем ждёт второй
app.on('second-instance', (_event, _argv, _folder, data) => {
  const visit = parseVisit(data);
  if (!visit || closed || seen.has(visit.id)) return;
  seen.add(visit.id);
  void accept(chromium, visit.id, nodeClock).then((mine) => mine && receive(visit.files));
});
// macOS: файл из Finder приходит событием, а не аргументом, и раньше ready — тоже
app.on('open-file', (event, file) => {
  event.preventDefault();
  if (!closed) receive([file]);
});

/** Кто открывает окна. */
export function onVisit(run: Open): void {
  open = run;
  for (const files of early.splice(0)) run(files);
}

/** Программа заканчивается: просьб больше не принимает, и второй запуск откроется сам. */
export function closeDoors(): void {
  closed = true;
}

export const standing: Standing = trusted
  ? await settle(
      () => app.requestSingleInstanceLock({ ...own }),
      () => handed(chromium, own.id, nodeClock),
      process.platform === 'darwin' ? () => lockFree(chromium, nodeClock) : undefined,
    )
  : 'alone';

if (standing === 'first') {
  const told = begin(chromium, nodeClock);
  void app.whenReady().then(() => told).then(() => begun(chromium, nodeClock));
}
