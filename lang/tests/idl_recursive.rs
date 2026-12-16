#![cfg(all(feature = "idl-build", not(feature = "lazy-account")))]

use {
    anchor_lang::{
        idl::{
            types::{IdlAccount, IdlTypeDef},
            IdlBuild,
        },
        prelude::*,
    },
    std::collections::BTreeMap,
};

declare_id!("Fg6PaFpoGXkYsidMpWTK6W2BeZ7FEfcYkg476zPFsLnS");

#[allow(dead_code)]
#[derive(AnchorSerialize, AnchorDeserialize)]
pub struct LeafData {
    pub value: u64,
}

#[allow(dead_code)]
#[derive(AnchorSerialize, AnchorDeserialize)]
pub enum RecursiveNode {
    Branch { children: Vec<RecursiveNode> },
    Leaf(LeafData),
}

#[allow(dead_code)]
#[derive(Clone, AnchorSerialize, AnchorDeserialize)]
pub enum OptionalBoxNode {
    Leaf(u32),
    Nested { next: Option<Box<OptionalBoxNode>> },
}

#[allow(dead_code)]
#[derive(Clone, AnchorSerialize, AnchorDeserialize)]
pub struct LeafA {
    pub a: u8,
}

#[allow(dead_code)]
#[derive(Clone, AnchorSerialize, AnchorDeserialize)]
pub struct LeafB {
    pub b: u16,
}

#[allow(dead_code)]
#[derive(Clone, AnchorSerialize, AnchorDeserialize)]
pub struct MutualA {
    pub next: Option<Box<MutualB>>,
    pub leaf: LeafA,
}

#[allow(dead_code)]
#[derive(Clone, AnchorSerialize, AnchorDeserialize)]
pub struct MutualB {
    pub next: Option<Box<MutualA>>,
    pub leaf: LeafB,
}

#[allow(dead_code)]
#[derive(AnchorSerialize, AnchorDeserialize)]
pub struct EventLeaf {
    pub tag: u32,
}

#[allow(dead_code)]
#[event]
pub struct RecursiveEvent {
    pub children: Vec<RecursiveEvent>,
    pub leaf: EventLeaf,
}

#[allow(dead_code)]
#[derive(Clone, AnchorSerialize, AnchorDeserialize)]
pub struct EventMutualInner {
    pub parent: Option<Box<MutualEvent>>,
}

#[allow(dead_code)]
#[event]
#[derive(Clone)]
pub struct MutualEvent {
    pub inner: Option<Box<EventMutualInner>>,
}

#[allow(dead_code)]
#[derive(Clone, AnchorSerialize, AnchorDeserialize)]
pub struct AccountLeaf {
    pub weight: u64,
}

#[allow(dead_code)]
#[derive(Clone, AnchorSerialize, AnchorDeserialize)]
pub struct TreeChild {
    pub parent: Option<Box<TreeAccount>>,
    pub leaf: AccountLeaf,
}

#[allow(dead_code)]
#[account]
pub struct TreeAccount {
    pub children: Vec<TreeChild>,
}

#[allow(dead_code)]
#[derive(Accounts)]
pub struct UseTree<'info> {
    pub tree: Account<'info, TreeAccount>,
}

#[allow(dead_code)]
#[derive(AnchorSerialize, AnchorDeserialize)]
pub struct WrapperMeta {
    pub flag: bool,
}

#[allow(dead_code)]
#[derive(AnchorSerialize, AnchorDeserialize)]
pub struct Wrapper<T> {
    pub inner: T,
    pub meta: WrapperMeta,
}

#[allow(dead_code)]
#[derive(AnchorSerialize, AnchorDeserialize)]
pub struct ArgOne {
    pub x: u8,
}

#[allow(dead_code)]
#[derive(AnchorSerialize, AnchorDeserialize)]
pub struct ArgTwo {
    pub y: u16,
}

#[allow(dead_code)]
#[derive(AnchorSerialize, AnchorDeserialize)]
pub struct GenericContainer {
    pub first: Wrapper<ArgOne>,
    pub second: Wrapper<ArgTwo>,
}

