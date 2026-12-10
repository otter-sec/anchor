use anchor_lang::{prelude::*, AccountDeserialize};

declare_id!("Fg6PaFpoGXkYsidMpWTK6W2BeZ7FEfcYkg476zPFsLnS");

#[account]
#[derive(Debug)]
pub struct SmallAccount {
    pub value: u32,
}

#[account(discriminator = [1])]
#[derive(Debug)]
pub struct ShortDiscriminator {
    pub value: u8,
}

// An `init` whose `space` leaves out the discriminator (e.g. `space = 4` for
// this type) deserializes a zeroed account shorter than the discriminator.
#[test]
fn try_deserialize_unchecked_rejects_incomplete_discriminator() {
    const DISC_LEN: usize = SmallAccount::DISCRIMINATOR.len();
    let bytes = [0; DISC_LEN];
    let expected = Error::from(ErrorCode::AccountDidNotDeserialize);

    for len in 0..DISC_LEN {
        let result = SmallAccount::try_deserialize_unchecked(&mut &bytes[..len]);
        assert_eq!(result.unwrap_err(), expected, "account data length {len}");
    }
}

#[test]
fn try_deserialize_unchecked_skips_custom_discriminator() {
    let account = ShortDiscriminator::try_deserialize_unchecked(&mut &[0, 42][..]).unwrap();
    assert_eq!(account.value, 42);
}
