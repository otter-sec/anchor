//! Phase 3 reproduction tests for Issue #5428:
//! `Slab<H, T>` does not show its tail item type, alignment, padding, offset,
//! or item size in the generated IDL, and does not detect ambiguous duplicate
//! header discriminators with different tail types.

use {
    anchor_lang_idl_spec::IdlTypeDef,
    std::{
        fs,
        path::{Path, PathBuf},
        process::{Command, Output},
    },
};

const SLAB_PROGRAM: &str = r#"use anchor_lang::prelude::*;
use anchor_lang::accounts::Slab;
use anchor_lang::bytemuck::{Pod, Zeroable};

declare_id!("Hy6xBbKVJBPx5PV7VsUqrJxGaRFgbmyJkYyzc1L6YMmU");

#[account]
pub struct Ledger {
    pub count: u64,
}

#[derive(Clone, Copy, Pod, Zeroable, IdlType)]
#[bytemuck(crate = "anchor_lang::bytemuck")]
#[idl(bytemuck)]
#[repr(C)]
pub struct Entry {
    pub amount: u64,
    pub tag: u32,
    pub _pad: u32,
}

#[derive(Accounts)]
pub struct Record {
    #[account(mut)]
    pub ledger: Slab<Ledger, Entry>,
}

#[program]
pub mod slab_prog {
    use super::*;

    #[discrim = 0]
    pub fn record(_ctx: &mut Context<Record>) -> Result<()> {
        Ok(())
    }
}
"#;

const DUPLICATE_HEADER_PROGRAM: &str = r#"use anchor_lang::prelude::*;
use anchor_lang::accounts::Slab;
use anchor_lang::bytemuck::{Pod, Zeroable};

declare_id!("Hy6xBbKVJBPx5PV7VsUqrJxGaRFgbmyJkYyzc1L6YMmU");

#[account]
pub struct SharedHeader {
    pub count: u64,
}

#[derive(Clone, Copy, Pod, Zeroable, IdlType)]
#[bytemuck(crate = "anchor_lang::bytemuck")]
#[idl(bytemuck)]
#[repr(C)]
pub struct Order {
    pub price: u64,
}

#[derive(Clone, Copy, Pod, Zeroable, IdlType)]
#[bytemuck(crate = "anchor_lang::bytemuck")]
#[idl(bytemuck)]
#[repr(C)]
pub struct Transaction {
    pub amount: u64,
    pub seq: u64,
}

#[derive(Accounts)]
pub struct UseOrders {
    #[account(mut)]
    pub orders: Slab<SharedHeader, Order>,
}

#[derive(Accounts)]
pub struct UseTransactions {
    #[account(mut)]
    pub txns: Slab<SharedHeader, Transaction>,
}

#[program]
pub mod dup_slab_prog {
    use super::*;

    #[discrim = 0]
    pub fn use_orders(_ctx: &mut Context<UseOrders>) -> Result<()> {
        Ok(())
    }

    #[discrim = 1]
    pub fn use_txns(_ctx: &mut Context<UseTransactions>) -> Result<()> {
        Ok(())
    }
}
"#;

fn write_crate(dir: &Path, name: &str, anchor_lang: &Path, source: &str) {
    if dir.exists() {
        fs::remove_dir_all(dir).unwrap();
    }
    fs::create_dir_all(dir.join("src")).unwrap();
    fs::write(
        dir.join("Cargo.toml"),
        format!(
            r#"[package]
name = "{name}"
version = "0.1.0"
edition = "2021"
publish = false

[features]
idl-build = ["anchor-lang/idl-build"]

[dependencies]
anchor-lang = {{ path = "{}" }}

[lints.rust.unexpected_cfgs]
level = "allow"

[workspace]
"#,
            anchor_lang.display()
        ),
    )
    .unwrap();
    fs::write(dir.join("src/lib.rs"), source).unwrap();
    let workspace_lock = anchor_lang
        .parent()
        .expect("lang-v2 should live under workspace root")
        .join("Cargo.lock");
    if workspace_lock.exists() {
        fs::copy(workspace_lock, dir.join("Cargo.lock")).unwrap();
    }
}

