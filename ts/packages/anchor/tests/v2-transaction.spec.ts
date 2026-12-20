import { Keypair, PublicKey, SystemProgram } from "@solana/web3.js";
import * as v2 from "../src/utils/v2";
import { associatedAddressPQ } from "../src/utils/token";

describe("SIMD-0759 TxV2 serialization and adversarial checks", () => {
  const recentBlockhash = new Uint8Array(32).fill(7);

  it("round-trips a mixed ML-DSA-44 and Ed25519 TransactionV2", () => {
    const pqOwner = PublicKey.findProgramAddressSync(
      [Buffer.from("typed-signer"), Buffer.from([0x01]), Buffer.alloc(32, 9)],
      SystemProgram.programId
    )[0];
    const edSigner = Keypair.generate().publicKey;
    const ix = SystemProgram.transfer({
      fromPubkey: pqOwner,
      toPubkey: edSigner,
      lamports: 1000,
    });
    const message = v2.compileMessageV2({
      payerKey: pqOwner,
      recentBlockhash,
      instructions: [ix],
    });
    const sig: v2.TypedSignature = {
      scheme: v2.SCHEME_ML_DSA_44,
      bump: 254,
      publicKey: new Uint8Array(v2.ML_DSA_44_PUBKEY_BYTES).fill(0xaa),
      signature: new Uint8Array(v2.ML_DSA_44_SIG_BYTES).fill(0xbb),
    };
    const wire = v2.serializeTransactionV2({
      version: 2,
      signatures: [sig],
      message,
    });
    const decoded = v2.deserializeTransactionV2(wire);
    expect(decoded.signatures).toHaveLength(1);
    expect(decoded.signatures[0].scheme).toBe(v2.SCHEME_ML_DSA_44);
    expect(decoded.messageBytes[0]).toBe(v2.TX_V2_VERSION_PREFIX);
  });

  it("rejects truncated ML-DSA-44 typed signatures", () => {
    const truncated = new Uint8Array([1, v2.SCHEME_ML_DSA_44, 255, 1, 2, 3]);
    expect(() => v2.deserializeTransactionV2(truncated)).toThrow(
      /Truncated ML-DSA-44/
    );
  });

  it("rejects unknown signature scheme discriminants", () => {
    const badScheme = new Uint8Array([1, 0x7f, 0, 0, 0]);
    expect(() => v2.deserializeTransactionV2(badScheme)).toThrow(
      /Unknown typed signature scheme/
    );
  });

  it("rejects corrupted TxV2 version prefix", () => {
    const badPrefix = new Uint8Array(1 + v2.ED25519_TYPED_SIG_WIRE_BYTES + 4);
    badPrefix[0] = 1;
    badPrefix[1] = v2.SCHEME_ED25519;
    badPrefix[1 + v2.ED25519_TYPED_SIG_WIRE_BYTES] = 0x80;
    expect(() => v2.deserializeTransactionV2(badPrefix)).toThrow(
      /Invalid TxV2 version prefix/
    );
  });

  it("rejects signature count mismatch during serialization", () => {
    const payer = Keypair.generate().publicKey;
    const message = v2.compileMessageV2({
      payerKey: payer,
      recentBlockhash,
      instructions: [],
    });
    expect(() =>
      v2.serializeTransactionV2({ version: 2, signatures: [], message })
    ).toThrow(/Expected 1 signatures, got 0/);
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
