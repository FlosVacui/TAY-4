// Контракт «ядро ↔ интерфейс» (ADR-0004). Типы — из Rust, остальное — перевозка.
export * from './generated';
export { CONTRACT_HASH } from './hash';
export { envelope } from './envelope';
export type { Clock, PortLike, ToWindow } from './ports';
export { CoreClient } from './core-client';
export { streamOf } from './partial';
export type { StartOptions, TaskEvent, Ticket } from './core-client';
export { WasmCore } from './wasm';
export type { SyncCore, ReplyOf } from './wasm';
export { problem } from './problem';
