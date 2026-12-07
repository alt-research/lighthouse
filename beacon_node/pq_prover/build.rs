mod revision_guard;

use std::{error::Error, io};

const REVISION_FILE: &str = include_str!("../../leanvm-revision");
const CURRENT_REVISION_FILE: &str = include_str!("../../leanvm-revision-v022");
const WORKSPACE_MANIFEST: &str = include_str!("../../Cargo.toml");
const WORKSPACE_LOCK: &str = include_str!("../../Cargo.lock");

fn main() -> Result<(), Box<dyn Error>> {
    for path in [
        "leanvm-revision",
        "leanvm-revision-v022",
        "Cargo.toml",
        "Cargo.lock",
        "beacon_node/pq_prover/revision_guard.rs",
    ] {
        println!("cargo:rerun-if-changed=../../{path}");
    }
    revision_guard::validate(
        REVISION_FILE,
        CURRENT_REVISION_FILE,
        WORKSPACE_MANIFEST,
        WORKSPACE_LOCK,
    )
    .map_err(io::Error::other)?;
    // Historical prover identity remains protocol 1. It never uses SDK0.22.
    println!(
        "cargo:rustc-env=LIGHTHOUSE_LEANVM_REVISION={}",
        REVISION_FILE.trim_end()
    );
    Ok(())
}
