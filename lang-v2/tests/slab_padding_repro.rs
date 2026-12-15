#![cfg(feature = "testing")]
//! Phase 3 & 4 regression tests for Issue #5429:
//! `Slab` padding and alignment differ between Host and Solana SBF.
//!
//! NOTE: Native `cargo-build-sbf` is not installed in this environment.
//! SBF layout expectations below are derived from an explicitly isolated
//! SBF ABI alignment model (`sbf_align = host_align.min(8)`, Solana account
//! data buffer alignment = 8) and are NOT native SBF execution proof.

use {
    anchor_lang::{
        accounts::Slab,
        pod::{PodI128, PodU128},
        testing::AccountBuffer,
        AnchorAccount, Discriminator, Owner,
    },
    bytemuck::{Pod, Zeroable},
    pinocchio::address::Address,
};

const PROGRAM_ID: [u8; 32] = [0x42; 32];

/// 8-byte header (`HEADER_OFFSET = 8`, `LEN_OFFSET = 16`, `after_len = 20`).
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Header8 {
    count: u64,
}

impl Owner for Header8 {
    const OWNER: Address = Address::new_from_array(PROGRAM_ID);
}

impl Discriminator for Header8 {
    const DISCRIMINATOR: &'static [u8] = &[1, 2, 3, 4, 5, 6, 7, 8];
}

/// Portable `#[repr(C)]` struct containing `u128` at a 16-byte-aligned offset.
/// `size_of == 32` and zero implicit padding on both Host and SBF,
/// yet `align_of == 16` on Host vs `8` on SBF.
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable, Debug, PartialEq)]
struct Aligned16Nested {
    a: u64,
    b: u64,
    c: u128,
}

/// Non-portable mixed-alignment `#[repr(C)]` struct (`u64` then `u128`).
/// On SBF (`align_of::<u128>() == 8`), `b` is at offset 8 and `size_of == 24` (packed).
/// On Host (`align_of::<u128>() == 16`), `b` is at offset 16 and `size_of == 32`
/// (8 bytes of implicit padding — rejected by `#[derive(Pod)]` on Host).
#[repr(C)]
#[allow(dead_code)]
struct MixedU64U128 {
    a: u64,
    b: u128,
}

/// Portable mixed-alignment nested struct using `PodU128` (align 1, size 16).
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable, Debug, PartialEq)]
struct PortableNestedPodU128 {
    tag: u8,
    amount: PodU128,
}

/// Simulated SBF alignment model: SBF caps scalar alignment at 8 bytes.
const fn sbf_simulated_align(host_align: usize) -> usize {
    if host_align > 8 {
        8
    } else {
        host_align
    }
}

/// Simulated SBF `ITEMS_OFFSET` for `Header8` (`LEN_OFFSET = 16`, `after_len = 20`).
const fn sbf_simulated_items_offset_for_header8(host_align: usize) -> usize {
    let after_len = 8 + core::mem::size_of::<Header8>() + 4;
    let a = sbf_simulated_align(host_align);
    (after_len + a - 1) & !(a - 1)
}

/// 16-byte header (`HEADER_OFFSET = 8`, `LEN_OFFSET = 24`, `after_len = 28`, `ITEMS_OFFSET = 32`).
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Header16 {
    a: u64,
    b: u64,
}

impl Owner for Header16 {
    const OWNER: Address = Address::new_from_array(PROGRAM_ID);
}

impl Discriminator for Header16 {
    const DISCRIMINATOR: &'static [u8] = &[9, 10, 11, 12, 13, 14, 15, 16];
}

#[repr(align(16))]
struct Aligned16AccountBuffer(AccountBuffer<512>);

fn setup_header_buffer(disc: &[u8], data_len: usize) -> Aligned16AccountBuffer {
    let wrapped = Aligned16AccountBuffer(AccountBuffer::<512>::new());
    wrapped
        .0
        .init([0xAA; 32], PROGRAM_ID, data_len, false, true, false);
    let mut data = [0u8; 512];
    data[..8].copy_from_slice(disc);
    wrapped.0.write_data(&data[..data_len]);
    wrapped.0.set_lamports(1_000_000_000);
    wrapped
}

fn setup_header8_buffer(data_len: usize) -> Aligned16AccountBuffer {
    setup_header_buffer(Header8::DISCRIMINATOR, data_len)
}

