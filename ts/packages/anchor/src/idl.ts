import { bs58, utf8 } from "./utils/bytes/index.js";
import { Inflate } from "pako";
import { toCamelCase } from "./utils/case.js";
import { Buffer } from "buffer";
import { PublicKey } from "@solana/web3.js";

export type Idl = {
  address: string;
  metadata: IdlMetadata;
  docs?: string[];
  instructions: IdlInstruction[];
  accounts?: IdlAccount[];
  events?: IdlEvent[];
  errors?: IdlErrorCode[];
  types?: IdlTypeDef[];
  constants?: IdlConst[];
};

export type IdlMetadata = {
  name: string;
  version: string;
  spec: string;
  description?: string;
  repository?: string;
  dependencies?: IdlDependency[];
  contact?: string;
  deployments?: IdlDeployments;
};

export type IdlDependency = {
  name: string;
  version: string;
};

export type IdlDeployments = {
  mainnet?: string;
  testnet?: string;
  devnet?: string;
  localnet?: string;
};

export type IdlInstruction = {
  name: string;
  docs?: string[];
  discriminator: IdlDiscriminator;
  accounts: IdlInstructionAccountItem[];
  args: IdlField[];
  returns?: IdlType;
};

export type IdlInstructionAccountItem =
  | IdlInstructionAccount
  | IdlInstructionAccounts;

export type IdlInstructionAccount = {
  name: string;
  docs?: string[];
  writable?: boolean;
  signer?: boolean;
  optional?: boolean;
  address?: string;
  pda?: IdlPda;
  relations?: string[];
};

export type IdlInstructionAccounts = {
  name: string;
  accounts: IdlInstructionAccount[];
};

export type IdlPda = {
  seeds: IdlSeed[];
  program?: IdlSeed;
};

export type IdlSeed = IdlSeedConst | IdlSeedArg | IdlSeedAccount;

export type IdlSeedConst = {
  kind: "const";
  value: number[];
};

export type IdlSeedArg = {
  kind: "arg";
  path: string;
};

export type IdlSeedAccount = {
  kind: "account";
  path: string;
  account?: string;
};

export type IdlAccount = {
  name: string;
  discriminator: IdlDiscriminator;
};

export type IdlEvent = {
  name: string;
  discriminator: IdlDiscriminator;
};

export type IdlConst = {
  name: string;
  type: IdlType;
  value: string;
};

export type IdlErrorCode = {
  name: string;
  code: number;
  msg?: string;
};

export type IdlField = {
  name: string;
  docs?: string[];
  type: IdlType;
};

export type IdlTypeDef = {
  name: string;
  docs?: string[];
  serialization?: IdlSerialization;
  repr?: IdlRepr;
  generics?: IdlTypeDefGeneric[];
  type: IdlTypeDefTy;
};

export type IdlSerialization =
  | "borsh"
  | "bytemuck"
  | "bytemuckunsafe"
  | { custom: string };

export type IdlRepr = IdlReprRust | IdlReprC | IdlReprTransparent;

export type IdlReprRust = {
  kind: "rust";
} & IdlReprModifier;

export type IdlReprC = {
  kind: "c";
} & IdlReprModifier;

export type IdlReprTransparent = {
  kind: "transparent";
};

export type IdlReprModifier = {
  packed?: boolean;
  align?: number;
};

export type IdlTypeDefGeneric = IdlTypeDefGenericType | IdlTypeDefGenericConst;

export type IdlTypeDefGenericType = {
  kind: "type";
  name: string;
};

export type IdlTypeDefGenericConst = {
  kind: "const";
  name: string;
  type: string;
};

export type IdlTypeDefTy =
  | IdlTypeDefTyEnum
  | IdlTypeDefTyStruct
  | IdlTypeDefTyType;

export type IdlTypeDefTyStruct = {
  kind: "struct";
  fields?: IdlDefinedFields;
};

export type IdlTypeDefTyEnum = {
  kind: "enum";
  variants: IdlEnumVariant[];
};

export type IdlTypeDefTyType = {
  kind: "type";
  alias: IdlType;
};

export type IdlEnumVariant = {
  name: string;
  fields?: IdlDefinedFields;
};

export type IdlDefinedFields = IdlDefinedFieldsNamed | IdlDefinedFieldsTuple;

export type IdlDefinedFieldsNamed = IdlField[];

export type IdlDefinedFieldsTuple = IdlType[];

export type IdlArrayLen = IdlArrayLenGeneric | IdlArrayLenValue;

export type IdlArrayLenGeneric = {
  generic: string;
};

export type IdlArrayLenValue = number;

export type IdlGenericArg = IdlGenericArgType | IdlGenericArgConst;