fn cargo_test(dir: &Path, target_dir: &Path, args: &[&str]) -> Output {
    Command::new("cargo")
        .arg("test")
        .args(args)
        .args(["--offline", "--manifest-path"])
        .arg(dir.join("Cargo.toml"))
        .args(["--", "--show-output", "--quiet", "--test-threads=1"])
        .env("CARGO_TARGET_DIR", target_dir)
        .output()
        .unwrap()
}

fn idl_block(stdout: &str, name: &str) -> String {
    stdout
        .split(&format!("--- IDL begin {name} ---\n"))
        .nth(1)
        .and_then(|block| block.split(&format!("\n--- IDL end {name} ---")).next())
        .unwrap_or_else(|| panic!("{name} IDL block should be printed"))
        .to_owned()
}

fn print_idl(case: &str, source: &str) -> (PathBuf, Output) {
    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let case_dir = manifest_dir.join("target/compile-cases").join(case);
    let anchor_lang = manifest_dir
        .parent()
        .expect("tests-v2 should live under the workspace root")
        .join("lang-v2");
    let program_dir = case_dir.join("program");
    write_crate(&program_dir, case, &anchor_lang, source);
    let output = cargo_test(
        &program_dir,
        &manifest_dir.join("target/compile-cases/slab-repro-target"),
        &["__anchor_private_print_idl", "--features", "idl-build"],
    );
    (case_dir, output)
}

#[test]
#[cfg_attr(
    miri,
    ignore = "spawns cargo and writes temporary workspaces; covered by normal cargo test"
)]
fn repro_5428_slab_program_idl_exposes_tail_and_padding() {
    let (case_dir, output) = print_idl("slab_idl_repro", SLAB_PROGRAM);
    assert!(
        output.status.success(),
        "cargo test failed in {}\n\nstdout:\n{}\n\nstderr:\n{}",
        case_dir.join("program").display(),
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8(output.stdout).unwrap();
    let program: serde_json::Value = serde_json::from_str(&idl_block(&stdout, "program")).unwrap();

    // Ledger account (8 bytes) + 4-byte len = 20 -> align 8 -> offset 24, padding 4, size 16.
    let ledger = program["accounts"]
        .as_array()
        .unwrap()
        .iter()
        .find(|acct| acct["name"] == "Ledger")
        .expect("Ledger account must exist in IDL accounts[]");

    let slab = ledger.get("slab").unwrap_or_else(|| {
        panic!("Ledger account in IDL is missing `slab` tail metadata: {ledger}")
    });
    assert_eq!(
        slab["item"],
        serde_json::json!({ "defined": { "name": "Entry" } })
    );
    assert_eq!(slab["align"], serde_json::json!(8));
    assert_eq!(slab["padding"], serde_json::json!(4));
    assert_eq!(slab["offset"], serde_json::json!(24));
    assert_eq!(slab["size"], serde_json::json!(16));

    let types: Vec<IdlTypeDef> = serde_json::from_value(program["types"].clone()).unwrap();
    assert!(
        types.iter().any(|ty| ty.name == "Entry"),
        "Slab tail item `Entry` must be registered in IDL types[]: {types:?}"
    );
}

#[test]
#[cfg_attr(
    miri,
    ignore = "spawns cargo and writes temporary workspaces; covered by normal cargo test"
)]
fn repro_5428_duplicate_header_with_different_tails_is_rejected() {
    let (case_dir, output) = print_idl("slab_idl_dup_header_repro", DUPLICATE_HEADER_PROGRAM);
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    // Must compile cleanly and fail specifically during IDL generation/validation,
    // NOT due to an unrelated Cargo resolution or compile error.
    assert!(
        !output.status.success()
            && stdout.contains("Conflicting Slab tail metadata")
            && stdout.contains("SharedHeader")
            && stdout.contains("Order")
            && stdout.contains("Transaction"),
        "IDL generation in {} must fail with an explicit conflicting-tail error naming \
         `SharedHeader`, `Order`, and `Transaction`.\nstatus: \
         {}\nstdout:\n{stdout}\nstderr:\n{stderr}",
        case_dir.join("program").display(),
        output.status
    );
}

