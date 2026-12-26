import { Keypair } from "@solana/web3.js";
import {
  addSignersToTransactionMessage,
  address,
  appendTransactionMessageInstructions,
  Blockhash,
  decompileTransactionMessage,
  getU32Codec,
  Instruction,
  Nonce,
  partiallySignTransactionWithSigners,
  getTransactionMessageComputeUnitLimit,
  setTransactionMessageComputeUnitLimit,
  setTransactionMessageConfig,
  setTransactionMessageFeePayer,
  setTransactionMessageFeePayerSigner,
  setTransactionMessageLifetimeUsingBlockhash,
  setTransactionMessageLifetimeUsingDurableNonce,
  SolanaError,
  SOLANA_ERROR__INSTRUCTION_ERROR__CUSTOM,
  Transaction,
  TransactionModifyingSigner,
  TransactionPartialSigner,
  TransactionSigner,
} from "@solana/kit";
import {
  AnchorProvider,
  getDefaultComputeUnitLimitFromEstimate,
  getDefaultLoadedAccountsDataSizeLimitFromEstimate,
  ProviderError,
  withDefaultResourceLimits,
} from "../src/provider";
import { ProgramError, translateError } from "../src/error";
import { createWallet } from "../src/wallet";
import {
  BLOCKHASH,
  confirmingResponders,
  decodeWireTransaction,
  expectFullySigned,
  latestBlockhashResponse,
  mockProvider,
  nonceAccountResponse,
  preflightFailureResponse,
  randomAddress,
  randomSigner,
  signatureBase58,
  simulationResponse,
  SYSTEM_PROGRAM,
  transferMessage,
  transferMessageV1,
} from "./helpers/mock-provider";

const COMPUTE_BUDGET_PROGRAM = "ComputeBudget111111111111111111111111111111";

/** A key pair wallet whose `signTransactions` calls are recorded. */
function spiedWallet() {
  const inner = createWallet(Keypair.generate().secretKey);
  const signTransactions = jest.fn(inner.signTransactions);
  const wallet: TransactionPartialSigner = {
    address: inner.address,
    signTransactions,
  };
  return { wallet, signTransactions };
}

