// Системное меню macOS: разделы приходят из окна, из того же реестра команд (3.2, раздел 6).
import type { MenuItemConstructorOptions } from 'electron';
import type { Dictionary } from '../i18n';
import type { SystemItem, SystemMenu } from '../session';

/** Их место — в меню приложения (3.2, «Верхняя полоса»). */
const OWN = ['help.about', 'file.quit'];

/** `run` — команда по имени: её выполнит окно, которое меню прислало. */
export function menuTemplate(
  sections: SystemMenu,
  words: Dictionary,
  run: (id: string) => void,
): MenuItemConstructorOptions[] {
  const line: MenuItemConstructorOptions = { type: 'separator' };
  const command = ({ id, label, key, enabled, checked }: SystemItem): MenuItemConstructorOptions => ({
    label,
    enabled,
    ...(key && { accelerator: key }),
    ...(checked !== null && { type: 'checkbox', checked }),
    click: () => run(id),
  });
  const all = sections.flatMap(({ items }) => items).filter((item) => item !== null && 'id' in item);
  const own = (id: string) => all.filter((item) => item.id === id).map(command);
  // Без этих пунктов на macOS в полях не работают Cmd+X, Cmd+C, Cmd+V и Cmd+A
  const fields: MenuItemConstructorOptions[] = [
    line,
    { role: 'cut', label: words.t('menu.cut') },
    { role: 'copy', label: words.t('menu.copy') },
    { role: 'paste', label: words.t('menu.paste') },
    { role: 'selectAll', label: words.t('menu.selectAll') },
  ];
  return [
    {
      label: words.t('app.name'),
      submenu: [...own('help.about'), line, { role: 'hide', label: words.t('menu.hide') }, line, ...own('file.quit')],
    },
    ...sections.map(({ title, items }) => ({
      label: title,
      submenu: [
        ...items
          .filter((item) => item === null || !('id' in item) || !OWN.includes(item.id))
          .map((item): MenuItemConstructorOptions => {
            if (item === null) return line;
            return 'id' in item ? command(item) : { label: item.title, submenu: item.items.map(command) };
          }),
        ...(items.some((item) => item !== null && 'id' in item && item.id === 'edit.undo') ? fields : []),
      ],
    })),
  ];
}
