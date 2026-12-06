//! Independent current-profile runtime acceptance. Historical fixtures are read
//! unchanged; these tests never regenerate an expected root or SSZ capture.

#[cfg(test)]
mod integrated_heze;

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
    #[test]
    fn current_envelope_authentication_roundtrips_without_dropping_registration_lists() {
        use types::*;
        let caps = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../consensus/types/tests/fixtures/eip8483-caps-2f2bf7128c/builders-17.ssz");
        let requests =
            ExecutionRequestsEip8483Current::<E>::from_ssz_bytes(&std::fs::read(caps).unwrap())
                .unwrap();
        let key = types::test_utils::generate_deterministic_keypair(0);
        let spec = ForkName::Eip8483Current.make_genesis_spec(E::default_spec());
        let fork = spec.fork_for_name(ForkName::Eip8483Current).unwrap();
        let genesis = Hash256::repeat_byte(42);
        let mut message = ExecutionPayloadEnvelopeEip8483Current::empty();
        message.execution_requests = requests.clone();
        let domain = spec.get_domain(Epoch::new(0), Domain::BeaconBuilder, &fork, genesis);
        let signature = key.sk.sign(message.signing_root(domain));
        let native = SignedExecutionPayloadEnvelopeEip8483Current { message, signature };
        assert!(native.verify_signature(&key.pk, &fork, genesis, &spec));
        let native = SignedExecutionPayloadEnvelope::Eip8483Current(native);
        let bytes = native.as_ssz_bytes();
        let native_root = native.tree_hash_root();
        let (projected, auth) = native.into_current_projection().unwrap();
        assert!(!projected.verify_signature(&key.pk, &fork, genesis, &spec));
        let auth = CurrentEnvelopeAuth::<E>::from_ssz_bytes(&auth.as_ssz_bytes()).unwrap();
        let restored = auth.restore(projected);
        assert_eq!(restored.as_ssz_bytes(), bytes);
        assert_eq!(restored.tree_hash_root(), native_root);
        assert_eq!(
            restored
                .execution_requests()
                .get_execution_requests_list()
                .len(),
            1
        );
        let pq_requests = ExecutionRequests::Eip8483Current(requests)
            .into_current_fork(ForkName::PqCurrent)
            .unwrap();
        let ExecutionRequests::PqCurrent(pq_requests) = pq_requests else {
            panic!("native PQ requests")
        };
        assert_eq!(pq_requests.builder_pq_registrations.len(), 17);
        assert_eq!(pq_requests.get_execution_requests_list()[0][0], 6);
        let pq_message = ExecutionPayloadEnvelopePqCurrent {
            payload: ExecutionPayloadGloas::<E>::default(),
            execution_requests: pq_requests,
            builder_index: 0,
            beacon_block_root: Hash256::ZERO,
            parent_beacon_block_root: Hash256::ZERO,
        };
        let native =
            SignedExecutionPayloadEnvelope::PqCurrent(SignedExecutionPayloadEnvelopePqCurrent {
                message: pq_message,
                signature: XmssSignature::empty(),
            });
        let bytes = native.as_ssz_bytes();
        let (projected, auth) = native.into_current_projection().unwrap();
        assert_eq!(
            auth.requests().to_ref().get_execution_requests_list()[0][0],
            6
        );
        assert_eq!(
            CurrentEnvelopeAuth::<E>::from_ssz_bytes(&auth.as_ssz_bytes())
                .unwrap()
                .restore(projected)
                .as_ssz_bytes(),
            bytes
        );
    }

    #[test]
    fn current_heze_envelope_keeps_its_native_selector_on_ssz_and_json_decode() {
        use context_deserialize::ContextDeserialize;
        use types::*;
        let native = SignedExecutionPayloadEnvelope::HezeCurrent(
            SignedExecutionPayloadEnvelopeHezeCurrent {
                message: ExecutionPayloadEnvelopeHezeCurrent::<E>::empty(),
                signature: bls::Signature::empty(),
            },
        );
        let bytes = native.as_ssz_bytes();
        let decoded = SignedExecutionPayloadEnvelope::<E>::from_ssz_bytes_by_fork(
            &bytes,
            ForkName::HezeCurrent,
        )
        .unwrap();
        assert!(matches!(
            decoded,
            SignedExecutionPayloadEnvelope::HezeCurrent(_)
        ));
        let json = serde_json::to_string(&native).unwrap();
        let decoded = SignedExecutionPayloadEnvelope::<E>::context_deserialize(
            &mut serde_json::Deserializer::from_str(&json),
            ForkName::HezeCurrent,
        )
        .unwrap();
        assert!(matches!(
            decoded,
            SignedExecutionPayloadEnvelope::HezeCurrent(_)
        ));
        let (projected, auth) = native.into_current_projection().unwrap();
        assert_eq!(auth.restore(projected).as_ssz_bytes(), bytes);
        let legacy =
            SignedExecutionPayloadEnvelope::Gloas(SignedExecutionPayloadEnvelopeGloas::<E> {
                message: ExecutionPayloadEnvelopeGloas::empty(),
                signature: bls::Signature::empty(),
            });
        assert!(legacy.into_current_projection().is_err());
    }

    #[test]
    fn current_consensus_uses_carried_leaf_while_registration_and_historical_binding_stay_strict() {
        let fixture: serde_json::Value = serde_json::from_str(include_str!(
            "../../../crypto/xmss/test_vectors/registration-pop-edba685d.json"
        ))
        .unwrap();
        let bytes = |name: &str| hex::decode(fixture[name].as_str().unwrap()).unwrap();
        let key = xmss::XmssPublicKey::from_bytes(&bytes("xmss_pubkey")).unwrap();
        let signature = xmss::XmssSignature::from_bytes(&bytes("nonzero_leaf_signature")).unwrap();
        let message = types::Hash256::from_slice(&bytes("message"));
        assert_eq!(
            state_processing::pq::verify_current_signature(&key, message, &signature),
            !xmss::FAKE_CRYPTO
        );
        assert!(!state_processing::pq::verify_signature(
            &key, 0, message, &signature
        ));
        assert!(!xmss::registration::verify_pop(
            &bytes("chain_id").try_into().unwrap(),
            &bytes("bls_pubkey").try_into().unwrap(),
            &key,
            &signature
        ));
        assert!(!state_processing::pq::verify_current_signature(
            &key,
            types::Hash256::repeat_byte(3),
            &signature
        ));
    }

    #[test]
    fn native_parent_request_validation_matches_all_frozen_current_pq_controls() {
        use types::*;
        let directory = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../consensus/state_processing/tests/fixtures/pq-parent-2f2bf7128c");
        let manifest: serde_json::Value =
            serde_json::from_slice(&std::fs::read(directory.join("manifest.json")).unwrap())
                .unwrap();
        let mut spec = ForkName::PqCurrent.make_genesis_spec(E::default_spec());
        spec.pq_fork_epoch = Some(Epoch::new(manifest["pq_fork_epoch"].as_u64().unwrap()));
        for (name, case) in manifest["cases"].as_object().unwrap() {
            let requests = ExecutionRequestsPqCurrent::<E>::from_ssz_bytes(
                &std::fs::read(directory.join(format!("{name}.requests.ssz"))).unwrap(),
            )
            .unwrap();
            let bid = ExecutionPayloadBidGloas::<E>::from_ssz_bytes(
                &std::fs::read(directory.join(format!("{name}.bid.ssz"))).unwrap(),
            )
            .unwrap();
            let bid = ExecutionPayloadBid::Gloas(bid);
            let child_hash = ExecutionBlockHash::from_root(Hash256::from_slice(
                &hex::decode(
                    case["child_parent_hash"]
                        .as_str()
                        .unwrap()
                        .trim_start_matches("0x"),
                )
                .unwrap(),
            ));
            assert_eq!(
                state_processing::per_block_processing::verify_current_parent_requests(
                    &ExecutionRequests::PqCurrent(requests),
                    bid.to_ref(),
                    child_hash,
                    &spec
                )
                .is_ok(),
                case["accepted"].as_bool().unwrap(),
                "{name}"
            );
        }
    }

    #[test]
    fn current_profile_rejects_incomplete_reordered_or_ambiguous_schedules() {
        use types::*;
        let good = ForkName::PqCurrent.make_genesis_spec(E::default_spec());
        assert!(good.validate_consensus_profile().is_ok());
        assert!(
            !good.is_heze_scheduled(),
            "current Heze must not start historical FOCIL duties"
        );
        assert_eq!(
            good.resolve_wire_fork(ForkName::Heze),
            ForkName::HezeCurrent
        );
        let mut missing = good.clone();
        missing.eip8483_fork_epoch = None;
        assert!(missing.validate_consensus_profile().is_err());
        let mut reordered = good.clone();
        reordered.heze_fork_epoch = Some(Epoch::new(2));
        reordered.eip8483_fork_epoch = Some(Epoch::new(1));
        assert!(reordered.validate_consensus_profile().is_err());
        let mut ambiguous = good;
        ambiguous.pq_fork_version = ambiguous.eip8483_fork_version;
        assert!(ambiguous.validate_consensus_profile().is_err());
        let historical = ForkName::Heze.make_genesis_spec(E::default_spec());
        assert!(historical.is_heze_scheduled());
        assert_eq!(historical.resolve_wire_fork(ForkName::Heze), ForkName::Heze);
    }
    #[test]
    fn current_validator_exit_clears_registration_before_pq_key_migration() {
        use types::*;
        let spec = ForkName::Eip8483Current.make_genesis_spec(E::default_spec());
        let mut state = BeaconState::<E>::from_ssz_bytes_by_fork(
            &capture("mixed.eip8483"),
            ForkName::Eip8483Current,
        )
        .unwrap();
        state.build_caches(&spec).unwrap();
        let legacy = *state.get_bls_validator_pubkey_bytes(0).unwrap();
        assert!(
            state
                .validator_pq_registrations()
                .unwrap()
                .iter()
                .any(|registration| registration.validator_index == 0)
        );
        state_processing::common::initiate_validator_exit(&mut state, 0, &spec).unwrap();
        assert!(
            !state
                .validator_pq_registrations()
                .unwrap()
                .iter()
                .any(|registration| registration.validator_index == 0)
        );
        state_processing::upgrade::current_profile::upgrade_to_pq(&mut state, &spec).unwrap();
        assert_eq!(
            state.get_validator(0).unwrap().pubkey,
            compute_legacy_xmss_pubkey(&legacy)
        );
    }

    #[test]
    fn current_owner_authorized_builder_exit_clears_registration() {
        use types::*;
        let spec = ForkName::Eip8483Current.make_genesis_spec(E::default_spec());
        let mut state = BeaconState::<E>::from_ssz_bytes_by_fork(
            &capture("mixed.eip8483"),
            ForkName::Eip8483Current,
        )
        .unwrap();
        // The frozen registration fixture is pre-finalization. Make the builder
        // deposit finalized before testing the independent exit authorization.
        let finalized = state.get_builder(0).unwrap().deposit_epoch + 1;
        *state.slot_mut() = finalized.start_slot(E::slots_per_epoch());
        state.finalized_checkpoint_mut().epoch = finalized;
        state.build_caches(&spec).unwrap();
        assert!(state.is_active_builder(0, &spec).unwrap());
        let key = *state.get_bls_builder_pubkey_bytes(0).unwrap();
        let source_address = state.get_builder(0).unwrap().execution_address;
        assert_eq!(state.builder_pq_registrations().unwrap().len(), 1);
        let request = BuilderExitRequest {
            source_address,
            pubkey: key,
        };
        assert_ne!(
            state
                .get_pending_balance_to_withdraw_for_builder(0)
                .unwrap(),
            0
        );
        state_processing::per_block_processing::process_operations::process_builder_exit_requests(
            &mut state,
            std::slice::from_ref(&request),
            &spec,
        )
        .unwrap();
        assert_eq!(
            state.builder_pq_registrations().unwrap().len(),
            1,
            "pending payment prevents exit and retains its authorization"
        );
        for index in 0..state.builder_pending_payments().unwrap().len() {
            state_processing::per_block_processing::settle_builder_payment(&mut state, index)
                .unwrap();
        }
        state_processing::per_block_processing::apply_parent_execution_payload_current(
            &mut state,
            &ExecutionRequests::Eip8483Current(Default::default()),
            &spec,
        )
        .unwrap();
        state_processing::per_block_processing::withdrawals::gloas::process_withdrawals(
            &mut state, &spec,
        )
        .unwrap();
        assert_eq!(
            state
                .get_pending_balance_to_withdraw_for_builder(0)
                .unwrap(),
            0
        );
        state_processing::per_block_processing::process_operations::process_builder_exit_requests(
            &mut state,
            &[BuilderExitRequest {
                source_address,
                pubkey: key,
            }],
            &spec,
        )
        .unwrap();
        assert!(state.builder_pq_registrations().unwrap().is_empty());
        assert_ne!(
            state.get_builder(0).unwrap().withdrawable_epoch,
            spec.far_future_epoch
        );
    }

    #[test]
    fn fresh_current_pq_genesis_advances_two_complete_epochs_without_eth1_or_bls_fields() {
        use types::*;
        let spec = ForkName::PqCurrent.make_genesis_spec(E::default_spec());
        let count = spec.min_genesis_active_validator_count;
        let validators = (1..=u8::try_from(count).unwrap())
            .map(|index| {
                let mut credentials = [0; 32];
                credentials[0] = 2;
                state_processing::genesis::PqGenesisValidator {
                    pubkey: XmssPublicKey::from_bytes(&[index; 32]).unwrap(),
                    vrf_root: Hash256::repeat_byte(index),
                    withdrawal_credentials: Hash256::from(credentials),
                    balance: spec.min_activation_balance,
                }
            })
            .collect();
        let mut state = state_processing::genesis::initialize_pq_genesis::<E>(
            Hash256::repeat_byte(1),
            spec.min_genesis_time,
            validators,
            None,
            &spec,
        )
        .unwrap();
        assert!(state_processing::genesis::is_valid_genesis_state(
            &state, &spec
        ));
        assert_eq!(state.fork_name_unchecked(), ForkName::PqCurrent);
        assert!(state.eth1_data().is_err());
        assert!(state.deposit_requests_start_index().is_err());
        assert!(state.current_sync_committee().is_err());
        for _ in 0..E::slots_per_epoch() * 2 {
            state_processing::per_slot_processing(
                &mut state,
                None,
                state_processing::upgrade::gloas::GloasVerificationContext::FullVerification,
                &spec,
            )
            .unwrap();
        }
        assert_eq!(state.current_epoch(), Epoch::new(2));
        assert_eq!(
            state
                .get_active_validator_indices(state.current_epoch(), &spec)
                .unwrap()
                .len() as u64,
            count
        );
        let root = state.canonical_root().unwrap();
        let BeaconState::PqCurrent(native) = state else {
            panic!("native current genesis")
        };
        assert_eq!(root, native.tree_hash_root());
    }
    #[test]
    fn complete_epochs_match_independent_heze_admission_and_pq_churn_oracles() {
        let directory = vectors().parent().unwrap().join("heze-epochs-2f2bf7128c");
        for (name, fork) in [
            ("new-bls-before-fork", ForkName::HezeCurrent),
            ("existing-bls-invalid-signature", ForkName::HezeCurrent),
            ("new-execution-valid", ForkName::HezeCurrent),
            ("new-execution-invalid", ForkName::HezeCurrent),
            ("new-compounding-valid", ForkName::HezeCurrent),
            ("pq-legacy-topup-churn", ForkName::PqCurrent),
            ("pq-new-legacy-churn", ForkName::PqCurrent),
        ] {
            let pre = std::fs::read(directory.join(format!("{name}.pre.ssz"))).unwrap();
            let expected = std::fs::read(directory.join(format!("{name}.post.ssz"))).unwrap();
            let expected_root =
                std::fs::read_to_string(directory.join(format!("{name}.post.root"))).unwrap();
            let spec = fork.make_genesis_spec(E::default_spec());
            let mut state = BeaconState::<E>::from_ssz_bytes_by_fork(&pre, fork).unwrap();
            state.build_caches(&spec).unwrap();
            state_processing::per_epoch_processing::process_epoch(&mut state, &spec).unwrap();
            assert_eq!(
                format!("{:#x}", state.canonical_root().unwrap()),
                expected_root.trim(),
                "{name}"
            );
            assert!(
                state.as_ssz_bytes() == expected,
                "{name}: complete epoch bytes differ"
            );
        }
    }

    #[test]
    fn current_carried_leaf_does_not_inherit_the_historical_schedule() {
        use types::*;
        let current =
            BeaconState::<E>::from_ssz_bytes_by_fork(&capture("mixed.pq"), ForkName::PqCurrent)
                .unwrap();
        let historical = BeaconState::<E>::new(
            0,
            Eth1Data::default(),
            &ForkName::Pq.make_genesis_spec(E::default_spec()),
        );
        let key = xmss::XmssSecretKey::from_seed(&[87; 32]);
        let message = Hash256::repeat_byte(21);
        let signature = key.sign(&message.0, 1).unwrap();
        assert!(state_processing::pq::verify_state_signature(
            &current,
            &key.public_key(),
            999,
            message,
            &signature
        ));
        assert!(!state_processing::pq::verify_state_signature(
            &historical,
            &key.public_key(),
            999,
            message,
            &signature
        ));
        assert_eq!(
            state_processing::pq::verification_leaf_index(&current, || panic!(
                "current verification must not evaluate the old schedule"
            ))
            .unwrap(),
            0
        );
        let mut wrong = signature.as_bytes().to_vec();
        wrong[20] ^= 1;
        let wrong = XmssSignature::from_bytes(&wrong).unwrap();
        assert!(!state_processing::pq::verify_state_signature(
            &current,
            &key.public_key(),
            1,
            message,
            &wrong
        ));
    }
    #[test]
    fn current_sdk_slashing_proofs_use_the_configured_backend_and_reject_wrong_claims() {
        use pq_prover::{InProcessBackend, ProverBackend};
        use state_processing::SigVerifiedOp;
        use types::*;
        let spec = ForkName::PqCurrent.make_genesis_spec(E::default_spec());
        let mut state =
            BeaconState::<E>::from_ssz_bytes_by_fork(&capture("mixed.pq"), ForkName::PqCurrent)
                .unwrap();
        let key = xmss::XmssSecretKey::from_seed(&[91; 32]);
        state.get_validator_mut(0).unwrap().pubkey = key.public_key();
        let backend = InProcessBackend::new_current(0, 2).unwrap();
        let make = |root| {
            let data = AttestationData {
                slot: state.slot(),
                beacon_block_root: Hash256::repeat_byte(root),
                target: Checkpoint {
                    epoch: state.current_epoch(),
                    root: Hash256::repeat_byte(7),
                },
                ..Default::default()
            };
            let statement =
                state_processing::pq::attestation_statement(&state, &data, &[0], &spec).unwrap();
            let signature = key.sign(&statement.message, u32::from(root)).unwrap();
            let proof = backend.prove(&[statement], &[vec![signature]]).unwrap();
            IndexedAttestationPqCurrent::<E> {
                attesting_indices: vec![0].try_into().unwrap(),
                data,
                proof: proof.into_bytes().try_into().unwrap(),
            }
        };
        let slashing = AttesterSlashing::PqCurrent(AttesterSlashingPqCurrent {
            attestation_1: make(1),
            attestation_2: make(2),
        });
        assert!(
            SigVerifiedOp::validate_with_pq_backend(slashing.clone(), &state, &spec, &backend)
                .is_ok()
        );
        assert!(
            SigVerifiedOp::validate_with_pq_backend(
                slashing.clone(),
                &state,
                &spec,
                &pq_prover::CurrentReferenceBackend
            )
            .is_err()
        );
        let mut wrong_claim = slashing.clone();
        let AttesterSlashing::PqCurrent(inner) = &mut wrong_claim else {
            unreachable!()
        };
        inner.attestation_1.data.beacon_block_root = Hash256::repeat_byte(19);
        assert!(
            SigVerifiedOp::validate_with_pq_backend(wrong_claim, &state, &spec, &backend).is_err()
        );
        let mut wrong_key = state.clone();
        wrong_key.get_validator_mut(0).unwrap().pubkey =
            xmss::XmssSecretKey::from_seed(&[92; 32]).public_key();
        assert!(
            SigVerifiedOp::validate_with_pq_backend(slashing.clone(), &wrong_key, &spec, &backend)
                .is_err()
        );
        let mut invalid = slashing;
        let AttesterSlashing::PqCurrent(inner) = &mut invalid else {
            unreachable!()
        };
        inner.attestation_2.proof = vec![255; 64].try_into().unwrap();
        assert!(SigVerifiedOp::validate_with_pq_backend(invalid, &state, &spec, &backend).is_err());
    }
    #[test]
    fn current_attester_committees_and_native_indexed_context_match_official_geometry() {
        use types::*;
        let directory = vectors().parent().unwrap().join("heze-epochs-2f2bf7128c");
        let bytes = std::fs::read(directory.join("pq-legacy-topup-churn.pre.ssz")).unwrap();
        let mut state =
            BeaconState::<E>::from_ssz_bytes_by_fork(&bytes, ForkName::PqCurrent).unwrap();
        let spec = ForkName::PqCurrent.make_genesis_spec(E::default_spec());
        state.build_caches(&spec).unwrap();
        let committees: serde_json::Value =
            serde_json::from_slice(&std::fs::read(directory.join("committees.json")).unwrap())
                .unwrap();
        for case in committees.as_array().unwrap() {
            let slot = Slot::new(case["slot"].as_u64().unwrap());
            let index = case["committee"].as_u64().unwrap();
            let expected: Vec<usize> = case["indices"]
                .as_array()
                .unwrap()
                .iter()
                .map(|i| usize::try_from(i.as_u64().unwrap()).unwrap())
                .collect();
            assert_eq!(
                state.get_beacon_committee(slot, index).unwrap().committee,
                expected
            );
            let mut attestation = Attestation::<E>::empty_for_signing(
                index,
                expected.len(),
                slot,
                Hash256::ZERO,
                Checkpoint::default(),
                Checkpoint {
                    epoch: state.current_epoch(),
                    root: Hash256::ZERO,
                },
                false,
                &spec,
            )
            .unwrap();
            let Attestation::Pq(inner) = &mut attestation else {
                panic!("native PQ attestation required")
            };
            inner.aggregation_bits.set(0, true).unwrap();
            let mut context = state_processing::ConsensusContext::new(slot);
            let indexed = context
                .get_indexed_attestation(&state, attestation.to_ref())
                .unwrap();
            assert!(matches!(indexed, IndexedAttestationRef::PqCurrent(_)));
            assert_eq!(indexed.attesting_indices_to_vec(), vec![expected[0] as u64]);
        }
    }
}
