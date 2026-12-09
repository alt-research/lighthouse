//! New fixtures are independently encoded by the stdlib Python oracle. Historical
//! fixtures and roots remain untouched. Patterned signature bytes test SSZ only.
use context_deserialize::ContextDeserialize;
use serde::Deserialize;
use ssz::{Decode, Encode};
use ssz_types::FixedVector;
use std::collections::BTreeMap;
use tree_hash::TreeHash;
use types::*;

#[derive(Deserialize)]
struct Fixture {
    ssz: String,
    root: Hash256,
}

#[derive(Deserialize)]
struct Fixtures {
    revision: String,
    fixtures: BTreeMap<String, Vec<Fixture>>,
}

fn fixtures() -> Fixtures {
    let fixtures: Fixtures = serde_json::from_str(include_str!(
        "../../../testing/ef_tests/source-pinned/pq780d3d1f/fixed-schema.json"
    ))
    .unwrap();
    assert_eq!(
        fixtures.revision,
        "780d3d1f6f2d70e54adf277ae124a53b95011bc2"
    );
    fixtures
}

fn check<T: Decode + Encode + TreeHash>(fixtures: &Fixtures, name: &str) {
    for fixture in &fixtures.fixtures[name] {
        let bytes = hex::decode(&fixture.ssz).unwrap();
        let value = T::from_ssz_bytes(&bytes).unwrap();
        assert_eq!(value.as_ssz_bytes(), bytes, "{name}");
        assert_eq!(value.tree_hash_root(), fixture.root, "{name}");
    }
}

#[test]
fn pq022_fixed_containers_match_independent_ssz_and_roots() {
    let fixtures = fixtures();
    check::<SignedBeaconBlockHeaderPq022>(&fixtures, "SignedBeaconBlockHeader");
    check::<SingleAttestationPq022>(&fixtures, "SingleAttestation");
    check::<PayloadAttestationMessagePq022>(&fixtures, "PayloadAttestationMessage");
    check::<SignedProposerPreferencesPq022>(&fixtures, "SignedProposerPreferences");
    check::<ProposerSlashingPq022>(&fixtures, "ProposerSlashing");
}

fn check_ptc<E: EthSpec>(name: &str) {
    let fixtures = fixtures();
    check::<FixedVector<u64, E::PTCSizePq>>(&fixtures, &format!("PTC_{name}"));
    check::<FixedVector<FixedVector<u64, E::PTCSizePq>, E::PtcWindowLength>>(
        &fixtures,
        &format!("PTC_window_{name}"),
    );
    // A retained historical window cannot be silently decoded as the new fork.
    for fixture in &fixtures.fixtures[&format!("PTC_window_{name}")] {
        let bytes = hex::decode(&fixture.ssz).unwrap();
        assert!(
            FixedVector::<FixedVector<u64, E::PTCSize>, E::PtcWindowLength>::from_ssz_bytes(&bytes)
                .is_err()
        );
    }
}

#[test]
fn pq022_ptc_presets_and_windows_match_independent_vectors() {
    assert_eq!(MainnetEthSpec::ptc_size_pq(), 32);
    assert_eq!(MinimalEthSpec::ptc_size_pq(), 8);
    assert_eq!(MainnetEthSpec::ptc_size(), 512);
    assert_eq!(MinimalEthSpec::ptc_size(), 16);
    check_ptc::<MainnetEthSpec>("mainnet");
    check_ptc::<MinimalEthSpec>("minimal");
}

