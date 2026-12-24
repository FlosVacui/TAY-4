import type { Plugin } from 'vite';

export interface Package {
  name: string;
  version: string;
  license: string;
}
export const SHIPPED: string[];
export function packageFolder(id: string): string | null;
export function packagesOf(ids: string[]): Package[];
export function forbidden(packages: Package[]): Package[];
export function bundledLicenses(file: string, extra?: string[]): Plugin;