#[test]
fn test_recursive_enum_insert_types_terminates() {
    let mut types: BTreeMap<String, IdlTypeDef> = BTreeMap::new();
    let ty = RecursiveNode::create_type().unwrap();
    types.insert(RecursiveNode::get_full_path(), ty);
    RecursiveNode::insert_types(&mut types);

    assert!(types.contains_key(&RecursiveNode::get_full_path()));
    assert!(types.contains_key(&LeafData::get_full_path()));

    // Calling insert_types without pre-inserting the root type also terminates.
    let mut empty_types: BTreeMap<String, IdlTypeDef> = BTreeMap::new();
    OptionalBoxNode::insert_types(&mut empty_types);
    assert!(empty_types.contains_key(&OptionalBoxNode::get_full_path()));
}

#[test]
fn test_mutually_recursive_types_insert_types_terminates() {
    let mut types: BTreeMap<String, IdlTypeDef> = BTreeMap::new();
    let ty = MutualA::create_type().unwrap();
    types.insert(MutualA::get_full_path(), ty);
    MutualA::insert_types(&mut types);

    assert!(types.contains_key(&MutualA::get_full_path()));
    assert!(types.contains_key(&MutualB::get_full_path()));
    assert!(types.contains_key(&LeafA::get_full_path()));
    assert!(types.contains_key(&LeafB::get_full_path()));
}

#[test]
fn test_recursive_event_gen_idl_terminates() {
    let mut types: BTreeMap<String, IdlTypeDef> = BTreeMap::new();
    let event = RecursiveEvent::__anchor_private_gen_idl_event(&mut types).unwrap();
    assert_eq!(event.name, RecursiveEvent::get_full_path());
    assert!(types.contains_key(&RecursiveEvent::get_full_path()));
    assert!(types.contains_key(&EventLeaf::get_full_path()));

    let mut mutual_types: BTreeMap<String, IdlTypeDef> = BTreeMap::new();
    let mutual = MutualEvent::__anchor_private_gen_idl_event(&mut mutual_types).unwrap();
    assert_eq!(mutual.name, MutualEvent::get_full_path());
    assert!(mutual_types.contains_key(&MutualEvent::get_full_path()));
    assert!(mutual_types.contains_key(&EventMutualInner::get_full_path()));
}

#[test]
fn test_recursive_account_gen_idl_accounts_preserves_account_and_types() {
    let mut accounts: BTreeMap<String, IdlAccount> = BTreeMap::new();
    let mut types: BTreeMap<String, IdlTypeDef> = BTreeMap::new();
    let items = UseTree::__anchor_private_gen_idl_accounts(&mut accounts, &mut types);

    assert_eq!(items.len(), 1);
    assert!(accounts.contains_key(&TreeAccount::get_full_path()));
    assert!(types.contains_key(&TreeAccount::get_full_path()));
    assert!(types.contains_key(&TreeChild::get_full_path()));
    assert!(types.contains_key(&AccountLeaf::get_full_path()));

    // Even when the account type is already present in `types` (e.g. from an
    // instruction argument), it must still be recorded in `accounts`.
    let mut accounts_again: BTreeMap<String, IdlAccount> = BTreeMap::new();
    UseTree::__anchor_private_gen_idl_accounts(&mut accounts_again, &mut types);
    assert!(accounts_again.contains_key(&TreeAccount::get_full_path()));
}

#[test]
fn test_generic_container_with_distinct_type_args_inserts_all_args() {
    let mut types: BTreeMap<String, IdlTypeDef> = BTreeMap::new();
    let ty = GenericContainer::create_type().unwrap();
    types.insert(GenericContainer::get_full_path(), ty);
    GenericContainer::insert_types(&mut types);

    assert!(types.contains_key(&GenericContainer::get_full_path()));
    assert!(types.contains_key(&Wrapper::<ArgOne>::get_full_path()));
    assert!(types.contains_key(&WrapperMeta::get_full_path()));
    assert!(types.contains_key(&ArgOne::get_full_path()));
    assert!(types.contains_key(&ArgTwo::get_full_path()));
}
