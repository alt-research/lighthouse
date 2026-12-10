//! Exercise the EF file loaders against the independently encoded, frozen SDK022 corpus.
//! Patterned signatures are SSZ fixtures, not a claim of cryptographic validity.
use super::*;
use flate2::read::GzDecoder;
use ssz::Encode;
use std::io::Read;
use tree_hash::TreeHash;
use types::{BeaconBlockBody, MainnetEthSpec, MinimalEthSpec};

fn frozen_bytes(preset: &str, name: &str) -> (Vec<u8>, types::Hash256) {
    let manifest: serde_json::Value = serde_json::from_str(include_str!(
        "../../source-pinned/pq780d3d1f/native-schema.json"
    ))
    .unwrap();
    let fixture = &manifest["presets"][preset][name];
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("source-pinned/pq780d3d1f")
        .join(fixture["file"].as_str().unwrap());
    let mut bytes = Vec::new();
    GzDecoder::new(std::fs::File::open(path).unwrap())
        .read_to_end(&mut bytes)
        .unwrap();
    assert_eq!(bytes.len(), fixture["length"].as_u64().unwrap() as usize);
    let root = serde_json::from_value(fixture["root"].clone()).unwrap();
    (bytes, root)
}

fn write_snappy(path: &Path, name: &str, bytes: &[u8]) {
    std::fs::write(
        path.join(name),
        snap::raw::Encoder::new().compress_vec(bytes).unwrap(),
    )
    .unwrap();
}

fn check_body_loaders<E: EthSpec>(preset: &str) {
    for label in ["zero", "pattern"] {
        let (bytes, root) = frozen_bytes(preset, &format!("BeaconBlockBody.{label}"));
        let dir = tempfile::tempdir().unwrap();
        write_snappy(dir.path(), "object.ssz_snappy", &bytes);
        std::fs::write(
            dir.path().join("proof.yaml"),
            format!("leaf: {root:?}\nleaf_index: 0\nbranch: []\n"),
        )
        .unwrap();

        let body =
            BeaconBlockBodyMerkleProofValidity::<E>::load_from_dir(dir.path(), ForkName::Pq022)
                .unwrap()
                .block_body;
        let kzg = KzgInclusionMerkleProofValidity::<E>::load_from_dir(dir.path(), ForkName::Pq022)
            .unwrap()
            .block;
        for loaded in [body, kzg] {
            let BeaconBlockBody::Pq022(loaded) = loaded else {
                panic!("native fixture must load as SDK022")
            };
            assert_eq!(loaded.as_ssz_bytes(), bytes);
            assert_eq!(loaded.tree_hash_root(), root);
        }
        // The native 1556-byte authentication must not be read as an older family.
        for fork in [ForkName::Gloas, ForkName::Pq, ForkName::PqCurrent] {
            assert!(
                BeaconBlockBodyMerkleProofValidity::<E>::load_from_dir(dir.path(), fork).is_err()
            );
            assert!(KzgInclusionMerkleProofValidity::<E>::load_from_dir(dir.path(), fork).is_err());
        }
    }
}

#[test]
fn pq022_ef_body_loaders_preserve_frozen_bytes_and_roots() {
    check_body_loaders::<MainnetEthSpec>("mainnet");
    check_body_loaders::<MinimalEthSpec>("minimal");
}

#[test]
fn pq022_ef_transition_rejects_retained_state_migration() {
    let dir = tempfile::tempdir().unwrap();
    // This must fail on the unsupported migration, before trying to read a pre-state.
    std::fs::write(
        dir.path().join("meta.yaml"),
        "post_fork: pq\nfork_epoch: 1\nblocks_count: 0\n",
    )
    .unwrap();
    assert!(matches!(
        TransitionTest::<MinimalEthSpec>::load_from_dir(dir.path(), ForkName::Pq022),
        Err(Error::FailedToParseTest(message))
            if message.contains("requires native genesis")
    ));
}
