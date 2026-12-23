import { Buffer } from "buffer";
import BN from "bn.js";
import {
  BorshCoder,
  FORMAT_JSON,
  Idl,
  MetadataEncoding,
  decodeIdlAccountRaw,
  decodeMetadataData,
} from "../src";
import { asBuffer } from "../src/utils/bytes/buffer";

// Hermes (React Native) ignores `Symbol.species` for typed arrays. A
// polyfilled `Buffer` inherits `subarray` from `Uint8Array`, so there it
// returns a plain `Uint8Array` without `readUIntLE`, `equals`, etc.
// Node returns a `Buffer`, so emulate Hermes by patching the prototype.
const nativeSubarray = Buffer.prototype.subarray;

function hermesSubarray(this: Buffer, start?: number, end?: number) {
  return new Uint8Array(this.buffer, this.byteOffset, this.byteLength).subarray(
    start,
    end
  );
}

const idl: Idl = {
  address: "Test111111111111111111111111111111111111111",
  metadata: { name: "rn", version: "0.0.0", spec: "0.1.0" },
  instructions: [
    {
      name: "bump",
      discriminator: [9, 9, 9, 9, 9, 9, 9, 9],
      accounts: [],
      args: [{ name: "amount", type: "u64" }],
    },
  ],
  accounts: [{ name: "Counter", discriminator: [1, 2, 3, 4, 5, 6, 7, 8] }],
  events: [{ name: "Bumped", discriminator: [8, 7, 6, 5, 4, 3, 2, 1] }],
  types: [
    {
      name: "Counter",
      type: {
        kind: "struct",
        fields: [
          { name: "count", type: "u32" },
          { name: "label", type: "string" },
          { name: "data", type: "bytes" },
        ],
      },
    },
    {
      name: "Bumped",
      type: { kind: "struct", fields: [{ name: "count", type: "u32" }] },
    },
  ],
};

describe("React Native (Hermes) Buffer#subarray", () => {
  const coder = new BorshCoder(idl);
  const counter = { count: 42, label: "rn", data: Buffer.from([1, 2, 3]) };
  let encodedCounter: Buffer;

  beforeAll(async () => {
    encodedCounter = await coder.accounts.encode("Counter", counter);
    Buffer.prototype.subarray = hermesSubarray as typeof nativeSubarray;
  });

  afterAll(() => {
    // Jest shares `Buffer` across test files in the same worker.
    Buffer.prototype.subarray = nativeSubarray;
  });

  it("emulates Hermes", () => {
    expect(Buffer.isBuffer(Buffer.alloc(2).subarray(1))).toBe(false);
  });

  it("decodes an account", () => {
    const decoded = coder.accounts.decode("Counter", encodedCounter);
    expect(decoded.count).toBe(42);
    expect(decoded.label).toBe("rn");
    expect(Buffer.isBuffer(decoded.data)).toBe(true);
    expect(decoded.data.equals(counter.data)).toBe(true);
  });

  it("decodes an account without knowing its type", () => {
    expect(coder.accounts.decodeAny(encodedCounter).count).toBe(42);
  });

  it("still rejects an unknown account discriminator", () => {
    const unknown = Buffer.concat([Buffer.alloc(8), Buffer.alloc(4)]);
    expect(() => coder.accounts.decodeAny(unknown)).toThrow(
      "Account not found"
    );
  });

  it("decodes an instruction", () => {
    const ix = coder.instruction.encode("bump", { amount: new BN(5) });
    const decoded = coder.instruction.decode(ix);
    expect(decoded?.name).toBe("bump");
    expect((decoded?.data as { amount: BN }).amount.toNumber()).toBe(5);
  });

  it("decodes an event", () => {
    const log = Buffer.from([8, 7, 6, 5, 4, 3, 2, 1, 7, 0, 0, 0]);
    const decoded = coder.events.decode(log.toString("base64"));
    expect(decoded?.name).toBe("Bumped");
    expect(decoded?.data.count).toBe(7);
  });

  it("returns raw IDL account data as a Buffer", () => {
    // Metadata account header, then the data length and padding.
    const payload = Buffer.from([0xde, 0xad, 0xbe, 0xef]);
    const account = Buffer.alloc(96 + payload.length);
    account.writeUInt8(2, 0); // metadata account discriminator
    account.write("idl", 67); // seed
    account.writeUInt8(MetadataEncoding.None, 83);
    account.writeUInt8(FORMAT_JSON, 85);
    account.writeUInt32LE(payload.length, 87);
    account.set(payload, 96);

    const { data } = decodeIdlAccountRaw(account);
    expect(Buffer.isBuffer(data)).toBe(true);
    expect(decodeMetadataData(data, MetadataEncoding.None)).toBe("deadbeef");
    expect(decodeMetadataData(data, MetadataEncoding.Base64)).toBe("3q2+7w==");
  });
});

describe("asBuffer", () => {
  it("returns a Buffer unchanged", () => {
    const buf = Buffer.from([1, 2, 3]);
    expect(asBuffer(buf)).toBe(buf);
  });

  it("wraps a Uint8Array view without copying", () => {
    const backing = new Uint8Array([0, 1, 2, 3, 4]);
    const view = backing.subarray(1, 4);
    const buf = asBuffer(view);
    expect(Buffer.isBuffer(buf)).toBe(true);
    expect([...buf]).toEqual([1, 2, 3]);
    backing[2] = 9;
    expect(buf[1]).toBe(9);
  });
});
