import {
  AccountMeta,
  Address,
  Instruction,
  Signature,
  TransactionSigner,
  TransactionVersion,
} from "@solana/kit";
import { AccountsCoder } from "../../coder/index.js";
import {
  Idl,
  IdlInstructionAccount,
  IdlInstructionAccountItem,
  IdlInstructionAccounts,
  IdlTypeDef,
} from "../../idl.js";
import Provider, { ConfirmOptions } from "../../provider.js";
import {
  AccountsGeneric,
  AccountsResolver,
  CustomAccountResolver,
} from "../accounts-resolver.js";
import { AddressInput, hasToBase58, toAddress } from "../common.js";
import { Accounts } from "../context.js";
import { InstructionFn } from "./instruction.js";
import { RpcFn } from "./rpc.js";
import { SimulateFn, SimulateResponse } from "./simulate.js";
import { ProgramTransactionMessage, TransactionFn } from "./transaction.js";
import {
  AllInstructions,
  InstructionAccountAddresses,
  MakeMethodsNamespace,
  MethodsFn,
} from "./types.js";
import { ViewFn } from "./views.js";

export type MethodsNamespace<
  IDL extends Idl = Idl,
  I extends AllInstructions<IDL> = AllInstructions<IDL>
> = MakeMethodsNamespace<IDL, I>;

export class MethodsBuilderFactory {
  public static build<IDL extends Idl, I extends AllInstructions<IDL>>(
    provider: Provider,
    programAddress: Address,
    idlIx: AllInstructions<IDL>,
    ixFn: InstructionFn<IDL>,
    txFn: TransactionFn<IDL>,
    rpcFn: RpcFn<IDL>,
    simulateFn: SimulateFn<IDL>,
    viewFn: ViewFn<IDL> | undefined,
    accountsCoder: AccountsCoder,
    idlTypes: IdlTypeDef[],
    customResolver?: CustomAccountResolver<IDL>
  ): MethodsFn<IDL, I, MethodsBuilder<IDL, I>> {
    return (...args) =>
      new MethodsBuilder(
        args,
        ixFn,
        txFn,
        rpcFn,
        simulateFn,
        viewFn,
        provider,
        programAddress,
        idlIx,
        accountsCoder,
        idlTypes,
        customResolver
      );
  }
}

/**
 * Accounts the caller must provide to `accounts()`: every account the
 * resolver cannot fill in itself. Takes the instruction's account list as a
 * tuple so that adjacency can be inspected.
 */
type ResolvedAccounts<Accounts extends readonly IdlInstructionAccountItem[]> =
  PartialUndefined<ResolvedAccountsRecursive<Accounts>>;

type ResolvedAccountsRecursive<
  Accounts extends readonly IdlInstructionAccountItem[]
> = OmitNever<{
  [N in Accounts[number]["name"]]: ResolvedAccount<
    Accounts[number] & { name: N },
    EventCpiAccountNames<Accounts>
  >;
}>;

/**
 * Names of the event CPI accounts the resolver fills in, mirroring
 * `AccountsResolver.resolveEventCpi`: only an `eventAuthority` immediately
 * followed by `program` counts, so an unrelated account of either name stays
 * required. Keep the two in sync.
 */
type EventCpiAccountNames<
  Accounts extends readonly IdlInstructionAccountItem[]
> = Accounts extends readonly [
  infer Head extends IdlInstructionAccountItem,
  infer Next extends IdlInstructionAccountItem,
  ...infer Rest extends readonly IdlInstructionAccountItem[]
]
  ? Head extends { name: "eventAuthority" }
    ? Next extends { name: "program" }
      ? "eventAuthority" | "program"
      : EventCpiAccountNames<[Next, ...Rest]>
    : EventCpiAccountNames<[Next, ...Rest]>
  : never;

type ResolvedAccount<
  A extends IdlInstructionAccountItem,
  EventCpi extends string
