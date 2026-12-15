// `TextEncoder`/`TextDecoder` are globals in browsers and in every Node
// version this package supports, so no `require("util")` is needed (which
// would throw in the ESM build).
export function decode(array: Buffer | Uint8Array): string {
  return new TextDecoder("utf-8").decode(array);
}

export function encode(input: string): Uint8Array {
  return new TextEncoder().encode(input);
}
