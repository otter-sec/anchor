use anchor_lang::prelude::*;

declare_id!("11111111111111111111111111111111");

declare_program!(evented);

#[cfg(any(target_os = "solana", target_arch = "bpf"))]
fn emit_dynamic_declared_event(event: evented::events::BorshEvent<'_>) -> anchor_lang::Result<()> {
    anchor_lang::emit!(event);
    Ok(())
}
