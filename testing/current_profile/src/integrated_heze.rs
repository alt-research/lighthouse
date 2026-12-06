use ssz::{Decode, Encode};
use std::path::PathBuf;
use tree_hash::TreeHash;
use types::{
    BeaconState, ChainSpec, ConsensusProfile, Epoch, EthSpec, ForkName, ForkVersionDecode,
    MainnetEthSpec, MinimalEthSpec,
};

fn directory(preset: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../consensus/state_processing/tests/fixtures/heze-integrated-fe2a31bd")
        .join(preset)
}

fn bytes(preset: &str, name: &str) -> Vec<u8> {
    std::fs::read(directory(preset).join(format!("{name}.ssz"))).unwrap()
}

fn root(preset: &str, name: &str) -> Vec<u8> {
    let text = std::fs::read_to_string(directory(preset).join(format!("{name}.root"))).unwrap();
    hex::decode(text.trim().trim_start_matches("0x")).unwrap()
}

fn spec<E: EthSpec>() -> ChainSpec {
    let mut spec = ForkName::Gloas.make_genesis_spec(E::default_spec());
    spec.consensus_profile = ConsensusProfile::HezeFe2a31bd;
    spec.heze_fork_epoch = Some(Epoch::new(2));
    spec.eip8483_fork_epoch = None;
    spec.pq_fork_epoch = Some(Epoch::new(4));
    spec
}

fn check_state<E: EthSpec>(state: &mut BeaconState<E>, preset: &str, name: &str) {
    state.apply_pending_mutations().unwrap();
    let actual = state.as_ssz_bytes();
    let expected = bytes(preset, name);
    assert!(
        actual == expected,
        "{name}: SSZ lengths {} / {}, first differing byte {:?}",
        actual.len(),
        expected.len(),
        actual.iter().zip(&expected).position(|(a, b)| a != b)
    );
    let derived = match state {
        BeaconState::Gloas(inner) => inner.tree_hash_root(),
        BeaconState::Eip8483Current(inner) => inner.tree_hash_root(),
        BeaconState::PqCurrent(inner) => inner.tree_hash_root(),
        _ => panic!("wrong native schema for integrated Heze"),
    };
    assert_eq!(
        derived.as_slice(),
        root(preset, name),
        "{name}: derived root"
    );
    assert_eq!(
        state.canonical_root().unwrap().as_slice(),
        root(preset, name),
        "{name}: cached root"
    );
}

fn check_upgrades<E: EthSpec>(preset: &str) {
    let spec = spec::<E>();
    spec.validate_consensus_profile().unwrap();
    for case in ["unregistered", "mixed"] {
        let mut state = BeaconState::<E>::from_ssz_bytes_by_fork(
            &bytes(preset, &format!("{case}.gloas")),
            ForkName::Gloas,
        )
        .unwrap();
        check_state(&mut state, preset, &format!("{case}.gloas"));
        let previous_version = state.fork().current_version;
        let previous_bid = state.latest_execution_payload_bid_gloas().unwrap().clone();
        state_processing::upgrade::current_profile::upgrade_to_heze(&mut state, &spec).unwrap();
        assert_eq!(state.fork_name_unchecked(), ForkName::Eip8483Current);
        assert_eq!(state.fork().previous_version, previous_version);
        assert_eq!(state.fork().current_version, spec.heze_fork_version);
        assert_eq!(
            state.latest_execution_payload_bid_gloas().unwrap(),
            &previous_bid
        );
        check_state(&mut state, preset, &format!("{case}.heze-initial"));
        if case == "mixed" {
            let native = state.as_eip8483current_mut().unwrap();
            let mut reserved =
                types::compute_legacy_xmss_pubkey(native.validators.get(2).unwrap().bls_pubkey())
                    .as_bytes()
                    .to_vec();
            reserved.extend_from_slice(&[0; 32]);
            for (index, owner, data) in [
                (0, 31, [vec![7; 32], vec![8; 32]].concat()),
                (1, 32, reserved),
            ] {
                native
                    .process_validator_pq_registration_request(
                        &types::ValidatorPqRegistrationRequest {
                            source_address: types::Address::repeat_byte(owner),
                            validator_pubkey: *native.validators.get(index).unwrap().bls_pubkey(),
                            pq_data: data.as_slice().try_into().unwrap(),
                        },
                        &spec,
                    )
                    .unwrap();
            }
            let builder = native.builders.get(0).unwrap();
            let request = types::BuilderPqRegistrationRequest {
                source_address: builder.execution_address,
                builder_pubkey: *builder.bls_pubkey(),
                pq_data: [42; 32].into(),
            };
            native
                .process_builder_pq_registration_request(&request, &spec)
                .unwrap();
        }
        check_state(&mut state, preset, &format!("{case}.heze-registered"));

        // The immutable oracle supplies a later Heze proposal before direct PQ activation.
        let mut state = BeaconState::<E>::from_ssz_bytes_by_fork(
            &bytes(preset, &format!("{case}.pq-pre")),
            ForkName::Eip8483Current,
        )
        .unwrap();
        let previous_bid = state.latest_execution_payload_bid_gloas().unwrap().clone();
        state_processing::upgrade::current_profile::upgrade_to_pq(&mut state, &spec).unwrap();
        assert_eq!(state.fork().previous_version, spec.heze_fork_version);
        assert_eq!(state.fork().current_version, spec.pq_fork_version);
        assert_eq!(
            state.latest_execution_payload_bid_gloas().unwrap(),
            &previous_bid
        );
        check_state(&mut state, preset, &format!("{case}.pq"));
    }
}

