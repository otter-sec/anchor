import { address, getBase58Decoder } from "@solana/kit";
import { EventParser } from "../src/program/event";
import { BorshCoder, Idl } from "../src";

describe("Events", () => {
  it("Parses multiple instructions", () => {
    const logs = [
      "Program 11111111111111111111111111111111 invoke [1]",
      "Program 11111111111111111111111111111111 success",
      "Program J2XMGdW2qQLx7rAdwWtSZpTXDgAQ988BLP9QTgUZvm54 invoke [1]",
      "Program J2XMGdW2qQLx7rAdwWtSZpTXDgAQ988BLP9QTgUZvm54 consumed 17867 of 200000 compute units",
      "Program J2XMGdW2qQLx7rAdwWtSZpTXDgAQ988BLP9QTgUZvm54 success",
    ];
    const idl: Idl = {
      address: "Test111111111111111111111111111111111111111",
      metadata: {
        name: "basic_0",
        version: "0.0.0",
        spec: "0.1.0",
      },
      instructions: [
        {
          name: "initialize",
          accounts: [],
          args: [],
          discriminator: [],
        },
      ],
    };
    const coder = new BorshCoder(idl);
    const programId = address("11111111111111111111111111111111");
    const eventParser = new EventParser(programId, coder);

    if (Array.from(eventParser.parseLogs(logs)).length > 0) {
      throw new Error("Should never find logs");
    }
  });
  it("Upgrade event check", () => {
    const logs = [
      "Upgraded program J2XMGdW2qQLx7rAdwWtSZpTXDgAQ988BLP9QTgUZvm54",
      "Program 11111111111111111111111111111111 invoke [1]",
      "Program 11111111111111111111111111111111 success",
      "Program J2XMGdW2qQLx7rAdwWtSZpTXDgAQ988BLP9QTgUZvm54 invoke [1]",
      "Program J2XMGdW2qQLx7rAdwWtSZpTXDgAQ988BLP9QTgUZvm54 consumed 17867 of 200000 compute units",
      "Program J2XMGdW2qQLx7rAdwWtSZpTXDgAQ988BLP9QTgUZvm54 success",
    ];
    const idl: Idl = {
      address: "Test111111111111111111111111111111111111111",
      metadata: {
        name: "basic_0",
        version: "0.0.0",
        spec: "0.1.0",
      },
      instructions: [
        {
          name: "initialize",
          accounts: [],
          args: [],
          discriminator: [],
        },
      ],
    };
    const coder = new BorshCoder(idl);
    const programId = address("11111111111111111111111111111111");
    const eventParser = new EventParser(programId, coder);

    if (Array.from(eventParser.parseLogs(logs)).length > 0) {
      throw new Error("Should never find logs");
    }
  });
  it("Find event with different start log.", (done) => {
    const logs = [
      "Upgraded program J2XMGdW2qQLx7rAdwWtSZpTXDgAQ988BLP9QTgUZvm54",
      "Program J2XMGdW2qQLx7rAdwWtSZpTXDgAQ988BLP9QTgUZvm54 invoke [1]",
      "Program log: Instruction: BuyNft",
      "Program 11111111111111111111111111111111 invoke [2]",
      "Program log: UhUxVlc2hGeTBjNPCGmmZjvNSuBOYpfpRPJLfJmTLZueJAmbgEtIMGl9lLKKH6YKy1AQd8lrsdJPPc7joZ6kCkEKlNLKhbUv",
      "Program 11111111111111111111111111111111 success",
      "Program 11111111111111111111111111111111 invoke [2]",
      "Program 11111111111111111111111111111111 success",
      "Program 11111111111111111111111111111111 invoke [2]",
      "Program 11111111111111111111111111111111 success",
      "Program TokenkegQfeZyiNwAJbNbGKPFXCWuBvf9Ss623VQ5DA invoke [2]",
      "Program log: Instruction: Transfer",
      "Program TokenkegQfeZyiNwAJbNbGKPFXCWuBvf9Ss623VQ5DA consumed 2549 of 141128 compute units",
      "Program TokenkegQfeZyiNwAJbNbGKPFXCWuBvf9Ss623VQ5DA success",
      "Program TokenkegQfeZyiNwAJbNbGKPFXCWuBvf9Ss623VQ5DA invoke [2]",
      "Program log: Instruction: CloseAccount",
      "Program TokenkegQfeZyiNwAJbNbGKPFXCWuBvf9Ss623VQ5DA consumed 1745 of 135127 compute units",
      "Program TokenkegQfeZyiNwAJbNbGKPFXCWuBvf9Ss623VQ5DA success",
      "Program log: UhUxVlc2hGeTBjNPCGmmZjvNSuBOYpfpRPJLfJmTLZueJAmbgEtIMGl9lLKKH6YKy1AQd8lrsdJPPc7joZ6kCkEKlNLKhbUv",
      "Program J2XMGdW2qQLx7rAdwWtSZpTXDgAQ988BLP9QTgUZvm54 consumed 73106 of 200000 compute units",
      "Program J2XMGdW2qQLx7rAdwWtSZpTXDgAQ988BLP9QTgUZvm54 success",
    ];

    const idl: Idl = {
      address: "Test111111111111111111111111111111111111111",
      metadata: {
        name: "basic_1",
        version: "0.0.0",
        spec: "0.1.0",
      },
      instructions: [
        {
          name: "initialize",
          accounts: [],
          args: [],
          discriminator: [],
        },
      ],
      events: [
        {
          name: "NftSold",
          discriminator: [82, 21, 49, 86, 87, 54, 132, 103],
        },
      ],
      types: [
        {
          name: "NftSold",
          type: {
            kind: "struct",
            fields: [
              {
                name: "nftMintAddress",
                type: "pubkey",
              },
              {
                name: "accountAddress",
                type: "pubkey",
              },
            ],
          },
        },
      ],
    };

    const coder = new BorshCoder(idl);
    const programId = address("J2XMGdW2qQLx7rAdwWtSZpTXDgAQ988BLP9QTgUZvm54");

    const eventParser = new EventParser(programId, coder);

    const gen = eventParser.parseLogs(logs);
    for (const event of gen) {
      expect(event.name).toEqual("NftSold");
      done();
    }
  });
  it("Find event from logs", (done) => {
    const logs = [
      "Program J2XMGdW2qQLx7rAdwWtSZpTXDgAQ988BLP9QTgUZvm54 invoke [1]",
      "Program log: Instruction: CancelListing",
      "Program log: TRANSFERRED SOME TOKENS",
      "Program TokenkegQfeZyiNwAJbNbGKPFXCWuBvf9Ss623VQ5DA invoke [2]",
      "Program log: Instruction: Transfer",
      "Program TokenkegQfeZyiNwAJbNbGKPFXCWuBvf9Ss623VQ5DA consumed 2549 of 182795 compute units",
      "Program TokenkegQfeZyiNwAJbNbGKPFXCWuBvf9Ss623VQ5DA success",
      "Program log: TRANSFERRED SOME TOKENS",
      "Program TokenkegQfeZyiNwAJbNbGKPFXCWuBvf9Ss623VQ5DA invoke [2]",
      "Program log: Instruction: CloseAccount",
      "Program TokenkegQfeZyiNwAJbNbGKPFXCWuBvf9Ss623VQ5DA consumed 1745 of 176782 compute units",
      "Program TokenkegQfeZyiNwAJbNbGKPFXCWuBvf9Ss623VQ5DA success",
      "Program log: Vtv9xLjCsE60Ati9kl3VVU/5y8DMMeC4LaGdMLkX8WU+G59Wsi3wfky8rnO9otGb56CTRerWx3hB5M/SlRYBdht0fi+crAgFYsJcx2CHszpSWRkXNxYQ6DxQ/JqIvKnLC/8Mln7310A=",
      "Program J2XMGdW2qQLx7rAdwWtSZpTXDgAQ988BLP9QTgUZvm54 consumed 31435 of 200000 compute units",
      "Program J2XMGdW2qQLx7rAdwWtSZpTXDgAQ988BLP9QTgUZvm54 success",
    ];

    const idl: Idl = {
      address: "Test111111111111111111111111111111111111111",
      metadata: {
        name: "basic_2",
        version: "0.0.0",
        spec: "0.1.0",
      },
      instructions: [
        {
          name: "cancelListing",
          discriminator: [],
          accounts: [
            {
              name: "globalState",
              writable: true,
            },
            {
              name: "nftHolderAccount",
              writable: true,
            },
            {
              name: "listingAccount",
              writable: true,
            },
            {
              name: "nftAssociatedAccount",
              writable: true,
            },
            {
              name: "signer",
              writable: true,
              signer: true,
            },
            {
              name: "tokenProgram",
            },
          ],
          args: [],
        },
      ],
      events: [
        {
          name: "ListingClosed",
          discriminator: [86, 219, 253, 196, 184, 194, 176, 78],
        },
      ],
      types: [
        {
          name: "ListingClosed",
          type: {
            kind: "struct",
            fields: [
              {
                name: "initializer",
                type: "pubkey",
              },
              {
                name: "nftMintAddress",
                type: "pubkey",
              },
              {
                name: "accountAddress",
                type: "pubkey",
              },
            ],
          },
        },
      ],
    };

    const coder = new BorshCoder(idl);
    const programId = address("J2XMGdW2qQLx7rAdwWtSZpTXDgAQ988BLP9QTgUZvm54");
    const eventParser = new EventParser(programId, coder);

    const gen = eventParser.parseLogs(logs);
    for (const event of gen) {
      expect(event.name).toEqual("ListingClosed");
      done();
    }
  });
  it("Listen to different program and send other program logs with same name", () => {
    const logs = [
      "Program 5VcVB7jEjdWJBkriXxayCrUUkwfhrPK3rXtnkxxUvMFP invoke [1]",
      "Program log: Instruction: CancelListing",
      "Program log: TRANSFERRED SOME TOKENS",
      "Program TokenkegQfeZyiNwAJbNbGKPFXCWuBvf9Ss623VQ5DA invoke [2]",
      "Program log: Instruction: Transfer",
      "Program TokenkegQfeZyiNwAJbNbGKPFXCWuBvf9Ss623VQ5DA consumed 2549 of 182795 compute units",
      "Program TokenkegQfeZyiNwAJbNbGKPFXCWuBvf9Ss623VQ5DA success",
      "Program log: TRANSFERRED SOME TOKENS",
      "Program TokenkegQfeZyiNwAJbNbGKPFXCWuBvf9Ss623VQ5DA invoke [2]",
      "Program log: Instruction: CloseAccount",
      "Program TokenkegQfeZyiNwAJbNbGKPFXCWuBvf9Ss623VQ5DA consumed 1745 of 176782 compute units",
      "Program TokenkegQfeZyiNwAJbNbGKPFXCWuBvf9Ss623VQ5DA success",
      "Program log: Vtv9xLjCsE60Ati9kl3VVU/5y8DMMeC4LaGdMLkX8WU+G59Wsi3wfky8rnO9otGb56CTRerWx3hB5M/SlRYBdht0fi+crAgFYsJcx2CHszpSWRkXNxYQ6DxQ/JqIvKnLC/8Mln7310A=",
      "Program 5VcVB7jEjdWJBkriXxayCrUUkwfhrPK3rXtnkxxUvMFP consumed 31435 of 200000 compute units",
      "Program 5VcVB7jEjdWJBkriXxayCrUUkwfhrPK3rXtnkxxUvMFP success",
    ];

    const idl: Idl = {
      address: "Test111111111111111111111111111111111111111",
      metadata: {
        name: "basic_2",
        version: "0.0.0",
        spec: "0.1.0",
      },
      instructions: [],
      events: [
        {
          name: "ListingClosed",
          discriminator: [],
        },
      ],
      types: [
        {
          name: "ListingClosed",
          type: {
            kind: "struct",
            fields: [
              {
                name: "initializer",
                type: "pubkey",
              },
              {
                name: "nftMintAddress",
                type: "pubkey",
              },
              {
                name: "accountAddress",
                type: "pubkey",
              },
            ],
          },
        },
      ],
    };

    const coder = new BorshCoder(idl);
    const programId = address("J2XMGdW2qQLx7rAdwWtSZpTXDgAQ988BLP9QTgUZvm54");
    const eventParser = new EventParser(programId, coder);

    if (Array.from(eventParser.parseLogs(logs)).length > 0) {
      throw new Error("Should never find logs");
    }
  });
  it("Handles malicious log injection attempts", () => {
    const logs = [
      "Program fake111111111111111111111111111111111111112 invoke [1]",
      "Program log: i logged success",
      "Program log: i logged success",
      "Program fake111111111111111111111111111111111111112 consumed 1411 of 200000 compute units",
      "Program fake111111111111111111111111111111111111112 success",
    ];

    const idl: Idl = {
      address: "Test111111111111111111111111111111111111111",
      metadata: {
        name: "basic_0",
        version: "0.0.0",
        spec: "0.1.0",
      },
      instructions: [
        {
          name: "initialize",
          accounts: [],
          args: [],
          discriminator: [],
        },
      ],
    };
    const coder = new BorshCoder(idl);
    const programId = address("11111111111111111111111111111111");
    const eventParser = new EventParser(programId, coder);

    // Should not find any events due to strict log parsing
    if (Array.from(eventParser.parseLogs(logs)).length > 0) {
      throw new Error(
        "Should never find logs with malicious injection attempts"
      );
    }
  });

  describe("CPI events", () => {
    const programId = address("Ay3d5coWHZojbJ1g4aB9ZxGLJt5oqWgjTg6LUpbHZTh3");
    const otherProgram = address("11111111111111111111111111111111");
    const payer = address("HAxcKNJ7KeiLpbXHbnHti3kjJC2myaamcztMD4wLyNAZ");
    const eventAuthority = address(
      "DbfkZXUzsqX42sdoBLqzaadYukt89JCysGWbu1xvHxqi"
    );
    const idl: Idl = {
      address: programId,
      metadata: { name: "probe", version: "0.1.0", spec: "0.1.0" },
      instructions: [],
      events: [
        { name: "Ping", discriminator: [175, 18, 107, 149, 11, 116, 28, 68] },
      ],
      types: [
        {
          name: "Ping",
          type: {
            kind: "struct",
            fields: [
              { name: "n", type: "u64" },
              { name: "via_cpi", type: "bool" },
            ],
          },
        },
      ],
    };
    const parser = new EventParser(programId, new BorshCoder(idl));
    const tag = [0xe4, 0x45, 0xa5, 0x2e, 0x51, 0xcb, 0x9a, 0x1d];
    const ping = [175, 18, 107, 149, 11, 116, 28, 68];
    const base58 = (bytes: number[]) =>
      getBase58Decoder().decode(new Uint8Array(bytes));
    // `emit_cpi!(Ping { n: 7, via_cpi: true })` as recorded by a validator.
    const pingData = "2arQmzy5TZKpHmaKTk4RCEMSKqt8xMwnKL4";
    const expected = [{ name: "Ping", data: { n: 7n, via_cpi: true } }];

    it("Parses a getTransaction result in json encoding", () => {
      const tx = {
        transaction: {
          message: { accountKeys: [payer, programId, eventAuthority] },
        },
        meta: {
          innerInstructions: [
            {
              index: 0,
              instructions: [
                {
                  accounts: [2],
                  data: pingData,
                  programIdIndex: 1,
                  stackHeight: 2,
                },
              ],
            },
          ],
          loadedAddresses: { readonly: [], writable: [] },
        },
      };
      expect([...parser.parseCpiEvents(tx)]).toEqual(expected);
    });

    it("Parses a getTransaction result in jsonParsed encoding", () => {
      const tx = {
        transaction: {
          message: {
            accountKeys: [payer, programId, eventAuthority].map((pubkey) => ({
              pubkey,
            })),
          },
        },
        meta: {
          innerInstructions: [
            {
              index: 0,
              instructions: [
                {
                  accounts: [eventAuthority],
                  data: pingData,
                  programId,
                  stackHeight: 2,
                },
              ],
            },
          ],
        },
      };
      expect([...parser.parseCpiEvents(tx)]).toEqual(expected);
    });

    it("Parses a simulateTransaction result", () => {
      const value = {
        err: null,
        innerInstructions: [
          {
            index: 0,
            instructions: [
              {
                accounts: [eventAuthority],
                data: pingData,
                programId,
                stackHeight: 2,
              },
            ],
          },
        ],
      };
      expect([...parser.parseCpiEvents(value)]).toEqual(expected);
    });

    it("Resolves program ids loaded from lookup tables", () => {
      const tx = {
        transaction: { message: { accountKeys: [payer] } },
        meta: {
          innerInstructions: [
            {
              index: 0,
              instructions: [{ programIdIndex: 2, data: pingData }],
            },
          ],
          loadedAddresses: {
            writable: [eventAuthority],
            readonly: [programId],
          },
        },
      };
      expect([...parser.parseCpiEvents(tx)]).toEqual(expected);
    });

    it("Yields events in instruction order and skips other instructions", () => {
      const event = (n: number, viaCpi: boolean) =>
        base58([...tag, ...ping, n, 0, 0, 0, 0, 0, 0, 0, viaCpi ? 1 : 0]);
      const value = {
        innerInstructions: [
          {
            index: 0,
            instructions: [
              { programId, data: event(1, true) },
              // Another program's instruction with the same bytes.
              { programId: otherProgram, data: event(2, true) },
              // This program, but not an event.
              { programId, data: base58([1, 2, 3, 4, 5, 6, 7, 8, 9]) },
              { programId, data: base58([...tag.slice(0, 4)]) },
              // A parsed instruction carries no data.
              { programId, parsed: {}, program: "probe" },
            ],
          },
          { index: 1, instructions: [{ programId, data: event(3, false) }] },
        ],
      };
      expect([...parser.parseCpiEvents(value)]).toEqual([
        { name: "Ping", data: { n: 1n, via_cpi: true } },
        { name: "Ping", data: { n: 3n, via_cpi: false } },
      ]);
    });

    it("Yields nothing without inner instructions", () => {
      expect([...parser.parseCpiEvents({ innerInstructions: null })]).toEqual(
        []
      );
      expect([
        ...parser.parseCpiEvents({
          transaction: { message: { accountKeys: [] } },
          meta: null,
        }),
      ]).toEqual([]);
    });

    it("Skips unknown events unless errorOnDecodeFailure is set", () => {
      const value = {
        innerInstructions: [
          {
            index: 0,
            instructions: [{ programId, data: base58([...tag, 1, 2, 3]) }],
          },
        ],
      };
      expect([...parser.parseCpiEvents(value)]).toEqual([]);
      expect(() => [...parser.parseCpiEvents(value, true)]).toThrow(
        "Unable to decode CPI event"
      );
    });
  });
});
