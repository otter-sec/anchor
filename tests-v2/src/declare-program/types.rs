use {
    anchor_lang::{idl_build::IdlAccountType, Discriminator, Id, InstructionData},
    declare_program_types::weird_types,
    solana_pubkey::Pubkey,
    std::collections::{BTreeMap, BTreeSet},
};

fn weird_types_id() -> Pubkey {
    "Hy6xBbKVJBPx5PV7VsUqrJxGaRFgbmyJkYyzc1L6YMmU"
        .parse()
        .unwrap()
}

#[test]
fn declared_weird_types_exports_program_marker_and_id() {
    assert_eq!(weird_types::ID, weird_types_id());
    assert_eq!(weird_types::program::WeirdTypes::id(), weird_types_id());
}

#[test]
fn declared_weird_types_compile_and_serialize() {
    fn assert_idl_type<T: IdlAccountType>() {}

    assert_idl_type::<weird_types::UnitMarker>();
    assert_idl_type::<weird_types::EmptyNamed>();
    assert_idl_type::<weird_types::PairTuple>();
    assert_idl_type::<weird_types::GenericBox<u64>>();
    assert_idl_type::<weird_types::FixedBytes<4>>();
    assert_idl_type::<weird_types::NestedGeneric<u16, 4>>();
    assert_idl_type::<weird_types::WeirdEnum<u16, 4>>();
    assert_idl_type::<weird_types::DocumentedBorsh>();
    assert_idl_type::<weird_types::PackedBytemuck>();
    assert_idl_type::<weird_types::TransparentBytemuck>();
    assert_idl_type::<weird_types::AlignedBytemuck>();
    assert_idl_type::<weird_types::PodMode>();
    assert_idl_type::<weird_types::PodVec<anchor_lang::pod::PodU64, 4>>();
    assert_idl_type::<weird_types::PodWrapperOnly>();
    assert_idl_type::<weird_types::PodVecOnly>();
    assert_idl_type::<weird_types::Collections>();

    assert!(<weird_types::UnitMarker as IdlAccountType>::__IDL_TYPE_DEF
        .expect("unit struct should retain its IDL type definition")
        .contains("\"name\":\"UnitMarker\""));
    let documented_type_def = <weird_types::DocumentedBorsh as IdlAccountType>::__IDL_TYPE_DEF
        .expect("documented type should retain its IDL type definition");
    assert!(documented_type_def
        .contains("\"docs\":[\"A borsh type with docs and explicit repr metadata.\"]"));
    assert!(documented_type_def.contains("\"repr\":{\"kind\":\"c\"}"));

    let data = weird_types::instruction::UseWeirdTypes {
        unit: weird_types::UnitMarker,
        empty: weird_types::EmptyNamed {},
        tuple: weird_types::PairTuple(7, true),
        alias: 99,
        generic: weird_types::GenericBox { value: 123 },
        fixed: weird_types::FixedBytes { data: [1, 2, 3, 4] },
        nested: weird_types::NestedGeneric {
            boxed: weird_types::GenericBox { value: 55 },
            fixed: weird_types::FixedBytes { data: [5, 6, 7, 8] },
            items: anchor_lang::Vec::from([9, 10]),
        },
        mode: weird_types::WeirdEnum::Named {
            fixed: [11, 12, 13, 14],
            boxed: weird_types::GenericBox { value: 15 },
        },
        boxed_alias: weird_types::GenericBox { value: 777 },
        documented: weird_types::DocumentedBorsh { value: 31337 },
        wide_map: BTreeMap::from([(1, 2), (3, 4)]),
        wide_set: BTreeSet::from([7, 9]),
    }
    .data();

    assert_eq!(
        weird_types::instruction::UseWeirdTypes::DISCRIMINATOR,
        &[90, 91, 92, 93]
    );
    assert_eq!(&data[..4], &[90, 91, 92, 93]);
    assert!(data.len() > 4);
}

