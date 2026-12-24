use {
    anchor_lang::{
        account,
        accounts::{Account, Slab},
        declare_id,
        testing::AccountBuffer,
        AccountDeserialize, AnchorAccount, Discriminator,
    },
    bytemuck::{checked::CheckedCastError, CheckedBitPattern, NoUninit},
    solana_program_error::ProgramError,
};

declare_id!("11111111111111111111111111111111");

#[repr(u8)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, CheckedBitPattern, NoUninit)]
pub enum Status {
    Open = 1,
    Closed = 2,
}

#[account(checked)]
#[derive(Debug, PartialEq, Eq)]
pub struct Header {
    pub status: Status,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, CheckedBitPattern, NoUninit)]
struct Entry {
    status: Status,
}

const OPEN: Entry = Entry {
    status: Status::Open,
};
const CLOSED: Entry = Entry {
    status: Status::Closed,
};

fn buffer(header: u8, items: &[u8]) -> AccountBuffer<256> {
    let data = [
        Header::DISCRIMINATOR,
        &[header],
        &(items.len() as u32).to_le_bytes(),
        items,
    ]
    .concat();
    let buffer = AccountBuffer::new();
    buffer.init([7; 32], ID.to_bytes(), data.len(), false, true, false);
    buffer.write_data(&data);
    buffer
}

#[test]
fn header_validation_on_load_and_client_deserialization() {
    for (byte, expected) in [(1, Some(Status::Open)), (0, None), (3, None)] {
        let buf = buffer(byte, &[]);
        let view = unsafe { buf.view() };
        for load in [Account::<Header>::load, Account::<Header>::load_mut] {
            assert_eq!(
                load(view).map(|header| header.status),
                expected.ok_or(ProgramError::InvalidAccountData)
            );
            assert!(view.check_borrow_mut().is_ok());
        }
        let full = [Header::DISCRIMINATOR, &[byte, 99]].concat();
        for decode in [Header::try_deserialize, Header::try_deserialize_unchecked] {
            let mut cursor = full.as_slice();
            assert_eq!(
                decode(&mut cursor).map(|header| header.status),
                expected.ok_or(ProgramError::InvalidAccountData)
            );
            assert_eq!(
                cursor,
                if expected.is_some() {
                    &[99]
                } else {
                    full.as_slice()
                }
            );
        }
    }
}

#[test]
fn live_header_is_checked_across_cpi() {
    let buf = buffer(1, &[]);
    let mut header = Account::<Header>::load_mut(unsafe { buf.view() }).unwrap();
    assert_eq!(header.status, Status::Open);
    let _ = header.cpi_handle_mut();
    // Simulate the account bytes returned by the runtime.
    buf.write_data(&[Header::DISCRIMINATOR, &[0]].concat());
    assert!(std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| header.status)).is_err());
    assert_eq!(
        header.revalidate_after_cpi(),
        Err(ProgramError::InvalidAccountData)
    );
    assert!(std::panic::catch_unwind(
        std::panic::AssertUnwindSafe(|| header.status = Status::Open)
    )
    .is_err());
    buf.write_data(&[Header::DISCRIMINATOR, &[2]].concat());
    header.revalidate_after_cpi().unwrap();
    assert_eq!(header.status, Status::Closed);
}

#[test]
fn tail_checks_selected_items_and_repairs_slots_without_reading_them() {
    let buf = buffer(1, &[1, 0, 2]);
    let mut slab = Slab::<Header, Entry>::load_mut(unsafe { buf.view() }).unwrap();
    assert_eq!(slab.try_first(), Ok(Some(&OPEN)));
    assert_eq!(slab.try_last(), Ok(Some(&CLOSED)));
    assert_eq!(slab.try_get(usize::MAX), Ok(None));
    assert_eq!(
        slab.try_get_mut(1),
        Err(CheckedCastError::InvalidBitPattern)
    );
    assert_eq!(
        slab.as_checked_slice(),
        Err(CheckedCastError::InvalidBitPattern)
    );
    assert_eq!(
        slab.as_checked_mut_slice(),
        Err(CheckedCastError::InvalidBitPattern)
    );
    assert_eq!(
        slab.try_swap_remove(1),
        Err(CheckedCastError::InvalidBitPattern)
    );
    assert_eq!(slab.len(), 3);
    assert_eq!(
        slab.set(usize::MAX, OPEN),
        Err(ProgramError::InvalidArgument)
    );
    slab.set(1, OPEN).unwrap();
    assert_eq!(slab.as_checked_slice().unwrap(), &[OPEN, OPEN, CLOSED]);
    assert_eq!(slab.try_swap_remove(0), Ok(Some(OPEN)));
    assert_eq!(slab.as_checked_slice().unwrap(), &[CLOSED, OPEN]);
    assert_eq!(slab.try_pop(), Ok(Some(OPEN)));
    slab.try_push(CLOSED).unwrap();
    assert_eq!(slab.try_get(1), Ok(Some(&CLOSED)));
}

#[test]
fn invalid_last_item_survives_failed_removal() {
    let buf = buffer(1, &[1, 0]);
    let mut slab = Slab::<Header, Entry>::load_mut(unsafe { buf.view() }).unwrap();
    assert_eq!(slab.try_pop(), Err(CheckedCastError::InvalidBitPattern));
    assert_eq!(slab.len(), 2);
    assert_eq!(slab.try_swap_remove(usize::MAX), Ok(None));
    assert_eq!(slab.try_swap_remove(0), Ok(Some(OPEN)));
    assert_eq!(slab.try_get(0), Err(CheckedCastError::InvalidBitPattern));
    slab.set(0, CLOSED).unwrap();
    assert_eq!(slab.try_pop(), Ok(Some(CLOSED)));
    assert_eq!(slab.try_pop(), Ok(None));
}

#[cfg(feature = "idl-build")]
#[test]
fn checked_header_idl_preserves_wire_values_and_alignment() {
    use anchor_lang::idl_build::IdlAccountType;
    #[account(checked)]
    struct CheckedFields {
        counter: u32,
        opaque: [u8; 2],
        status: Status,
        flag: bool,
    }

    let definition = CheckedFields::__idl_type_def().unwrap();
    for entry in [
        r#""repr":{"align":4,"kind":"c"}"#,
        r#"{"name":"counter","type":"u32"}"#,
        r#"{"name":"opaque","type":{"array":["u8",2]}}"#,
        r#"{"name":"status","type":"u8"}"#,
        r#"{"name":"flag","type":"u8"}"#,
    ] {
        assert!(definition.contains(entry), "{definition}");
    }
}
