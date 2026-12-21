import {
  Keypair,
  PublicKey,
  SystemProgram,
  TransactionInstruction,
} from "@solana/web3.js";
import * as v2 from "../src/utils/v2";
import { associatedAddressPQ } from "../src/utils/token";

const concat = (...parts: Uint8Array[]) =>
  Uint8Array.from(Buffer.concat(parts));

describe("SIMD-0759 TxV2 serialization and adversarial checks", () => {
  const recentBlockhash = new Uint8Array(32).fill(7);

  it("uses Anchor's v1 resource-limit defaults", () => {
    const message = v2.compileMessageV2({
      payerKey: PublicKey.default,
      recentBlockhash,
      instructions: [],
    });

    expect(message.transactionConfig?.computeUnitLimit).toBe(200_000);
    expect(message.transactionConfig?.loadedAccountsDataSizeLimit).toBe(
      64 * 1024 * 1024
    );
  });

  it("serializes the hand-constructed message-first 0x82 fixture", () => {
    const payer = Keypair.generate().publicKey;
    const signer = Keypair.generate().publicKey;
    const writable = Keypair.generate().publicKey;
    const readonly = Keypair.generate().publicKey;
    const secondProgram = Keypair.generate().publicKey;
    const instructionOne = new TransactionInstruction({
      programId: SystemProgram.programId,
      keys: [
        { pubkey: payer, isSigner: true, isWritable: true },
        { pubkey: writable, isSigner: false, isWritable: true },
        { pubkey: readonly, isSigner: false, isWritable: false },
      ],
      data: Buffer.from([0xaa, 0xbb]),
    });
    const instructionTwo = new TransactionInstruction({
      programId: secondProgram,
      keys: [
        { pubkey: signer, isSigner: true, isWritable: true },
        { pubkey: writable, isSigner: false, isWritable: true },
      ],
      data: Buffer.from([0xcc]),
    });
    const priorityFeeLamports = BigInt("4294967297");
    const message = v2.compileMessageV2({
      payerKey: payer,
      recentBlockhash,
      instructions: [instructionOne, instructionTwo],
      transactionConfig: {
        priorityFeeLamports,
        computeUnitLimit: 300_000,
        loadedAccountsDataSizeLimit: 65_536,
        heapSize: 32_768,
      },
    });
    const edSignature = new Uint8Array(v2.ED25519_SIG_BYTES).fill(0x11);
    const mlPublicKey = new Uint8Array(v2.ML_DSA_44_PUBKEY_BYTES).fill(0x22);
    const mlSignature = new Uint8Array(v2.ML_DSA_44_SIG_BYTES).fill(0x33);
    const signatures: v2.TypedSignature[] = [
      { scheme: v2.SCHEME_ED25519, signature: edSignature },
      {
        scheme: v2.SCHEME_ML_DSA_44,
        bump: 254,
        publicKey: mlPublicKey,
        signature: mlSignature,
      },
    ];
    const messageFixture = concat(
      Uint8Array.from([0x82, 2, 0, 3]),
      Uint8Array.of(0x1f, 0, 0, 0),
      recentBlockhash,
      Uint8Array.from([2, 6]),
      payer.toBytes(),
      signer.toBytes(),
      writable.toBytes(),
      SystemProgram.programId.toBytes(),
      readonly.toBytes(),
      secondProgram.toBytes(),
      // Priority fee, compute units, loaded data and heap size, little-endian.
      Uint8Array.of(1, 0, 0, 0, 1, 0, 0, 0),
      Uint8Array.of(0xe0, 0x93, 4, 0, 0, 0, 1, 0, 0, 0x80, 0, 0),
      // Both instruction headers precede the instruction payloads.
      Uint8Array.of(3, 3, 2, 0, 5, 2, 1, 0),
      Uint8Array.of(0, 2, 4, 0xaa, 0xbb, 1, 2, 0xcc)
    );
    const expectedWire = concat(
      messageFixture,
      Uint8Array.of(0),
      edSignature,
      Uint8Array.of(1, 254),
      mlPublicKey,
      mlSignature
    );

    const wire = v2.serializeTransactionV2({
      version: 2,
      signatures,
      message,
    });

    expect(wire).toEqual(expectedWire);
    expect(wire[0]).toBe(0x82);
    expect(wire.length).toBeLessThanOrEqual(4096);
    const decoded = v2.deserializeTransactionV2(wire);
    expect(decoded.messageBytes).toEqual(messageFixture);
    expect(decoded.signatures).toEqual(signatures);
    expect(() => v2.deserializeTransactionV2(wire.slice(0, -1))).toThrow(
      /Truncated ML-DSA-44/
    );
  });

  it("accepts exactly 4096 bytes and rejects an extra byte", () => {
    const message = v2.compileMessageV2({
      payerKey: Keypair.generate().publicKey,
      recentBlockhash,
      instructions: [
        new TransactionInstruction({
          programId: SystemProgram.programId,
          keys: [],
          data: Buffer.alloc(0),
        }),
      ],
    });
    const signature: v2.TypedSignature = {
      scheme: v2.SCHEME_ED25519,
      signature: new Uint8Array(v2.ED25519_SIG_BYTES),
    };
    const encode = (size: number) =>
      v2.serializeTransactionV2({
        version: 2,
        signatures: [signature],
        message: {
          ...message,
          instructions: [
            { ...message.instructions[0], data: new Uint8Array(size) },
          ],
        },
      });
    // 42 fixed bytes, two keys, two limits, one header and one signature.
    const wire = encode(3913);
    expect(wire.length).toBe(4096);
    expect(v2.deserializeTransactionV2(wire).signatures).toEqual([signature]);
    expect(() => encode(3914)).toThrow(/4096/);
  });

  it("rejects truncated typed signatures and trailing data", () => {
    const message = v2.compileMessageV2({
      payerKey: PublicKey.default,
      recentBlockhash,
      instructions: [],
    });
    const signature: v2.TypedSignature = {
      scheme: v2.SCHEME_ED25519,
      signature: new Uint8Array(v2.ED25519_SIG_BYTES).fill(0x44),
    };
    const wire = v2.serializeTransactionV2({
      version: 2,
      signatures: [signature],
      message,
    });

    expect(() => v2.deserializeTransactionV2(wire.slice(0, -1))).toThrow();
    expect(() =>
      v2.deserializeTransactionV2(concat(wire, Uint8Array.from([0xff])))
    ).toThrow();
  });

  it("rejects an unknown scheme and a corrupted version prefix", () => {
    const message = v2.compileMessageV2({
      payerKey: PublicKey.default,
      recentBlockhash,
      instructions: [],
    });
    const signature: v2.TypedSignature = {
      scheme: v2.SCHEME_ED25519,
      signature: new Uint8Array(v2.ED25519_SIG_BYTES).fill(0x55),
    };
    const wire = v2.serializeTransactionV2({
      version: 2,
      signatures: [signature],
      message,
    });
    const unknownScheme = wire.slice();
    unknownScheme[wire.length - v2.ED25519_TYPED_SIG_WIRE_BYTES] = 0x7f;
    const badPrefix = wire.slice();
    badPrefix[0] = 0x81;
    for (const mask of [0x01, 0x02, 0x20]) {
      const badConfigMask = wire.slice();
      badConfigMask[4] = mask;
      expect(() => v2.deserializeTransactionV2(badConfigMask)).toThrow(
        /configuration mask/
      );
    }

    expect(() => v2.deserializeTransactionV2(unknownScheme)).toThrow();
    expect(() => v2.deserializeTransactionV2(badPrefix)).toThrow();
  });

  it("rejects invalid limits before signing", () => {
    const message = v2.compileMessageV2({
      payerKey: PublicKey.default,
      recentBlockhash,
      instructions: [],
    });
    for (const transactionConfig of [
      { heapSize: 32769 },
      { computeUnitLimit: 2 ** 32 },
      { priorityFeeLamports: BigInt(-1) },
      { loadedAccountsDataSizeLimit: 1.5 },
    ]) {
      expect(() =>
        v2.serializeMessageV2({ ...message, transactionConfig })
      ).toThrow(/configuration/);
    }
  });

  it("rejects a signature count mismatch during serialization", () => {
    const message = v2.compileMessageV2({
      payerKey: PublicKey.default,
      recentBlockhash,
      instructions: [],
    });

    expect(() =>
      v2.serializeTransactionV2({ version: 2, signatures: [], message })
    ).toThrow();
  });

  it("derives ATA for off-curve ML-DSA-44 System Program PDA owners", () => {
    const [offCurveOwner] = PublicKey.findProgramAddressSync(
      [Buffer.from("typed-signer"), Buffer.from([0x01]), Buffer.alloc(32, 3)],
      SystemProgram.programId
    );
    expect(PublicKey.isOnCurve(offCurveOwner.toBytes())).toBe(false);
    const mint = Keypair.generate().publicKey;
    const ata = associatedAddressPQ({ mint, owner: offCurveOwner });
    expect(ata).toBeInstanceOf(PublicKey);
  });
});
