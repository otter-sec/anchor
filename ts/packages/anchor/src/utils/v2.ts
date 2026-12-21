import {
  type Blockhash,
  MessageV1,
  PublicKey as V1PublicKey,
  TransactionInstruction as V1Instruction,
} from "@anchor-lang/solana-web3-v3";
import type { V1TransactionConfig } from "./v1.js";
import { PublicKey, TransactionInstruction } from "@solana/web3.js";

// SIMD-0759 TxV2 wire constants (Ed25519 = 0x00, ML-DSA-44 = 0x01).
export const TX_V2_VERSION_PREFIX = 0x82;
export const SCHEME_ED25519 = 0x00;
export const SCHEME_ML_DSA_44 = 0x01;
export const ED25519_SIG_BYTES = 64;
export const ML_DSA_44_PUBKEY_BYTES = 1312;
export const ML_DSA_44_SIG_BYTES = 2420;
export const ED25519_TYPED_SIG_WIRE_BYTES = 1 + ED25519_SIG_BYTES;
export const ML_DSA_44_TYPED_SIG_WIRE_BYTES =
  1 + 1 + ML_DSA_44_PUBKEY_BYTES + ML_DSA_44_SIG_BYTES;

export type TypedSignature =
  | {
      readonly scheme: typeof SCHEME_ED25519;
      readonly signature: Uint8Array;
    }
  | {
      readonly scheme: typeof SCHEME_ML_DSA_44;
      readonly bump: number;
      readonly publicKey: Uint8Array;
      readonly signature: Uint8Array;
    };

export interface PqTransactionSigner {
  readonly publicKey: PublicKey;
  readonly scheme: typeof SCHEME_ED25519 | typeof SCHEME_ML_DSA_44;
  signMessageV2(messageBytes: Uint8Array): Promise<TypedSignature>;
}

export interface CompiledInstructionV2 {
  readonly programIdIndex: number;
  readonly accountKeyIndexes: readonly number[];
  readonly data: Uint8Array;
}

export interface MessageV2 {
  readonly version: 2;
  readonly transactionConfig?: V1TransactionConfig;
  readonly numRequiredSignatures: number;
  readonly numReadonlySignedAccounts: number;
  readonly numReadonlyUnsignedAccounts: number;
  readonly staticAccountKeys: readonly PublicKey[];
  readonly recentBlockhash: Uint8Array;
  readonly instructions: readonly CompiledInstructionV2[];
}

export interface TransactionV2 {
  readonly version: 2;
  readonly signatures: readonly TypedSignature[];
  readonly message: MessageV2;
}

function concatBytes(chunks: readonly Uint8Array[]): Uint8Array {
  let total = 0;
  for (const c of chunks) total += c.length;
  const out = new Uint8Array(total);
  let offset = 0;
  for (const c of chunks) {
    out.set(c, offset);
    offset += c.length;
  }
  return out;
}

// Serialize one SIMD-0759 typed signature without legacy 64-byte truncation.
export function serializeTypedSignature(sig: TypedSignature): Uint8Array {
  if (sig.scheme === SCHEME_ED25519) {
    if (sig.signature.length !== ED25519_SIG_BYTES) {
      throw new Error(
        `Invalid Ed25519 signature length: ${sig.signature.length}`
      );
    }
    const out = new Uint8Array(ED25519_TYPED_SIG_WIRE_BYTES);
    out[0] = SCHEME_ED25519;
    out.set(sig.signature, 1);
    return out;
  }
  if (sig.scheme === SCHEME_ML_DSA_44) {
    if (sig.bump < 0 || sig.bump > 255 || !Number.isInteger(sig.bump)) {
      throw new Error(`Invalid ML-DSA-44 PDA bump: ${sig.bump}`);
    }
    if (sig.publicKey.length !== ML_DSA_44_PUBKEY_BYTES) {
      throw new Error(
        `Invalid ML-DSA-44 publicKey length: ${sig.publicKey.length}`
      );
    }
    if (sig.signature.length !== ML_DSA_44_SIG_BYTES) {
      throw new Error(
        `Invalid ML-DSA-44 signature length: ${sig.signature.length}`
      );
    }
    const out = new Uint8Array(ML_DSA_44_TYPED_SIG_WIRE_BYTES);
    out[0] = SCHEME_ML_DSA_44;
    out[1] = sig.bump;
    out.set(sig.publicKey, 2);
    out.set(sig.signature, 2 + ML_DSA_44_PUBKEY_BYTES);
    return out;
  }
  throw new Error(
    `Unsupported signature scheme: ${String((sig as any).scheme)}`
  );
}

