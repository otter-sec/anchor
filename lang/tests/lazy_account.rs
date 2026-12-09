//! `LazyAccount` loads return an error instead of panicking when the account
//! data is shorter than its discriminator or its body is truncated.

#![cfg(feature = "lazy-account")]

use anchor_lang::{accounts::lazy_account::LazyAccount, prelude::*};

declare_id!("Fg6PaFpoGXkYsidMpWTK6W2BeZ7FEfcYkg476zPFsLnS");

#[account]
#[derive(Debug, PartialEq)]
pub struct LazyData {
    pub value: u64,
    pub pair: Pair,
    pub name: String,
    pub flag: Option<u8>,
    pub items: Vec<u16>,
    pub kind: Kind,
    pub tail: u8,
}

#[derive(AnchorSerialize, AnchorDeserialize, Clone, Debug, PartialEq)]
pub struct Pair {
    pub a: u16,
    pub b: u8,
}

#[derive(AnchorSerialize, AnchorDeserialize, Clone, Debug, PartialEq)]
pub enum Kind {
    A,
    B,
}

fn sample() -> LazyData {
    LazyData {
        value: 7,
        pair: Pair { a: 5, b: 6 },
        name: String::from("ab"),
        flag: Some(3),
        items: vec![1, 2],
        kind: Kind::B,
        tail: 9,
    }
}

fn encoded() -> Vec<u8> {
    let mut data = Vec::new();
    sample().try_serialize(&mut data).unwrap();
    data
}

/// Runs `f` on a `LazyAccount` over `data`, skipping the discriminator check
/// as `init` does.
fn with_lazy<R>(mut data: Vec<u8>, f: impl FnOnce(&LazyAccount<LazyData>) -> R) -> R {
    let key = Pubkey::new_unique();
    let owner = crate::ID;
    let mut lamports = 0;
    let info = AccountInfo::new(&key, false, true, &mut lamports, &mut data, &owner, false);
    let account = LazyAccount::try_from_unchecked(&info).unwrap();
    f(&account)
}

fn did_not_deserialize() -> Error {
    ErrorCode::AccountDidNotDeserialize.into()
}

#[test]
fn lazy_account_loads_valid_data() {
    let expected = sample();
    with_lazy(encoded(), |acc| {
        assert_eq!(*acc.load_value().unwrap(), expected.value);
        assert_eq!(*acc.load_pair().unwrap(), expected.pair);
        assert_eq!(*acc.load_name().unwrap(), expected.name);
        assert_eq!(*acc.load_flag().unwrap(), expected.flag);
        assert_eq!(*acc.load_items().unwrap(), expected.items);
        assert_eq!(*acc.load_kind().unwrap(), expected.kind);
        assert_eq!(*acc.load_tail().unwrap(), expected.tail);
    });
    with_lazy(encoded(), |acc| assert_eq!(*acc.load().unwrap(), expected));
}

#[test]
fn lazy_account_rejects_incomplete_discriminator() {
    for len in 0..LazyData::DISCRIMINATOR.len() {
        let data = vec![0; len];
        with_lazy(data.clone(), |acc| {
            assert_eq!(acc.load().unwrap_err(), did_not_deserialize(), "{len}")
        });
        with_lazy(data.clone(), |acc| {
            assert_eq!(
                acc.load_value().unwrap_err(),
                did_not_deserialize(),
                "{len}"
            )
        });
        with_lazy(data.clone(), |acc| {
            assert_eq!(acc.load_name().unwrap_err(), did_not_deserialize(), "{len}")
        });
        with_lazy(data, |acc| {
            assert_eq!(acc.load_tail().unwrap_err(), did_not_deserialize(), "{len}")
        });
    }
}

#[test]
fn lazy_account_field_loads_reject_truncated_body() {
    let full = encoded();
    let disc = LazyData::DISCRIMINATOR.len();
    // Each field's end offset in the encoded account.
    let value_end = disc + 8;
    let pair_end = value_end + 2 + 1;
    let name_end = pair_end + 4 + 2;
    let flag_end = name_end + 1 + 1;
    let items_end = flag_end + 4 + 2 * 2;
    let kind_end = items_end + 1;
    let tail_end = kind_end + 1;
    assert_eq!(tail_end, full.len());

    let expected = sample();
    for len in disc..full.len() {
        let data = full[..len].to_vec();
        let check = |res: Result<bool>, end: usize, field: &str| match res {
            Ok(matches) => assert!(end <= len && matches, "{field} at {len}"),
            Err(err) => {
                assert!(end > len, "{field} at {len}: {err:?}");
                assert_eq!(err, did_not_deserialize(), "{field} at {len}");
            }
        };
        with_lazy(data.clone(), |acc| {
            check(
                acc.load_value().map(|v| *v == expected.value),
                value_end,
                "value",
            )
        });
        with_lazy(data.clone(), |acc| {
            check(
                acc.load_pair().map(|v| *v == expected.pair),
                pair_end,
                "pair",
            )
        });
        with_lazy(data.clone(), |acc| {
            check(
                acc.load_name().map(|v| *v == expected.name),
                name_end,
                "name",
            )
        });
        with_lazy(data.clone(), |acc| {
            check(
                acc.load_flag().map(|v| *v == expected.flag),
                flag_end,
                "flag",
            )
        });
        with_lazy(data.clone(), |acc| {
            check(
                acc.load_items().map(|v| *v == expected.items),
                items_end,
                "items",
            )
        });
        with_lazy(data.clone(), |acc| {
            check(
                acc.load_kind().map(|v| *v == expected.kind),
                kind_end,
                "kind",
            )
        });
        with_lazy(data.clone(), |acc| {
            check(
                acc.load_tail().map(|v| *v == expected.tail),
                tail_end,
                "tail",
            )
        });
        with_lazy(data.clone(), |acc| {
            assert!(acc.load().is_err(), "load at {len}")
        });
        with_lazy(data, |acc| {
            assert!(acc.exit(&crate::ID).is_err(), "exit at {len}")
        });
    }
}

#[test]
fn lazy_account_rejects_oversized_length_prefix() {
    let disc = LazyData::DISCRIMINATOR.len();
    let mut data = encoded();
    // Claim far more `name` bytes than the account holds.
    data[disc + 11..disc + 15].copy_from_slice(&u32::MAX.to_le_bytes());
    with_lazy(data.clone(), |acc| {
        assert_eq!(acc.load_name().unwrap_err(), did_not_deserialize())
    });
    with_lazy(data.clone(), |acc| {
        assert_eq!(acc.load_tail().unwrap_err(), did_not_deserialize())
    });
    with_lazy(data, |acc| assert!(acc.load().is_err()));
}