> = A extends IdlInstructionAccounts
  ? // A composite whose accounts all resolve is itself omittable.
    keyof ResolvedAccountsRecursive<A["accounts"]> extends never
    ? never
    : ResolvedAccountsRecursive<A["accounts"]>
  : A extends NonNullable<Pick<IdlInstructionAccount, "address">>
  ? never
  : A extends NonNullable<Pick<IdlInstructionAccount, "pda">>
  ? never
  : A extends NonNullable<Pick<IdlInstructionAccount, "relations">>
  ? never
  : A extends { name: EventCpi }
  ? never
  : A extends { signer: true }
  ? AddressInput | undefined
  : PartialAccount<A>;

type PartialUndefined<
  T,
  P extends keyof T = {
    [K in keyof T]: undefined extends T[K] ? K : never;
  }[keyof T]
> = Partial<Pick<T, P>> & Pick<T, Exclude<keyof T, P>>;

type OmitNever<T extends Record<string, any>> = {
  [K in keyof T as T[K] extends never ? never : K]: T[K];
};

export type PartialAccounts<
  A extends IdlInstructionAccountItem = IdlInstructionAccountItem
> = Partial<{
  [N in A["name"]]: PartialAccount<A & { name: N }>;
}>;

type PartialAccount<
  A extends IdlInstructionAccountItem = IdlInstructionAccountItem
> = A extends IdlInstructionAccounts
  ? PartialAccounts<A["accounts"][number]>
  : A extends { optional: true }
  ? AddressInput | null
  : AddressInput;

export function isPartialAccounts(
  partialAccount: any
): partialAccount is PartialAccounts {
  return (
    typeof partialAccount === "object" &&
    partialAccount !== null &&
    !hasToBase58(partialAccount) // Ensures not a legacy public key
  );
}

export function flattenPartialAccounts<A extends IdlInstructionAccountItem>(
  partialAccounts: PartialAccounts<A>,
  throwOnNull: boolean
): AccountsGeneric {
  const toReturn: AccountsGeneric = {};
  for (const accountName in partialAccounts) {
    const account = partialAccounts[accountName];
    if (account === null) {
      if (throwOnNull)
        throw new Error(
          "Failed to resolve optionals due to IDL type mismatch with input accounts!"
        );
      continue;
    }
    toReturn[accountName] = isPartialAccounts(account)
      ? flattenPartialAccounts(account, true)
      : toAddress(account);
  }
  return toReturn;
}

export class MethodsBuilder<
  IDL extends Idl,
  I extends AllInstructions<IDL>,
  A extends I["accounts"][number] = I["accounts"][number]
