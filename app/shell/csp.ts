/**
 * Политика окна (arc42, раздел 8.5). `style-src-attr` из документа убран: стили
 * элементов Svelte и KaTeX ставят через CSSOM, на него политика не действует.
 */
export const CSP = [
  "default-src 'none'",
  "script-src 'self' 'wasm-unsafe-eval'",
  "style-src 'self'",
  "img-src 'self' blob: data:",
  "font-src 'self'",
  "connect-src 'self'",
  "worker-src 'self'",
  "base-uri 'none'",
  "form-action 'none'",
  "frame-ancestors 'none'",
].join('; ');
