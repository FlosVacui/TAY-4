// Общий вход всех прогонов Electron: npm run test:electron и прямого playwright.
import { lockShell, requireShell } from '../../scripts/shell-ready.mjs';

export default function setup(): () => void {
  requireShell();
  return lockShell();
}