#[test]
fn declared_btree_collections_keep_their_generic_args() {
    let declared = weird_types::Collections {
        map: [(1u8, 2u16), (3, 4)].into_iter().collect(),
        set: [5u64, 6].into_iter().collect(),
    };
    let map: std::collections::BTreeMap<u8, u16> = declared.map.clone();
    let set: std::collections::BTreeSet<u64> = declared.set.clone();
    let bytes =
        anchor_lang::wincode::config::serialize(&declared, anchor_lang::BORSH_CONFIG).unwrap();
    let expected =
        anchor_lang::wincode::config::serialize(&(map, set), anchor_lang::BORSH_CONFIG).unwrap();
    assert_eq!(bytes, expected);
}

#[test]
fn declared_btree_collections_accept_bytes_keys() {
    let key = |bytes: &[u8]| anchor_lang::Vec::from(bytes);
    let declared = weird_types::ByteCollections {
        map: [(key(b"b"), 2u8), (key(b"a"), 1)].into_iter().collect(),
        set: [key(b"ab"), key(b"a")].into_iter().collect(),
    };
    let map: std::collections::BTreeMap<std::vec::Vec<u8>, u8> =
        [(b"a".to_vec(), 1), (b"b".to_vec(), 2)]
            .into_iter()
            .collect();
    let set: std::collections::BTreeSet<std::vec::Vec<u8>> =
        [b"a".to_vec(), b"ab".to_vec()].into_iter().collect();
    let bytes =
        anchor_lang::wincode::config::serialize(&declared, anchor_lang::BORSH_CONFIG).unwrap();
    let expected =
        anchor_lang::wincode::config::serialize(&(map, set), anchor_lang::BORSH_CONFIG).unwrap();
    assert_eq!(bytes, expected);
}

#[test]
fn declared_weird_type_docs_and_repr_metadata_compile() {
    fn assert_pod<T: anchor_lang::bytemuck::Pod>() {}

    assert_pod::<weird_types::PackedBytemuck>();
    assert_pod::<weird_types::TransparentBytemuck>();
    assert_pod::<weird_types::AlignedBytemuck>();

    assert_eq!(
        core::mem::size_of::<weird_types::PackedBytemuck>(),
        core::mem::size_of::<u64>() + core::mem::size_of::<u8>()
    );
    assert_eq!(core::mem::align_of::<weird_types::PackedBytemuck>(), 1);
    assert_eq!(core::mem::size_of::<weird_types::TransparentBytemuck>(), 8);
    assert_eq!(core::mem::align_of::<weird_types::AlignedBytemuck>(), 16);
    assert_eq!(core::mem::size_of::<weird_types::AlignedBytemuck>(), 16);
    assert_eq!(core::mem::size_of::<weird_types::PodWrapperOnly>(), 1);
    assert_eq!(
        core::mem::size_of::<weird_types::PodVec<anchor_lang::pod::PodU64, 4>>(),
        34
    );
    assert_eq!(
        core::mem::align_of::<weird_types::PodVec<anchor_lang::pod::PodU64, 4>>(),
        1
    );
    assert_eq!(core::mem::size_of::<weird_types::PodVecOnly>(), 34);
    assert_eq!(core::mem::align_of::<weird_types::PodVecOnly>(), 1);

    let packed = weird_types::PackedBytemuck { wide: 7, tag: 9 };
    assert_eq!(anchor_lang::bytemuck::bytes_of(&packed).len(), 9);

    let packed_type_def = <weird_types::PackedBytemuck as IdlAccountType>::__IDL_TYPE_DEF
        .expect("packed type should retain its IDL type definition");
    assert!(packed_type_def
        .contains("\"docs\":[\"A packed bytemuck type with no implicit repr(C) override.\"]"));
    assert!(packed_type_def.contains("\"repr\":{\"kind\":\"c\",\"packed\":true}"));
}
