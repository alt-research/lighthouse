//! Fail closed on SDK family drift, including aliases in the workspace lock.
use std::collections::BTreeSet;

const UPSTREAM: &str = "https://github.com/leanEthereum/leanVM";

fn revision(text: &str) -> Result<&str, &'static str> {
    let revision = text.strip_suffix('\n').unwrap_or(text);
    if revision.len() != 40
        || !revision
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
    {
        return Err("leanVM revisions must be full lowercase Git SHAs");
    }
    Ok(revision)
}

pub fn validate(
    historical: &str,
    current: &str,
    manifest: &str,
    lock: &str,
) -> Result<(), &'static str> {
    let historical = revision(historical)?;
    let current = revision(current)?;
    if historical == current {
        return Err("historical and SDK0.22 families must remain distinct");
    }
    let mut names = BTreeSet::new();
    for line in manifest.lines().filter(|line| line.contains(UPSTREAM)) {
        let (name, _) = line
            .split_once('=')
            .ok_or("invalid leanVM manifest entry")?;
        let name = name.trim();
        let pin = match name {
            "lean_vm" | "lean_xmss" => historical,
            "leanvm_claims" if line.contains("package = \"claims\"") => historical,
            "lean_xmss_v022" if line.contains("package = \"lean_xmss\"") => current,
            "lean_vm_v022" if line.contains("package = \"lean_vm\"") => current,
            _ => return Err("unrecognized leanVM dependency family or package alias"),
        };
        if !names.insert(name) || !line.contains(&format!("rev = \"{pin}\"")) {
            return Err("leanVM manifest dependency does not match its pinned family");
        }
    }
    if names.len() != 5 {
        return Err("missing leanVM workspace dependency");
    }
    let old_source = format!("source = \"git+{UPSTREAM}?rev={historical}#{historical}\"");
    let new_source = format!("source = \"git+{UPSTREAM}?rev={current}#{current}\"");
    let allowed_new = BTreeSet::from([
        "aggregation",
        "claims",
        "fiat_shamir_prover",
        "isa",
        "keccak256",
        "lean_da",
        "lean_sphincs",
        "lean_vm",
        "lean_vrf",
        "lean_xmss",
        "stable_keccak_gkr",
        "stable_lean_vm_core",
        "stable_parallel",
        "stable_pcs",
        "stable_primitives",
        "verifier",
        "zkdsl_compiler",
    ]);
    let mut old_packages = BTreeSet::new();
    let mut new_packages = BTreeSet::new();
    for package in lock.split("[[package]]") {
        let source = package
            .lines()
            .find(|line| line.starts_with("source = ") && line.contains(UPSTREAM));
        let Some(source) = source else { continue };
        let name = package
            .lines()
            .find_map(|line| line.strip_prefix("name = \"")?.strip_suffix('"'))
            .ok_or("leanVM lock package has no name")?;
        if source == old_source {
            if !old_packages.insert(name) {
                return Err("duplicate historical leanVM lock package");
            }
        } else if source == new_source && allowed_new.contains(name) {
            if !new_packages.insert(name) {
                return Err("duplicate SDK0.22 lock package");
            }
        } else {
            return Err("leanVM lock source or package does not match a pinned family");
        }
    }
    if !["lean_vm", "lean_xmss", "claims"]
        .iter()
        .all(|name| old_packages.contains(name))
        || new_packages != allowed_new
    {
        return Err("missing leanVM lock packages");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    const OLD: &str = include_str!("../../leanvm-revision");
    const NEW: &str = include_str!("../../leanvm-revision-v022");
    const MANIFEST: &str = include_str!("../../Cargo.toml");
    const LOCK: &str = include_str!("../../Cargo.lock");

    #[test]
    fn dual_sdk_lock_guard_accepts_only_explicit_revision_families() {
        assert_eq!(validate(OLD, NEW, MANIFEST, LOCK), Ok(()));
        for invalid in ["9d84a9b\n", "G".repeat(40).as_str(), "", "0\n"] {
            assert!(validate(OLD, invalid, MANIFEST, LOCK).is_err());
        }
        assert!(validate(OLD, OLD, MANIFEST, LOCK).is_err());
        let old = OLD.trim_end();
        let new = NEW.trim_end();
        assert!(validate(OLD, NEW, &MANIFEST.replace(&format!("lean_xmss_v022 = {{ package = \"lean_xmss\", git = \"{UPSTREAM}\", rev = \"{new}\""), &format!("lean_xmss_v022 = {{ package = \"lean_xmss\", git = \"{UPSTREAM}\", rev = \"{old}\"")), LOCK).is_err());
        assert!(
            validate(
                OLD,
                NEW,
                &MANIFEST.replace("lean_xmss_v022 =", "unrecognized_sdk ="),
                LOCK
            )
            .is_err()
        );
        assert!(
            validate(
                OLD,
                NEW,
                &MANIFEST.replace("package = \"claims\"", "package = \"lean_xmss\""),
                LOCK
            )
            .is_err()
        );
        assert!(
            validate(
                OLD,
                NEW,
                MANIFEST,
                &LOCK.replace(&format!("?rev={new}#{new}"), &format!("?rev={old}#{old}"))
            )
            .is_err()
        );
        assert!(
            validate(
                OLD,
                NEW,
                MANIFEST,
                &LOCK.replace(&format!("?rev={new}#{new}"), &format!("?rev={new}#{old}"))
            )
            .is_err()
        );
        assert!(validate(OLD, NEW, MANIFEST, &format!("{LOCK}\n[[package]]\nname = \"unreviewed_sdk\"\nsource = \"git+{UPSTREAM}?rev={new}#{new}\"\n")).is_err());
    }
}
