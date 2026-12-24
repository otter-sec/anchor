//! `AnchorDeserialize` / `AnchorSerialize` are traits as well as derives.
//!
//! This file checks that both uses work. `#[event]` (and `#[derive]` on a
//! plain struct) implement the traits, so a type can appear in a bound
//! (`T: Event + AnchorDeserialize`) with no extra derive. It also encodes a
//! derived struct to bytes with `BORSH_CONFIG` and decodes those bytes back
//! to the same value.

use anchor_lang::{
    event, prelude::Address, AnchorDeserialize, AnchorSerialize, Discriminator, Event,
    String as AnchorString, Vec as AnchorVec, BORSH_CONFIG,
};

#[event]
#[derive(Debug, PartialEq)]
pub struct Uploaded {
    pub sender: Address,
    pub len: u16,
    pub memo: String,
    pub tags: Vec<u8>,
}

#[derive(Debug, PartialEq, AnchorSerialize, AnchorDeserialize)]
pub struct Plain {
    pub a: u64,
    pub b: Option<[u8; 32]>,
}

#[derive(Debug, AnchorSerialize, AnchorDeserialize)]
pub struct FloatPayload {
    pub value: f64,
}

#[derive(AnchorDeserialize)]
pub struct ReadOnly {
    pub a: u64,
}

#[derive(Debug, PartialEq, AnchorSerialize, AnchorDeserialize)]
pub struct AnchorStringPayload {
    pub value: AnchorString,
}

/// The shape of `anchor_client::handle_program_log`: only the two public
/// trait names appear in the bound.
fn decode_event<T: Event + AnchorDeserialize>(bytes: &[u8]) -> Option<T> {
    let payload = bytes.strip_prefix(T::DISCRIMINATOR)?;
    anchor_lang::wincode::config::deserialize::<T, _>(payload, BORSH_CONFIG).ok()
}

fn roundtrip<T: AnchorSerialize + AnchorDeserialize>(value: &T) -> T {
    let bytes = anchor_lang::wincode::config::serialize(value, BORSH_CONFIG).unwrap();
    anchor_lang::wincode::config::deserialize::<T, _>(&bytes, BORSH_CONFIG).unwrap()
}

fn assert_deserialize<T: AnchorDeserialize>() {}
fn assert_serialize<T: AnchorSerialize>() {}

#[test]
fn default_event_decodes_with_only_the_public_bound() {
    let event = Uploaded {
        sender: Address::new_from_array([7; 32]),
        len: 3,
        memo: "hi".into(),
        tags: vec![1, 2, 3],
    };
    let bytes = event.data();
    assert_eq!(decode_event::<Uploaded>(&bytes), Some(event));
}

#[test]
fn event_data_is_borsh_shaped() {
    // disc(8) + sender(32) + len(2) + memo(u32 len + 2) + tags(u32 len + 3)
    let event = Uploaded {
        sender: Address::new_from_array([7; 32]),
        len: 3,
        memo: "hi".into(),
        tags: vec![1, 2, 3],
    };
    let bytes = event.data();
    assert_eq!(bytes.len(), 8 + 32 + 2 + 4 + 2 + 4 + 3);
    assert_eq!(&bytes[..8], Uploaded::DISCRIMINATOR);
    assert_eq!(&bytes[40..42], &3u16.to_le_bytes());
    assert_eq!(&bytes[42..46], &2u32.to_le_bytes());
    assert_eq!(&bytes[46..48], b"hi");
}

#[test]
fn dynamic_event_writes_into_caller_storage_fallibly() {
    let event = Uploaded {
        sender: Address::new_from_array([7; 32]),
        len: 3,
        memo: "hi".into(),
        tags: vec![1, 2, 3],
    };
    let owned = event.data();
    let mut exact = AnchorVec::with_capacity(55);
    event
        .try_write_data(&mut exact)
        .expect("dynamic event fits caller-selected storage");
    assert_eq!(exact.as_slice(), owned.as_slice());

    let mut short = AnchorVec::with_capacity(55);
    short.try_push(0xaa).unwrap();
    event.try_write_data(&mut short).unwrap();
    assert_eq!(short[0], 0xaa);
    assert_eq!(&short[1..], owned.as_slice());
}

fn emit_uploaded(event: Uploaded, storage: &mut AnchorVec<u8>) -> anchor_lang::Result<()> {
    anchor_lang::emit!(event, storage);
    Ok(())
}

#[test]
fn emit_macro_accepts_caller_storage_for_unbounded_events() {
    let event = || Uploaded {
        sender: Address::new_from_array([7; 32]),
        len: 3,
        memo: "hi".into(),
        tags: vec![1, 2, 3],
    };

    let mut exact = AnchorVec::with_capacity(55);
    emit_uploaded(event(), &mut exact).expect("caller storage fits the event");
    assert_eq!(exact.as_slice(), event().data().as_slice());

    let mut short = AnchorVec::with_capacity(54);
    emit_uploaded(event(), &mut short).expect("caller storage can grow");
    assert_eq!(short.as_slice(), event().data().as_slice());
}

#[test]
fn wrong_discriminator_is_not_decoded() {
    let mut bytes = Uploaded {
        sender: Address::new_from_array([0; 32]),
        len: 0,
        memo: String::new(),
        tags: Vec::new(),
    }
    .data();
    bytes[0] ^= 0xff;
    assert_eq!(decode_event::<Uploaded>(&bytes), None);
}

#[test]
fn anchor_string_round_trips_and_rejects_invalid_utf8() {
    let value = AnchorStringPayload {
        value: "hello, 世界".into(),
    };
    assert_eq!(roundtrip(&value), value);

    let mut invalid = AnchorVec::from([4, 0, 0, 0, 0xff, 0xfe, 0xfd, 0xfc]);
    assert!(
        anchor_lang::wincode::config::deserialize::<AnchorString, _>(&mut invalid, BORSH_CONFIG)
            .is_err()
    );
}

#[test]
fn anchor_string_supports_host_string_interop() {
    let value: AnchorString = "hello".into();
    assert_eq!(
        <AnchorString as core::borrow::Borrow<str>>::borrow(&value),
        "hello"
    );

    let host: std::string::String = value.into();
    assert_eq!(host, "hello");
}

#[test]
fn derives_satisfy_the_traits() {
    assert_serialize::<Uploaded>();
    assert_deserialize::<Uploaded>();
    assert_serialize::<Plain>();
    assert_deserialize::<Plain>();
    assert_deserialize::<ReadOnly>();
    // Primitives and containers come for free through the blanket impl.
    assert_deserialize::<u64>();
    assert_deserialize::<Vec<Address>>();
    assert_serialize::<Option<String>>();
}

#[test]
fn plain_struct_round_trips() {
    let value = Plain {
        a: 9,
        b: Some([1; 32]),
    };
    assert_eq!(roundtrip(&value), value);
}

#[test]
fn wincode_accepts_nan_on_borsh_shaped_surfaces() {
    let value = FloatPayload { value: f64::NAN };
    let bytes = anchor_lang::wincode::config::serialize(&value, BORSH_CONFIG).unwrap();
    let decoded: FloatPayload =
        anchor_lang::wincode::config::deserialize(&bytes, BORSH_CONFIG).unwrap();

    assert!(decoded.value.is_nan());
}
