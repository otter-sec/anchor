// Loads the ESM build (dist/esm) in native Node ESM and exercises the code
// paths that used to rely on CommonJS. Run after `yarn build:node`.
import assert from "node:assert/strict";
import { mkdtempSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { Keypair } from "@solana/web3.js";

const anchor = await import("../../dist/esm/index.js");

// Re-exports and the borsh coder.
const value = new anchor.BN(42);
assert.equal(value.toNumber(), 42);
const coder = new anchor.BorshCoder({
  address: "Test111111111111111111111111111111111111111",
  metadata: { name: "esm", version: "0.0.0", spec: "0.1.0" },
  instructions: [],
  types: [
    {
      name: "S",
      type: { kind: "struct", fields: [{ name: "a", type: "u64" }] },
    },
  ],
});
const encoded = coder.types.encode("S", { a: value });
assert.equal(coder.types.decode("S", encoded).a.toNumber(), 42);

// utf8 used `require("util")` outside the browser.
const { utf8 } = anchor.utils.bytes;
assert.equal(utf8.decode(utf8.encode("héllo")), "héllo");

// AnchorProvider.local() loaded NodeWallet and read the keypair file with
// `require`.
const payer = Keypair.generate();
const walletPath = join(mkdtempSync(join(tmpdir(), "anchor-esm-")), "id.json");
writeFileSync(walletPath, JSON.stringify(Array.from(payer.secretKey)));
process.env.ANCHOR_WALLET = walletPath;
const provider = anchor.AnchorProvider.local();
assert.ok(provider.wallet.publicKey.equals(payer.publicKey));
process.env.ANCHOR_PROVIDER_URL = "http://127.0.0.1:8899";
assert.ok(anchor.AnchorProvider.env().wallet.publicKey.equals(payer.publicKey));

console.log("ESM build OK");