describe("AnchorProvider", () => {
  describe("construction", () => {
    it("builds Kit clients from cluster endpoints", () => {
      const wallet = Keypair.generate();
      const provider = new AnchorProvider(
        "http://127.0.0.1:8899",
        createWallet(wallet.secretKey)
      );
      expect(provider.rpc).toBeDefined();
      expect(provider.rpcSubscriptions).toBeDefined();
      expect(provider.wallet.address).toBe(wallet.publicKey.toBase58());
    });

    it("completes partial options with the defaults", () => {
      const { provider } = mockProvider({}, { opts: { skipPreflight: true } });
      expect(provider.opts).toEqual({
        skipPreflight: true,
        commitment: "confirmed",
        preflightCommitment: "confirmed",
      });
    });

    it("builds version 1 messages by default", () => {
      const { provider } = mockProvider({});
      expect(provider.transactionVersion).toBe(1);
    });

    it("keeps the transaction version out of the confirmation options", () => {
      const { provider } = mockProvider(
        {},
        { opts: { transactionVersion: 0, skipPreflight: true } }
      );
      expect(provider.transactionVersion).toBe(0);
      expect(provider.opts).not.toHaveProperty("transactionVersion");
    });
  });

  describe("simulate", () => {
    it("compiles messages with the wallet as fee payer and a fresh blockhash", async () => {
      const { provider, wallet, requests } = mockProvider({
        getLatestBlockhash: latestBlockhashResponse,
        simulateTransaction: simulationResponse,
      });

      const response = await provider.simulate(transferMessage(wallet.address));

      expect(response.logs).toHaveLength(1);
      expect(response.unitsConsumed).toBe(150n);

      const request = requests.find((r) => r.method === "simulateTransaction")!;
      const { message } = decodeWireTransaction(request);
      expect(message.lifetimeToken).toBe(BLOCKHASH);
      expect(message.staticAccounts[0]).toBe(wallet.address);
      expect(message.staticAccounts).toContain(SYSTEM_PROGRAM);
      expect((request.params[1] as any).sigVerify).toBeUndefined();
    });

    it("keeps an explicit fee payer and signs for it", async () => {
      const { provider, wallet, requests } = mockProvider({
        getLatestBlockhash: latestBlockhashResponse,
        simulateTransaction: simulationResponse,
      });

      // Gas-sponsor pattern: the sponsor pays fees but is not referenced by
      // any instruction; it must still end up signing.
      const sponsor = randomSigner();
      const message = setTransactionMessageFeePayer(
        sponsor.address,
        transferMessage(wallet.address)
      );
      await provider.simulate(message, [sponsor.signer]);

      const request = requests.find((r) => r.method === "simulateTransaction")!;
      const { transaction, message: compiled } = decodeWireTransaction(request);
      expect(compiled.staticAccounts[0]).toBe(sponsor.address);
      expectFullySigned(transaction, 2);
    });

    it("signs and verifies signatures when signers are provided", async () => {
      const { provider, requests } = mockProvider({
        getLatestBlockhash: latestBlockhashResponse,
        simulateTransaction: simulationResponse,
      });

      const sender = randomSigner();
      await provider.simulate(transferMessage(sender.address), [sender.signer]);

      const request = requests.find((r) => r.method === "simulateTransaction")!;
      expect((request.params[1] as any).sigVerify).toBe(true);
      // Both the wallet and the extra signer signed for real: the decoder
      // maps zeroed (missing) signatures to null.
      expectFullySigned(decodeWireTransaction(request).transaction, 2);
    });

    it("keeps a lifetime already set on the message", async () => {
      const { provider, wallet, requests } = mockProvider({
        simulateTransaction: simulationResponse,
      });

      const ownBlockhash =
        "GHtXQBsoZHVnNFa9YevAzFr17DJjgHXk3ycTKD5xD3Zi" as Blockhash;
      const message = setTransactionMessageLifetimeUsingBlockhash(
        { blockhash: ownBlockhash, lastValidBlockHeight: 50n },
        transferMessage(wallet.address)
      );
      await provider.simulate(message);

      expect(requests.map((r) => r.method)).toEqual(["simulateTransaction"]);
      const { message: compiled } = decodeWireTransaction(requests[0]);
      expect(compiled.lifetimeToken).toBe(ownBlockhash);
    });

    it("requests post-simulation accounts when includeAccounts is set", async () => {
      const { provider, wallet, requests } = mockProvider({
        getLatestBlockhash: latestBlockhashResponse,
        simulateTransaction: (request) =>
          simulationResponse({
            accounts: (request.params[1] as any).accounts.addresses.map(
              () => null
            ),
          }),
      });

      await provider.simulate(
        transferMessage(wallet.address),
        undefined,
        undefined,
        true
      );

      const request = requests.find((r) => r.method === "simulateTransaction")!;
      const accountsConfig = (request.params[1] as any).accounts;
      // Every non-program account: the wallet (fee payer and sender) and
      // the recipient of the transfer.
      expect(accountsConfig.addresses).toHaveLength(2);
      expect(accountsConfig.addresses).toContain(wallet.address);
      expect(accountsConfig.addresses).not.toContain(SYSTEM_PROGRAM);
    });

    it("throws a SimulateError carrying logs when simulation fails", async () => {
      const { provider, wallet } = mockProvider({
        getLatestBlockhash: latestBlockhashResponse,
        simulateTransaction: () =>
          simulationResponse({
            err: { InstructionError: [0, { Custom: 6000 }] },
            logs: ["Program log: Error: Custom(6000)"],
          }),
      });

      const promise = provider.simulate(transferMessage(wallet.address));
      await expect(promise).rejects.toThrow('"Custom":6000');
      await expect(promise).rejects.toMatchObject({
        logs: ["Program log: Error: Custom(6000)"],
      });
    });
  });

  describe("sendAndConfirm", () => {
    it("sends a fully signed transaction and returns its signature", async () => {
      const { provider, wallet, requests } = mockProvider(
        confirmingResponders()
      );

      const signature = await provider.sendAndConfirm(
        transferMessage(wallet.address)
      );

      const request = requests.find((r) => r.method === "sendTransaction")!;
      const { transaction } = decodeWireTransaction(request);
      expectFullySigned(transaction, 1);
      expect(signature).toBe(signatureBase58(transaction));
    });

    it("uses the signers attached to the message", async () => {
      const { provider, requests } = mockProvider(confirmingResponders());

      const sender = randomSigner();
      const message = addSignersToTransactionMessage(
        [sender.signer],
        transferMessage(sender.address)
      );
      await provider.sendAndConfirm(message);

      const request = requests.find((r) => r.method === "sendTransaction")!;
      expectFullySigned(decodeWireTransaction(request).transaction, 2);
    });

    it("uses a fee payer signer attached to the message", async () => {
      const { provider, wallet, requests } = mockProvider(
        confirmingResponders()
      );

      // The pattern recommended for manual signing: no `signers` argument,
      // the sponsor is discovered from the message itself.
      const sponsor = randomSigner();
      const message = setTransactionMessageFeePayerSigner(
        sponsor.signer,
        transferMessage(wallet.address)
      );
      await provider.sendAndConfirm(message);

      const request = requests.find((r) => r.method === "sendTransaction")!;
      const { transaction, message: compiled } = decodeWireTransaction(request);
      expect(compiled.staticAccounts[0]).toBe(sponsor.address);
      expectFullySigned(transaction, 2);
    });

    it("skips signers the transaction does not require", async () => {
      const { provider, wallet, requests } = mockProvider(
        confirmingResponders()
      );

      // Kit key pair signers refuse to sign transactions they are not part
      // of, so the provider must not hand them such transactions.
      const bystander = randomSigner();
      await provider.sendAndConfirm(transferMessage(wallet.address), [
        bystander.signer,
      ]);

      const request = requests.find((r) => r.method === "sendTransaction")!;
      expectFullySigned(decodeWireTransaction(request).transaction, 1);
    });

    it("rejects required signers that can only sign and send", async () => {
      const { provider } = mockProvider(confirmingResponders());

      const sendingOnly: TransactionSigner = {
        address: randomAddress(),
        signAndSendTransactions: async () => [],
      };
      const promise = provider.sendAndConfirm(
        transferMessage(sendingOnly.address),
        [sendingOnly]
      );
      await expect(promise).rejects.toThrow("can only sign and send");
    });

    it("does not refresh the blockhash of a message carrying its own", async () => {
      const { provider, wallet, requests } = mockProvider(
        confirmingResponders()
      );

      const message = setTransactionMessageLifetimeUsingBlockhash(
        { blockhash: BLOCKHASH, lastValidBlockHeight: 50n },
        transferMessage(wallet.address)
      );
      await provider.sendAndConfirm(message);

      expect(requests.map((r) => r.method)).not.toContain("getLatestBlockhash");
    });

    it("confirms durable nonce messages through the nonce account", async () => {
      const nonce = BLOCKHASH as string as Nonce;
      const nonceAccountAddress = randomAddress();
      const { provider, wallet, requests } = mockProvider({
        ...confirmingResponders(),
        getAccountInfo: nonceAccountResponse(nonce),
      });

      const message = setTransactionMessageLifetimeUsingDurableNonce(
        { nonce, nonceAccountAddress, nonceAuthorityAddress: wallet.address },
        transferMessage(wallet.address)
      );
      const signature = await provider.sendAndConfirm(message);

      // Sent as is: the nonce is the lifetime token and the advance
      // instruction comes first.
      const sent = requests.find((r) => r.method === "sendTransaction")!;
      const { transaction, message: compiled } = decodeWireTransaction(sent);
      expect(signature).toBe(signatureBase58(transaction));
      expect(compiled.lifetimeToken).toBe(nonce);
      if (!("instructions" in compiled)) {
        throw new Error("Expected a version 0 message");
      }
      const [advance] = compiled.instructions;
      expect(compiled.staticAccounts[advance.programAddressIndex]).toBe(
        SYSTEM_PROGRAM
      );
      expect(getU32Codec().decode(advance.data!)).toBe(4);

      // Confirmed by watching the nonce account, not a blockhash expiry.
      const methods = requests.map((r) => r.method);
      expect(methods).not.toContain("getLatestBlockhash");
      expect(methods).not.toContain("getEpochInfo");
      const lookup = requests.find((r) => r.method === "getAccountInfo")!;
      expect(lookup.params[0]).toBe(nonceAccountAddress);
      // Estimated against the nonce itself rather than a fresh blockhash.
      const simulation = requests.find(
        (r) => r.method === "simulateTransaction"
      )!;
      expect(simulation.params[1]).toMatchObject({
        replaceRecentBlockhash: false,
      });
    });

    it("throws a ProviderError carrying logs on preflight failure", async () => {
      const { provider, wallet, requests } = mockProvider(
        {
          getLatestBlockhash: latestBlockhashResponse,
          sendTransaction: (request) =>
            preflightFailureResponse(request, {
              InstructionError: [0, { Custom: 6000 }],
            }),
        },
        { opts: { estimateResourceLimits: false } }
      );

      const promise = provider.sendAndConfirm(transferMessage(wallet.address));
      await expect(promise).rejects.toThrow(ProviderError);
      await expect(promise).rejects.toThrow("Custom program error: #6000");
      await expect(promise).rejects.toMatchObject({
        logs: ["Program log: AnchorError thrown in programs/test/src/lib.rs"],
      });

      // No retry for non-"already processed" failures.
      expect(
        requests.filter((r) => r.method === "sendTransaction")
      ).toHaveLength(1);
    });

    it("falls back to the provider options for unset per-call options", async () => {
      const { provider, wallet, requests } = mockProvider(
        {
          getLatestBlockhash: latestBlockhashResponse,
          sendTransaction: (request) =>
            preflightFailureResponse(request, {
              InstructionError: [0, { Custom: 6000 }],
            }),
        },
        { opts: { commitment: "processed", preflightCommitment: "processed" } }
      );

      // Only `skipPreflight` is given: the commitments come from the provider
      // rather than the library default (`confirmed`).
      const promise = provider.sendAndConfirm(
        transferMessage(wallet.address),
        undefined,
        { skipPreflight: true }
      );
      await expect(promise).rejects.toThrow("Custom program error: #6000");

      const blockhash = requests.find(
        (r) => r.method === "getLatestBlockhash"
      )!;
      expect(blockhash.params[0]).toEqual({ commitment: "processed" });
      const send = requests.find((r) => r.method === "sendTransaction")!;
      expect(send.params[1]).toMatchObject({
        skipPreflight: true,
        preflightCommitment: "processed",
      });
    });

    it("refreshes the blockhash and retries when already processed", async () => {
      let sends = 0;
      const { provider, wallet, requests } = mockProvider(
        {
          getLatestBlockhash: latestBlockhashResponse,
          getTransaction: () => null,
          sendTransaction: (request) => {
            sends += 1;
            return preflightFailureResponse(
              request,
              sends < 3
                ? "AlreadyProcessed"
                : { InstructionError: [0, { Custom: 6000 }] }
            );
          },
        },
        { opts: { estimateResourceLimits: false } }
      );

      const promise = provider.sendAndConfirm(transferMessage(wallet.address));
      await expect(promise).rejects.toThrow("Custom program error: #6000");

      expect(
        requests.filter((r) => r.method === "sendTransaction")
      ).toHaveLength(3);
      // One blockhash fetch per attempt.
      expect(
        requests.filter((r) => r.method === "getLatestBlockhash")
      ).toHaveLength(3);
    });

    it("does not retry when the message carries its own blockhash", async () => {
      const { provider, wallet, requests } = mockProvider(
        {
          getTransaction: () => null,
          sendTransaction: (request) =>
            preflightFailureResponse(request, "AlreadyProcessed"),
        },
        { opts: { estimateResourceLimits: false } }
      );

      const message = setTransactionMessageLifetimeUsingBlockhash(
        { blockhash: BLOCKHASH, lastValidBlockHeight: 50n },
        transferMessage(wallet.address)
      );
      await expect(provider.sendAndConfirm(message)).rejects.toThrow(
        ProviderError
      );
      expect(
        requests.filter((r) => r.method === "sendTransaction")
      ).toHaveLength(1);
    });

    it("recovers logs and translates errors of failed sends", async () => {
      const logs = ["Program log: Custom error"];
      const failure = new SolanaError(SOLANA_ERROR__INSTRUCTION_ERROR__CUSTOM, {
        code: 6000,
        index: 0,
      });
      const { provider, wallet, requests } = mockProvider({
        getLatestBlockhash: latestBlockhashResponse,
        simulateTransaction: simulationResponse,
        sendTransaction: () => {
          throw failure;
        },
        getTransaction: () => ({
          slot: 2,
          meta: { logMessages: logs, err: { InstructionError: [0, {}] } },
          transaction: ["", "base64"],
        }),
      });

      const promise = provider.sendAndConfirm(transferMessage(wallet.address));
      await expect(promise).rejects.toThrow(ProviderError);
      await expect(promise).rejects.toMatchObject({ logs });

      // The Kit error survives in the cause chain, so translateError can
      // resolve the custom error code without message scraping.
      const err = await promise.catch((e) => e);
      const translated = translateError(err, new Map([[6000, "Custom error"]]));
      expect(translated).toBeInstanceOf(ProgramError);
      expect(translated.code).toBe(6000);
      expect(translated.msg).toBe("Custom error");
      const lookup = requests.find((r) => r.method === "getTransaction")!;
      expect(lookup.params[1]).toMatchObject({
        maxSupportedTransactionVersion: 1,
      });
    });
  });

  describe("resource limits", () => {
    const DEFAULT_LIMITS = {
      computeUnitLimit: 200_000,
      loadedAccountsDataSizeLimit: 64 * 1024 * 1024,
    };

    function sentConfig(requests: { method: string; params: unknown[] }[]) {
      const sent = requests.find((r) => r.method === "sendTransaction")!;
      const { message } = decodeWireTransaction(sent);
      const decompiled = decompileTransactionMessage(message);
      return decompiled.version === 1 ? decompiled.config : undefined;
    }

    it("estimates the limits left unset before sending", async () => {
      const { provider, wallet, requests } = mockProvider({
        ...confirmingResponders(),
        simulateTransaction: () =>
          simulationResponse({ loadedAccountsDataSize: 4096 }),
      });

      await provider.sendAndConfirm(transferMessageV1(wallet.address));

      const simulation = requests.find(
        (r) => r.method === "simulateTransaction"
      )!;
      expect(simulation.params[1]).toMatchObject({
        commitment: "confirmed",
        replaceRecentBlockhash: true,
        sigVerify: false,
      });
      // 150 consumed units, plus the 300 unit minimum headroom, and 4096
      // loaded bytes, plus the 512 KiB headroom.
      expect(sentConfig(requests)).toEqual({
        computeUnitLimit: 450,
        loadedAccountsDataSizeLimit: 4096 + 512 * 1024,
      });
      const send = requests.find((r) => r.method === "sendTransaction")!;
      expect((send.params[1] as any).skipPreflight).toBeUndefined();
    });

    it("maps estimates with the provider's getComputeUnitLimitFromEstimate", async () => {
      const { provider, wallet, requests } = mockProvider(
        {
          ...confirmingResponders(),
          simulateTransaction: () =>
            simulationResponse({ loadedAccountsDataSize: 4096 }),
        },
        { opts: { getComputeUnitLimitFromEstimate: (units) => units * 2.5 } }
      );

      await provider.sendAndConfirm(transferMessageV1(wallet.address));

      expect(sentConfig(requests)?.computeUnitLimit).toBe(375);
      expect(provider.opts).not.toHaveProperty(
        "getComputeUnitLimitFromEstimate"
      );
    });

    it("caps mapped estimates at the compute unit maximum", async () => {
      const { provider, wallet, requests } = mockProvider({
        ...confirmingResponders(),
        simulateTransaction: () =>
          simulationResponse({
            unitsConsumed: 1_390_000,
            loadedAccountsDataSize: 4096,
          }),
      });

      await provider.sendAndConfirm(transferMessageV1(wallet.address));

      expect(sentConfig(requests)?.computeUnitLimit).toBe(1_400_000);
    });

    it("keeps the limits set on the message", async () => {
      const { provider, wallet, requests } = mockProvider(
        confirmingResponders()
      );
      const limits = {
        computeUnitLimit: 50_000,
        loadedAccountsDataSizeLimit: 10_000,
      };

      await provider.sendAndConfirm(
        setTransactionMessageConfig(limits, transferMessageV1(wallet.address))
      );

      expect(requests.map((r) => r.method)).not.toContain(
        "simulateTransaction"
      );
      expect(sentConfig(requests)).toEqual(limits);
    });

    it("estimates each message of a batch", async () => {
      const { provider, wallet, requests } = mockProvider({
        ...confirmingResponders(),
        simulateTransaction: () =>
          simulationResponse({ loadedAccountsDataSize: 4096 }),
      });

      await provider.sendAll([
        { message: transferMessageV1(wallet.address) },
        { message: transferMessageV1(wallet.address) },
      ]);

      expect(
        requests.filter((r) => r.method === "simulateTransaction")
      ).toHaveLength(2);
      expect(sentConfig(requests)).toEqual({
        computeUnitLimit: 450,
        loadedAccountsDataSizeLimit: 4096 + 512 * 1024,
      });
    });

    it("maps loaded account data estimates with the provider's getLoadedAccountsDataSizeLimitFromEstimate", async () => {
      const { provider, wallet, requests } = mockProvider(
        {
          ...confirmingResponders(),
          simulateTransaction: () =>
            simulationResponse({ loadedAccountsDataSize: 4096 }),
        },
        { opts: { getLoadedAccountsDataSizeLimitFromEstimate: (b) => b * 2 } }
      );

      await provider.sendAndConfirm(transferMessageV1(wallet.address));

      expect(sentConfig(requests)?.loadedAccountsDataSizeLimit).toBe(8192);
      expect(provider.opts).not.toHaveProperty(
        "getLoadedAccountsDataSizeLimitFromEstimate"
      );
    });

    it("caps mapped loaded account data estimates at 64 MiB", async () => {
      const { provider, wallet, requests } = mockProvider({
        ...confirmingResponders(),
        simulateTransaction: () =>
          simulationResponse({
            loadedAccountsDataSize: 64 * 1024 * 1024 - 1024,
          }),
      });

      await provider.sendAndConfirm(transferMessageV1(wallet.address));

      expect(sentConfig(requests)?.loadedAccountsDataSizeLimit).toBe(
        64 * 1024 * 1024
      );
    });

    it("estimates legacy and version 0 messages with an appended compute budget instruction", async () => {
      const { provider, wallet, requests } = mockProvider(
        confirmingResponders()
      );

      await provider.sendAndConfirm(transferMessage(wallet.address));

      const sent = requests.find((r) => r.method === "sendTransaction")!;
      const message = decompileTransactionMessage(
        decodeWireTransaction(sent).message
      );
      const instructions = message.instructions as readonly Instruction[];
      expect(instructions.map((ix) => ix.programAddress)).toEqual([
        SYSTEM_PROGRAM,
        COMPUTE_BUDGET_PROGRAM,
      ]);
      expect(getTransactionMessageComputeUnitLimit(message)).toBe(450);
    });

    it("keeps a compute unit limit instruction already on the message", async () => {
      const { provider, wallet, requests } = mockProvider(
        confirmingResponders()
      );

      await provider.sendAndConfirm(
        setTransactionMessageComputeUnitLimit(
          20_000,
          transferMessage(wallet.address)
        )
      );

      expect(requests.map((r) => r.method)).not.toContain(
        "simulateTransaction"
      );
      const sent = requests.find((r) => r.method === "sendTransaction")!;
      const message = decompileTransactionMessage(
        decodeWireTransaction(sent).message
      );
      expect(getTransactionMessageComputeUnitLimit(message)).toBe(20_000);
    });

    it("sends legacy and version 0 messages as is when estimation is disabled", async () => {
      const { provider, wallet, requests } = mockProvider(
        confirmingResponders()
      );

      await provider.sendAndConfirm(
        transferMessage(wallet.address),
        undefined,
        { estimateResourceLimits: false }
      );

      expect(requests.map((r) => r.method)).not.toContain(
        "simulateTransaction"
      );
      const sent = requests.find((r) => r.method === "sendTransaction")!;
      const message = decompileTransactionMessage(
        decodeWireTransaction(sent).message
      );
      const instructions = message.instructions as readonly Instruction[];
      expect(instructions.map((ix) => ix.programAddress)).toEqual([
        SYSTEM_PROGRAM,
      ]);
      expect((sent.params[1] as any).skipPreflight).toBeUndefined();
    });

    it("uses the runtime defaults for version 1 messages when estimation is disabled", async () => {
      const { provider, wallet, requests } = mockProvider(
        confirmingResponders(),
        { opts: { estimateResourceLimits: false } }
      );

      await provider.sendAndConfirm(transferMessageV1(wallet.address));

      expect(requests.map((r) => r.method)).not.toContain(
        "simulateTransaction"
      );
      expect(sentConfig(requests)).toEqual(DEFAULT_LIMITS);
    });

    it("budgets 200,000 compute units per instruction by default, like version 0", async () => {
      const { provider, wallet, requests } = mockProvider(
        confirmingResponders(),
        { opts: { estimateResourceLimits: false } }
      );
      const memo: Instruction = {
        programAddress: address("MemoSq4gqABAXKb96qnH8TysNcWxMyWCqXgDLGmfcHr"),
        accounts: [],
        data: new TextEncoder().encode("memo"),
      };

      await provider.sendAndConfirm(
        appendTransactionMessageInstructions(
          [memo, memo],
          transferMessageV1(wallet.address)
        )
      );

      // A transfer and two memos.
      expect(sentConfig(requests)?.computeUnitLimit).toBe(600_000);
    });

    it("caps the default compute units and skips compute budget instructions", () => {
      const memo: Instruction = {
        programAddress: address("MemoSq4gqABAXKb96qnH8TysNcWxMyWCqXgDLGmfcHr"),
        accounts: [],
        data: new TextEncoder().encode("memo"),
      };
      const computeBudget: Instruction = {
        programAddress: address("ComputeBudget111111111111111111111111111111"),
        accounts: [],
        data: new Uint8Array([3, 1, 0, 0, 0, 0, 0, 0, 0]),
      };
      const limitOf = (instructions: Instruction[]) =>
        getTransactionMessageComputeUnitLimit(
          withDefaultResourceLimits(
            appendTransactionMessageInstructions(
              instructions,
              transferMessageV1(randomAddress())
            )
          )
        );

      // The transfer alone: compute budget instructions do not count.
      expect(limitOf([computeBudget, computeBudget])).toBe(200_000);
      expect(limitOf(Array(9).fill(memo))).toBe(1_400_000);
    });

    it("warns when a version 1 message carries compute budget instructions", async () => {
      const warn = jest.spyOn(console, "warn").mockImplementation(() => {});
      try {
        const { provider, wallet } = mockProvider(confirmingResponders());
        await provider.sendAndConfirm(
          appendTransactionMessageInstructions(
            [
              {
                programAddress: address(
                  "ComputeBudget111111111111111111111111111111"
                ),
                accounts: [],
                data: new Uint8Array([3, 1, 0, 0, 0, 0, 0, 0, 0]),
              },
            ],
            transferMessageV1(wallet.address)
          )
        );
        expect(warn).toHaveBeenCalledWith(
          expect.stringContaining("ignore compute budget instructions")
        );

        warn.mockClear();
        await provider.sendAndConfirm(transferMessageV1(wallet.address));
        expect(warn).not.toHaveBeenCalled();
      } finally {
        warn.mockRestore();
      }
    });

    it("uses the runtime defaults without simulating when preflight is skipped", async () => {
      const { provider, wallet, requests } = mockProvider(
        confirmingResponders()
      );

      await provider.sendAndConfirm(
        transferMessageV1(wallet.address),
        undefined,
        { skipPreflight: true }
      );

      expect(requests.map((r) => r.method)).not.toContain(
        "simulateTransaction"
      );
      expect(sentConfig(requests)).toEqual(DEFAULT_LIMITS);
    });

    it("reports a failed estimation like a failed preflight", async () => {
      const logs = [
        "Program log: AnchorError thrown in programs/test/src/lib.rs",
      ];
      const { provider, wallet, requests } = mockProvider({
        ...confirmingResponders(),
        simulateTransaction: () =>
          simulationResponse({
            err: { InstructionError: [0, { Custom: 6000 }] },
            logs,
            loadedAccountsDataSize: 4096,
          }),
      });

      const promise = provider.sendAndConfirm(
        transferMessageV1(wallet.address)
      );
      await expect(promise).rejects.toThrow(ProviderError);
      await expect(promise).rejects.toThrow("Custom program error: #6000");
      await expect(promise).rejects.toMatchObject({ logs });
      expect(requests.map((r) => r.method)).not.toContain("sendTransaction");

      const err = await promise.catch((e) => e);
      const translated = translateError(err, new Map([[6000, "Custom error"]]));
      expect(translated).toBeInstanceOf(ProgramError);
      expect(translated.code).toBe(6000);
    });

    it("simulates with the runtime defaults for the limits left unset", async () => {
      const { provider, wallet, requests } = mockProvider({
        getLatestBlockhash: latestBlockhashResponse,
        simulateTransaction: simulationResponse,
      });

      await provider.simulate(transferMessageV1(wallet.address));

      const simulations = requests.filter(
        (r) => r.method === "simulateTransaction"
      );
      expect(simulations).toHaveLength(1);
      const { message } = decodeWireTransaction(simulations[0]);
      const decompiled = decompileTransactionMessage(message);
      expect(decompiled.version === 1 && decompiled.config).toEqual(
        DEFAULT_LIMITS
      );
    });
  });

  describe("withDefaultResourceLimits", () => {
    it("sets the limits a version 1 message leaves unset", () => {
      const message = withDefaultResourceLimits(
        transferMessageV1(randomAddress())
      );
      expect(message.version === 1 && message.config).toEqual({
        computeUnitLimit: 200_000,
        loadedAccountsDataSizeLimit: 64 * 1024 * 1024,
      });
    });

    it("keeps the limits set on the message", () => {
      const limits = {
        computeUnitLimit: 50_000,
        loadedAccountsDataSizeLimit: 10_000,
      };
      const message = withDefaultResourceLimits(
        setTransactionMessageConfig(limits, transferMessageV1(randomAddress()))
      );
      expect(message.version === 1 && message.config).toEqual(limits);
    });

    it("returns other messages as is", () => {
      const message = transferMessage(randomAddress());
      expect(withDefaultResourceLimits(message)).toBe(message);
    });
  });

  describe("getDefaultLoadedAccountsDataSizeLimitFromEstimate", () => {
    it("adds 512 KiB of headroom", () => {
      expect(getDefaultLoadedAccountsDataSizeLimitFromEstimate(0)).toBe(
        524_288
      );
      expect(getDefaultLoadedAccountsDataSizeLimitFromEstimate(4096)).toBe(
        528_384
      );
    });
  });

  describe("getDefaultComputeUnitLimitFromEstimate", () => {
    it.each([
      [0, 300],
      [1_000, 1_300],
      [100_000, 108_400],
      [500_000, 510_000],
      [1_000_000, 1_020_000],
    ])("maps %i consumed units to a limit of %i", (units, limit) => {
      expect(getDefaultComputeUnitLimitFromEstimate(units)).toBe(limit);
    });
  });

  describe("sendAll", () => {
    function decodedConfig(request: { method: string; params: unknown[] }) {
      const decompiled = decompileTransactionMessage(
        decodeWireTransaction(request).message
      );
      return decompiled.version === 1 ? decompiled.config : undefined;
    }

    it("sends a message depending on an earlier one of the batch", async () => {
      // The second message cannot be simulated before the first lands, e.g.
      // because it uses an account the first creates.
      let simulations = 0;
      const { provider, wallet, requests } = mockProvider({
        ...confirmingResponders(),
        simulateTransaction: () =>
          ++simulations === 1
            ? simulationResponse({ loadedAccountsDataSize: 4096 })
            : simulationResponse({
                err: "AccountNotFound",
                loadedAccountsDataSize: 0,
              }),
      });

      const signatures = await provider.sendAll([
        { message: transferMessageV1(wallet.address) },
        { message: transferMessageV1(wallet.address) },
      ]);

      expect(signatures).toHaveLength(2);
      const sent = requests.filter((r) => r.method === "sendTransaction");
      expect(sent).toHaveLength(2);
      expect(decodedConfig(sent[0])).toEqual({
        computeUnitLimit: 450,
        loadedAccountsDataSizeLimit: 4096 + 512 * 1024,
      });
      // The default limits, with its own preflight left to catch failures.
      expect(decodedConfig(sent[1])).toEqual({
        computeUnitLimit: 200_000,
        loadedAccountsDataSizeLimit: 64 * 1024 * 1024,
      });
      expect((sent[1].params[1] as any).skipPreflight).toBeUndefined();
    });

    it("sends nothing when the first message fails to simulate", async () => {
      const { provider, wallet, requests } = mockProvider({
        ...confirmingResponders(),
        simulateTransaction: () =>
          simulationResponse({
            err: { InstructionError: [0, { Custom: 6000 }] },
            loadedAccountsDataSize: 4096,
          }),
      });

      await expect(
        provider.sendAll([
          { message: transferMessageV1(wallet.address) },
          { message: transferMessageV1(wallet.address) },
        ])
      ).rejects.toThrow(ProviderError);
      expect(requests.map((r) => r.method)).not.toContain("sendTransaction");
    });

    it("signs the whole batch with the wallet in a single request", async () => {
      const { wallet, signTransactions } = spiedWallet();
      const { provider, requests } = mockProvider(confirmingResponders(), {
        wallet,
      });

      const sender = randomSigner();
      const signatures = await provider.sendAll([
        { message: transferMessage(wallet.address) },
        { message: transferMessage(sender.address), signers: [sender.signer] },
      ]);

      expect(signatures).toHaveLength(2);
      expect(signTransactions).toHaveBeenCalledTimes(1);
      expect(signTransactions.mock.calls[0][0]).toHaveLength(2);

      const sent = requests.filter((r) => r.method === "sendTransaction");
      expect(sent).toHaveLength(2);
      expectFullySigned(decodeWireTransaction(sent[0]).transaction, 1);
      expectFullySigned(decodeWireTransaction(sent[1]).transaction, 2);
      // A single blockhash fetch is shared across the batch.
      expect(
        requests.filter((r) => r.method === "getLatestBlockhash")
      ).toHaveLength(1);
    });

    it("confirms each transaction by its own lifetime", async () => {
      const nonce = BLOCKHASH as string as Nonce;
      const nonceAccountAddress = randomAddress();
      const { provider, wallet, requests } = mockProvider({
        ...confirmingResponders(),
        getAccountInfo: nonceAccountResponse(nonce),
      });

      const durable = setTransactionMessageLifetimeUsingDurableNonce(
        { nonce, nonceAccountAddress, nonceAuthorityAddress: wallet.address },
        transferMessage(wallet.address)
      );
      const signatures = await provider.sendAll([
        { message: durable },
        { message: transferMessage(wallet.address) },
      ]);

      expect(signatures).toHaveLength(2);
      const sent = requests
        .filter((r) => r.method === "sendTransaction")
        .map((r) => decodeWireTransaction(r).message.lifetimeToken);
      expect(sent).toEqual([nonce, BLOCKHASH]);
      // The blockhash is fetched for the second message only; the first is
      // confirmed through its nonce account.
      const methods = requests.map((r) => r.method);
      expect(methods.filter((m) => m === "getLatestBlockhash")).toHaveLength(1);
      expect(methods.filter((m) => m === "getAccountInfo")).toHaveLength(1);
    });

    it("skips the wallet for transactions it does not sign", async () => {
      const { wallet, signTransactions } = spiedWallet();
      const { provider, requests } = mockProvider(confirmingResponders(), {
        wallet,
      });

      // Paid for and signed by the sponsor alone: the wallet has nothing to
      // sign and must not be asked to.
      const sponsor = randomSigner();
      const message = setTransactionMessageFeePayer(
        sponsor.address,
        transferMessage(sponsor.address)
      );
      await provider.sendAll([{ message, signers: [sponsor.signer] }]);

      expect(signTransactions).not.toHaveBeenCalled();
      const sent = requests.find((r) => r.method === "sendTransaction")!;
      expectFullySigned(decodeWireTransaction(sent).transaction, 1);
    });

    it("merges wallet signatures back into a mixed batch in order", async () => {
      const { wallet, signTransactions } = spiedWallet();
      const { provider, requests } = mockProvider(confirmingResponders(), {
        wallet,
      });

      // Sponsor-paid, wallet-paid, sponsor-paid: the wallet only signs the
      // middle one, and every signed transaction must land in its own slot.
      const sponsor = randomSigner();
      const sponsored = () => ({
        message: setTransactionMessageFeePayer(
          sponsor.address,
          transferMessage(sponsor.address)
        ),
        signers: [sponsor.signer],
      });
      const signatures = await provider.sendAll([
        sponsored(),
        { message: transferMessage(wallet.address) },
        sponsored(),
      ]);

      expect(signTransactions).toHaveBeenCalledTimes(1);
      expect(signTransactions.mock.calls[0][0]).toHaveLength(1);

      const sent = requests
        .filter((r) => r.method === "sendTransaction")
        .map((r) => decodeWireTransaction(r));
      expect(sent.map((s) => s.message.staticAccounts[0])).toEqual([
        sponsor.address,
        wallet.address,
        sponsor.address,
      ]);
      expect(sent.map((s) => signatureBase58(s.transaction))).toEqual(
        signatures
      );
      for (const { transaction } of sent) {
        expectFullySigned(transaction, 1);
      }
    });
  });

  describe("wallet kinds", () => {
    it("signs through a modifying wallet", async () => {
      const inner = createWallet(Keypair.generate().secretKey);
      const modifyAndSignTransactions = jest.fn(
        async (transactions: readonly Transaction[]) =>
          await Promise.all(
            transactions.map((tx) =>
              partiallySignTransactionWithSigners([inner], tx)
            )
          )
      );
      const wallet: TransactionModifyingSigner = {
        address: inner.address,
        modifyAndSignTransactions,
      };
      const { provider, requests } = mockProvider(confirmingResponders(), {
        wallet,
      });

      await provider.sendAndConfirm(transferMessage(wallet.address));

      expect(modifyAndSignTransactions).toHaveBeenCalledTimes(1);
      const sent = requests.find((r) => r.method === "sendTransaction")!;
      expectFullySigned(decodeWireTransaction(sent).transaction, 1);
    });

    it("prefers partial signing for wallets implementing both", async () => {
      const { wallet: partial, signTransactions } = spiedWallet();
      const modifyAndSignTransactions = jest.fn();
      const wallet: TransactionPartialSigner & TransactionModifyingSigner = {
        ...partial,
        modifyAndSignTransactions,
      };
      const { provider } = mockProvider(confirmingResponders(), { wallet });

      await provider.sendAndConfirm(transferMessage(wallet.address));

      expect(signTransactions).toHaveBeenCalledTimes(1);
      expect(modifyAndSignTransactions).not.toHaveBeenCalled();
    });
  });
});
