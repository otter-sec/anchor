import { Connection } from "@solana/web3.js";
import { Idl, Program } from "../src";

// Jest 27 does not expose Node's structuredClone in its test environment.
if (typeof globalThis.structuredClone !== "function") {
  globalThis.structuredClone = (value) => JSON.parse(JSON.stringify(value));
}

describe("views", () => {
  const provider = { connection: new Connection("http://localhost:8899") };
  const idl: Idl = {
    address: "Test111111111111111111111111111111111111111",
    metadata: { name: "views", version: "0.0.0", spec: "0.1.0" },
    instructions: [
      {
        name: "nested_write",
        discriminator: [1, 2, 3, 4, 5, 6, 7, 8],
        accounts: [
          {
            name: "group",
            accounts: [{ name: "config" }, { name: "target", writable: true }],
          },
        ],
        args: [],
        returns: "u64",
      },
      {
        name: "flat_write",
        discriminator: [9, 9, 9, 9, 9, 9, 9, 9],
        accounts: [{ name: "target", writable: true }],
        args: [],
        returns: "u64",
      },
      {
        name: "nested_read",
        discriminator: [8, 8, 8, 8, 8, 8, 8, 8],
        accounts: [{ name: "group", accounts: [{ name: "target" }] }],
        args: [],
        returns: "u64",
      },
      {
        name: "flat_read",
        discriminator: [7, 7, 7, 7, 7, 7, 7, 7],
        accounts: [{ name: "target" }],
        args: [],
        returns: "u64",
      },
    ],
  };
  const program = new Program(idl, provider);

  it("exposes views only for instructions with no writable accounts", () => {
    expect(Object.keys(program.views ?? {}).sort()).toEqual([
      "flatRead",
      "nestedRead",
    ]);
  });

  it("rejects .view() when a writable account is nested in a group", async () => {
    await expect(program.methods.nestedWrite().view()).rejects.toThrow(
      "Method does not support views"
    );
  });

  const invoke = `Program ${idl.address} invoke [1]`;
  const success = `Program ${idl.address} success`;
  const returned = (value: number) => {
    const data = Buffer.alloc(8);
    data.writeUInt32LE(value);
    return `Program return: ${idl.address} ${data.toString("base64")}`;
  };

  function readWithLogs(logs: string[]) {
    const client = new Program(idl, {
      ...provider,
      simulate: async () => ({ logs }),
    });
    return client.methods
      .flatRead()
      .accountsStrict({ target: client.programId });
  }

  it("accepts a single return log without invocation markers", async () => {
    const value = await readWithLogs([returned(2)]).view();
    expect(value.toNumber()).toBe(2);
  });

  it("decodes the view between calls to the same program", async () => {
    const ix = await readWithLogs([]).instruction();
    const value = await readWithLogs([
      invoke,
      returned(1),
      success,
      invoke,
      returned(2),
      success,
      invoke,
      returned(3),
      success,
    ])
      .preInstructions([ix])
      .postInstructions([ix])
      .view();

    expect(value.toNumber()).toBe(2);
  });

  it("counts pre-instructions even when they have no return data", async () => {
    const ix = await readWithLogs([]).instruction();
    const value = await readWithLogs([
      invoke,
      success,
      invoke,
      returned(2),
      success,
    ])
      .preInstructions([ix])
      .view();

    expect(value.toNumber()).toBe(2);
  });

  it("ignores returns from a nested invocation of the same program", async () => {
    const value = await readWithLogs([
      invoke,
      `Program ${idl.address} invoke [2]`,
      returned(1),
      success,
      returned(2),
      success,
    ]).view();

    expect(value.toNumber()).toBe(2);
  });

  it("does not borrow a post-instruction's return when the view has none", async () => {
    const ix = await readWithLogs([]).instruction();
    await expect(
      readWithLogs([invoke, success, invoke, returned(3), success])
        .postInstructions([ix])
        .view()
    ).rejects.toThrow("View expected return log");
  });
});
