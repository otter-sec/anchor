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

// Encode a Solana compact-u16 length prefix.
export function encodeCompactU16(value: number): Uint8Array {
  if (!Number.isInteger(value) || value < 0 || value > 0xffff) {
    throw new Error(`compact-u16 out of range: ${value}`);
  }
  const out: number[] = [];
  let rem = value;
  for (;;) {
    let elem = rem & 0x7f;
    rem >>= 7;
    if (rem === 0) {
      out.push(elem);
      break;
    }
    elem |= 0x80;
    out.push(elem);
  }
  return Uint8Array.from(out);
}

// Decode a Solana compact-u16 length prefix from bytes at offset.
export function decodeCompactU16(
  bytes: Uint8Array,
  offset: number
): { value: number; nextOffset: number } {
  let value = 0;
  let shift = 0;
  let pos = offset;
  for (let i = 0; i < 3; i++) {
    if (pos >= bytes.length) {
      throw new Error("Unexpected EOF while decoding compact-u16");
    }
    const byte = bytes[pos++];
    value |= (byte & 0x7f) << shift;
    if ((byte & 0x80) === 0) {
      return { value, nextOffset: pos };
    }
    shift += 7;
  }
  throw new Error("Invalid compact-u16 encoding");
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
  throw new Error(`Unsupported signature scheme: ${String((sig as any).scheme)}`);
}

// Deserialize one SIMD-0759 typed signature at offset.
export function deserializeTypedSignature(
  bytes: Uint8Array,
  offset: number
): { signature: TypedSignature; nextOffset: number } {
  if (offset >= bytes.length) {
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

// Compile instructions into a SIMD-0759 MessageV2 without web3.js v0/v1 limits.
export function compileMessageV2(params: {
  payerKey: PublicKey;
  recentBlockhash: Uint8Array;
  instructions: readonly TransactionInstruction[];
}): MessageV2 {
  if (params.recentBlockhash.length !== 32) {
    throw new Error("recentBlockhash must be 32 bytes");
  }
  const metaMap = new Map<
    string,
    { key: PublicKey; isSigner: boolean; isWritable: boolean }
  >();
  metaMap.set(params.payerKey.toBase58(), {
    key: params.payerKey,
    isSigner: true,
    isWritable: true,
  });

  for (const ix of params.instructions) {
    const progStr = ix.programId.toBase58();
    if (!metaMap.has(progStr)) {
      metaMap.set(progStr, {
        key: ix.programId,
        isSigner: false,
        isWritable: false,
      });
    }
    for (const acc of ix.keys) {
      const kStr = acc.pubkey.toBase58();
      const prev = metaMap.get(kStr);
      if (prev) {
        prev.isSigner = prev.isSigner || acc.isSigner;
        prev.isWritable = prev.isWritable || acc.isWritable;
      } else {
        metaMap.set(kStr, {
          key: acc.pubkey,
          isSigner: acc.isSigner,
          isWritable: acc.isWritable,
        });
      }
    }
  }

  const payerStr = params.payerKey.toBase58();
  const entries = Array.from(metaMap.values());
  const writableSigners = entries.filter(
    (e) => e.isSigner && e.isWritable && e.key.toBase58() !== payerStr
  );
  const readonlySigners = entries.filter((e) => e.isSigner && !e.isWritable);
  const writableUnsigned = entries.filter((e) => !e.isSigner && e.isWritable);
  const readonlyUnsigned = entries.filter((e) => !e.isSigner && !e.isWritable);

  const ordered = [
    metaMap.get(payerStr)!,
    ...writableSigners,
    ...readonlySigners,
    ...writableUnsigned,
    ...readonlyUnsigned,
  ];
  const indexOf = new Map<string, number>();
  ordered.forEach((e, i) => indexOf.set(e.key.toBase58(), i));

  const instructions: CompiledInstructionV2[] = params.instructions.map(
    (ix) => ({
      programIdIndex: indexOf.get(ix.programId.toBase58())!,
      accountKeyIndexes: ix.keys.map((k) => indexOf.get(k.pubkey.toBase58())!),
      data: Uint8Array.from(ix.data),
    })
  );

  return {
    version: 2,
    numRequiredSignatures: 1 + writableSigners.length + readonlySigners.length,
    numReadonlySignedAccounts: readonlySigners.length,
    numReadonlyUnsignedAccounts: readonlyUnsigned.length,
    staticAccountKeys: ordered.map((e) => e.key),
    recentBlockhash: Uint8Array.from(params.recentBlockhash),
    instructions,
  };
}

// Serialize a SIMD-0759 MessageV2 with 0x82 version prefix.
export function serializeMessageV2(message: MessageV2): Uint8Array {
  const chunks: Uint8Array[] = [
    Uint8Array.from([
      TX_V2_VERSION_PREFIX,
      message.numRequiredSignatures,
      message.numReadonlySignedAccounts,
      message.numReadonlyUnsignedAccounts,
    ]),
    encodeCompactU16(message.staticAccountKeys.length),
    ...message.staticAccountKeys.map((k) => Uint8Array.from(k.toBytes())),
    message.recentBlockhash,
    encodeCompactU16(message.instructions.length),
  ];
  for (const ix of message.instructions) {
    chunks.push(
      Uint8Array.from([ix.programIdIndex]),
      encodeCompactU16(ix.accountKeyIndexes.length),
      Uint8Array.from(ix.accountKeyIndexes),
      encodeCompactU16(ix.data.length),
      ix.data
    );
  }
  return concatBytes(chunks);
}

// Serialize a signed SIMD-0759 TransactionV2 to raw wire bytes.
export function serializeTransactionV2(tx: TransactionV2): Uint8Array {
  if (tx.signatures.length !== tx.message.numRequiredSignatures) {
    throw new Error(
      `Expected ${tx.message.numRequiredSignatures} signatures, got ${tx.signatures.length}`
    );
  }
  return concatBytes([
    encodeCompactU16(tx.signatures.length),
    ...tx.signatures.map(serializeTypedSignature),
    serializeMessageV2(tx.message),
  ]);
}

// Deserialize a SIMD-0759 TransactionV2 wire payload with strict checks.
export function deserializeTransactionV2(bytes: Uint8Array): {
  signatures: TypedSignature[];
  messageBytes: Uint8Array;
} {
  const sigCount = decodeCompactU16(bytes, 0);
  let pos = sigCount.nextOffset;
  const signatures: TypedSignature[] = [];
  for (let i = 0; i < sigCount.value; i++) {
    const parsed = deserializeTypedSignature(bytes, pos);
    signatures.push(parsed.signature);
    pos = parsed.nextOffset;
  }
  if (pos >= bytes.length || bytes[pos] !== TX_V2_VERSION_PREFIX) {
    throw new Error(
      `Invalid TxV2 version prefix: expected 0x82, got 0x${(bytes[pos] ?? 0).toString(16)}`
    );
  }
  return { signatures, messageBytes: bytes.slice(pos) };
}