// Deserialize one SIMD-0759 typed signature at offset.
export function deserializeTypedSignature(
  bytes: Uint8Array,
  offset: number
): { signature: TypedSignature; nextOffset: number } {
  if (!Number.isInteger(offset) || offset < 0 || offset >= bytes.length) {
    throw new Error("Unexpected EOF reading typed signature scheme");
  }
  const scheme = bytes[offset];
  if (scheme === SCHEME_ED25519) {
    const end = offset + ED25519_TYPED_SIG_WIRE_BYTES;
    if (end > bytes.length) {
      throw new Error("Truncated Ed25519 typed signature");
    }
    return {
      signature: {
        scheme: SCHEME_ED25519,
        signature: bytes.slice(offset + 1, end),
      },
      nextOffset: end,
    };
  }
  if (scheme === SCHEME_ML_DSA_44) {
    const end = offset + ML_DSA_44_TYPED_SIG_WIRE_BYTES;
    if (end > bytes.length) {
      throw new Error("Truncated ML-DSA-44 typed signature");
    }
    const bump = bytes[offset + 1];
    const pkStart = offset + 2;
    const sigStart = pkStart + ML_DSA_44_PUBKEY_BYTES;
    return {
      signature: {
        scheme: SCHEME_ML_DSA_44,
        bump,
        publicKey: bytes.slice(pkStart, sigStart),
        signature: bytes.slice(sigStart, end),
      },
      nextOffset: end,
    };
  }
  throw new Error(`Unknown typed signature scheme: 0x${scheme.toString(16)}`);
}

// SIMD-0759 inherits the SIMD-0385 message layout and transaction limits.
const MAX_TRANSACTION_BYTES = 4096;
enum ConfigMask {
  PriorityFee = 0b11,
  ComputeUnitLimit = 1 << 2,
  LoadedAccountsDataSizeLimit = 1 << 3,
  HeapSize = 1 << 4,
}

function blockhash(bytes: Uint8Array): Blockhash {
  if (bytes.length !== 32) throw new Error("recentBlockhash must be 32 bytes");
  return new PublicKey(bytes).toBase58() as Blockhash;
}

function toV1Key(key: PublicKey): V1PublicKey {
  return new V1PublicKey(key.toBase58());
}

/** Use V1 resource defaults. Compute budget instructions are no-ops. */
export function compileMessageV2(params: {
  payerKey: PublicKey;
  recentBlockhash: Uint8Array;
  instructions: readonly TransactionInstruction[];
  transactionConfig?: V1TransactionConfig;
}): MessageV2 {
  const compiled = MessageV1.compile({
    payerKey: toV1Key(params.payerKey),
    recentBlockhash: blockhash(params.recentBlockhash),
    instructions: params.instructions.map(
      (ix) =>
        new V1Instruction({
          programId: toV1Key(ix.programId),
          keys: ix.keys.map((key) => ({ ...key, pubkey: toV1Key(key.pubkey) })),
          data: Uint8Array.from(ix.data),
        })
    ),
  });
  return {
    version: 2,
    ...compiled.header,
    staticAccountKeys: compiled.staticAccountKeys.map(
      (key) => new PublicKey(key.toBase58())
    ),
    recentBlockhash: Uint8Array.from(params.recentBlockhash),
    instructions: compiled.compiledInstructions,
    transactionConfig: {
      ...params.transactionConfig,
      computeUnitLimit: params.transactionConfig?.computeUnitLimit ?? 200_000,
      loadedAccountsDataSizeLimit:
        params.transactionConfig?.loadedAccountsDataSizeLimit ??
        64 * 1024 * 1024,
    },
  };
}

function inRange(value: number, min: number, max: number): boolean {
  return Number.isInteger(value) && value >= min && value <= max;
}

function validateMessage(message: MessageV1): void {
  const { header, staticAccountKeys, compiledInstructions } = message;
  const {
    numRequiredSignatures: required,
    numReadonlySignedAccounts,
    numReadonlyUnsignedAccounts,
  } = header;
  const count = staticAccountKeys.length;
  if (
    !inRange(required, 1, 12) ||
    !inRange(numReadonlySignedAccounts, 0, required - 1) ||
    !inRange(numReadonlyUnsignedAccounts, 0, count - required) ||
    count > 64
  ) {
    throw new Error("Invalid TxV2 message header");
  }
  if (new Set(staticAccountKeys.map((key) => key.toBase58())).size !== count) {
    throw new Error("Duplicate TxV2 account");
  }
  if (compiledInstructions.length > 64)
    throw new Error("Too many TxV2 instructions");
  for (const ix of compiledInstructions) {
    if (
      !inRange(ix.programIdIndex, 1, count - 1) ||
      ix.accountKeyIndexes.length > 255 ||
      ix.accountKeyIndexes.some((i) => !inRange(i, 0, count - 1)) ||
      ix.data.length > MAX_TRANSACTION_BYTES
    ) {
      throw new Error("Invalid TxV2 instruction");
    }
  }
  const {
    computeUnitLimit,
    loadedAccountsDataSizeLimit,
    heapSize,
    priorityFeeLamports,
  } = message.transactionConfig ?? {};
  if (
    (computeUnitLimit !== undefined &&
      !inRange(computeUnitLimit, 0, 0xffffffff)) ||
    (loadedAccountsDataSizeLimit !== undefined &&
      !inRange(loadedAccountsDataSizeLimit, 0, 0xffffffff)) ||
    (heapSize !== undefined &&
      (!inRange(heapSize, 32768, 262144) || heapSize % 1024 !== 0)) ||
    (priorityFeeLamports !== undefined &&
      (typeof priorityFeeLamports !== "bigint" ||
        BigInt.asUintN(64, priorityFeeLamports) !== priorityFeeLamports))
  ) {
    throw new Error("Invalid TxV2 transaction configuration");
  }
}

