#![cfg(feature = "lazy-account")]

use {
    anchor_lang::{__private::Lazy, prelude::*, Discriminator},
    std::cell::Cell,
};

declare_id!("Fg6PaFpoGXkYsidMpWTK6W2BeZ7FEfcYkg476zPFsLnS");

thread_local! {
    static SIZE_OF_CALLS: Cell<usize> = const { Cell::new(0) };
}

/// A variable-size type that counts how many times its size is looked up.
#[derive(Clone, Debug, PartialEq)]
pub struct Counted(String);

impl AnchorSerialize for Counted {
    fn serialize<W: std::io::Write>(&self, writer: &mut W) -> std::io::Result<()> {
        AnchorSerialize::serialize(&self.0, writer)
    }
}

impl AnchorDeserialize for Counted {
    fn deserialize_reader<R: std::io::Read>(reader: &mut R) -> std::io::Result<Self> {
        String::deserialize_reader(reader).map(Self)
    }
}

impl Lazy for Counted {
    fn size_of(buf: &[u8]) -> usize {
        SIZE_OF_CALLS.set(SIZE_OF_CALLS.get() + 1);
        String::size_of(buf)
    }
}

#[account]
#[derive(Debug, PartialEq)]
pub struct ManyUnsized {
    a: Counted,
    b: Counted,
    c: u64,
    d: Counted,
    e: Counted,
    f: Counted,
    g: Counted,
    h: Counted,
    i: Counted,
    j: u8,
}

fn many_unsized() -> ManyUnsized {
    // Give every field a different length, so that a wrong offset can't go unnoticed
    let counted = |len| Counted("x".repeat(len));
    ManyUnsized {
        a: counted(1),
        b: counted(2),
        c: 3,
        d: counted(4),
        e: counted(5),
        f: counted(6),
        g: counted(7),
        h: counted(8),
        i: counted(0),
        j: 9,
    }
}

fn with_lazy_account(f: impl FnOnce(&LazyAccount<'static, ManyUnsized>)) {
    let mut data = ManyUnsized::DISCRIMINATOR.to_vec();
    many_unsized().serialize(&mut data).unwrap();
    let info: &'static AccountInfo<'static> = Box::leak(Box::new(AccountInfo::new(
        Box::leak(Box::new(Pubkey::new_unique())),
        false,
        true,
        Box::leak(Box::new(1)),
        data.leak(),
        &ID,
        false,
    )));
    f(&LazyAccount::try_from(info).unwrap());
}

#[test]
fn offset_looks_up_each_previous_size_once() {
    with_lazy_account(|account| {
        SIZE_OF_CALLS.set(0);
        assert_eq!(*account.load_j().unwrap(), 9);
        // There are 8 variable-size fields before `j`
        assert_eq!(SIZE_OF_CALLS.get(), 8);
    });
}

#[test]
fn loads_each_field() {
    let expected = many_unsized();
    // Load each field from a new account, so that no field is already initialized
    macro_rules! assert_loads {
        ($($load:ident => $field:ident),* $(,)?) => {
            $(with_lazy_account(|account| {
                assert_eq!(*account.$load().unwrap(), expected.$field);
            });)*
        };
    }
    assert_loads!(
        load_a => a,
        load_b => b,
        load_c => c,
        load_d => d,
        load_e => e,
        load_f => f,
        load_g => g,
        load_h => h,
        load_i => i,
        load_j => j,
    );
}
