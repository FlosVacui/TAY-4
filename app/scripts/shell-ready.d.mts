export const APP: string;
export function missing(folder?: string, needed?: string[]): string[];
export function requireShell(folder?: string, needed?: string[]): void;
export function testsRunning(folder?: string): number | null;
export function lockShell(folder?: string): () => void;
