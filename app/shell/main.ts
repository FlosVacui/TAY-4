// Вход главного процесса. Здесь только перехват сбоев: он обязан встать раньше
// всех остальных модулей, иначе Electron покажет своё окно с английским текстом.
import { writeSync } from 'node:fs';
import { app, clipboard, dialog } from 'electron';

// Вызов к диску, который не отвечает, занимает поток Node, пока не ответит система.
// Потоков всего четыре: несколько таких вызовов остановили бы и живой диск. Число
// читается один раз, при первом обращении к диску
process.env.UV_THREADPOOL_SIZE ??= '16';

/** Проверки без экрана: ни одного окна, и окон с ошибкой тоже. */
const hidden = !app.isPackaged && process.env.TAY4_HIDDEN === '1';
if (hidden) {
  dialog.showErrorBox = (title, content) => say(`${title}: ${content}`);
  // Системные диалоги — тоже окна. Проверка подставляет свои ответы, а без неё
  // диалог считается закрытым
  Object.assign(dialog, {
    showOpenDialog: () => Promise.resolve({ canceled: true, filePaths: [] }),
    showSaveDialog: () => Promise.resolve({ canceled: true, filePath: '' }),
    // Последняя кнопка — отказ: вопрос, который повторяют до ответа, иначе не кончился бы
    showMessageBox: ({ buttons = [] }: Electron.MessageBoxOptions) =>
      Promise.resolve({ response: Math.max(buttons.length - 1, 0), checkboxChecked: false }),
  });
  // Буфер обмена пользователя проверка не трогает
  Object.assign(clipboard, { write: () => Promise.resolve() });
}

/** Сразу в поток: обычная запись не успела бы до выхода. */
function say(text: string): void {
  try {
    writeSync(2, `${text}\n`);
  } catch {
    // Потока нет: программу запустили без консоли
  }
}

function stop(error: unknown): void {
  const name = error instanceof Error ? error.name : 'unknown';
  if (hidden) say(`сбой запуска: ${error instanceof Error ? (error.stack ?? name) : name}`);
  // Словари могли не загрузиться: текст — на двух языках и здесь
  else dialog.showErrorBox('ТАУ-4: CONTROL', `Программа не запустилась (${name}).\nThe program failed to start.`);
  app.exit(1);
}
process.on('uncaughtException', stop);
process.on('unhandledRejection', stop);

// Ожидание держит событие ready: схему app: program успевает объявить до него
try {
  const { standing } = await import('./standing');
  // Окно открыла программа, которая уже работает
  if (standing === 'handed') app.exit(0);
  else {
    const { takeOver } = await import('./program');
    process.off('uncaughtException', stop);
    process.off('unhandledRejection', stop);
    takeOver();
  }
} catch (error) {
  stop(error);
}
