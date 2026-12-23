export interface Lock {
  /** Замок всё ещё наш. */
  mine(): boolean;
  free(): void;
}
export function lockFile(folder?: string): string;
export function holder(folder?: string): { pid: number; who: string } | null;
export function takeLock(who: string, folder?: string): Lock;
export function buildUnderLock(make: (next: string) => void, folder?: string): void;