#[test]
fn repro_5429_u128_tail_offset_matches_sbf_model() {
    let expected_sbf_offset = sbf_simulated_items_offset_for_header8(core::mem::align_of::<u128>());
    assert_eq!(expected_sbf_offset, 24);
    assert_eq!(Slab::<Header8, u128>::TAIL_ALIGN, 8);
    assert_eq!(Slab::<Header8, u128>::TAIL_PADDING, 4);
    assert_eq!(Slab::<Header8, u128>::ITEMS_OFFSET, expected_sbf_offset);
    assert_eq!(Slab::<Header8, u128>::space_for(0), expected_sbf_offset);
    assert_eq!(Slab::<Header8, u128>::space_for(3), 24 + 3 * 16);
}

#[test]
fn repro_5429_i128_tail_offset_matches_sbf_model() {
    let expected_sbf_offset = sbf_simulated_items_offset_for_header8(core::mem::align_of::<i128>());
    assert_eq!(expected_sbf_offset, 24);
    assert_eq!(Slab::<Header8, i128>::TAIL_ALIGN, 8);
    assert_eq!(Slab::<Header8, i128>::TAIL_PADDING, 4);
    assert_eq!(Slab::<Header8, i128>::ITEMS_OFFSET, expected_sbf_offset);
    assert_eq!(Slab::<Header8, i128>::space_for(0), expected_sbf_offset);
}

#[test]
fn repro_5429_nested_align16_struct_tail_offset_matches_sbf_model() {
    let expected_sbf_offset =
        sbf_simulated_items_offset_for_header8(core::mem::align_of::<Aligned16Nested>());
    assert_eq!(expected_sbf_offset, 24);
    assert_eq!(Slab::<Header8, Aligned16Nested>::TAIL_ALIGN, 8);
    assert_eq!(Slab::<Header8, Aligned16Nested>::TAIL_PADDING, 4);
    assert_eq!(
        Slab::<Header8, Aligned16Nested>::ITEMS_OFFSET,
        expected_sbf_offset
    );
    assert_eq!(
        Slab::<Header8, Aligned16Nested>::space_for(0),
        expected_sbf_offset
    );
}

#[test]
fn portable_types_have_consistent_size_and_offset() {
    // u8: align 1, size 1 -> offset 20, padding 0
    assert_eq!(Slab::<Header8, u8>::TAIL_ALIGN, 1);
    assert_eq!(Slab::<Header8, u8>::TAIL_PADDING, 0);
    assert_eq!(Slab::<Header8, u8>::space_for(0), 20);
    assert_eq!(Slab::<Header8, u8>::space_for(4), 24);

    // u64: align 8, size 8 -> offset 24, padding 4
    assert_eq!(Slab::<Header8, u64>::TAIL_ALIGN, 8);
    assert_eq!(Slab::<Header8, u64>::TAIL_PADDING, 4);
    assert_eq!(Slab::<Header8, u64>::space_for(0), 24);
    assert_eq!(Slab::<Header8, u64>::space_for(2), 40);

    // PodU128 / PodI128: align 1, size 16 -> offset 20, padding 0
    assert_eq!(Slab::<Header8, PodU128>::TAIL_ALIGN, 1);
    assert_eq!(Slab::<Header8, PodU128>::TAIL_PADDING, 0);
    assert_eq!(Slab::<Header8, PodU128>::space_for(0), 20);
    assert_eq!(Slab::<Header8, PodU128>::space_for(2), 52);

    assert_eq!(Slab::<Header8, PodI128>::TAIL_ALIGN, 1);
    assert_eq!(Slab::<Header8, PodI128>::TAIL_PADDING, 0);
    assert_eq!(Slab::<Header8, PodI128>::space_for(0), 20);

    // PortableNestedPodU128: align 1, size 17 -> offset 20, padding 0
    assert_eq!(core::mem::size_of::<PortableNestedPodU128>(), 17);
    assert_eq!(Slab::<Header8, PortableNestedPodU128>::TAIL_ALIGN, 1);
    assert_eq!(Slab::<Header8, PortableNestedPodU128>::TAIL_PADDING, 0);
    assert_eq!(Slab::<Header8, PortableNestedPodU128>::space_for(0), 20);
    assert_eq!(Slab::<Header8, PortableNestedPodU128>::space_for(2), 54);
}