#[test]
fn explicit_fork_decoders_select_1556_byte_family_and_reject_old_families() {
    let fixtures = fixtures();
    for fixture in &fixtures.fixtures["SignedBeaconBlockHeader"] {
        let bytes = hex::decode(&fixture.ssz).unwrap();
        let value =
            SignedBeaconBlockHeader::from_ssz_bytes_by_fork(&bytes, ForkName::Pq022).unwrap();
        assert!(matches!(value, SignedBeaconBlockHeader::Pq022(_)));
        assert_eq!(value.as_ssz_bytes(), bytes);
        for fork in [ForkName::Gloas, ForkName::Pq, ForkName::PqCurrent] {
            assert!(SignedBeaconBlockHeader::from_ssz_bytes_by_fork(&bytes, fork).is_err());
        }
    }
    for fixture in &fixtures.fixtures["SingleAttestation"] {
        let bytes = hex::decode(&fixture.ssz).unwrap();
        let value = SingleAttestation::from_ssz_bytes_by_fork(&bytes, ForkName::Pq022).unwrap();
        assert!(matches!(value, SingleAttestation::Pq022(_)));
        let json = serde_json::to_string(&value).unwrap();
        let mut decoder = serde_json::Deserializer::from_str(&json);
        let decoded =
            SingleAttestation::context_deserialize(&mut decoder, ForkName::Pq022).unwrap();
        assert_eq!(decoded, value);
        for fork in [ForkName::Gloas, ForkName::Pq, ForkName::PqCurrent] {
            assert!(SingleAttestation::from_ssz_bytes_by_fork(&bytes, fork).is_err());
            let mut decoder = serde_json::Deserializer::from_str(&json);
            assert!(SingleAttestation::context_deserialize(&mut decoder, fork).is_err());
        }
    }
    for fixture in &fixtures.fixtures["PayloadAttestationMessage"] {
        let bytes = hex::decode(&fixture.ssz).unwrap();
        assert!(matches!(
            PayloadAttestationMessage::from_ssz_bytes_by_fork(&bytes, ForkName::Pq022).unwrap(),
            PayloadAttestationMessage::Pq022(_)
        ));
        for fork in [ForkName::Gloas, ForkName::Pq, ForkName::PqCurrent] {
            assert!(PayloadAttestationMessage::from_ssz_bytes_by_fork(&bytes, fork).is_err());
        }
    }
    for fixture in &fixtures.fixtures["SignedProposerPreferences"] {
        let bytes = hex::decode(&fixture.ssz).unwrap();
        assert!(matches!(
            SignedProposerPreferences::from_ssz_bytes_by_fork(&bytes, ForkName::Pq022).unwrap(),
            SignedProposerPreferences::Pq022(_)
        ));
        for fork in [ForkName::Gloas, ForkName::Pq, ForkName::PqCurrent] {
            assert!(SignedProposerPreferences::from_ssz_bytes_by_fork(&bytes, fork).is_err());
        }
    }
    for fixture in &fixtures.fixtures["ProposerSlashing"] {
        let bytes = hex::decode(&fixture.ssz).unwrap();
        assert!(matches!(
            ProposerSlashing::from_ssz_bytes_by_fork(&bytes, ForkName::Pq022).unwrap(),
            ProposerSlashing::Pq022(_)
        ));
        for fork in [ForkName::Gloas, ForkName::Pq, ForkName::PqCurrent] {
            assert!(ProposerSlashing::from_ssz_bytes_by_fork(&bytes, fork).is_err());
        }
    }
}

#[test]
fn pq022_wire_context_does_not_reinterpret_retained_fork() {
    let spec = ForkName::Pq022.make_genesis_spec(MinimalEthSpec::default_spec());
    spec.validate_consensus_profile().unwrap();
    assert_eq!(
        spec.fork_name_at_slot::<MinimalEthSpec>(spec.genesis_slot),
        ForkName::Pq022
    );
    assert_eq!(spec.resolve_wire_fork(ForkName::Pq), ForkName::Pq022);
    assert_eq!(
        spec.resolve_wire_fork(ForkName::PqCurrent),
        ForkName::PqCurrent
    );
    assert_eq!(ForkName::Pq022.wire_name(), "pq");
    let legacy = ForkName::PqCurrent.make_genesis_spec(MinimalEthSpec::default_spec());
    assert_eq!(legacy.resolve_wire_fork(ForkName::Pq), ForkName::PqCurrent);
}

#[test]
fn pq022_bounds_match_pinned_mainnet_and_minimal_presets() {
    assert_eq!(
        MainnetEthSpec::max_signed_aggregate_and_proof_size_pq022(),
        1_054_383
    );
    assert_eq!(
        MinimalEthSpec::max_signed_aggregate_and_proof_size_pq022(),
        1_051_310
    );
    assert_eq!(
        MainnetEthSpec::max_signed_execution_payload_bid_size_pq022(),
        198_392
    );
    assert_eq!(
        MinimalEthSpec::max_signed_execution_payload_bid_size_pq022(),
        198_392
    );
}

#[derive(Deserialize)]
struct NativeCase {
    file: String,
    length: usize,
    sha256: String,
    gzip_sha256: String,
    root: Hash256,
}

