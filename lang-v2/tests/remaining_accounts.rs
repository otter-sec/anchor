use {
    anchor_lang::{
        solana_program::{
            instruction::{AccountMeta, Instruction},
            program,
        },
        testing::AccountBuffer,
        AccountViewCompat, Bumps, Context,
    },
    solana_address::Address,
    solana_program_error::ProgramError,
};

struct DummyHeader;
impl Bumps for DummyHeader {
    type Bumps = ();
}

const PROGRAM_ID: Address = Address::new_from_array([0x42; 32]);
const OWNER: [u8; 32] = [0xAA; 32];

fn account(
    address_byte: u8,
    data_len: usize,
    is_signer: bool,
    is_writable: bool,
) -> AccountBuffer<128> {
    let buffer = AccountBuffer::new();
    buffer.init(
        [address_byte; 32],
        OWNER,
        data_len,
        is_signer,
        is_writable,
        false,
    );
    buffer
}

#[test]
fn remaining_accounts_returns_the_same_trailing_slice() {
    let first = account(1, 0, false, false);
    let second = account(2, 16, false, false);
    let third = account(3, 0, false, false);
    let views = unsafe { [first.view(), second.view(), third.view()] };
    let mut ctx = Context::new(&PROGRAM_ID, DummyHeader, (), &views[1..]);

    let remaining = ctx.remaining_accounts();
    assert_eq!(remaining.len(), 2);
    assert_eq!(remaining[0].key().to_bytes(), [2; 32]);
    assert_eq!(remaining[1].key().to_bytes(), [3; 32]);
    assert!(!remaining[0].data_is_empty());
    assert_eq!(remaining[0].try_data_len().unwrap(), 16);
    assert_eq!(remaining[0].try_borrow_data().unwrap().len(), 16);
    let mut first_remaining = remaining[0];
    assert_eq!(first_remaining.try_borrow_mut_data().unwrap().len(), 16);
    assert!(core::ptr::eq(remaining, ctx.remaining_accounts()));
}

#[test]
fn remaining_accounts_returns_empty_when_nothing_trails() {
    let mut ctx = Context::new(&PROGRAM_ID, DummyHeader, (), &[]);
    assert!(ctx.remaining_accounts().is_empty());
}

#[test]
fn remaining_cpi_handles_preserve_transaction_flags() {
    let writable = account(1, 0, false, true);
    let signer = account(2, 0, true, false);
    let views = unsafe { [writable.view(), signer.view()] };
    let mut ctx = Context::new(&PROGRAM_ID, DummyHeader, (), &views);
    let handles = ctx.remaining_cpi_handles_preserving_flags().unwrap();

    assert_eq!(handles.len(), 2);
    assert!(handles[0].is_writable());
    assert!(!handles[0].is_signer());
    assert!(!handles[1].is_writable());
    assert!(handles[1].is_signer());
}

#[test]
fn remaining_cpi_handles_keep_runtime_borrow_checks() {
    let writable = account(1, 0, false, true);
    let views = [unsafe { writable.view() }];
    let mut ctx = Context::new(&PROGRAM_ID, DummyHeader, (), &views);
    let account = &ctx.remaining_accounts()[0];
    let _borrow = account.try_borrow().unwrap();
    let handles = ctx.remaining_cpi_handles_preserving_flags().unwrap();
    let instruction = Instruction {
        program_id: PROGRAM_ID,
        accounts: vec![AccountMeta::new(*account.address(), false)],
        data: vec![],
    };

    assert_eq!(
        program::invoke(&instruction, &handles).unwrap_err(),
        ProgramError::AccountBorrowFailed,
    );
}

#[test]
fn remaining_alias_shares_borrow_state_with_declared_view() {
    let buffer = account(1, 8, false, true);
    let mut declared = unsafe { buffer.view() };
    let views = [declared];
    let declared_address = *declared.address();
    let guard = declared.try_borrow_mut().expect("declared borrow");
    let mut ctx = Context::new(&PROGRAM_ID, DummyHeader, (), &views);

    let remaining = ctx.remaining_accounts();
    assert_eq!(*remaining[0].address(), declared_address);
    assert_eq!(
        remaining[0].try_borrow().err(),
        Some(ProgramError::AccountBorrowFailed),
        "a remaining alias must observe the declared view's borrow"
    );
    drop(guard);
    assert!(remaining[0].try_borrow().is_ok());
}
