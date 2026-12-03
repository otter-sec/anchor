use {
    crate::context::{Bumps, Context},
    pinocchio::{account::AccountView, address::Address},
    solana_program_error::ProgramError,
};

/// Dispatch from the SBF loader's r1 and r2 input pointers.
///
/// # Safety
/// Both pointers must come from the same invocation. The SBF runtime must
/// provide the SIMD-0449 account pointer table.
#[doc(hidden)]
#[inline(always)]
pub unsafe fn dispatch_entrypoint(
    input: *mut u8,
    instruction_data: *const u8,
    dispatch: impl FnOnce(&Address, &[AccountView], &[u8]) -> u64,
) -> u64 {
    // Pinocchio prepares the views and records their original data lengths.
    let mut status = 0;
    pinocchio::entrypoint::process_program_input(
        input,
        instruction_data.cast_mut(),
        |id, views, data| {
            status = dispatch(id, views, data);
            Ok(())
        },
    );
    status
}

/// Trait that `#[derive(Accounts)]` implements on account structs.
pub trait TryAccounts: Bumps + Sized {
    /// Number of account views expected by the dispatcher, including nested groups.
    #[doc(hidden)]
    const HEADER_SIZE: usize;

    /// Parsed instruction args carried alongside validated accounts.
    /// Accounts structs without `#[instruction(...)]` use `()`.
    type IxArgs<'ix>;

    /// Validate the provided account views and apply their update constraints.
    fn try_accounts<'ix>(
        program_id: &Address,
        views: &[AccountView],
        ix_data: &'ix [u8],
    ) -> Result<(Self, Self::Bumps, Self::IxArgs<'ix>), ProgramError>;

    /// Validation-only account construction path used by the dispatcher so it
    /// can run `update(...)` hooks after access-control. Manual callers should
    /// continue to use [`Self::try_accounts`], which preserves the historical
    /// "validate + update" behavior by default.
    #[doc(hidden)]
    #[inline(always)]
    fn validate_accounts<'ix>(
        program_id: &Address,
        views: &[AccountView],
        ix_data: &'ix [u8],
    ) -> Result<(Self, Self::Bumps, Self::IxArgs<'ix>), ProgramError> {
        Self::try_accounts(program_id, views, ix_data)
    }

    #[doc(hidden)]
    fn update_accounts(&mut self) -> Result<(), ProgramError>;

    #[doc(hidden)]
    fn exit_accounts<'ix>(&mut self, ix_data: &'ix [u8]) -> Result<(), ProgramError>;
}

/// Run a handler inside a fully-constructed [`Context`].
///
/// Splits the runtime account views into declared and trailing accounts.
#[doc(hidden)]
#[inline(always)]
pub fn run_handler<'a, T: TryAccounts, R>(
    program_id: &'a Address,
    views: &'a [AccountView],
    ix_data: &'a [u8],
    handler: impl FnOnce(&mut Context<'a, T>, T::IxArgs<'a>) -> Result<R, ProgramError>,
) -> Result<R, ProgramError> {
    let (declared, remaining) = views
        .split_at_checked(T::HEADER_SIZE)
        .ok_or(crate::ErrorCode::AccountNotEnoughKeys)?;
    let (ctx_accounts, bumps, ix_args) = T::validate_accounts(program_id, declared, ix_data)?;
    let mut ctx = Context::new(program_id, ctx_accounts, bumps, remaining);
    let result = handler(&mut ctx, ix_args)?;
    ctx.accounts.exit_accounts(ix_data)?;
    Ok(result)
}
