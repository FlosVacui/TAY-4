import type { ElectronApplication, Page } from '@playwright/test';
import { expect } from '@playwright/test';

/** Меню рисует система, а не окно. `TAY4_MAC=1` включает это на любой ОС. */
export const mac = process.platform === 'darwin' || process.env.TAY4_MAC === '1';

/** Выбрать пункт меню. Щёлкать меню в окне мимо этого помощника нельзя: на macOS его там нет. */
export async function choose(program: ElectronApplication, page: Page, section: RegExp, item: RegExp): Promise<void> {
  if (!mac) {
    // Кадры невидимого окна редки: щелчок мышью ждал бы их
    await page.getByRole('menuitem', { name: section }).dispatchEvent('click');
    await page.getByRole('menuitem', { name: item }).or(page.getByRole('menuitemcheckbox', { name: item })).dispatchEvent('click');
    return;
  }
  // Меню окна приходит в систему не сразу
  await expect
    .poll(() =>
      program.evaluate(
        ({ Menu }, [title, label]) => {
          const own = Menu.getApplicationMenu()?.items.find((i) => new RegExp(title).test(i.label));
          // Пункт бывает и во вложенном меню: «Десятичный знак в CSV»
          const all = own?.submenu?.items.flatMap((i) => [i, ...(i.submenu?.items ?? [])]);
          const found = all?.find((i) => new RegExp(label).test(i.label));
          if (!found?.enabled) return false;
          found.click();
          return true;
        },
        [section.source, item.source] as const,
      ),
    )
    .toBe(true);
}
