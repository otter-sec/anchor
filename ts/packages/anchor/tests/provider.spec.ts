import {
  Connection,
  Keypair,
  PublicKey,
  SystemProgram,
  Transaction,
  VersionedTransaction,
} from "@solana/web3.js";
import NodeWallet from "../src/nodewallet";
import { AnchorProvider, Wallet } from "../src/provider";
import { isVersionedTransaction } from "../src/utils/common";
import { simulateTransaction } from "../src/utils/rpc";

// A v1 message containing two accounts and one instruction. Version 1
// transactions place their signatures after the message.
const V1_TRANSACTION = new Uint8Array([
  0x81,
  2,
  1,
  1,
  0,
  0,
  0,
  0,
  ...new Array(32).fill(10),
  1,
  2,
  ...new Array(32).fill(11),
  ...new Array(32).fill(12),
  1,
  1,
  3,
  0,
  0,
  1,
  2,
  3,
  ...new Array(128).fill(0),
]);

describe("AnchorProvider transaction-v1 support", () => {
  it("processes a normal web3.js-deserialized version 1 transaction", async () => {
    const transaction = VersionedTransaction.deserialize(V1_TRANSACTION);
    const connection = {
      commitment: "processed",
      simulateTransaction: jest.fn().mockResolvedValue({
        context: { slot: 1 },
        value: { err: null, logs: [] },
      }),
    } as unknown as Connection;
    const wallet = { publicKey: PublicKey.default } as unknown as Wallet;
    const provider = new AnchorProvider(connection, wallet);

    expect(transaction.version).toBe(1);
    expect(transaction.signatures).toHaveLength(2);
    expect(transaction.message.compiledInstructions).toHaveLength(1);
    expect(isVersionedTransaction(transaction)).toBe(true);
    await expect(provider.simulate(transaction)).resolves.toMatchObject({
      err: null,
    });
    expect(connection.simulateTransaction).toHaveBeenCalledWith(transaction, {
      commitment: undefined,
    });
  });

  describe.each(["sendAndConfirm", "sendAll"] as const)("%s", (method) => {
    it.each([
      "returned error",
      "rejected object",
      "rejected string",
      "transport error",
    ])("handles a %s during confirmation", async (outcome) => {
      const transaction = VersionedTransaction.deserialize(V1_TRANSACTION);
      jest.spyOn(transaction, "serialize").mockReturnValue(new Uint8Array());
      const signature = "mocked-signature";
      const transactionError =
        outcome === "rejected string"
          ? "AccountNotFound"
          : { InstructionError: [0, { Custom: 2002 }] };
      const transportError = new Error("RPC unavailable");
      const confirmTransaction = jest.fn();
      if (outcome === "returned error") {
        confirmTransaction.mockResolvedValue({
          value: { err: transactionError },
        });
      } else {
        confirmTransaction.mockRejectedValue(
          outcome === "transport error" ? transportError : transactionError
        );
      }
      const logs = ["Program failed"];
      const connection = {
        commitment: "processed",
        sendRawTransaction: jest.fn().mockResolvedValue(signature),
        confirmTransaction,
        getTransaction: jest.fn().mockResolvedValue({
          meta: { logMessages: logs },
        }),
      } as unknown as Connection;
      const wallet = {
        publicKey: PublicKey.default,
        signTransaction: jest.fn().mockImplementation(async (tx) => tx),
        signAllTransactions: jest.fn().mockImplementation(async (txs) => txs),
      } as unknown as Wallet;
      const provider = new AnchorProvider(connection, wallet);
      const sent =
        method === "sendAndConfirm"
          ? provider.sendAndConfirm(transaction)
          : provider.sendAll([{ tx: transaction }]);

      if (outcome === "transport error") {
        await expect(sent).rejects.toBe(transportError);
        expect(connection.getTransaction).not.toHaveBeenCalled();
      } else {
        await expect(sent).rejects.toMatchObject({
          message: expect.stringContaining(
            `Raw transaction ${signature} failed`
          ),
          logs,
        });
        expect(connection.getTransaction).toHaveBeenCalledWith(
          expect.any(String),
          {
            commitment: "confirmed",
            maxSupportedTransactionVersion: 1,
          }
        );
      }
    });
  });
});

describe("simulate with signers", () => {
  const payer = Keypair.generate();
  const newAccount = Keypair.generate();

  function createAccountTx(): Transaction {
    const tx = new Transaction().add(
      SystemProgram.createAccount({
        fromPubkey: payer.publicKey,
        newAccountPubkey: newAccount.publicKey,
        lamports: 1,
        space: 0,
        programId: SystemProgram.programId,
      })
    );
    tx.recentBlockhash = "GfVcyD5tT6Aua4yzGiVy5gM2y2qXmZRr5GnMaCu2FQVc";
    return tx;
  }

  function mockConnection() {
    const rpcRequest = jest.fn().mockResolvedValue({
      jsonrpc: "2.0",
      id: "1",
      result: { context: { slot: 1 }, value: { err: null, logs: [] } },
    });
    const connection = {
      commitment: "processed",
      _rpcRequest: rpcRequest,
    } as unknown as Connection;
    const simulated = () => {
      const [encoded, config] = rpcRequest.mock.calls[0][1];
      expect(config.sigVerify).toBe(true);
      return Transaction.from(Buffer.from(encoded, "base64"));
    };
    return { connection, simulated };
  }

  it("keeps the wallet signature next to the extra signer's", async () => {
    const { connection, simulated } = mockConnection();
    const provider = new AnchorProvider(connection, new NodeWallet(payer));

    await provider.simulate(createAccountTx(), [newAccount]);

    const tx = simulated();
    expect(tx.signatures.map((s) => s.publicKey.toBase58())).toEqual([
      payer.publicKey.toBase58(),
      newAccount.publicKey.toBase58(),
    ]);
    expect(tx.verifySignatures()).toBe(true);
  });

  it("uses the first signer as the fee payer when none is set", async () => {
    const { connection, simulated } = mockConnection();

    await simulateTransaction(connection, createAccountTx(), [
      payer,
      newAccount,
    ]);

    const tx = simulated();
    expect(tx.feePayer?.equals(payer.publicKey)).toBe(true);
    expect(tx.verifySignatures()).toBe(true);
  });
});
