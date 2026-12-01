//! `anchor new` must key `Anchor.toml` by the snake_case lib name, as
//! `anchor init` does, so `keys list` and `keys sync` can find the entry.

use {std::process::Command, tempfile::tempdir};

fn anchor(dir: &std::path::Path, args: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_anchor"))
        .current_dir(dir)
        .args(args)
        .output()
        .unwrap()
}

#[test]
fn new_keys_dashed_program_by_lib_name() {
    let tmp = tempdir().unwrap();
    let out = anchor(tmp.path(), &["init", "ws", "--no-install", "--no-git"]);
    assert!(out.status.success(), "{out:?}");
    let ws = tmp.path().join("ws");

    let out = anchor(&ws, &["new", "my-prog"]);
    assert!(out.status.success(), "{out:?}");

    let toml = std::fs::read_to_string(ws.join("Anchor.toml")).unwrap();
    assert!(toml.contains("my_prog = "), "{toml}");
    assert!(!toml.contains("my-prog = "), "{toml}");

    // The snake_case spelling is the same program, so it is a duplicate.
    let out = anchor(&ws, &["new", "my_prog"]);
    assert!(!out.status.success());
    assert!(String::from_utf8_lossy(&out.stderr).contains("already exists"));
}