#[derive(Deserialize)]
struct NativeFixtures {
    revision: String,
    presets: BTreeMap<String, BTreeMap<String, NativeCase>>,
}

fn native_bytes(fixture: &NativeCase) -> Vec<u8> {
    use std::io::Read;
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../testing/ef_tests/source-pinned/pq780d3d1f")
        .join(&fixture.file);
    let compressed = std::fs::read(path).unwrap();
    assert_eq!(
        hex::encode(ethereum_hashing::hash(&compressed)),
        fixture.gzip_sha256
    );
    let mut raw = Vec::new();
    flate2::read::GzDecoder::new(compressed.as_slice())
        .read_to_end(&mut raw)
        .unwrap();
    assert_eq!(raw.len(), fixture.length);
    assert_eq!(hex::encode(ethereum_hashing::hash(&raw)), fixture.sha256);
    raw
}

fn check_native<T: Decode + Encode + TreeHash>(cases: &BTreeMap<String, NativeCase>, name: &str) {
    for label in ["zero", "pattern"] {
        let fixture = &cases[&format!("{name}.{label}")];
        let raw = native_bytes(fixture);
        let value =
            T::from_ssz_bytes(&raw).unwrap_or_else(|error| panic!("{name}.{label}: {error:?}"));
        assert_eq!(value.as_ssz_bytes(), raw, "{name}.{label}");
        assert_eq!(value.tree_hash_root(), fixture.root, "{name}.{label}");
    }
}

fn check_native_preset<E: EthSpec>(preset: &str) {
    let fixtures: NativeFixtures = serde_json::from_str(include_str!(
        "../../../testing/ef_tests/source-pinned/pq780d3d1f/native-schema.json"
    ))
    .unwrap();
    assert_eq!(
        fixtures.revision,
        "780d3d1f6f2d70e54adf277ae124a53b95011bc2"
    );
    let cases = &fixtures.presets[preset];
    assert_eq!(cases.len(), 26, "every frozen case must be executed");
    check_native::<AttestationPq022<E>>(cases, "Attestation");
    check_native::<IndexedAttestationPq022<E>>(cases, "IndexedAttestation");
    check_native::<AttesterSlashingPq022<E>>(cases, "AttesterSlashing");
    check_native::<AggregateAndProofPq022<E>>(cases, "AggregateAndProof");
    check_native::<SignedAggregateAndProofPq022<E>>(cases, "SignedAggregateAndProof");
    check_native::<ExecutionRequestsPq022<E>>(cases, "ExecutionRequests");
    check_native::<SignedExecutionPayloadBidPq022<E>>(cases, "SignedExecutionPayloadBid");
    check_native::<ExecutionPayloadEnvelopePq022<E>>(cases, "ExecutionPayloadEnvelope");
    check_native::<SignedExecutionPayloadEnvelopePq022<E>>(cases, "SignedExecutionPayloadEnvelope");
    // The public fork-context codecs must preserve the same independent bytes
    // and roots as the concrete types, on both presets and both frozen patterns.
    for label in ["zero", "pattern"] {
        let fixture = &cases[&format!("ExecutionPayloadEnvelope.{label}")];
        let raw = native_bytes(fixture);
        let decoded =
            ExecutionPayloadEnvelope::<E>::from_ssz_bytes_by_fork(&raw, ForkName::Pq022).unwrap();
        assert_eq!(decoded.as_ssz_bytes(), raw);
        assert_eq!(decoded.tree_hash_root(), fixture.root);
        let json = serde_json::to_value(&decoded).unwrap();
        let decoded =
            ExecutionPayloadEnvelope::<E>::context_deserialize(json, ForkName::Pq022).unwrap();
        assert_eq!(decoded.as_ssz_bytes(), raw);
        assert_eq!(decoded.tree_hash_root(), fixture.root);
        let fixture = &cases[&format!("SignedExecutionPayloadEnvelope.{label}")];
        let raw = native_bytes(fixture);
        let decoded =
            SignedExecutionPayloadEnvelope::<E>::from_ssz_bytes_by_fork(&raw, ForkName::Pq022)
                .unwrap();
        assert_eq!(decoded.as_ssz_bytes(), raw);
        assert_eq!(decoded.tree_hash_root(), fixture.root);
        let json = serde_json::to_value(&decoded).unwrap();
        let decoded =
            SignedExecutionPayloadEnvelope::<E>::context_deserialize(json, ForkName::Pq022)
                .unwrap();
        assert_eq!(decoded.as_ssz_bytes(), raw);
        assert_eq!(decoded.tree_hash_root(), fixture.root);
        assert!(
            SignedExecutionPayloadEnvelope::<E>::from_ssz_bytes_by_fork(&raw, ForkName::PqCurrent)
                .is_err()
        );
    }
    check_native::<BeaconBlockBodyPq022<E>>(cases, "BeaconBlockBody");
    check_native::<BeaconBlockPq022<E>>(cases, "BeaconBlock");
    check_native::<SignedBeaconBlockPq022<E>>(cases, "SignedBeaconBlock");
    let spec = ForkName::Pq022.make_genesis_spec(E::default_spec());
    for label in ["zero", "pattern"] {
        let fixture = &cases[&format!("BeaconState.{label}")];
        let raw = native_bytes(fixture);
        let mut state = BeaconState::<E>::from_ssz_bytes(&raw, &spec).unwrap();
        assert_eq!(state.fork_name_unchecked(), ForkName::Pq022);
        assert_eq!(state.as_ssz_bytes(), raw);
        assert_eq!(
            state.canonical_root().unwrap(),
            fixture.root,
            "BeaconState.{label}"
        );
        assert_eq!(
            state.canonical_root().unwrap(),
            fixture.root,
            "BeaconState.{label} cached"
        );
        assert_eq!(
            BeaconState::<E>::from_ssz_bytes_by_fork(&raw, ForkName::Pq022).unwrap(),
            state
        );
        let slashing_bytes = native_bytes(&cases[&format!("AttesterSlashing.{label}")]);
        let slashing =
            AttesterSlashing::<E>::from_ssz_bytes_by_fork(&slashing_bytes, ForkName::Pq022)
                .unwrap();
        assert!(matches!(slashing, AttesterSlashing::Pq022(_)));
        assert_eq!(
            slashing.tree_hash_root(),
            cases[&format!("AttesterSlashing.{label}")].root
        );
        let json = serde_json::to_string(&slashing).unwrap();
        let mut decoder = serde_json::Deserializer::from_str(&json);
        let decoded =
            AttesterSlashing::<E>::context_deserialize(&mut decoder, ForkName::Pq022).unwrap();
        assert_eq!(decoded, slashing);
        let block = native_bytes(&cases[&format!("SignedBeaconBlock.{label}")]);
        let decoded =
            SignedBeaconBlock::<E>::from_ssz_bytes_by_fork(&block, ForkName::Pq022).unwrap();
        assert_eq!(decoded.fork_name_unchecked(), ForkName::Pq022);
        assert_eq!(decoded.as_ssz_bytes(), block);
        assert_eq!(
            decoded.tree_hash_root(),
            cases[&format!("SignedBeaconBlock.{label}")].root
        );
        assert_eq!(
            SignedBeaconBlock::<E>::any_from_ssz_bytes(&block).unwrap(),
            decoded
        );
    }
}