#[test]
fn non_portable_mixed_alignment_struct_size_diverges_between_host_and_sbf() {
    // Documents the explicit limitation: normalizing outer TAIL_ALIGN does NOT
    // normalize size_of::<T>() for mixed-alignment #[repr(C)] structs like
    // MixedU64U128 (24 bytes on SBF vs 32 bytes on Host).
    assert_eq!(core::mem::size_of::<MixedU64U128>(), 32);
    assert_eq!(core::mem::offset_of!(MixedU64U128, b), 16);
}

#[test]
fn u128_push_pop_swap_remove_and_by_value_accessors_work_safely() {
    let space = Slab::<Header8, u128>::space_for(4);
    assert_eq!(space, 24 + 4 * 16);
    let wrapped = setup_header8_buffer(space);
    let view = unsafe { wrapped.0.view() };
    let mut slab = Slab::<Header8, u128>::load_mut(view).unwrap();

    assert_eq!(slab.capacity(), 4);
    assert_eq!(slab.len(), 0);
    assert!(slab.is_empty());

    // Empty slice never panics even for align-16 T.
    assert!(slab.as_slice().is_empty());
    assert!(slab.as_mut_slice().is_empty());

    let v0 = 0x1122_3344_5566_7788_99aa_bbcc_ddee_ff00_u128;
    let v1 = 0xdead_beef_cafe_babe_0123_4567_89ab_cdef_u128;
    let v2 = u128::MAX;
    slab.try_push(v0).unwrap();
    slab.try_push(v1).unwrap();
    slab.try_push(v2).unwrap();

    assert_eq!(slab.len(), 3);
    assert_eq!(slab.get_copied(0), Some(v0));
    assert_eq!(slab.get_copied(1), Some(v1));
    assert_eq!(slab.get_copied(2), Some(v2));
    assert_eq!(slab.get_copied(3), None);

    // Overwrite via `set`.
    let v1_new = 42_u128;
    slab.set(1, v1_new).unwrap();
    assert_eq!(slab.get_copied(1), Some(v1_new));
    assert!(slab.set(3, 99).is_err());

    // swap_remove(0) moves last item (v2) into slot 0 and returns v0.
    assert_eq!(slab.swap_remove(0), v0);
    assert_eq!(slab.len(), 2);
    assert_eq!(slab.get_copied(0), Some(v2));
    assert_eq!(slab.get_copied(1), Some(v1_new));

    // pop() returns LIFO.
    assert_eq!(slab.pop(), Some(v1_new));
    assert_eq!(slab.pop(), Some(v2));
    assert_eq!(slab.pop(), None);
}

#[test]
fn i128_and_nested_align16_by_value_roundtrip() {
    // i128
    {
        let space = Slab::<Header8, i128>::space_for(2);
        let wrapped = setup_header8_buffer(space);
        let view = unsafe { wrapped.0.view() };
        let mut slab = Slab::<Header8, i128>::load_mut(view).unwrap();
        slab.try_push(i128::MIN).unwrap();
        slab.try_push(-1).unwrap();
        assert_eq!(slab.get_copied(0), Some(i128::MIN));
        assert_eq!(slab.pop(), Some(-1));
        assert_eq!(slab.pop(), Some(i128::MIN));
    }

    // Aligned16Nested
    {
        let space = Slab::<Header8, Aligned16Nested>::space_for(2);
        let wrapped = setup_header8_buffer(space);
        let view = unsafe { wrapped.0.view() };
        let mut slab = Slab::<Header8, Aligned16Nested>::load_mut(view).unwrap();
        let item = Aligned16Nested {
            a: 1,
            b: 2,
            c: u128::MAX - 7,
        };
        slab.try_push(item).unwrap();
        assert_eq!(slab.get_copied(0), Some(item));
        assert_eq!(slab.pop(), Some(item));
    }
}

