//! Token-2022 `PermissionedBurn` extension CPI helpers.
//!
//! A mint with this extension rejects plain `Burn` and `BurnChecked`. Burns go
//! through the extension's own instructions, which also need the mint's
//! permissioned burn authority as a signer.
//!
//! `spl-token-2022-interface` 2 has no builders for these instructions, so the
//! instruction data is encoded here. The layout matches
//! `pinocchio-token-2022`: the extension discriminator, a one byte instruction
//! tag, then the arguments.

extern crate alloc;

use {
    super::common::validate_token_2022_program,
    alloc::{vec, vec::Vec},
    anchor_lang::{CpiContext, CpiHandle, CpiHandleMut, ToCpiAccounts},
    pinocchio::address::Address,
    solana_instruction::{AccountMeta, Instruction},
    solana_program_error::ProgramError,
};

/// Token-2022 `TokenInstruction` tag of the extension.
const PERMISSIONED_BURN_DISCRIMINATOR: u8 = 46;
const INITIALIZE: u8 = 0;
const BURN: u8 = 1;
const BURN_CHECKED: u8 = 2;

#[derive(ToCpiAccounts)]
pub struct PermissionedBurnInitialize<'a> {
    pub mint: CpiHandleMut<'a>,
}

#[derive(ToCpiAccounts)]
pub struct PermissionedBurn<'a> {
    pub account: CpiHandleMut<'a>,
    pub mint: CpiHandleMut<'a>,
    #[signer]
    pub permissioned_burn_authority: CpiHandle<'a>,
    #[signer]
    pub authority: CpiHandle<'a>,
}

#[derive(ToCpiAccounts)]
pub struct PermissionedBurnChecked<'a> {
    pub account: CpiHandleMut<'a>,
    pub mint: CpiHandleMut<'a>,
    #[signer]
    pub permissioned_burn_authority: CpiHandle<'a>,
    #[signer]
    pub authority: CpiHandle<'a>,
}

fn initialize_data(authority: &Address) -> Vec<u8> {
    let mut data = Vec::with_capacity(34);
    data.push(PERMISSIONED_BURN_DISCRIMINATOR);
    data.push(INITIALIZE);
    data.extend_from_slice(authority.as_ref());
    data
}

fn burn_data(amount: u64) -> Vec<u8> {
    let mut data = Vec::with_capacity(10);
    data.push(PERMISSIONED_BURN_DISCRIMINATOR);
    data.push(BURN);
    data.extend_from_slice(&amount.to_le_bytes());
    data
}

fn burn_checked_data(amount: u64, decimals: u8) -> Vec<u8> {
    let mut data = Vec::with_capacity(11);
    data.push(PERMISSIONED_BURN_DISCRIMINATOR);
    data.push(BURN_CHECKED);
    data.extend_from_slice(&amount.to_le_bytes());
    data.push(decimals);
    data
}

fn burn_accounts(
    account: &Address,
    mint: &Address,
    permissioned_burn_authority: &Address,
    authority: &Address,
) -> Vec<AccountMeta> {
    vec![
        AccountMeta::new(*account, false),
        AccountMeta::new(*mint, false),
        AccountMeta::new_readonly(*permissioned_burn_authority, true),
        AccountMeta::new_readonly(*authority, true),
    ]
}

/// Sets the permissioned burn authority on a mint that has not been
/// initialized yet.
pub fn permissioned_burn_initialize<'a>(
    ctx: CpiContext<'a, PermissionedBurnInitialize<'a>>,
    authority: &Address,
) -> Result<(), ProgramError> {
    validate_token_2022_program(ctx.program)?;
    let ix = Instruction {
        program_id: *ctx.program,
        accounts: vec![AccountMeta::new(*ctx.accounts.mint.address(), false)],
        data: initialize_data(authority),
    };
    ctx.invoke_ix(ix)
}

pub fn permissioned_burn<'a>(
    ctx: CpiContext<'a, PermissionedBurn<'a>>,
    amount: u64,
) -> Result<(), ProgramError> {
    validate_token_2022_program(ctx.program)?;
    let ix = Instruction {
        program_id: *ctx.program,
        accounts: burn_accounts(
            ctx.accounts.account.address(),
            ctx.accounts.mint.address(),
            ctx.accounts.permissioned_burn_authority.address(),
            ctx.accounts.authority.address(),
        ),
        data: burn_data(amount),
    };
    ctx.invoke_ix(ix)
}

pub fn permissioned_burn_checked<'a>(
    ctx: CpiContext<'a, PermissionedBurnChecked<'a>>,
    amount: u64,
    decimals: u8,
) -> Result<(), ProgramError> {
    validate_token_2022_program(ctx.program)?;
    let ix = Instruction {
        program_id: *ctx.program,
        accounts: burn_accounts(
            ctx.accounts.account.address(),
            ctx.accounts.mint.address(),
            ctx.accounts.permissioned_burn_authority.address(),
            ctx.accounts.authority.address(),
        ),
        data: burn_checked_data(amount, decimals),
    };
    ctx.invoke_ix(ix)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn initialize_data_layout() {
        let authority = Address::new_from_array([7; 32]);
        let data = initialize_data(&authority);
        assert_eq!(data.len(), 34);
        assert_eq!(&data[..2], &[46, 0]);
        assert_eq!(&data[2..], &[7; 32]);
    }

    #[test]
    fn burn_data_layout() {
        let data = burn_data(0x0102_0304_0506_0708);
        assert_eq!(
            data.as_slice(),
            &[46, 1, 0x08, 0x07, 0x06, 0x05, 0x04, 0x03, 0x02, 0x01]
        );
    }

    #[test]
    fn burn_checked_data_layout() {
        let data = burn_checked_data(1_000, 6);
        assert_eq!(data.as_slice(), &[46, 2, 0xe8, 0x03, 0, 0, 0, 0, 0, 0, 6]);
    }

    #[test]
    fn burn_accounts_order_and_flags() {
        let keys: [Address; 4] =
            core::array::from_fn(|i| Address::new_from_array([i as u8 + 1; 32]));
        let metas = burn_accounts(&keys[0], &keys[1], &keys[2], &keys[3]);
        let got: Vec<(Address, bool, bool)> = metas
            .iter()
            .map(|m| (m.pubkey, m.is_signer, m.is_writable))
            .collect();
        assert_eq!(
            got.as_slice(),
            &[
                (keys[0], false, true),
                (keys[1], false, true),
                (keys[2], true, false),
                (keys[3], true, false),
            ]
        );
    }
}