/** Return the exact bytes to sign, including the V2 version byte. */
export function serializeMessageV2(message: MessageV2): Uint8Array {
  const v1 = new MessageV1({
    header: {
      numRequiredSignatures: message.numRequiredSignatures,
      numReadonlySignedAccounts: message.numReadonlySignedAccounts,
      numReadonlyUnsignedAccounts: message.numReadonlyUnsignedAccounts,
    },
    staticAccountKeys: message.staticAccountKeys.map(toV1Key),
    recentBlockhash: blockhash(message.recentBlockhash),
    compiledInstructions: message.instructions.map((ix) => ({
      ...ix,
      accountKeyIndexes: [...ix.accountKeyIndexes],
    })),
    transactionConfig: message.transactionConfig,
  });
  validateMessage(v1);
  const bytes = v1.serialize();
  // Reserve at least the smallest typed signature for every required signer.
  checkSize(
    bytes.length + message.numRequiredSignatures * ED25519_TYPED_SIG_WIRE_BYTES
  );
  bytes[0] = TX_V2_VERSION_PREFIX;
  return bytes;
}

function checkSize(length: number): void {
  if (length > MAX_TRANSACTION_BYTES) {
    throw new Error("TxV2 transaction exceeds 4096 bytes");
  }
}

export function serializeTransactionV2(tx: TransactionV2): Uint8Array {
  if (tx.signatures.length !== tx.message.numRequiredSignatures) {
    throw new Error(
      `Expected ${tx.message.numRequiredSignatures} signatures, got ${tx.signatures.length}`
    );
  }
  const bytes = concatBytes([
    serializeMessageV2(tx.message),
    ...tx.signatures.map(serializeTypedSignature),
  ]);
  checkSize(bytes.length);
  return bytes;
}

/** Decode the wire layout only. This does not verify signatures. */
export function deserializeTransactionV2(bytes: Uint8Array): {
  signatures: TypedSignature[];
  messageBytes: Uint8Array;
} {
  checkSize(bytes.length);
  if (bytes[0] !== TX_V2_VERSION_PREFIX) {
    throw new Error("Invalid TxV2 version prefix: expected 0x82");
  }
  if (bytes.length < 42) throw new Error("Truncated TxV2 message header");
  const mask = new DataView(
    bytes.buffer,
    bytes.byteOffset,
    bytes.byteLength
  ).getUint32(4, true);
  const supported =
    ConfigMask.PriorityFee |
    ConfigMask.ComputeUnitLimit |
    ConfigMask.LoadedAccountsDataSizeLimit |
    ConfigMask.HeapSize;
  const fee = mask & ConfigMask.PriorityFee;
  if (
    (mask & ~supported) !== 0 ||
    (fee !== 0 && fee !== ConfigMask.PriorityFee)
  ) {
    throw new Error("Invalid TxV2 configuration mask");
  }

  // Decode a copy so a Buffer view cannot change the original signed bytes.
  const copy = Uint8Array.from(bytes);
  copy[0] = 0x81;
  const message = MessageV1.deserialize(copy);
  validateMessage(message);
  const encoded = message.serialize();
  if (!encoded.every((byte, i) => byte === copy[i])) {
    throw new Error("Invalid TxV2 message encoding");
  }
  let pos = encoded.length;
  const signatures: TypedSignature[] = [];
  for (let i = 0; i < message.header.numRequiredSignatures; i++) {
    const parsed = deserializeTypedSignature(bytes, pos);
    signatures.push(parsed.signature);
    pos = parsed.nextOffset;
  }
  if (pos !== bytes.length)
    throw new Error("Trailing bytes after TxV2 signatures");
  return { signatures, messageBytes: bytes.slice(0, encoded.length) };
}
