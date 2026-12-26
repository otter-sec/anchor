import {
  addSignersToTransactionMessage,
  appendTransactionMessageInstructions,
  createTransactionMessage,
  Instruction,
  pipe,
  TransactionMessage,
  TransactionMessageWithSigners,
  TransactionVersion,
} from "@solana/kit";
import { Idl } from "../../idl.js";
import Provider, { hasComputeBudgetInstructions } from "../../provider.js";
import { splitArgsAndCtx } from "../context.js";
import { InstructionFn } from "./instruction.js";
import {
  AllInstructions,
  InstructionContextFn,
  MakeInstructionsNamespace,
} from "./types.js";

export default class TransactionFactory {
  public static build<IDL extends Idl, I extends AllInstructions<IDL>>(
    idlIx: I,
    ixFn: InstructionFn<IDL, I>,
    provider: Provider
  ): TransactionFn<IDL, I> {
    const txFn: TransactionFn<IDL, I> = (
      ...args
    ): ProgramTransactionMessage => {
      const [, ctx] = splitArgsAndCtx(idlIx, [...args]);
      const instructions = [
        ...(ctx.preInstructions ?? []),
        ixFn(...args),
        ...(ctx.postInstructions ?? []),
      ];
      return pipe(
        createTransactionMessage({
          version: resolveTransactionVersion(
            ctx.transactionVersion,
            provider.transactionVersion,
            instructions
          ),
        }),
        (message) =>
          appendTransactionMessageInstructions(instructions, message),
        (message) => addSignersToTransactionMessage(ctx.signers ?? [], message)
      );
    };

    return txFn;
  }
}

/**
 * Picks the version of a transaction message: the one requested for the
 * call, else the provider's, else version 0, as a provider that does not
 * declare one may not set the resource limits version 1 messages need.
 *
 * Version 1 messages ignore compute budget instructions, so instructions
 * carrying any are built into a version 0 message when version 1 only comes
 * from the provider. Requesting version 1 for the call with such
 * instructions throws, as they would silently have no effect.
 */
export function resolveTransactionVersion(
  requested: TransactionVersion | undefined,
  providerVersion: TransactionVersion | undefined,
  instructions: Instruction[]
): TransactionVersion {
  const withComputeBudget = hasComputeBudgetInstructions({ instructions });
  if (requested !== undefined) {
    if (requested === 1 && withComputeBudget) {
      throw new Error(
        "Version 1 transaction messages ignore compute budget instructions. " +
          "Remove them and set the limits, priority fee and heap size in the " +
          "message config (see Kit's `setTransactionMessageConfig`), or build " +
          "a version 0 message with `.transactionVersion(0)`."
      );
    }
    return requested;
  }
  const version = providerVersion ?? 0;
  return version === 1 && withComputeBudget ? 0 : version;
}

/**
 * A transaction message built by the transaction namespace: it carries the
 * instructions and any signers given in the context, but no fee payer or
 * lifetime. The provider adds both when sending; when signing manually,
 * set them before compiling. Version 1 messages also need resource limits,
 * as they are budgeted zero compute units and zero loaded account bytes
 * otherwise: `AnchorProvider` sets them when sending, and
 * `withDefaultResourceLimits` sets defaults when sending by other means.
 *
 * ```typescript
 * const message = await program.methods.increment().transactionMessage();
 * const transaction = await signTransactionMessageWithSigners(
 *   pipe(
 *     message,
 *     (m) => withDefaultResourceLimits(m),
 *     (m) => setTransactionMessageFeePayerSigner(wallet, m),
 *     (m) => setTransactionMessageLifetimeUsingBlockhash(latestBlockhash, m)
 *   )
 * );
 * ```
 */
export type ProgramTransactionMessage = TransactionMessage &
  TransactionMessageWithSigners;

/**
 * The namespace provides functions to build transaction messages for each
 * method of a program.
 *
 * ## Usage
 *
 * ```javascript
 * program.transaction.<method>(...args, ctx);
 * ```
 *
 * ## Parameters
 *
 * 1. `args` - The positional arguments for the program. The type and number
 *    of these arguments depend on the program being used.
 * 2. `ctx`  - [[Context]] non-argument parameters to pass to the method.
 *    Always the last parameter in the method call.
 *
 * ## Example
 *
 * To create a transaction message for the `increment` method above,
 *
 * ```javascript
 * const message = await program.transaction.increment({
 *   accounts: {
 *     counter,
 *   },
 * });
 * ```
 */
export type TransactionNamespace<
  IDL extends Idl = Idl,
  I extends AllInstructions<IDL> = AllInstructions<IDL>
> = MakeInstructionsNamespace<IDL, I, ProgramTransactionMessage>;

/**
 * Tx is a function to create a transaction message for a given program
 * instruction.
 */
export type TransactionFn<
  IDL extends Idl = Idl,
  I extends AllInstructions<IDL> = AllInstructions<IDL>
> = InstructionContextFn<IDL, I, ProgramTransactionMessage>;