#[test]
#[should_panic(expected = "align_of::<T>()")]
fn u128_as_slice_rejects_misaligned_host_buffer_without_ub() {
    // Depending on AccountBuffer's internal offset before `data`, either
    // Header8 (ITEMS_OFFSET = 24, 8 mod 16) or Header16 (ITEMS_OFFSET = 32, 0 mod 16)
    // places `items[0]` at an 8-mod-16 address on Host.
    let probe = setup_header_buffer(Header8::DISCRIMINATOR, 64);
    let data_addr = unsafe { probe.0.view() }.data_ptr() as usize;
    if (data_addr + Slab::<Header8, u128>::ITEMS_OFFSET) % 16 != 0 {
        let space = Slab::<Header8, u128>::space_for(1);
        let wrapped = setup_header8_buffer(space);
        let view = unsafe { wrapped.0.view() };
        let mut slab = Slab::<Header8, u128>::load_mut(view).unwrap();
        slab.try_push(123_u128).unwrap();
        let _ = slab.as_slice();
    } else {
        let space = Slab::<Header16, u128>::space_for(1);
        let wrapped = setup_header_buffer(Header16::DISCRIMINATOR, space);
        let view = unsafe { wrapped.0.view() };
        let mut slab = Slab::<Header16, u128>::load_mut(view).unwrap();
        slab.try_push(123_u128).unwrap();
        let _ = slab.as_slice();
    }
}

#[test]
#[should_panic(expected = "align_of::<T>()")]
fn u128_get_mut_rejects_misaligned_host_buffer_without_ub() {
    let probe = setup_header_buffer(Header8::DISCRIMINATOR, 64);
    let data_addr = unsafe { probe.0.view() }.data_ptr() as usize;
    if (data_addr + Slab::<Header8, u128>::ITEMS_OFFSET) % 16 != 0 {
        let space = Slab::<Header8, u128>::space_for(1);
        let wrapped = setup_header8_buffer(space);
        let view = unsafe { wrapped.0.view() };
        let mut slab = Slab::<Header8, u128>::load_mut(view).unwrap();
        slab.try_push(123_u128).unwrap();
        let _ = slab.get_mut(0);
    } else {
        let space = Slab::<Header16, u128>::space_for(1);
        let wrapped = setup_header_buffer(Header16::DISCRIMINATOR, space);
        let view = unsafe { wrapped.0.view() };
        let mut slab = Slab::<Header16, u128>::load_mut(view).unwrap();
        slab.try_push(123_u128).unwrap();
        let _ = slab.get_mut(0);
    }
}

#[test]
fn non_portable_mixed_alignment_type_is_rejected_at_compile_time() {
    use std::{fs, path::PathBuf, process::Command};

    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let workspace_root = manifest_dir.parent().unwrap();
    let case_dir = workspace_root.join("target/compile-cases/slab_mixed_align_reject");
    if case_dir.exists() {
        fs::remove_dir_all(&case_dir).unwrap();
    }
    fs::create_dir_all(case_dir.join("src")).unwrap();
    fs::write(
        case_dir.join("Cargo.toml"),
        format!(
            r#"[package]
name = "slab_mixed_align_reject"
version = "0.1.0"
edition = "2021"
publish = false

[dependencies]
anchor-lang = {{ path = "{}" }}

[workspace]
"#,
            manifest_dir.display()
        ),
    )
    .unwrap();
    fs::copy(
        workspace_root.join("Cargo.lock"),
        case_dir.join("Cargo.lock"),
    )
    .unwrap();
    fs::write(
        case_dir.join("src/lib.rs"),
        r#"
use anchor_lang::prelude::*;
use anchor_lang::accounts::Slab;
use anchor_lang::bytemuck::{Pod, Zeroable};

#[account]
pub struct Header8 {
    pub count: u64,
}

#[derive(Clone, Copy, Pod, Zeroable, IdlType)]
#[bytemuck(crate = "anchor_lang::bytemuck")]
#[idl(bytemuck)]
#[repr(C)]
pub struct MixedU64U128 {
    pub a: u64,
    pub b: u128,
}

pub fn use_slab(s: &mut Slab<Header8, MixedU64U128>, v: MixedU64U128) -> Result<()> {
    s.try_push(v)?;
    Ok(())
}
"#,
    )
    .unwrap();

    let output = Command::new("cargo")
        .args(["check", "--offline", "--manifest-path"])
        .arg(case_dir.join("Cargo.toml"))
        .env("CARGO_TARGET_DIR", workspace_root.join("target"))
        .output()
        .unwrap();

    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        !output.status.success(),
        "MixedU64U128 must be rejected at compile time"
    );
    assert!(
        stderr.contains("padding") && stderr.contains("Pod"),
        "expected Pod / padding compile error, got:\n{stderr}"
    );
}
