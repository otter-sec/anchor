#![allow(dead_code, unexpected_cfgs)]

use anchor_lang::{prelude::*, InstructionData, TryAccounts, Vec as AnchorVec};

declare_id!("11111111111111111111111111111111");

#[program]
pub mod prefix_only_instruction_args {
    use super::*;

    pub fn ix(ctx: &mut Context<PrefixOnly>, amount: u64, step: i32) -> Result<()> {
        let _ = ctx;
        let _ = amount;
        let _ = step;
        Ok(())
    }
}

#[derive(Accounts)]
pub struct NoArgs {
    pub account: UncheckedAccount,
}

#[derive(Accounts)]
#[instruction(_amount: u64, _step: i32)]
pub struct WithArgs {
    pub account: UncheckedAccount,
}

#[derive(Accounts)]
#[instruction(_amount: u64)]
pub struct PrefixOnly {
    pub account: UncheckedAccount,
}

fn _no_args_maps_to_unit() {
    let _: <NoArgs as TryAccounts>::IxArgs<'static> = ();
}

#[test]
fn no_instruction_args_maps_to_unit() {
    _no_args_maps_to_unit();
}

fn _instruction_args_are_tuple<'a>(args: <WithArgs as TryAccounts>::IxArgs<'a>) -> (u64, i32) {
    args
}

fn _instruction_args_keep_declared_prefix<'a>(
    args: <PrefixOnly as TryAccounts>::IxArgs<'a>,
) -> (u64,) {
    args
}

#[test]
fn instruction_args_map_to_tuple() {
    let _: fn(_) -> _ = _instruction_args_are_tuple;
}

#[test]
fn instruction_attr_keeps_prefix_tuple() {
    let _: fn(_) -> _ = _instruction_args_keep_declared_prefix;
}

#[test]
fn generated_instruction_writes_into_caller_storage() {
    let instruction = instruction::Ix {
        amount: 7,
        step: -3,
    };
    let owned = instruction.data();
    let mut exact = AnchorVec::with_capacity(20);
    instruction
        .try_write_data(&mut exact)
        .expect("fixed instruction fits its exact wire size");
    assert_eq!(exact.as_slice(), owned.as_slice());

    let mut short = AnchorVec::with_capacity(20);
    short.try_push(0xaa).unwrap();
    instruction.try_write_data(&mut short).unwrap();
    assert_eq!(short[0], 0xaa);
    assert_eq!(&short[1..], owned.as_slice());
}
