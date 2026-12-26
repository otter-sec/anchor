use anchor_lang::prelude::*;

declare_id!("Hy6xBbKVJBPx5PV7VsUqrJxGaRFgbmyJkYyzc1L6YMmU");

declare_program!(weird_types);

#[cfg(any(target_os = "solana", target_arch = "bpf"))]
fn target_collection_types_preserve_map_set_semantics(value: &weird_types::Collections) {
    let _: &anchor_lang::__alloc::collections::BTreeMap<u8, u16> = &value.map;
    let _: &anchor_lang::__alloc::collections::BTreeSet<u64> = &value.set;
}
