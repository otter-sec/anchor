//! Ensures `init` and `init_if_needed` can be combined with
//! `rent_exempt = skip`.
//!
//! The file only needs to **compile**; no runtime logic executes.

#![allow(dead_code)]

use anchor_lang::prelude::*;

declare_id!("Fg6PaFpoGXkYsidMpWTK6W2BeZ7FEfcYkg476zPFsLnS");

#[derive(Accounts)]
pub struct InitSkip<'info> {
    #[account(init, payer = payer, space = 8, rent_exempt = skip)]
    pub data: Account<'info, Dummy>,
    #[account(mut)]
    pub payer: Signer<'info>,
    pub system_program: Program<'info, System>,
}

#[cfg(feature = "init-if-needed")]
#[derive(Accounts)]
pub struct InitIfNeededSkip<'info> {
    #[account(init_if_needed, payer = payer, space = 8, rent_exempt = skip)]
    pub data: Account<'info, Dummy>,
    #[account(mut)]
    pub payer: Signer<'info>,
    pub system_program: Program<'info, System>,
}

#[account]
pub struct Dummy {}
