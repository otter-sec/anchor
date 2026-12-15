import * as borsh from "@anchor-lang/borsh";
import BN from "bn.js";
import { BorshCoder, Idl } from "../src";
import { IdlCoder } from "../src/coder/borsh/idl";

// An empty struct (`pub struct Empty;` or `pub struct Empty {}`) is 0 bytes
// in Borsh. When it is the last field of another struct, the bytes before it
// must still be encoded.
const idl: Idl = {
  address: "Test111111111111111111111111111111111111111",
  metadata: { name: "empty_struct", version: "0.0.0", spec: "0.1.0" },
  instructions: [
    {
      name: "withEmptyArgs",
      discriminator: [1, 2, 3, 4, 5, 6, 7, 8],
      accounts: [],
      args: [
        { name: "amount", type: "u64" },
        { name: "opts", type: { defined: { name: "Empty" } } },
      ],
    },
  ],
  accounts: [{ name: "Holder", discriminator: [8, 7, 6, 5, 4, 3, 2, 1] }],
  types: [
    { name: "Empty", type: { kind: "struct" } },
    {
      name: "Holder",
      type: {
        kind: "struct",
        fields: [
          { name: "count", type: "u32" },
          { name: "flag", type: "bool" },
          { name: "marker", type: { defined: { name: "Empty" } } },
        ],
      },
    },
    {
      name: "Tuple",
      type: { kind: "struct", fields: ["u16", { defined: { name: "Empty" } }] },
    },
    {
      name: "Outer",
      type: {
        kind: "struct",
        fields: [
          { name: "inner", type: { defined: { name: "Holder" } } },
          { name: "tail", type: "u8" },
        ],
      },
    },
  ],
};

describe("Empty struct as the last field", () => {
  const coder = new BorshCoder(idl);

  it("keeps the instruction args before it", () => {
    const ix = coder.instruction.encode("withEmptyArgs", {
      amount: new BN(5),
      opts: {},
    });
    // 8 discriminator bytes + 8 bytes for `amount`.
    expect(ix.length).toBe(16);
    const decoded = coder.instruction.decode(ix);
    expect(decoded?.name).toBe("withEmptyArgs");
    const data = decoded?.data as { amount: BN; opts: object };
    expect(data.amount.toNumber()).toBe(5);
    expect(data.opts).toEqual({});
  });

  it("round-trips an account", async () => {
    const holder = { count: 42, flag: true, marker: {} };
    const encoded = await coder.accounts.encode("Holder", holder);
    expect(encoded.length).toBe(8 + 4 + 1);
    expect(coder.accounts.decode("Holder", encoded)).toEqual(holder);
    expect(coder.accounts.size("Holder")).toBe(encoded.length);
  });

  it("round-trips a tuple struct", () => {
    const encoded = coder.types.encode("Tuple", { 0: 7, 1: {} });
    expect([...encoded]).toEqual([7, 0]);
    expect(coder.types.decode("Tuple", encoded)).toEqual({ 0: 7, 1: {} });
  });

  it("round-trips a struct nested in another struct", () => {
    const outer = { inner: { count: 1, flag: false, marker: {} }, tail: 9 };
    const encoded = coder.types.encode("Outer", outer);
    expect(encoded.length).toBe(4 + 1 + 1);
    expect(coder.types.decode("Outer", encoded)).toEqual(outer);
    expect(IdlCoder.typeSize({ defined: { name: "Outer" } }, idl)).toBe(
      encoded.length
    );
  });

  it("encodes an empty struct on its own to 0 bytes", () => {
    expect(coder.types.encode("Empty", {}).length).toBe(0);
  });

  it("reports 0 bytes written for an empty struct at any offset", () => {
    const empty = borsh.struct([]);
    expect(empty.encode({}, Buffer.alloc(8), 0)).toBe(0);
    expect(empty.encode({}, Buffer.alloc(8), 5)).toBe(0);
  });
});