#[test]
fn pq022_minimal_all_native_containers_match_unmodified_pyspec() {
    check_native_preset::<MinimalEthSpec>("minimal");
}

#[test]
fn pq022_mainnet_all_native_containers_match_unmodified_pyspec() {
    check_native_preset::<MainnetEthSpec>("mainnet");
}

#[test]
fn pq022_auth_sidecar_keeps_native_signature_and_dependency_proof_after_body_pruning() {
    type E = MinimalEthSpec;
    for proof in [None, Some(vec![]), Some(vec![1, 2, 3, 4])] {
        let selector = if proof.is_some() { 5 } else { 4 };
        let mut message = ExecutionPayloadEnvelopePq022::<E> {
            payload: ExecutionPayloadGloas::default(),
            execution_requests: Default::default(),
            builder_index: 0,
            beacon_block_root: Hash256::ZERO,
            parent_beacon_block_root: Hash256::ZERO,
        };
        message.payload.dependency_proof =
            proof.map(|proof| DependencyProof8288::new(proof).unwrap());
        let original = SignedExecutionPayloadEnvelope::Pq022(SignedExecutionPayloadEnvelopePq022 {
            message,
            signature: XmssSignatureV022::from([0x22; 1556]),
        });
        let bytes = original.as_ssz_bytes();
        let root = original.tree_hash_root();
        let decoded =
            SignedExecutionPayloadEnvelope::<E>::from_ssz_bytes_by_fork(&bytes, ForkName::Pq022)
                .unwrap();
        assert_eq!(decoded.as_ssz_bytes(), bytes);
        assert_eq!(decoded.tree_hash_root(), root);
        let json = serde_json::to_value(&original).unwrap();
        let decoded =
            SignedExecutionPayloadEnvelope::<E>::context_deserialize(json, ForkName::Pq022)
                .unwrap();
        assert_eq!(decoded.as_ssz_bytes(), bytes);
        assert_eq!(decoded.tree_hash_root(), root);
        let (projection, auth) = original.into_current_projection().unwrap();
        let stored = auth.as_ssz_bytes();
        assert_eq!(stored[0], selector);
        let auth = CurrentEnvelopeAuth::<E>::from_ssz_bytes(&stored).unwrap();
        assert_eq!(auth.fork_name(), ForkName::Pq022);
        let summary = SignedExecutionPayloadEnvelopeSummary::from(&projection);
        let body = ExecutionPayloadBody::from(&projection.message.payload);
        let projected = summary.into_envelope(body);
        assert!(projected.message.payload.dependency_proof.is_none());
        assert!(auth.matches_summary(&SignedExecutionPayloadEnvelopeSummary::from(&projected)));
        let restored = auth.restore(projected);
        assert_eq!(restored.as_ssz_bytes(), bytes);
        assert_eq!(restored.tree_hash_root(), root);
        let mut wrong_family = stored;
        wrong_family[0] = if selector == 5 { 3 } else { 2 };
        assert!(CurrentEnvelopeAuth::<E>::from_ssz_bytes(&wrong_family).is_err());
    }
}

