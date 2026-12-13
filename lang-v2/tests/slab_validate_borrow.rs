use {
    anchor_lang::{
        accounts::{Account, SlabSchema},
        testing::AccountBuffer,
        AnchorAccount,
    },
    bytemuck::{Pod, Zeroable},
    pinocchio::account::AccountView,
    solana_program_error::ProgramError,
};

const DATA_OFFSET: usize = 8;
const DATA_LEN: usize = DATA_OFFSET + core::mem::size_of::<WritingHeader>();

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct WritingHeader {
    value: u64,
}

impl SlabSchema for WritingHeader {
    const DATA_OFFSET: usize = DATA_OFFSET;
    const MIN_DATA_LEN: usize = DATA_LEN;

    // Misbehaving validator: tries to write through an aliased view while the
    // slab's `data` slice is live.
    fn validate(mut view: AccountView, _data: &[u8]) -> Result<(), ProgramError> {
        let mut data = view.try_borrow_mut()?;
        data[0] = 0xEE;
        Ok(())
    }
}

type WritingAccount = Account<WritingHeader>;

fn setup_account() -> AccountBuffer<128> {
    let buf = AccountBuffer::<128>::new();
    buf.init([0x44; 32], [0x55; 32], DATA_LEN, false, true, false);
    buf.write_data(&[0u8; DATA_LEN]);
    buf
}

fn assert_released_and_untouched(buf: &AccountBuffer<128>) {
    let mut view = unsafe { buf.view() };
    let data = view
        .try_borrow_mut()
        .expect("a failed load must release its validation borrow");
    assert_eq!(data[0], 0, "validate must not have written the account");
}

#[test]
fn load_blocks_mutable_borrow_during_validate() {
    let buf = setup_account();
    let err = WritingAccount::load(unsafe { buf.view() })
        .err()
        .expect("validate's mutable borrow must fail");
    assert_eq!(err, ProgramError::AccountBorrowFailed);
    assert_released_and_untouched(&buf);
}

#[test]
fn load_mut_blocks_mutable_borrow_during_validate() {
    let buf = setup_account();
    let err = WritingAccount::load_mut(unsafe { buf.view() })
        .err()
        .expect("validate's mutable borrow must fail");
    assert_eq!(err, ProgramError::AccountBorrowFailed);
    assert_released_and_untouched(&buf);
}

thread_local! {
    static VALIDATING_VIEW: std::cell::Cell<Option<AccountView>> = const { std::cell::Cell::new(None) };
    static VALIDATIONS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

#[repr(transparent)]
#[derive(Clone, Copy, bytemuck::NoUninit)]
struct ObservedHeader(u8);

// SAFETY: ObservedHeader has u8's layout and only accepts bytes 0 and 1.
unsafe impl bytemuck::CheckedBitPattern for ObservedHeader {
    type Bits = u8;

    fn is_valid_bit_pattern(bits: &u8) -> bool {
        VALIDATIONS.with(|count| count.set(count.get() + 1));
        VALIDATING_VIEW.with(|slot| {
            let view = slot.get().unwrap();
            assert_eq!(
                view.check_borrow_mut(),
                Err(ProgramError::AccountBorrowFailed)
            );
        });
        *bits <= 1
    }
}

impl SlabSchema for ObservedHeader {
    const DATA_OFFSET: usize = 0;
    const MIN_DATA_LEN: usize = 1;

    fn validate(_: AccountView, _: &[u8]) -> Result<(), ProgramError> {
        Ok(())
    }
}

#[test]
fn bit_validation_holds_the_borrow_and_releases_it_on_error() {
    let buf = setup_account();
    let view = unsafe { buf.view() };
    VALIDATING_VIEW.with(|slot| slot.set(Some(view)));
    for load in [
        Account::<ObservedHeader>::load,
        Account::<ObservedHeader>::load_mut,
    ] {
        buf.write_data(&[1]);
        drop(load(view).unwrap());
        buf.write_data(&[2]);
        assert_eq!(load(view).err(), Some(ProgramError::InvalidAccountData));
        assert!(view.check_borrow_mut().is_ok());
    }
    VALIDATING_VIEW.with(|slot| slot.set(None));
}

#[test]
fn header_validation_is_cached_until_a_writable_cpi() {
    let buf = setup_account();
    let view = unsafe { buf.view() };
    VALIDATING_VIEW.with(|slot| slot.set(Some(view)));
    VALIDATIONS.with(|count| {
        count.set(0);
        let mut header = Account::<ObservedHeader>::load_mut(view).unwrap();
        assert_eq!(header.0, 0);
        header.0 = 1;
        let _ = header.cpi_handle();
        assert_eq!(header.0, 1);
        assert_eq!(count.get(), 1);

        let _ = header.cpi_handle_mut();
        buf.write_data(&[0]);
        assert_eq!(header.0, 0);
        header.0 = 1;
        assert_eq!(header.0, 1);
        assert_eq!(count.get(), 2);
    });
    VALIDATING_VIEW.with(|slot| slot.set(None));
}
