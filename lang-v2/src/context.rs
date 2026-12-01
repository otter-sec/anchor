use {
    crate::{CpiHandle, Vec},
    pinocchio::{account::AccountView, address::Address},
    solana_program_error::ProgramError,
};

/// Instruction-scoped context passed to every handler. Holds the
/// declared accounts, program_id, PDA bumps, and access to trailing accounts.
pub struct Context<'a, T: Bumps> {
    /// Program id as a reference — lives for the whole instruction
    /// since it comes from the entrypoint's input buffer.
    pub program_id: &'a Address,

    /// Declared accounts (the `#[derive(Accounts)]` struct).
    pub accounts: T,

    /// Bump seeds found during constraint validation. Provided as a
    /// convenience so handlers don't have to recalculate bump seeds or
    /// pass them in as arguments.
    pub bumps: T::Bumps,

    remaining_accounts: &'a [AccountView],
}

impl<'a, T: Bumps> Context<'a, T> {
    #[doc(hidden)]
    #[inline(always)]
    pub fn new(
        program_id: &'a Address,
        accounts: T,
        bumps: T::Bumps,
        remaining_accounts: &'a [AccountView],
    ) -> Self {
        Self {
            program_id,
            accounts,
            bumps,
            remaining_accounts,
        }
    }

    /// Returns trailing accounts beyond the declared `T` fields.
    ///
    /// A trailing account can alias a declared account. The views are raw,
    /// so aliasing is only rejected when a conflicting borrow is taken:
    /// loading a view through an account wrapper, borrowing its data, or
    /// passing it to a CPI fails while a declared wrapper holds a
    /// conflicting borrow of the same account.
    /// The returned lifetime is tied to the instruction input, not the
    /// mutable borrow of `Context`, so callers can inspect trailing accounts
    /// and then update their declared accounts in the same handler.
    pub fn remaining_accounts(&mut self) -> &'a [AccountView] {
        self.remaining_accounts
    }

    /// Build CPI handles for all remaining accounts while preserving each
    /// account's transaction writable and signer flags.
    ///
    /// Call [`crate::CpiHandle::into_readonly`] on handles that do not need
    /// writable access in the target program.
    pub fn remaining_cpi_handles_preserving_flags(
        &mut self,
    ) -> Result<Vec<CpiHandle<'a>>, ProgramError> {
        let accounts = self.remaining_accounts();
        let mut handles = Vec::try_with_capacity(accounts.len())?;
        for account in accounts {
            let handle = if account.is_writable() {
                CpiHandle::writable_with_borrow_check(account, true)
            } else {
                CpiHandle::readonly(account)
            };
            handles
                .try_push(handle)
                .map_err(|_| ProgramError::InvalidArgument)?;
        }
        Ok(handles)
    }
}

/// Trait linking an accounts struct to its generated bumps struct.
pub trait Bumps {
    type Bumps;
}