#[test]
fn pq022_attestation_storage_appends_tags_and_keeps_all_retained_tags() {
    type E = MinimalEthSpec;
    for (fork, selector) in [
        (ForkName::Base, 0),
        (ForkName::Electra, 1),
        (ForkName::Gloas, 2),
        (ForkName::Pq, 3),
        (ForkName::PqCurrent, 3),
        (ForkName::Pq022, 4),
    ] {
        let spec = fork.make_genesis_spec(E::default_spec());
        let att = Attestation::<E>::empty_for_signing(
            0,
            1,
            spec.genesis_slot,
            Hash256::ZERO,
            Checkpoint::default(),
            Checkpoint::default(),
            false,
            &spec,
        )
        .unwrap();
        let stored = AttestationOnDisk::from(att.clone()).as_ssz_bytes();
        assert_eq!(stored[0], selector);
        let restored = Attestation::<E>::from(AttestationOnDisk::from_ssz_bytes(&stored).unwrap());
        assert_eq!(restored, att);
    }
}

#[test]
fn pq022_slashing_storage_appends_tags_and_keeps_all_retained_tags() {
    type E = MinimalEthSpec;
    // Both indexed forms have variable indices. The BLS form holds a fixed
    // signature; the PQ form holds a variable proof. These inputs test storage
    // framing only and make no claim of slashability or cryptographic validity.
    for (fork, selector) in [
        (ForkName::Base, 0),
        (ForkName::Electra, 1),
        (ForkName::Gloas, 2),
        (ForkName::Pq, 3),
        (ForkName::PqCurrent, 4),
        (ForkName::Pq022, 5),
    ] {
        let mut indexed = if fork.pq_enabled() { 136u32 } else { 228u32 }
            .to_le_bytes()
            .to_vec();
        indexed.extend_from_slice(&[0; 128]);
        if fork.pq_enabled() {
            indexed.extend_from_slice(&136u32.to_le_bytes());
        } else {
            indexed.extend_from_slice(&bls::AggregateSignature::empty().as_ssz_bytes());
        }
        let mut raw = 8u32.to_le_bytes().to_vec();
        raw.extend_from_slice(&(8u32 + indexed.len() as u32).to_le_bytes());
        raw.extend_from_slice(&indexed);
        raw.extend_from_slice(&indexed);
        let slashing = AttesterSlashing::<E>::from_ssz_bytes_by_fork(&raw, fork).unwrap();
        let stored = AttesterSlashingOnDisk::from(slashing.clone()).as_ssz_bytes();
        assert_eq!(stored[0], selector);
        assert_eq!(
            AttesterSlashing::<E>::from(AttesterSlashingOnDisk::from_ssz_bytes(&stored).unwrap()),
            slashing
        );
    }
}