fn check_wire<E: EthSpec>(preset: &str) {
    macro_rules! check {
        ($ty:ty, $name:literal) => {{
            let raw = bytes(preset, $name);
            let value = <$ty>::from_ssz_bytes(&raw).unwrap();
            assert_eq!(value.as_ssz_bytes(), raw);
            assert_eq!(value.tree_hash_root().as_slice(), root(preset, $name));
        }};
    }
    check!(types::ExecutionRequestsEip8483Current<E>, "heze-requests");
    check!(types::BeaconBlockBodyEip8483Current<E>, "heze-body");
    check!(types::BeaconBlockBodyPqCurrent<E>, "pq-body");
    check!(types::IndexedAttestationPqCurrent<E>, "pq-indexed");
    let raw = bytes(preset, "mixed.heze-initial");
    let current = spec::<E>().resolve_wire_fork(ForkName::Heze);
    assert!(BeaconState::<E>::from_ssz_bytes_by_fork(&raw, current).is_ok());
    for other in [ConsensusProfile::Historical, ConsensusProfile::Heze2f2bf712] {
        assert!(
            BeaconState::<E>::from_ssz_bytes_by_fork(&raw, other.resolve_wire_fork(ForkName::Heze))
                .is_err()
        );
    }
}

#[test]
fn integrated_heze_minimal_upgrades_match_independent_full_states() {
    check_upgrades::<MinimalEthSpec>("minimal");
}

#[test]
fn integrated_heze_mainnet_upgrades_match_independent_full_states() {
    check_upgrades::<MainnetEthSpec>("mainnet");
}

#[test]
fn integrated_heze_minimal_wire_and_wrong_profile_controls() {
    check_wire::<MinimalEthSpec>("minimal");
}

#[test]
fn integrated_heze_mainnet_wire_and_wrong_profile_controls() {
    check_wire::<MainnetEthSpec>("mainnet");
}

fn check_parent_commitments<E: EthSpec>(preset: &str) {
    use types::{
        ExecutionBlockHash, ExecutionPayloadBid, ExecutionPayloadBidGloas, ExecutionRequests,
        ExecutionRequestsEip8483Current, Hash256,
    };
    let directory = directory("").join("parents");
    let manifest: serde_json::Value =
        serde_json::from_slice(&std::fs::read(directory.join("manifest.json")).unwrap()).unwrap();
    let spec = spec::<E>();
    assert_eq!(spec.eip8483_fork_epoch, None);
    for (name, case) in manifest["presets"][preset]["cases"].as_object().unwrap() {
        let requests = ExecutionRequestsEip8483Current::<E>::from_ssz_bytes(
            &std::fs::read(directory.join(preset).join(format!("{name}.requests.ssz"))).unwrap(),
        )
        .unwrap();
        let bid = ExecutionPayloadBid::Gloas(
            ExecutionPayloadBidGloas::<E>::from_ssz_bytes(
                &std::fs::read(directory.join(preset).join(format!("{name}.bid.ssz"))).unwrap(),
            )
            .unwrap(),
        );
        let child_hash = ExecutionBlockHash::from_root(Hash256::from_slice(
            &hex::decode(
                case["child_parent_hash"]
                    .as_str()
                    .unwrap()
                    .trim_start_matches("0x"),
            )
            .unwrap(),
        ));
        let result = state_processing::per_block_processing::verify_current_parent_requests(
            &ExecutionRequests::Eip8483Current(requests),
            bid.to_ref(),
            child_hash,
            &spec,
        );
        assert_eq!(
            result.is_ok(),
            case["accepted"].as_bool().unwrap(),
            "{preset}/{name}: {result:?}"
        );
    }
}

#[test]
fn integrated_heze_minimal_first_full_parent_matches_independent_decisions() {
    check_parent_commitments::<MinimalEthSpec>("minimal");
}

#[test]
fn integrated_heze_mainnet_first_full_parent_matches_independent_decisions() {
    check_parent_commitments::<MainnetEthSpec>("mainnet");
}