export type IdlGenericArgType = { kind: "type"; type: IdlType };

export type IdlGenericArgConst = { kind: "const"; value: string };

export type IdlType =
  | "bool"
  | "u8"
  | "i8"
  | "u16"
  | "i16"
  | "u32"
  | "i32"
  | "f32"
  | "u64"
  | "i64"
  | "f64"
  | "u128"
  | "i128"
  | "u256"
  | "i256"
  | "bytes"
  | "string"
  | "pubkey"
  | IdlTypeOption
  | IdlTypeCOption
  | IdlTypeVec
  | IdlTypeArray
  | IdlTypeDefined
  | IdlTypeGeneric;

export type IdlTypeOption = {
  option: IdlType;
};

export type IdlTypeCOption = {
  coption: IdlType;
};

export type IdlTypeVec = {
  vec: IdlType;
};

export type IdlTypeArray = {
  array: [idlType: IdlType, size: IdlArrayLen];
};

export type IdlTypeDefined = {
  defined: {
    name: string;
    generics?: IdlGenericArg[];
  };
};

export type IdlTypeGeneric = {
  generic: string;
};

export type IdlDiscriminator = number[];

export function isCompositeAccounts(
  accountItem: IdlInstructionAccountItem
): accountItem is IdlInstructionAccounts {
  return "accounts" in accountItem;
}

// Account format defined at
// https://github.com/solana-program/program-metadata/blob/734e947d/clients/js/src/generated/accounts/metadata.ts#L123-L138
const PROGRAM_METADATA_PROGRAM_ID = new PublicKey(
  "ProgM6JCCvbYkfKqJYHePx4xxSUSqJp7rh8Lyv7nk7S"
);
const IDL_METADATA_SEED = "idl";
const ACCOUNT_DISCRIMINATOR_METADATA = 2;
const DATA_SOURCE_DIRECT = 0;
// Only JSON formatted data is currently supported
export const FORMAT_JSON = 1;
const SEED_SIZE = 16;
const DATA_LENGTH_SIZE = 4;
const DATA_LENGTH_PADDING = 5;
const PUBKEY_SIZE = 32;
const ZEROABLE_OPTION_PUBKEY_SIZE = 32;
const METADATA_HEADER_SIZE =
  1 +
  PUBKEY_SIZE +
  ZEROABLE_OPTION_PUBKEY_SIZE +
  1 +
  1 +
  SEED_SIZE +
  1 +
  1 +
  1 +
  1;

export enum MetadataCompression {
  None = 0,
  Gzip = 1,
  Zlib = 2,
}

export enum MetadataEncoding {
  None = 0,
  Utf8 = 1,
  Base58 = 2,
  Base64 = 3,
}

export enum Format {
  None = 0,
  Json = 1,
  Yaml = 2,
  Toml = 3,
}

export type MetadataAccount = {
  format: number;
  dataSource: number;
  compression: MetadataCompression;
  encoding: MetadataEncoding;
  data: Buffer;
};

/**
 * Default maximum size, in bytes, of decompressed IDL data (16 MiB).
 *
 * Real IDLs are far smaller than this. The limit exists because the IDL account
 * is controlled by the program's metadata authority, and a small compressed
 * payload can otherwise expand to gigabytes and crash the client process.
 *
 * Matches `MAX_IDL_BUFFER_BYTES` in the CLI's historical IDL fetcher.
 */
export const DEFAULT_MAX_IDL_DATA_SIZE = 16 * 1024 * 1024;

export type DecodeIdlOptions = {
  /**
   * Maximum size, in bytes, of the decompressed IDL data. Decoding throws once
   * the data grows past this size.
   *
   * Defaults to {@link DEFAULT_MAX_IDL_DATA_SIZE}.
   */
  maxDataSize?: number;
};

function encodeMetadataSeed(seed: string): Buffer {
  const encodedSeed = Buffer.from(utf8.encode(seed));
  if (encodedSeed.length > SEED_SIZE) {
    throw new Error(`Metadata seed '${seed}' exceeds ${SEED_SIZE} bytes`);
  }

  const paddedSeed = Buffer.alloc(SEED_SIZE);
  encodedSeed.copy(paddedSeed);
  return paddedSeed;
}

export function idlAddress(programId: PublicKey): PublicKey {
  // Canonical metadata uses a null authority seed, which is serialized as `[]`.
  return PublicKey.findProgramAddressSync(
    [
      programId.toBuffer(),
      Buffer.alloc(0),
      encodeMetadataSeed(IDL_METADATA_SEED),
    ],
    PROGRAM_METADATA_PROGRAM_ID
  )[0];
}

