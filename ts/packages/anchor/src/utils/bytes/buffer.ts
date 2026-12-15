import { Buffer } from "buffer";

/**
 * Returns `bytes` as a `Buffer`, sharing its memory instead of copying.
 *
 * `Buffer#subarray` is inherited from `Uint8Array`. Engines that ignore
 * `Symbol.species` for typed arrays, such as Hermes in React Native, return
 * a plain `Uint8Array` from it, which has no `readUIntLE`, `equals`, etc.
 */
export function asBuffer(bytes: Uint8Array): Buffer {
  return Buffer.isBuffer(bytes)
    ? bytes
    : Buffer.from(bytes.buffer, bytes.byteOffset, bytes.byteLength);
}
