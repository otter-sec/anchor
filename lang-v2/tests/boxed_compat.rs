#![cfg(feature = "compat")]

use anchor_lang::prelude::*;

declare_id!("11111111111111111111111111111111");

#[account]
pub struct Data {
    pub value: u64,
}

#[derive(Accounts)]
pub struct BoxedAccount {
    pub data: Box<Account<Data>>,
}

#[test]
fn boxed_account_compat_surface_compiles() {
    fn assert_account<T: AnchorAccount>() {}
    assert_account::<Box<Account<Data>>>();
    assert_eq!(
        <Box<Account<Data>> as Discriminator>::DISCRIMINATOR,
        Data::DISCRIMINATOR
    );
}
