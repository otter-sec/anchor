import * as anchor from "@anchor-lang/core";
import {
  getCreateAccountInstruction,
  SYSTEM_PROGRAM_ADDRESS,
} from "@solana-program/system";
import {
  getInitializeAccount3Instruction,
  getInitializeMint2Instruction,
  getMintSize,
  getTokenSize,
  TOKEN_PROGRAM_ADDRESS,
} from "@solana-program/token";
import {
  Address,
  airdropFactory,
  appendTransactionMessageInstructions,
  createSolanaRpc,
  createTransactionMessage,
  generateKeyPairSigner,
  lamports,
  TransactionSigner,
} from "@solana/kit";

import { Bench } from "../target/types/bench";
import { BenchData, ComputeUnits } from "../scripts/utils";

describe("Compute units", () => {
  // Configure the client to use the local cluster
  const provider = anchor.AnchorProvider.env();
  anchor.setProvider(provider);

  const program = anchor.workspace.Bench as anchor.Program<Bench>;
  const owner = provider.wallet.address;

  let mintAddress: Address;
  let tokenAddress: Address;

  const computeUnits: ComputeUnits = {};

  const measureComputeUnits = async (
    ixName: string,
    options?: Partial<{
      accountCounts: number[];
      getAddress: (accountName: string) => Address;
    }>
  ) => {
    options ??= {};
    options.accountCounts ??= [1, 2, 4, 8];

    for (const accountCount of options.accountCounts) {
      // Check whether the init version of the instruction exists
      const ixNameInit = `${ixName}Init`;
      const hasInitVersion = program.idl.instructions.some((ix) =>
        ix.name.startsWith(ixNameInit)
      );

      const ixNames = [ixName];
      if (hasInitVersion) {
        // Init version has priority
        ixNames.unshift(ixNameInit);
      }

      const accounts: Record<string, Address> = {};
      const signers: TransactionSigner[] = [];

      for (const ixName of ixNames) {
        const method =
          `${ixName}${accountCount}` as keyof typeof program.methods;

        // Remove signers when it's not an init instruction.
        if (ixName !== ixNameInit) {
          signers.splice(0);
        }

        for (const ix of program.idl.instructions) {
          if (ix.name !== method) continue;

          for (const account of ix.accounts) {
            // Only set account keys if it hasn't been set before
            if (accounts[account.name]) {
              continue;
            }

            if (account.name === "payer") {
              accounts[account.name] = owner;
              continue;
            }

            // Skip other accounts to not override Anchor defaults
            if (!account.name.startsWith("account")) {
              continue;
            }

            if (options.getAddress) {
              accounts[account.name] = options.getAddress(account.name);
              continue;
            }

            const signer = await generateKeyPairSigner();
            accounts[account.name] = signer.address;

            if ("signer" in account && account.signer) {
              signers.push(signer);
            }
          }
        }

        // Send tx
        console.log({ method });
        const signature = await program.methods[method]()
          .accountsPartial(accounts)
          .signers(signers)
          .transactionVersion("legacy")
          .rpc({ estimateResourceLimits: false });

        const tx = await provider.rpc
          .getTransaction(signature, {
            commitment: "confirmed",
            encoding: "json",
            maxSupportedTransactionVersion: 0,
          })
          .send();
        const consumed = tx?.meta?.computeUnitsConsumed;
        if (consumed === undefined) {
          throw new Error(`Missing compute units for ${method} (${signature})`);
        }
        computeUnits[method] = Number(consumed);
      }
    }
  };

  before(async () => {
    const { value: payerBalance } = await provider.rpc.getBalance(owner).send();
    if (payerBalance === BigInt(0)) {
      const airdrop = airdropFactory({
        rpc: createSolanaRpc(process.env.ANCHOR_PROVIDER_URL!),
        rpcSubscriptions: provider.rpcSubscriptions,
      });
      await airdrop({
        recipientAddress: owner,
        lamports: lamports(BigInt(1_000_000_000)),
        commitment: "confirmed",
      });
    }

    const [mint, token] = await Promise.all([
      generateKeyPairSigner(),
      generateKeyPairSigner(),
    ]);
    mintAddress = mint.address;
    tokenAddress = token.address;
    const mintSize = BigInt(getMintSize());
    const tokenSize = BigInt(getTokenSize());
    const [mintRent, tokenRent] = await Promise.all([
      provider.rpc.getMinimumBalanceForRentExemption(mintSize).send(),
      provider.rpc.getMinimumBalanceForRentExemption(tokenSize).send(),
    ]);

    const message = appendTransactionMessageInstructions(
      [
        getCreateAccountInstruction({
          payer: provider.wallet,
          newAccount: mint,
          lamports: mintRent,
          space: mintSize,
          programAddress: TOKEN_PROGRAM_ADDRESS,
        }),
        getInitializeMint2Instruction({
          mint: mintAddress,
          decimals: 0,
          mintAuthority: owner,
        }),
        getCreateAccountInstruction({
          payer: provider.wallet,
          newAccount: token,
          lamports: tokenRent,
          space: tokenSize,
          programAddress: TOKEN_PROGRAM_ADDRESS,
        }),
        getInitializeAccount3Instruction({
          account: tokenAddress,
          mint: mintAddress,
          owner,
        }),
      ],
      createTransactionMessage({ version: "legacy" })
    );
    await provider.sendAndConfirm(message, [], {
      estimateResourceLimits: false,
    });
  });

  it("AccountInfo", async () => {
    await measureComputeUnits("accountInfo");
  });

  it("Account Empty", async () => {
    await measureComputeUnits("accountEmpty");
  });

  it("Account Sized", async () => {
    await measureComputeUnits("accountSized");
  });

  it("Account Unsized", async () => {
    await measureComputeUnits("accountUnsized");
  });

  it("Boxed Account Empty", async () => {
    await measureComputeUnits("boxedAccountEmpty");
  });

  it("Boxed Account Sized", async () => {
    await measureComputeUnits("boxedAccountSized");
  });

  it("Boxed Account Unsized", async () => {
    await measureComputeUnits("boxedAccountUnsized");
  });

  it("Boxed Interface Account Mint", async () => {
    await measureComputeUnits("boxedInterfaceAccountMint", {
      getAddress: () => mintAddress,
    });
  });

  it("Boxed Interface Account Token", async () => {
    await measureComputeUnits("boxedInterfaceAccountToken", {
      getAddress: () => tokenAddress,
    });
  });

  it("Interface Account Mint", async () => {
    await measureComputeUnits("interfaceAccountMint", {
      getAddress: () => mintAddress,
    });
  });

  it("Interface Account Token", async () => {
    await measureComputeUnits("interfaceAccountToken", {
      getAddress: () => tokenAddress,
      accountCounts: [1, 2, 4],
    });
  });

  it("Interface", async () => {
    await measureComputeUnits("interface", {
      getAddress: () => TOKEN_PROGRAM_ADDRESS,
    });
  });

  it("Program", async () => {
    await measureComputeUnits("program", {
      getAddress: () => SYSTEM_PROGRAM_ADDRESS,
    });
  });

  it("Signer", async () => {
    await measureComputeUnits("signer");
  });

  it("SystemAccount", async () => {
    await measureComputeUnits("systemAccount");
  });

  it("UncheckedAccount", async () => {
    await measureComputeUnits("uncheckedAccount");
  });

  after(async function () {
    if (this.test?.parent?.tests.some((test) => test.state !== "passed")) {
      return;
    }
    const bench = await BenchData.open();
    await bench.update({ computeUnits });
  });
});