export function seed(): string {
  return "idl";
}

/**
 * Get the parsed IDL from the given account data.
 *
 * **Note:** Only JSON IDLs are supported.
 *
 * @see {@link decodeIdlAccountRaw} to get the raw IDL account.
 *
 * @param data IDL account data
 * @param options decoding options
 * @returns the parsed IDL
 */
export function decodeIdlAccount<IDL extends Idl = Idl>(
  data: Buffer,
  options?: DecodeIdlOptions
): IDL {
  const { data: rawData, compression, encoding } = decodeIdlAccountRaw(data);
  // Any other encoding turns the bytes into hex/base58/base64 text, which is
  // never valid JSON. Rejecting it up front also avoids base58 encoding, whose
  // cost grows quadratically with the data size.
  if (encoding !== MetadataEncoding.Utf8) {
    throw new Error(
      `IDL has encoding '${encoding}', only UTF-8 JSON IDLs (${MetadataEncoding.Utf8}) are supported`
    );
  }
  const decoded = decodeMetadataData(
    uncompressMetadataData(rawData, compression, options?.maxDataSize),
    encoding
  );
  return JSON.parse(decoded);
}

/**
 * Decode an IDL account.
 *
 * **Note:** Only JSON IDLs are supported.
 *
 * @see {@link decodeIdlAccount} to get the parsed IDL.
 *
 * @param data IDL account data
 * @returns the decoded account fields
 */
export function decodeIdlAccountRaw(data: Buffer) {
  const minimumSize =
    METADATA_HEADER_SIZE + DATA_LENGTH_SIZE + DATA_LENGTH_PADDING;
  if (data.length < minimumSize) {
    throw new Error("Metadata account is too small");
  }

  let offset = 0;
  const discriminator = data.readUInt8(offset);
  if (discriminator !== ACCOUNT_DISCRIMINATOR_METADATA) {
    throw new Error(
      `Invalid metadata account discriminator: ${discriminator.toString()}`
    );
  }
  offset += 1;

  const program = new PublicKey(data.subarray(offset, offset + PUBKEY_SIZE));
  offset += PUBKEY_SIZE;

  const authorityBytes = data.subarray(
    offset,
    offset + ZEROABLE_OPTION_PUBKEY_SIZE
  );
  const authority = authorityBytes.every((b) => b === 0)
    ? null
    : new PublicKey(authorityBytes);
  offset += ZEROABLE_OPTION_PUBKEY_SIZE;

  const mutable = Boolean(data.readUInt8(offset));
  offset += 1;

  const canonical = Boolean(data.readUInt8(offset));
  offset += 1;

  const seed = utf8.decode(data.subarray(offset, offset + SEED_SIZE));
  offset += SEED_SIZE;

  const encoding = data.readUInt8(offset) as MetadataEncoding;
  offset += 1;

  const compression = data.readUInt8(offset) as MetadataCompression;
  offset += 1;

  const format = data.readUInt8(offset) as Format;
  // `None` only means no format was set: the program-metadata CLI writes it
  // when it can't tell the format from the file, and its `fetch` ignores the
  // format. The data is still parsed as JSON.
  if (format !== Format.Json && format !== Format.None) {
    throw new Error(
      `IDL has data format '${format}', only JSON IDLs (${Format.Json}) and (${Format.None}) are supported`
    );
  }
  offset += 1;

  const dataSource = data.readUInt8(offset);
  if (dataSource !== DATA_SOURCE_DIRECT) {
    throw new Error(
      `IDL has source '${dataSource}', only directly embedded data (${DATA_SOURCE_DIRECT}) is supported`
    );
  }
  offset += 1;

  const dataLength = data.readUInt32LE(offset);
  offset += DATA_LENGTH_SIZE + DATA_LENGTH_PADDING;
  if (data.length < offset + dataLength) {
    throw new Error("Metadata account data is truncated");
  }

  return {
    discriminator,
    program,
    authority,
    mutable,
    canonical,
    seed,
    encoding,
    compression,
    format,
    dataSource,
    dataLength,
    data: data.subarray(offset, offset + dataLength),
  };
}

export function uncompressMetadataData(
  data: Buffer,
  compression: MetadataCompression,
  maxDataSize: number = DEFAULT_MAX_IDL_DATA_SIZE
): Buffer {
  // Also rejects NaN, which would otherwise disable the limit.
  if (!(maxDataSize >= 0)) {
    throw new Error(`Invalid maximum IDL data size: ${maxDataSize}`);
  }

  switch (compression) {
    case MetadataCompression.None:
      // Can't trigger with the default limit since accounts are at most
      // 10 MiB, but keeps a lower custom limit consistent across compressions.
      if (data.length > maxDataSize) {
        throw new Error(
          `IDL data size exceeds the maximum of ${maxDataSize} bytes`
        );
      }
      return data;
    case MetadataCompression.Gzip:
    case MetadataCompression.Zlib:
      return inflateWithLimit(data, maxDataSize);
    default:
      throw new Error(
        `Unsupported metadata compression: ${String(compression as number)}`
      );
  }
}