> {
  private _accounts: AccountsGeneric = {};
  private _remainingAccounts: Array<AccountMeta> = [];
  private _signers: Array<TransactionSigner> = [];
  private _preInstructions: Array<Instruction> = [];
  private _postInstructions: Array<Instruction> = [];
  private _accountsResolver: AccountsResolver<IDL>;
  private _resolveAccounts: boolean = true;
  private _transactionVersion?: TransactionVersion;

  constructor(
    private _args: Array<any>,
    private _ixFn: InstructionFn<IDL>,
    private _txFn: TransactionFn<IDL>,
    private _rpcFn: RpcFn<IDL>,
    private _simulateFn: SimulateFn<IDL>,
    private _viewFn: ViewFn<IDL> | undefined,
    provider: Provider,
    programAddress: Address,
    idlIx: AllInstructions<IDL>,
    accountsCoder: AccountsCoder,
    idlTypes: IdlTypeDef[],
    customResolver?: CustomAccountResolver<IDL>
  ) {
    this._accountsResolver = new AccountsResolver(
      _args,
      this._accounts,
      provider,
      programAddress,
      idlIx,
      accountsCoder,
      idlTypes,
      customResolver
    );
  }

  public args(args: Array<any>): void {
    this._args = args;
    this._accountsResolver.args(args);
  }

  /**
   * Set instruction accounts with account resolution.
   *
   * This method only accepts accounts that cannot be resolved.
   *
   * See {@link accountsPartial} for overriding the account resolution or
   * {@link accountsStrict} for strictly specifying all accounts.
   */
  public accounts(accounts: ResolvedAccounts<I["accounts"]>) {
    // @ts-ignore
    return this.accountsPartial(accounts);
  }

  /**
   * Set instruction accounts with account resolution.
   *
   * There is no functional difference between this method and {@link accounts}
   * method, the only difference is this method allows specifying all accounts
   * even if they can be resolved. On the other hand, {@link accounts} method
   * doesn't accept accounts that can be resolved.
   */
  public accountsPartial(accounts: PartialAccounts<A>) {
    this._resolveAccounts = true;
    this._accountsResolver.resolveOptionals(accounts);
    return this;
  }

  /**
   * Set instruction accounts without account resolution.
   *
   * All accounts strictly need to be specified when this method is used.
   *
   * See {@link accounts} and {@link accountsPartial} methods for automatically
   * resolving accounts.
   *
   * @param accounts instruction accounts
   */
  public accountsStrict(accounts: Accounts<A>) {
    this._resolveAccounts = false;
    this._accountsResolver.resolveOptionals(accounts);
    return this;
  }

  /**
   * Set instruction signers.
   *
   * Note that calling this method appends the given signers to the existing
   * signers (instead of overriding them).
   *
   * @param signers signers to append
   */
  public signers(signers: Array<TransactionSigner>) {
    this._signers = this._signers.concat(signers);
    return this;
  }

  /**
   * Set remaining accounts.
   *
   * Note that calling this method appends the given accounts to the existing
   * remaining accounts (instead of overriding them).
   *
   * @param accounts remaining accounts
   */
  public remainingAccounts(accounts: Array<AccountMeta>) {
    this._remainingAccounts = this._remainingAccounts.concat(accounts);
    return this;
  }

  /**
   * Set previous instructions.
   *
   * See {@link postInstructions} to set the post instructions instead.
   *
   * @param ixs instructions
   * @param prepend whether to prepend to the existing previous instructions
   */
  public preInstructions(ixs: Array<Instruction>, prepend = false) {
    if (prepend) {
      this._preInstructions = ixs.concat(this._preInstructions);
    } else {
      this._preInstructions = this._preInstructions.concat(ixs);
    }
    return this;
  }

  /**
   * Set post instructions.
   *
   * See {@link preInstructions} to set the previous instructions instead.
   *
   * @param ixs instructions
   */
  public postInstructions(ixs: Array<Instruction>) {
    this._postInstructions = this._postInstructions.concat(ixs);
    return this;
  }

  /**
   * Set the version of the transaction message, overriding the provider's
   * `transactionVersion`: `1` for `AnchorProvider` by default, else `0`.
   * Without it, instructions using the compute budget program are built into
   * a version 0 message, as version 1 messages ignore them.
   *
   * Version `1` messages cannot use address lookup tables and may not be
   * supported by every wallet; use `0` in those cases. Requesting `1` for a
   * message with compute budget instructions throws.
   *
   * @param version transaction message version
   */
  public transactionVersion(version: TransactionVersion) {
    this._transactionVersion = version;
    return this;
  }

  /**
   * Get the addresses of the instruction accounts.
   *
   * The return type is an object with account names as keys and their
   * addresses as their values.
   *
   * Note that an account address is `undefined` if the account hasn't yet
   * been specified or resolved.
   */
  public async addresses(): Promise<
    Partial<InstructionAccountAddresses<IDL, I>>
  > {
    if (this._resolveAccounts) {
      await this._accountsResolver.resolve();
    }
    // @ts-ignore
    return this._accounts;
  }

  /**
   * Create an instruction based on the current configuration.
   *
   * See {@link transactionMessage} to create a transaction message instead.
   *
   * @returns the instruction
   */
  public async instruction(): Promise<Instruction> {
    if (this._resolveAccounts) {
      await this._accountsResolver.resolve();
    }

    // @ts-ignore
    return this._ixFn(...this._args, {
      accounts: this._accounts,
      signers: this._signers,
      remainingAccounts: this._remainingAccounts,
      preInstructions: this._preInstructions,
      postInstructions: this._postInstructions,
    });
  }

  /**
   * Create a transaction message based on the current configuration.
   *
   * The message carries the instructions and signers but no fee payer nor
   * lifetime: the provider sets both when sending, and when signing
   * manually they must be set before compiling. Use {@link rpc} to
   * conveniently send and confirm the configured transaction instead.
   *
   * See {@link instruction} to only create an instruction instead.
   *
   * @returns the transaction message
   */
  public async transactionMessage(): Promise<ProgramTransactionMessage> {
    if (this._resolveAccounts) {
      await this._accountsResolver.resolve();
    }

    // @ts-ignore
    return this._txFn(...this._args, {
      accounts: this._accounts,
      signers: this._signers,
      remainingAccounts: this._remainingAccounts,
      preInstructions: this._preInstructions,
      postInstructions: this._postInstructions,
      transactionVersion: this._transactionVersion,
    });
  }

  /**
   * Simulate the configured transaction.
   *
   * @param options confirmation options
   * @returns the simulation response
   */
  public async simulate(options?: ConfirmOptions): Promise<SimulateResponse> {
    if (this._resolveAccounts) {
      await this._accountsResolver.resolve();
    }

    // @ts-ignore
    return this._simulateFn(...this._args, {
      accounts: this._accounts,
      signers: this._signers,
      remainingAccounts: this._remainingAccounts,
      preInstructions: this._preInstructions,
      postInstructions: this._postInstructions,
      transactionVersion: this._transactionVersion,
      options,
    });
  }

  /**
   * View the configured transaction.
   *
   * Note that to use this method, the instruction needs to return a value and
   * all its accounts must be read-only.
   *
   * @param options confirmation options
   * @returns the return value of the instruction
   */
  public async view(options?: ConfirmOptions): Promise<any> {
    if (this._resolveAccounts) {
      await this._accountsResolver.resolve();
    }

    if (!this._viewFn) {
      throw new Error(
        [
          "Method does not support views.",
          "The instruction should return a value, and its accounts must be read-only",
        ].join(" ")
      );
    }

    // @ts-ignore
    return this._viewFn(...this._args, {
      accounts: this._accounts,
      signers: this._signers,
      remainingAccounts: this._remainingAccounts,
      preInstructions: this._preInstructions,
      postInstructions: this._postInstructions,
      transactionVersion: this._transactionVersion,
      options,
    });
  }

  /**
   * Send and confirm the configured transaction.
   *
   * See {@link rpcAndAddresses} to both send the transaction and get the
   * resolved account addresses.
   *
   * @param options confirmation options
   * @returns the transaction signature
   */
  public async rpc(options?: ConfirmOptions): Promise<Signature> {
    if (this._resolveAccounts) {
      await this._accountsResolver.resolve();
    }

    // @ts-ignore
    return this._rpcFn(...this._args, {
      accounts: this._accounts,
      signers: this._signers,
      remainingAccounts: this._remainingAccounts,
      preInstructions: this._preInstructions,
      postInstructions: this._postInstructions,
      transactionVersion: this._transactionVersion,
      options,
    });
  }

  /**
   * Conveniently call both {@link rpc} and {@link addresses} methods.
   *
   * @param options confirmation options
   * @returns the transaction signature and account addresses
   */
  public async rpcAndAddresses(options?: ConfirmOptions): Promise<{
    signature: Signature;
    addresses: InstructionAccountAddresses<IDL, I>;
  }> {
    return {
      signature: await this.rpc(options),
      addresses: (await this.addresses()) as Required<
        InstructionAccountAddresses<IDL, I>
      >,
    };
  }

  /**
   * Get instruction information necessary to include the instruction inside a
   * transaction.
   *
   * # Example
   *
   * ```ts
   * const { instruction, signers, addresses } = await method.prepare();
   * ```
   */
  public async prepare(): Promise<{
    instruction: Instruction;
    signers: TransactionSigner[];
    addresses: Partial<InstructionAccountAddresses<IDL, I>>;
  }> {
    return {
      instruction: await this.instruction(),
      signers: this._signers,
      addresses: await this.addresses(),
    };
  }
}
