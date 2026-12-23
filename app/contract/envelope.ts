import type { Envelope } from './generated';

/** Обёртка сообщения. */
export function envelope<M>(
  meta: M,
  columns: Float64Array[] = [],
  blobs: Uint8Array[] = [],
): Envelope<M> {
  return { meta, columns, blobs };
}

const HEAD = 16;
const pad8 = (n: number) => (n + 7) & ~7;

/** Собрать запрос одним куском; разметка — crates/wasm/src/pack.rs. */
export function pack<M>(message: Envelope<M>): Uint8Array<ArrayBuffer> {
  const meta = new TextEncoder().encode(JSON.stringify(message.meta));
  const { columns, blobs } = message;
  const table = pad8(HEAD + 4 * (columns.length + blobs.length));
  const numbers = columns.reduce((n, c) => n + c.length, 0);
  const files = blobs.reduce((n, b) => n + b.length, 0);
  const out = new Uint8Array(table + 8 * numbers + meta.length + files);
  const view = new DataView(out.buffer);
  [meta.length, columns.length, blobs.length].forEach((n, i) => view.setUint32(4 * i, n, true));
  [...columns, ...blobs].forEach((part, i) => view.setUint32(HEAD + 4 * i, part.length, true));
  let at = table;
  for (const column of columns) {
    // Все поддержанные процессоры — с младшим байтом первым.
    new Float64Array(out.buffer, at, column.length).set(column);
    at += 8 * column.length;
  }
  out.set(meta, at);
  at += meta.length;
  for (const blob of blobs) {
    out.set(blob, at);
    at += blob.length;
  }
  return out;
}

/** Разобрать ответ. Столбцы и файлы копируются: память модуля переиспользуется. */
export function unpack<M>(bytes: Uint8Array): Envelope<M> {
  const own = new Uint8Array(bytes);
  const view = new DataView(own.buffer);
  const word = (i: number) => view.getUint32(4 * i, true);
  const [metaLength, columnCount, blobCount] = [word(0), word(1), word(2)];
  let at = pad8(HEAD + 4 * (columnCount + blobCount));
  const columns = Array.from({ length: columnCount }, (_, i) => {
    const length = word(4 + i);
    const column = new Float64Array(own.buffer, at, length);
    at += 8 * length;
    return column;
  });
  const meta = JSON.parse(new TextDecoder().decode(own.subarray(at, at + metaLength))) as M;
  at += metaLength;
  const blobs = Array.from({ length: blobCount }, (_, i) => {
    const length = word(4 + columnCount + i);
    at += length;
    return own.slice(at - length, at);
  });
  return { meta, columns, blobs };
}
