use anchor_lang::{prelude::*, AccountDeserialize};

declare_id!("Fg6PaFpoGXkYsidMpWTK6W2BeZ7FEfcYkg476zPFsLnS");

#[account(zero_copy)]
#[derive(Debug)]
pub struct UnalignedZeroCopy {
    pub value: u128,
}

#[account(zero_copy(unsafe), discriminator = [1])]
pub struct ShortDiscriminator {
    pub value: u8,
}

// Explicit bytemuck derives must suppress the injected ones (E0119 otherwise).
#[account(zero_copy)]
#[derive(bytemuck::Pod, bytemuck::Zeroable)]
pub struct ExplicitBytemuckDerives {
    pub value: u64,
}

// Deriving only Zeroable must still get Pod injected. Compile-only check.
#[account(zero_copy)]
#[derive(bytemuck::Zeroable)]
pub struct OnlyZeroableDerived {
    pub value: u64,
}

mod reexport {
    pub use bytemuck;
}

// Re-exported bytemuck paths count as explicit derives too.
#[account(zero_copy)]
#[derive(crate::reexport::bytemuck::Pod, crate::reexport::bytemuck::Zeroable)]
pub struct ReexportedBytemuckDerives {
    pub value: u64,
}

#[test]
fn zero_copy_accepts_explicit_bytemuck_derives() {
    let account = ExplicitBytemuckDerives { value: 7 };
    let bytes = anchor_lang::__private::bytemuck::bytes_of(&account);
    assert_eq!(bytes, 7u64.to_le_bytes());
}

#[cfg(feature = "idl-build")]
#[test]
fn zero_copy_idl_serialization_ignores_derive_spelling() {
    use anchor_lang::idl::{types::IdlSerialization, IdlBuild};

    for ty in [
        UnalignedZeroCopy::create_type(),
        ExplicitBytemuckDerives::create_type(),
        ReexportedBytemuckDerives::create_type(),
    ] {
        assert!(matches!(
            ty.unwrap().serialization,
            IdlSerialization::Bytemuck
        ));
    }
}

#[test]
fn zero_copy_try_deserialize_handles_unaligned_bytes() {
    let account = UnalignedZeroCopy { value: 42 };
    let mut raw = Vec::with_capacity(
        1 + UnalignedZeroCopy::DISCRIMINATOR.len() + core::mem::size_of::<UnalignedZeroCopy>(),
    );
    raw.push(0);
    raw.extend_from_slice(UnalignedZeroCopy::DISCRIMINATOR);
    raw.extend_from_slice(anchor_lang::__private::bytemuck::bytes_of(&account));

    let mut data: &[u8] = &raw[1..];
    let deserialized = UnalignedZeroCopy::try_deserialize(&mut data).unwrap();

    assert_eq!(deserialized.value, account.value);
}

#[test]
fn zero_copy_try_deserialize_unchecked_rejects_invalid_lengths() {
    const DISC_LEN: usize = UnalignedZeroCopy::DISCRIMINATOR.len();
    const ACCOUNT_LEN: usize = DISC_LEN + core::mem::size_of::<UnalignedZeroCopy>();
    let bytes = [0; ACCOUNT_LEN + 1];
    let expected = Error::from(ErrorCode::AccountDidNotDeserialize);

    for len in [0, DISC_LEN - 1, DISC_LEN, ACCOUNT_LEN - 1, ACCOUNT_LEN + 1] {
        let result = UnalignedZeroCopy::try_deserialize_unchecked(&mut &bytes[..len]);
        assert_eq!(result.unwrap_err(), expected, "account data length {len}");
    }
}

#[test]
fn zero_copy_try_deserialize_unchecked_skips_custom_discriminator() {
    let account = ShortDiscriminator::try_deserialize_unchecked(&mut &[0, 42][..]).unwrap();
    assert_eq!(account.value, 42);
}
