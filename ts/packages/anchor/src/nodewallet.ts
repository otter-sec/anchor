import {
  Keypair,
  PublicKey,
  Transaction,
  VersionedTransaction,
} from "@solana/web3.js";
import { Wallet } from "./provider.js";
import { isVersionedTransaction } from "./utils/common.js";

// `require` doesn't exist in the ESM build. `process.getBuiltinModule`
// (Node >= 20.16) loads `fs` from both builds, and keeps it out of browser
// bundles since it's only resolved at call time.
function nodeFs(): typeof import("fs") {
  return (
    process as unknown as { getBuiltinModule(id: "fs"): typeof import("fs") }
  ).getBuiltinModule("fs");
}

/**
 * Node only wallet.
 */
export default class NodeWallet implements Wallet {
  constructor(readonly payer: Keypair) {}

  static local(): NodeWallet {
    if (!process.env.ANCHOR_WALLET) {
      throw new Error(
        "expected environment variable `ANCHOR_WALLET` is not set."
      );
    }

    const payer = Keypair.fromSecretKey(
      Uint8Array.from(
        JSON.parse(
          nodeFs().readFileSync(process.env.ANCHOR_WALLET, {
            encoding: "utf-8",
          })
        )
      )
    );

    return new NodeWallet(payer);
  }

  async signTransaction<T extends Transaction | VersionedTransaction>(
    tx: T
  ): Promise<T> {
    if (isVersionedTransaction(tx)) {
      tx.sign([this.payer]);
    } else {
      tx.partialSign(this.payer);
    }

    return tx;
  }

  async signAllTransactions<T extends Transaction | VersionedTransaction>(
    txs: T[]
  ): Promise<T[]> {
    return txs.map((t) => {
      if (isVersionedTransaction(t)) {
        t.sign([this.payer]);
      } else {
        t.partialSign(this.payer);
      }
      return t;
    });
  }

  get publicKey(): PublicKey {
    return this.payer.publicKey;
  }
}
