import type { Key } from '../i18n';
import type { AppView } from './app-view';
import type { TabModel } from './models';
import type { Readable } from './store';
import type { TabId } from './studies';

let current: AppView | null = null;

/** Назначить вид страницы: делает точка входа до монтирования компонентов. */
export function provideView(view: AppView | null): void {
  current = view;
}

/** Вид этой страницы. */
export function useView(): AppView {
  if (!current) throw new Error('вид не назначен: provideView');
  return current;
}

export const useTab = (id: TabId): Readable<TabModel> => useView().model(id);
/** Подпись по ключу на нынешнем языке. */
export const t = (key: Key, args = {}): string => useView().t(key, args);
