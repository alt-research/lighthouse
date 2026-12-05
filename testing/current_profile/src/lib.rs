//! Independent current-profile runtime acceptance. Historical fixtures are read
//! unchanged; these tests never regenerate an expected root or SSZ capture.

#[cfg(test)]
mod tests {
    use ssz::{Decode, Encode};
    use std::path::PathBuf;
    use tree_hash::TreeHash;
    use types::ForkVersionDecode;
    use types::{
        BeaconBlockBodyEip8483Current, BeaconBlockBodyHezeCurrent, BeaconBlockBodyPqCurrent,
        BeaconState, ConsensusProfile, EthSpec, ExecutionRequestsEip8483Current,
        ExecutionRequestsPqCurrent, ForkName, MinimalEthSpec as E,
    };

    fn vectors() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../consensus/state_processing/tests/fixtures/heze-pq-2f2bf7128c")
    }
    fn capture(name: &str) -> Vec<u8> {
        std::fs::read(vectors().join(format!("{name}.ssz"))).unwrap()
    }
    fn root(name: &str) -> Vec<u8> {
        let text = std::fs::read_to_string(vectors().join(format!("{name}.root"))).unwrap();
        hex::decode(text.trim().trim_start_matches("0x")).unwrap()
    }

    #[test]
    fn runtime_states_preserve_all_independent_ssz_and_cached_roots() {
        for case in ["mixed", "unregistered"] {
            for (stage, fork) in [
                ("gloas", ForkName::Gloas),
                ("heze", ForkName::HezeCurrent),
                ("eip8483", ForkName::Eip8483Current),
                ("pq", ForkName::PqCurrent),
            ] {
                let name = format!("{case}.{stage}");
                let bytes = capture(&name);
                let mut state = BeaconState::<E>::from_ssz_bytes_by_fork(&bytes, fork).unwrap();
                assert_eq!(state.fork_name_unchecked(), fork);
                assert_eq!(
                    state.as_ssz_bytes(),
                    bytes,
                    "{name}: changed physical fields"
                );
                assert_eq!(
                    match &state {
                        BeaconState::Gloas(inner) => inner.tree_hash_root(),
                        BeaconState::HezeCurrent(inner) => inner.tree_hash_root(),
                        BeaconState::Eip8483Current(inner) => inner.tree_hash_root(),
                        BeaconState::PqCurrent(inner) => inner.tree_hash_root(),
                        _ => panic!("wrong runtime variant"),
                    }
                    .as_slice(),
                    root(&name),
                    "{name}: derive root"
                );
                assert_eq!(
                    state.canonical_root().unwrap().as_slice(),
                    root(&name),
                    "{name}: cached root"
                );
            }
        }
    }
    #[test]
    fn runtime_bodies_and_requests_match_frozen_sparse_layouts() {
        macro_rules! check {
            ($ty:ty,$name:literal) => {{
                let bytes = capture($name);
                let value = <$ty>::from_ssz_bytes(&bytes).unwrap();
                assert_eq!(value.as_ssz_bytes(), bytes);
                assert_eq!(value.tree_hash_root().as_slice(), root($name), $name);
            }};
        }
        check!(BeaconBlockBodyHezeCurrent<E>, "heze-body");
        check!(BeaconBlockBodyEip8483Current<E>, "eip8483-body");
        check!(BeaconBlockBodyPqCurrent<E>, "pq-body");
        check!(
            types::IndexedAttestationPqCurrent<E>,
            "pq-indexed-attestation"
        );

        check!(ExecutionRequestsPqCurrent<E>, "pq-requests");
    }
    #[test]
    fn current_registration_caps_match_frozen_independent_vectors() {
        let caps = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../consensus/types/tests/fixtures/eip8483-caps-2f2bf7128c");
        for count in [16, 17, 1024] {
            let bytes = std::fs::read(caps.join(format!("builders-{count}.ssz"))).unwrap();
            let expected =
                std::fs::read_to_string(caps.join(format!("builders-{count}.root"))).unwrap();
            let value = ExecutionRequestsEip8483Current::<E>::from_ssz_bytes(&bytes).unwrap();
            assert_eq!(value.builder_pq_registrations.len(), count);
            assert_eq!(value.as_ssz_bytes(), bytes);
            assert_eq!(format!("{:#x}", value.tree_hash_root()), expected.trim());
        }
        let invalid = std::fs::read(caps.join("builders-1025.invalid.ssz")).unwrap();
        assert!(ExecutionRequestsEip8483Current::<E>::from_ssz_bytes(&invalid).is_err());
    }

    #[test]
    fn native_upgrade_entry_points_preserve_independent_full_states() {
        for case in ["mixed", "unregistered"] {
            let mut state = BeaconState::<E>::from_ssz_bytes_by_fork(
                &capture(&format!("{case}.gloas")),
                ForkName::Gloas,
            )
            .unwrap();
            let mut spec = E::default_spec();
            spec.consensus_profile = ConsensusProfile::Heze2f2bf712;
            for stage in ["heze", "eip8483", "pq"] {
                match stage {
                    "heze" => state_processing::upgrade::current_profile::upgrade_to_heze(
                        &mut state, &spec,
                    ),
                    "eip8483" => state_processing::upgrade::current_profile::upgrade_to_eip8483(
                        &mut state, &spec,
                    ),
                    "pq" => {
                        state_processing::upgrade::current_profile::upgrade_to_pq(&mut state, &spec)
                    }
                    _ => unreachable!(),
                }
                .unwrap();
                let name = format!("{case}.{stage}");
                let expected_name = if stage == "eip8483" {
                    "unregistered.eip8483".to_owned()
                } else {
                    name.clone()
                };
                assert!(
                    state.as_ssz_bytes() == capture(&expected_name),
                    "{name}: native upgrade bytes differ"
                );
                assert_eq!(
                    state.canonical_root().unwrap().as_slice(),
                    root(&expected_name),
                    "{name}"
                );
                if case == "mixed" && stage == "eip8483" {
                    let native = state.as_eip8483current_mut().unwrap();
                    let mut reserved = types::compute_legacy_xmss_pubkey(
                        native.validators.get(2).unwrap().bls_pubkey(),
                    )
                    .as_bytes()
                    .to_vec();
                    reserved.extend_from_slice(&[0; 32]);
                    for (index, owner, data) in [
                        (0, 31, [vec![7; 32], vec![8; 32]].concat()),
                        (1, 32, reserved),
                    ] {
                        let request = types::ValidatorPqRegistrationRequest {
                            source_address: types::Address::repeat_byte(owner),
                            validator_pubkey: *native.validators.get(index).unwrap().bls_pubkey(),
                            pq_data: data.as_slice().try_into().unwrap(),
                        };
                        native
                            .process_validator_pq_registration_request(&request, &spec)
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
                    assert!(
                        state.as_ssz_bytes() == capture(&name),
                        "native registration state differs"
                    );
                    assert_eq!(state.canonical_root().unwrap().as_slice(), root(&name));
                }
            }
        }
    }

    #[test]
    fn profile_configuration_cannot_alias_historical_forks() {
        let historical = E::default_spec();
        for fork in [
            ForkName::HezeCurrent,
            ForkName::Eip8483Current,
            ForkName::PqCurrent,
        ] {
            assert!(historical.fork_epoch(fork).is_none());
            let spec = fork.make_genesis_spec(historical.clone());
            assert_eq!(spec.consensus_profile, ConsensusProfile::Heze2f2bf712);
            assert_eq!(spec.fork_name_at_epoch(types::Epoch::new(0)), fork);
            for old in [ForkName::Heze, ForkName::Eip8483, ForkName::Pq] {
                assert!(spec.fork_epoch(old).is_none());
            }
        }
        for (old, tag) in [
            (ForkName::Pq, 8),
            (ForkName::Heze, 9),
            (ForkName::Eip8483, 10),
        ] {
            assert_eq!(old.as_ssz_bytes(), vec![tag]);
        }
    }
}