/**
 * Inflate gzip or zlib data, failing as soon as the output grows past
 * `maxDataSize` bytes.
 *
 * Pako's one-shot `inflate`/`ungzip` only return after the whole output has
 * been built, so a size check on the result comes too late. Streaming lets us
 * stop after at most `maxDataSize` plus one output chunk.
 */
function inflateWithLimit(data: Buffer, maxDataSize: number): Buffer {
  // Like `inflate`/`ungzip`, this detects the gzip or zlib header on its own.
  const inflator = new Inflate();
  let size = 0;
  inflator.onData = (chunk) => {
    size += chunk.length;
    if (size > maxDataSize) {
      throw new Error(
        `Decompressed IDL data exceeds the maximum of ${maxDataSize} bytes`
      );
    }
    Inflate.prototype.onData.call(inflator, chunk);
  };

  // Same flush mode as the one-shot `inflate`.
  inflator.push(data);
  if (inflator.err) {
    throw new Error(
      `Failed to decompress IDL data: ${
        inflator.msg || `zlib error ${inflator.err}`
      }`
    );
  }
  if (!inflator.result) {
    throw new Error("Failed to decompress IDL data: unexpected end of data");
  }

  // Wrap pako's output instead of copying it.
  const result = inflator.result as Uint8Array;
  return Buffer.from(result.buffer, result.byteOffset, result.byteLength);
}

export function decodeMetadataData(
  data: Buffer,
  encoding: MetadataEncoding
): string {
  switch (encoding) {
    // 'None' is actually hex-encoded
    case MetadataEncoding.None:
      return data.toString("hex");
    case MetadataEncoding.Utf8:
      return utf8.decode(data);
    case MetadataEncoding.Base58:
      return bs58.encode(data);
    case MetadataEncoding.Base64:
      return data.toString("base64");
    default:
      throw new Error(
        `Unsupported metadata encoding: ${String(encoding as number)}`
      );
  }
}

/**
 * Convert the given IDL to camelCase.
 *
 * The IDL is generated from Rust which has different conventions compared to
 * JS/TS, e.g. instruction names in Rust are snake_case.
 *
 * The conversion happens automatically for programs, however, if you are using
 * internals such as `BorshInstructionCoder` and you only have the original
 * (not camelCase) IDL, you might need to use this function.
 *
 * @param idl IDL to convert to camelCase
 * @returns camelCase version of the IDL
 */
export function convertIdlToCamelCase<I extends Idl>(idl: I) {
  const KEYS_TO_CONVERT = ["name", "path", "account", "relations", "generic"];

  // `my_account.field` is getting converted to `myAccountField` but we
  // need `myAccount.field`, so camelCase each dot-separated segment in
  // isolation. The local helper has a distinct name from the imported
  // `toCamelCase` to avoid the shadowing that would otherwise turn the
  // self-reference below into infinite recursion.
  const toCamelCasePath = (s: any) =>
    s
      .split(".")
      .map((part: any) => toCamelCase(part))
      .join(".");

  const recursivelyConvertNamesToCamelCase = (obj: Record<string, any>) => {
    for (const key in obj) {
      const val = obj[key];
      if (KEYS_TO_CONVERT.includes(key)) {
        obj[key] = Array.isArray(val)
          ? val.map(toCamelCasePath)
          : toCamelCasePath(val);
      } else if (typeof val === "object") {
        recursivelyConvertNamesToCamelCase(val);
      }
    }
  };

  const camelCasedIdl = structuredClone(idl);
  recursivelyConvertNamesToCamelCase(camelCasedIdl);
  return camelCasedIdl;
}

/** Conveniently handle all defined field kinds with proper type support. */
export function handleDefinedFields<U, N, T>(
  fields: IdlDefinedFields | undefined,
  unitCb: () => U,
  namedCb: (fields: IdlDefinedFieldsNamed) => N,
  tupleCb: (fields: IdlDefinedFieldsTuple) => T
) {
  // Unit
  if (!fields?.length) return unitCb();

  // Named
  if ((fields as IdlDefinedFieldsNamed)[0].name) {
    return namedCb(fields as IdlDefinedFieldsNamed);
  }

  // Tuple
  return tupleCb(fields as IdlDefinedFieldsTuple);
}