#[test]
#[cfg_attr(
    miri,
    ignore = "spawns cargo and writes temporary workspaces; covered by normal cargo test"
)]
fn slab_idl_allows_duplicate_identical_header_and_tail() {
    const IDENTICAL_DUP_PROGRAM: &str = r#"use anchor_lang::prelude::*;
use anchor_lang::accounts::Slab;
use anchor_lang::bytemuck::{Pod, Zeroable};

declare_id!("Hy6xBbKVJBPx5PV7VsUqrJxGaRFgbmyJkYyzc1L6YMmU");

#[account]
pub struct SharedHeader {
    pub count: u64,
}

#[derive(Clone, Copy, Pod, Zeroable, IdlType)]
#[bytemuck(crate = "anchor_lang::bytemuck")]
#[idl(bytemuck)]
#[repr(C)]
pub struct Order {
    pub price: u64,
}

#[derive(Accounts)]
pub struct UseOrdersA {
    #[account(mut)]
    pub orders: Slab<SharedHeader, Order>,
}

#[derive(Accounts)]
pub struct UseOrdersB {
    #[account(mut)]
    pub orders: Slab<SharedHeader, Order>,
}

#[program]
pub mod identical_dup_prog {
    use super::*;

    #[discrim = 0]
    pub fn a(_ctx: &mut Context<UseOrdersA>) -> Result<()> {
        Ok(())
    }

    #[discrim = 1]
    pub fn b(_ctx: &mut Context<UseOrdersB>) -> Result<()> {
        Ok(())
    }
}
"#;

    let (case_dir, output) = print_idl("slab_idl_identical_dup", IDENTICAL_DUP_PROGRAM);
    assert!(
        output.status.success(),
        "identical Slab<SharedHeader, Order> in two instructions must not conflict in \
         {}\nstdout:\n{}\nstderr:\n{}",
        case_dir.join("program").display(),
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8(output.stdout).unwrap();
    let program: serde_json::Value = serde_json::from_str(&idl_block(&stdout, "program")).unwrap();
    let accounts = program["accounts"].as_array().unwrap();
    assert_eq!(accounts.len(), 1);
    assert_eq!(
        accounts[0]["slab"]["item"],
        serde_json::json!({ "defined": { "name": "Order" } })
    );
}

#[test]
#[cfg_attr(
    miri,
    ignore = "spawns cargo and writes temporary workspaces; covered by normal cargo test"
)]
fn slab_idl_resolves_primitives_arrays_pod_wrappers_pod_enum_generics_and_header_only() {
    const RICH_TAIL_PROGRAM: &str = r#"use anchor_lang::prelude::*;
use anchor_lang::accounts::Slab;
use anchor_lang::bytemuck::{Pod, Zeroable};

declare_id!("Hy6xBbKVJBPx5PV7VsUqrJxGaRFgbmyJkYyzc1L6YMmU");

#[pod_wrapper]
#[derive(Clone, Copy, Debug)]
#[repr(u8)]
pub enum Status {
    Open = 0,
    Closed = 1,
}

#[derive(Clone, Copy, IdlType)]
#[repr(C)]
pub struct Pair<T: Pod + Zeroable + anchor_lang::idl_build::IdlAccountType> {
    pub first: T,
    pub second: T,
}

unsafe impl<T: Pod + Zeroable + anchor_lang::idl_build::IdlAccountType> Pod for Pair<T> {}
unsafe impl<T: Pod + Zeroable + anchor_lang::idl_build::IdlAccountType> Zeroable for Pair<T> {}

#[account]
pub struct HPrim { pub v: u64 }
#[account]
pub struct HPod { pub v: u64 }
#[account]
pub struct HArr { pub v: u64 }
#[account]
pub struct HEnum { pub v: u64 }
#[account]
pub struct HGen { pub v: u64 }
#[account]
pub struct HPlain { pub v: u64 }

#[derive(Accounts)]
pub struct UseAll {
    pub s_prim: Slab<HPrim, u128>,
    pub s_pod: Slab<HPod, PodU128>,
    pub s_arr: Slab<HArr, [u8; 32]>,
    pub s_enum: Slab<HEnum, PodStatus>,
    pub s_gen: Slab<HGen, Pair<PodU64>>,
    pub s_plain: Account<HPlain>,
}

#[program]
pub mod rich_slab_prog {
    use super::*;

    #[discrim = 0]
    pub fn run(_ctx: &mut Context<UseAll>) -> Result<()> {
        Ok(())
    }
}
"#;

    let (case_dir, output) = print_idl("slab_idl_rich_tails", RICH_TAIL_PROGRAM);
    assert!(
        output.status.success(),
        "rich tail program failed in {}\nstdout:\n{}\nstderr:\n{}",
        case_dir.join("program").display(),
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8(output.stdout).unwrap();
    let program: serde_json::Value = serde_json::from_str(&idl_block(&stdout, "program")).unwrap();

    let find_acct = |name: &str| {
        program["accounts"]
            .as_array()
            .unwrap()
            .iter()
            .find(|a| a["name"] == name)
            .unwrap_or_else(|| panic!("missing account {name}"))
    };

    assert_eq!(
        find_acct("HPrim")["slab"],
        serde_json::json!({ "item": "u128", "align": 8, "padding": 4, "offset": 24, "size": 16 })
    );
    assert_eq!(
        find_acct("HPod")["slab"],
        serde_json::json!({ "item": { "defined": { "name": "PodU128" } }, "align": 1, "padding": 0, "offset": 20, "size": 16 })
    );
    assert_eq!(
        find_acct("HArr")["slab"],
        serde_json::json!({ "item": { "array": ["u8", 32] }, "align": 1, "padding": 0, "offset": 20, "size": 32 })
    );
    assert_eq!(
        find_acct("HEnum")["slab"],
        serde_json::json!({ "item": { "defined": { "name": "PodStatus" } }, "align": 1, "padding": 0, "offset": 20, "size": 1 })
    );
    assert_eq!(
        find_acct("HGen")["slab"],
        serde_json::json!({
            "item": { "defined": { "name": "Pair", "generics": [{ "kind": "type", "type": { "defined": { "name": "PodU64" } } }] } },
            "align": 1,
            "padding": 0,
            "offset": 20,
            "size": 16
        })
    );
    assert!(
        find_acct("HPlain").get("slab").is_none(),
        "Account<HPlain> (HeaderOnly) must omit `slab` metadata"
    );

    let types: Vec<IdlTypeDef> = serde_json::from_value(program["types"].clone()).unwrap();
    for required in ["PodU128", "PodStatus", "Pair", "PodU64"] {
        assert!(
            types.iter().any(|t| t.name == required),
            "expected `{required}` in IDL types[]"
        );
    }
}

#[test]
fn legacy_idl_without_slab_deserializes_and_non_slab_omits_slab() {
    let legacy_json = r#"{
        "address": "11111111111111111111111111111111",
        "metadata": { "name": "legacy", "version": "0.1.0", "spec": "0.1.0" },
        "instructions": [],
        "accounts": [{ "name": "Counter", "discriminator": [1, 2, 3, 4, 5, 6, 7, 8] }]
    }"#;
    let idl: anchor_lang_idl_spec::Idl = serde_json::from_str(legacy_json).unwrap();
    assert_eq!(idl.accounts.len(), 1);
    assert!(idl.accounts[0].slab.is_none());

    let reserialized = serde_json::to_string(&idl).unwrap();
    assert!(!reserialized.contains("\"slab\""));
}
