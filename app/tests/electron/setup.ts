// Общий вход всех прогонов Electron: npm run test:electron и прямого playwright.
import { takeLock } from '../../scripts/dist-lock.mjs';
import { requireShell } from '../../scripts/shell-ready.mjs';

export default function setup(): () => void {
  // Сначала замок: иначе сборка подменила бы dist между проверкой и запуском
  const lock = takeLock('идут тесты Electron');
  try {
    requireShell();
  } catch (error) {
    lock.free();
    throw error;
  }
  return lock.free;
}
