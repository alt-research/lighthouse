//! Real SDK0.22 native IL publication through the minimal-preset HTTP server.
use beacon_chain::{ChainConfig, custody_context::NodeCustodyType};
use eth2::types::EventKind;
use futures::FutureExt;
use reqwest::StatusCode;
use std::time::Duration;
use types::{ChainSpec, Domain, EthSpec, ForkName, Hash256, SignedRoot, Slot, Spec};
type E = Spec;

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn native_builder_inputs_http_uses_real_preferences_and_reports_inactive_registration() {
    use beacon_chain::{chain_config::PqProverConfig, test_utils::HARNESS_GENESIS_TIME};
    use state_processing::AllCaches;
    use std::sync::Arc;
    use types::{Address, Builder, Epoch, ProposerPreferences, SignedProposerPreferencesPq022};
    let mut spec = ForkName::Pq022.make_genesis_spec(ChainSpec::minimal());
    spec.consensus_profile = types::ConsensusProfile::Dependency8288Pq022Material;
    spec.pq_fork_version = [0x82, 0x88, 0, 4];
    spec.x_committee_counts = vec![1];
    spec.min_genesis_active_validator_count = 16;
    spec.min_genesis_time = 0;
    let keys: Vec<_> = (1..=16)
        .map(|i| xmss::v022::XmssSecretKey::from_pruned_seed(&[i + 0x50; 32], 321..=330).unwrap())
        .collect();
    let vrf = genesis::pq::VrfTree::from_seed(&[0xf9; 32]);
    let validators = keys
        .iter()
        .map(|key| state_processing::genesis::PqGenesisValidator {
            pubkey: key.public_key(),
            vrf_root: vrf.root(),
            withdrawal_credentials: Hash256::repeat_byte(4),
            balance: 32_000_000_000,
        })
        .collect();
    let header = execution_layer::test_utils::generate_genesis_header::<E>(&spec).unwrap();
    let mut state = state_processing::genesis::initialize_pq_genesis(
        header.block_hash().0,
        HARNESS_GENESIS_TIME,
        validators,
        Some(header),
        &spec,
    )
    .unwrap();
    let builder = xmss::v022::XmssSecretKey::from_pruned_seed(&[0x7d; 32], 501..=510).unwrap();
    let builder_key = builder.public_key();
    state
        .builders_mut()
        .unwrap()
        .push(Builder {
            pubkey: builder_key,
            version: types::consts::gloas::PAYLOAD_BUILDER_VERSION,
            execution_address: Address::repeat_byte(0x42),
            balance: 32_000_000_000,
            deposit_epoch: Epoch::new(0),
            withdrawable_epoch: spec.far_future_epoch,
        })
        .unwrap();
    let mut tester =
        http_api::test_utils::InteractiveTester::<E>::new_with_initializer_and_mutator(
            Some(spec.clone()),
            16,
            Some(Box::new(move |builder| {
                builder
                    .deterministic_keypairs(16)
                    .chain_config(ChainConfig {
                        pq_prover: Some(PqProverConfig::InProcess {
                            threads: 2,
                            allow_unbound_leaves: false,
                        }),
                        verify_envelope_payload_hash_on_cl: false,
                        ..Default::default()
                    })
                    .genesis_state_ephemeral_store(state)
                    .mock_execution_layer_with_profile()
            })),
            None,
            http_api::Config::default(),
            false,
            NodeCustodyType::Fullnode,
        )
        .await;
    tester.client = tester.client.with_consensus_profile(spec.consensus_profile);
    // This test qualifies CL HTTP/VRF production over an explicit empty-payload
    // transport fixture. It does not claim genuine EL dependency proving.
    tester
        .harness
        .execution_block_generator()
        .set_generate_blobs(false);
    tester.harness.set_current_slot(Slot::new(1));
    let chain = &tester.harness.chain;
    // The exact fresh native genesis used by the devnet has no BLS registry.
    // Both epochs must expose each committee member's actual 32-byte XMSS key.
    let mut requested: Vec<_> = (0..16).collect();
    requested.extend([0, u64::MAX]);
    for epoch in [Epoch::new(0), Epoch::new(1)] {
        let duties = tester
            .client
            .post_validator_duties_inclusion_list(epoch, &requested)
            .await
            .unwrap();
        assert_eq!(duties.execution_optimistic, Some(false));
        assert!(!duties.data.is_empty());
        let mut seen = std::collections::HashSet::new();
        for duty in &duties.data {
            assert!(seen.insert(duty.validator_index));
            assert_eq!(duty.slot.epoch(E::slots_per_epoch()), epoch);
            let (committee, root) = chain
                .inclusion_list_committee(chain.genesis_block_root, duty.slot)
                .unwrap();
            assert!(committee.contains(&duty.validator_index));
            assert_eq!(duties.dependent_root, root);
            let json = serde_json::to_value(duty).unwrap();
            assert_eq!(
                json["pubkey"],
                keys[duty.validator_index as usize].public_key().to_string()
            );
            assert_eq!(json["pubkey"].as_str().unwrap().len(), 66);
        }
        assert!(
            tester
                .client
                .post_validator_duties_inclusion_list(epoch, &[u64::MAX])
                .await
                .unwrap()
                .data
                .is_empty()
        );
        assert!(
            tester
                .client
                .post_validator_duties_inclusion_list(epoch, &[])
                .await
                .unwrap()
                .data
                .is_empty()
        );
    }
    assert_eq!(
        tester
            .client
            .post_validator_duties_inclusion_list(Epoch::new(2), &requested)
            .await
            .unwrap_err()
            .status(),
        Some(StatusCode::BAD_REQUEST)
    );
    // JSON and SSZ state queries must use native PTC8, not legacy PTC16.
    for slot in [
        None,
        Some(Slot::new(1)),
        Some(Slot::new(E::slots_per_epoch())),
    ] {
        let json = tester
            .client
            .get_beacon_states_ptc_pq022::<E>(eth2::types::StateId::Head, slot)
            .await
            .unwrap()
            .unwrap();
        let bytes = tester
            .client
            .get_beacon_states_ptc_ssz(eth2::types::StateId::Head, slot)
            .await
            .unwrap()
            .unwrap();
        let ssz = <eth2::types::PtcDataPq022<E> as ssz::Decode>::from_ssz_bytes(&bytes).unwrap();
        assert_eq!(json.data, ssz);
        assert_eq!(bytes.len(), 8 + 8 * E::ptc_size_pq());
        let state = tester.harness.get_current_state();
        let expected = state.get_ptc(slot.unwrap_or(state.slot()), &spec).unwrap();
        assert_eq!(
            json.data.validators.to_vec(),
            expected.0.iter().map(|&i| i as u64).collect::<Vec<_>>()
        );
        assert!(<eth2::types::PtcData<E> as ssz::Decode>::from_ssz_bytes(&bytes).is_err());
    }
    // A malformed native proof must report its actual validation failure, not
    // an unrelated v1 route's "unsupported v4" rejection.
    let mut invalid_url = tester.client.server().expose_full().clone();
    invalid_url.set_path("/eth/v4/validator/blocks/1");
    invalid_url.set_query(Some("randao_reveal=0x00&include_payload=true"));
    let invalid = reqwest::Client::new()
        .post(invalid_url)
        .header(eth2::CONSENSUS_VERSION_HEADER, "pq")
        .json(&eth2::types::BuilderConfig::empty())
        .send()
        .await
        .unwrap();
    assert_eq!(invalid.status(), StatusCode::BAD_REQUEST);
    let invalid: serde_json::Value = invalid.json().await.unwrap();
    assert_eq!(invalid["message"], "BAD_REQUEST: invalid PQ RANDAO proof");
    // Missing required Engine capabilities must remain a production failure.
    // The private prefix handler hid this behind "Unsupported endpoint version: v4".
    let reveal = vrf.proof(Slot::new(1)).unwrap();
    let error = tester
        .client
        .post_validator_blocks_pq022_proposal::<E>(Slot::new(1), &reveal, None)
        .await
        .expect_err("missing native IL Engine capability must fail");
    let message = format!("{error:?}");
    assert!(message.contains("engine_newPayloadPqIlV2"), "{message}");
    assert!(
        !message.contains("Unsupported endpoint version"),
        "{message}"
    );
    let mut capabilities = execution_layer::test_utils::DEFAULT_ENGINE_CAPABILITIES;
    capabilities.new_payload_pq_il_v2 = true;
    capabilities.get_payload_v8 = true;
    capabilities.get_inclusion_list_pq_v1 = true;
    capabilities.verify_inclusion_list_pq_v1 = true;
    tester
        .harness
        .mock_execution_layer
        .as_ref()
        .unwrap()
        .server
        .set_engine_capabilities(capabilities);
    chain
        .execution_layer
        .as_ref()
        .unwrap()
        .get_engine_capabilities(Some(Duration::ZERO))
        .await
        .unwrap();
    // Exercise actual fresh-genesis production before any envelope is published.

    chain
        .produce_block_pq(
            Slot::new(1),
            reveal.clone(),
            beacon_chain::graffiti_calculator::GraffitiSettings::Unspecified,
        )
        .await
        .unwrap();
    let proposal = tester
        .client
        .post_validator_blocks_pq022_proposal::<E>(Slot::new(1), &reveal, None)
        .await
        .unwrap();
    let eth2::types::Pq022BlockProposal::WithEnvelope(contents) = proposal else {
        panic!("fresh native genesis should self-build")
    };
    assert_eq!(contents.block.slot, Slot::new(1));
    assert_eq!(
        contents.execution_payload_envelope.beacon_block_root,
        tree_hash::TreeHash::tree_hash_root(&contents.block)
    );
    let parent = chain.genesis_block_root;
    let slot = Slot::new(2);
    assert_eq!(
        tester
            .client
            .get_native_builder_inputs(slot, 0, 1, Some(parent))
            .await
            .unwrap_err()
            .status(),
        Some(StatusCode::INTERNAL_SERVER_ERROR)
    );
    let mut state = chain
        .canonical_head
        .cached_head()
        .snapshot
        .beacon_state
        .clone();
    state.build_all_caches(&spec).unwrap();
    state_processing::state_advance::complete_state_advance(&mut state, None, slot, None, &spec)
        .unwrap();
    let index = state.get_beacon_proposer_index(slot, &spec).unwrap();
    let dependent_root = state
        .proposer_shuffling_decision_root_at_epoch(state.current_epoch(), parent, &spec)
        .unwrap();
    let message = ProposerPreferences {
        proposal_slot: slot,
        validator_index: index as u64,
        dependent_root,
        fee_recipient: Address::repeat_byte(0x52),
        target_gas_limit: 30_000_000,
    };
    let domain = spec.get_domain(
        Epoch::new(0),
        Domain::ProposerPreferences,
        &state.fork(),
        chain.genesis_validators_root,
    );
    let signed = SignedProposerPreferencesPq022 {
        signature: keys[index]
            .sign(&message.signing_root(domain).0, 321)
            .unwrap(),
        message,
    };
    // This SDK-authenticated cache is the same authority used by normal gossip.
    chain
        .verify_pq022_proposer_preferences_for_gossip(Arc::new(signed))
        .unwrap();
    let inputs = tester
        .client
        .get_native_builder_inputs(slot, 0, 1, Some(parent))
        .await
        .unwrap();
    assert_eq!(inputs.slot, slot);
    assert_eq!(inputs.parent_block_root, parent);
    assert_eq!(
        inputs.genesis_validators_root,
        chain.genesis_validators_root
    );
    assert_eq!(inputs.builder_pubkey, builder_key);
    assert_eq!(inputs.proposer_index, index as u64);
    assert_eq!(inputs.fee_recipient, Address::repeat_byte(0x52));
    assert_eq!(inputs.target_gas_limit, 30_000_000);
    assert!(!inputs.builder_active);
    assert!(!inputs.builder_eligible());
    assert!(inputs.inclusion_list_materials.is_empty());
    assert_eq!(
        tester
            .client
            .get_native_builder_inputs(Slot::new(0), 0, 1, None)
            .await
            .unwrap_err()
            .status(),
        Some(StatusCode::BAD_REQUEST)
    );
    assert_eq!(
        tester
            .client
            .get_native_builder_inputs(slot, 0, 1, Some(Hash256::repeat_byte(0xaa)))
            .await
            .unwrap_err()
            .status(),
        Some(StatusCode::INTERNAL_SERVER_ERROR)
    );
    tester.harness.set_current_slot(Slot::new(5));
    assert!(
        tester
            .client
            .get_native_builder_inputs(slot, 0, 1, Some(parent))
            .await
            .is_err()
    );
    // Complete the actual VC path: SDK022 signing -> v2 HTTP gossip validation
    // -> node import. Range-sync-only tests do not exercise this gate.
    let slot = Slot::new(5);
    let proposal = tester
        .client
        .post_validator_blocks_pq022_proposal::<E>(slot, &vrf.proof(slot).unwrap(), None)
        .await
        .unwrap();
    let eth2::types::Pq022BlockProposal::WithEnvelope(contents) = proposal else {
        panic!("local native envelope required")
    };
    let proposer = contents.block.proposer_index as usize;
    let domain = spec.get_domain(
        slot.epoch(E::slots_per_epoch()),
        Domain::BeaconProposer,
        &spec.fork_at_epoch(slot.epoch(E::slots_per_epoch())),
        chain.genesis_validators_root,
    );
    let block = types::BeaconBlock::Pq022(contents.block);
    let signature = keys[proposer]
        .sign(&block.signing_root(domain).0, 322)
        .unwrap();
    let signed = types::SignedBeaconBlock::from_block(block, signature).unwrap();
    let root = signed.canonical_root();
    for unknown_index in [false, true] {
        let mut bad = signed.clone();
        let types::SignedBeaconBlock::Pq022(message) = &mut bad else {
            unreachable!()
        };
        if unknown_index {
            message.message.proposer_index = u64::MAX;
        } else {
            message.signature = types::XmssSignatureV022::empty();
        }
        let request = eth2::types::PublishBlockRequest::try_from(Arc::new(bad)).unwrap();
        let error = tester
            .client
            .post_beacon_blocks_v2_ssz(
                &request,
                Some(eth2::types::BroadcastValidation::Gossip),
                None,
            )
            .await
            .unwrap_err();
        assert_eq!(error.status(), Some(StatusCode::BAD_REQUEST));
        let text = format!("{error:?}");
        assert!(!text.contains("BlsRegistryKeysUnavailable"), "{text}");
        assert!(
            text.contains(if unknown_index {
                "UnknownValidator"
            } else {
                "InvalidSignature"
            }),
            "{text}"
        );
    }
    // Explicit controlled EL acceptance isolates consensus publication. This
    // transport fixture does not manufacture a dependency proof for any tx.
    tester.harness.mock_execution_layer.as_ref().unwrap().server.push_method_response("engine_newPayloadPqIlV2", serde_json::json!({"jsonrpc":"2.0","id":1,"result":{"status":"VALID","latestValidHash":contents.execution_payload_envelope.payload.block_hash,"validationError":null,"inclusionListSatisfied":true}}));
    let request = eth2::types::PublishBlockRequest::try_from(Arc::new(signed)).unwrap();
    tester
        .client
        .post_beacon_blocks_v2_ssz(
            &request,
            Some(eth2::types::BroadcastValidation::Gossip),
            None,
        )
        .await
        .unwrap();
    assert_eq!(chain.head_beacon_block_root(), root);
    // Complete the following VC step too: native block import alone leaves its
    // execution payload EMPTY until the authenticated envelope reaches the EL.
    use ssz::Encode;
    let envelope = contents.execution_payload_envelope;
    assert_eq!(envelope.beacon_block_root, root);
    let domain = spec.get_domain(
        slot.epoch(E::slots_per_epoch()),
        Domain::BeaconBuilder,
        &spec.fork_at_epoch(slot.epoch(E::slots_per_epoch())),
        chain.genesis_validators_root,
    );
    let signature = keys[proposer]
        .sign(&envelope.signing_root(domain).0, 323)
        .unwrap();
    let signed_envelope = types::SignedExecutionPayloadEnvelopePq022 {
        message: envelope,
        signature,
    };
    let submission = eth2::types::Pq022SignedEnvelopeContents {
        signed_execution_payload_envelope: signed_envelope.clone(),
        kzg_proofs: contents.kzg_proofs,
        blobs: contents.blobs,
    };
    let endpoint = tester
        .client
        .post_beacon_execution_payload_envelopes_path(Some(
            eth2::types::BroadcastValidation::Consensus,
        ))
        .unwrap();
    for json in [false, true] {
        for includes_blobs in [false, true] {
            let mut bad = submission.clone();
            bad.signed_execution_payload_envelope.signature = types::XmssSignatureV022::empty();
            let body = match (json, includes_blobs) {
                (true, true) => serde_json::to_vec(&bad).unwrap(),
                (true, false) => {
                    serde_json::to_vec(&bad.signed_execution_payload_envelope).unwrap()
                }
                (false, true) => bad.as_ssz_bytes(),
                (false, false) => bad.signed_execution_payload_envelope.as_ssz_bytes(),
            };
            let response = reqwest::Client::new()
                .post(endpoint.clone())
                .header(eth2::CONSENSUS_VERSION_HEADER, "pq")
                .header(eth2::BLOB_DATA_INCLUDED_HEADER, includes_blobs.to_string())
                .header(
                    "Content-Type",
                    if json {
                        "application/json"
                    } else {
                        "application/octet-stream"
                    },
                )
                .body(body)
                .send()
                .await
                .unwrap();
            assert_eq!(response.status(), StatusCode::BAD_REQUEST);
            let error = response.text().await.unwrap();
            assert!(error.contains("BadSignature"), "{error}");
        }
    }
    // This is precisely the real VC's full-contents SSZ submission method.
    tester
        .client
        .post_beacon_execution_payload_envelope_pq022(&submission)
        .await
        .unwrap();
    let expected = types::SignedExecutionPayloadEnvelope::Pq022(signed_envelope);
    assert_eq!(
        tester
            .client
            .get_beacon_execution_payload_envelopes_current::<E>(eth2::types::BlockId::Root(root))
            .await
            .unwrap()
            .unwrap()
            .into_data(),
        expected
    );
    assert_eq!(
        tester
            .client
            .get_beacon_execution_payload_envelopes_current_ssz::<E>(eth2::types::BlockId::Root(
                root
            ))
            .await
            .unwrap()
            .unwrap(),
        expected
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn native_il_http_json_ssz_events_and_gossip_keep_real_authentication() {
    use beacon_chain::{chain_config::PqProverConfig, test_utils::HARNESS_GENESIS_TIME};
    use types::{SignedInclusionListPq022, XmssSignatureV022};
    let mut spec = ForkName::Pq022.make_genesis_spec(ChainSpec::minimal());
    spec.x_committee_counts = vec![1];
    spec.min_genesis_active_validator_count = 16;
    spec.min_genesis_time = 0;
    let keys: Vec<_> = (1..=16)
        .map(|i| xmss::v022::XmssSecretKey::from_pruned_seed(&[i + 0x60; 32], 321..=330).unwrap())
        .collect();
    let vrf = genesis::pq::VrfTree::from_seed(&[0xfa; 32]);
    let validators = keys
        .iter()
        .map(|key| state_processing::genesis::PqGenesisValidator {
            pubkey: key.public_key(),
            vrf_root: vrf.root(),
            withdrawal_credentials: Hash256::repeat_byte(4),
            balance: 32_000_000_000,
        })
        .collect();
    let header = execution_layer::test_utils::generate_genesis_header::<E>(&spec).unwrap();
    let state = state_processing::genesis::initialize_pq_genesis(
        header.block_hash().0,
        HARNESS_GENESIS_TIME,
        validators,
        Some(header),
        &spec,
    )
    .unwrap();
    let mut tester =
        http_api::test_utils::InteractiveTester::<E>::new_with_initializer_and_mutator(
            Some(spec.clone()),
            16,
            Some(Box::new(move |builder| {
                builder
                    .deterministic_keypairs(16)
                    .chain_config(ChainConfig {
                        pq_prover: Some(PqProverConfig::InProcess {
                            threads: 2,
                            allow_unbound_leaves: false,
                        }),
                        verify_envelope_payload_hash_on_cl: false,
                        ..ChainConfig::default()
                    })
                    .genesis_state_ephemeral_store(state)
                    .mock_execution_layer()
            })),
            None,
            http_api::Config::default(),
            false,
            NodeCustodyType::Fullnode,
        )
        .await;
    let slot = Slot::new(1);
    tester.harness.set_current_slot(slot);
    let chain = &tester.harness.chain;
    let (committee, dependent_root) = chain
        .inclusion_list_committee(chain.genesis_block_root, slot)
        .unwrap();
    let index = committee[0];
    let other = committee
        .iter()
        .copied()
        .find(|member| *member != index)
        .unwrap();
    let domain = spec.get_domain(
        slot.epoch(E::slots_per_epoch()),
        Domain::InclusionListCommittee,
        &spec.fork_at_epoch(slot.epoch(E::slots_per_epoch())),
        chain.genesis_validators_root,
    );
    let make = |index: u64, byte: u8| {
        let message = types::InclusionList {
            slot,
            validator_index: index,
            dependent_root,
            transactions: vec![vec![0x7f, byte].try_into().unwrap()]
                .try_into()
                .unwrap(),
        };
        SignedInclusionListPq022 {
            signature: keys[index as usize]
                .sign(&message.signing_root(domain).0, 321)
                .unwrap(),
            message,
        }
    };
    let signed = make(index, 1);
    let second = make(other, 2);
    let mut events = chain
        .event_handler
        .as_ref()
        .unwrap()
        .subscribe_inclusion_list();
    let mut invalid = signed.clone();
    invalid.signature = XmssSignatureV022::empty();
    assert_eq!(
        tester
            .client
            .post_validator_native_inclusion_list(&invalid)
            .await
            .unwrap_err()
            .status(),
        Some(StatusCode::BAD_REQUEST)
    );
    assert_eq!(
        tester
            .client
            .post_validator_native_inclusion_list_ssz(&invalid)
            .await
            .unwrap_err()
            .status(),
        Some(StatusCode::BAD_REQUEST)
    );
    assert!(
        chain
            .inclusion_list_store
            .read()
            .get_native_signed_inclusion_lists(slot, dependent_root, &[index])
            .is_empty()
    );
    assert!(
        tester
            .network_rx
            .network_recv
            .recv()
            .now_or_never()
            .is_none()
    );
    tester
        .client
        .post_validator_native_inclusion_list(&signed)
        .await
        .unwrap();
    let event = tokio::time::timeout(Duration::from_secs(10), events.recv())
        .await
        .unwrap()
        .unwrap();
    let EventKind::InclusionListPq022(event) = event else {
        panic!("native IL event required")
    };
    assert_eq!(event.data, signed);
    let network = tokio::time::timeout(
        Duration::from_secs(10),
        tester.network_rx.network_recv.recv(),
    )
    .await
    .unwrap()
    .unwrap();
    let network::NetworkMessage::Publish { messages } = network else {
        panic!("native IL publication required")
    };
    assert!(messages.iter().any(|message|matches!(message,lighthouse_network::PubsubMessage::InclusionListPq022(list) if **list==signed)));
    // An exact retry over the other encoding neither republishes nor changes auth.
    tester
        .client
        .post_validator_native_inclusion_list_ssz(&signed)
        .await
        .unwrap();
    assert!(
        tester
            .network_rx
            .network_recv
            .recv()
            .now_or_never()
            .is_none()
    );
    let mut another_signature = signed.clone();
    another_signature.signature = keys[index as usize]
        .sign(&signed.message.signing_root(domain).0, 322)
        .unwrap();
    tester
        .client
        .post_validator_native_inclusion_list_ssz(&another_signature)
        .await
        .unwrap();
    let event = tokio::time::timeout(Duration::from_secs(10), events.recv())
        .await
        .unwrap()
        .unwrap();
    assert!(matches!(event,EventKind::InclusionListPq022(event) if event.data==another_signature));
    let network = tokio::time::timeout(
        Duration::from_secs(10),
        tester.network_rx.network_recv.recv(),
    )
    .await
    .unwrap()
    .unwrap();
    assert!(
        matches!(network,network::NetworkMessage::Publish {messages} if messages.iter().any(|message|matches!(message,lighthouse_network::PubsubMessage::InclusionListPq022(list) if **list==another_signature)))
    );
    assert!(
        !chain
            .inclusion_list_store
            .read()
            .seen_twice(slot, dependent_root, index)
    );
    assert!(
        chain
            .inclusion_list_store
            .read()
            .seen_two_valid_messages(slot, dependent_root, index)
    );
    tester
        .client
        .post_validator_native_inclusion_list_ssz(&second)
        .await
        .unwrap();
    let event = tokio::time::timeout(Duration::from_secs(10), events.recv())
        .await
        .unwrap()
        .unwrap();
    assert!(matches!(event,EventKind::InclusionListPq022(event) if event.data==second));
    let stored = chain
        .inclusion_list_store
        .read()
        .get_native_signed_inclusion_lists(slot, dependent_root, &[index, other]);
    assert_eq!(stored.len(), 2);
    assert!(stored.contains(&signed));
    assert!(stored.contains(&second));
    assert!(
        chain
            .inclusion_list_store
            .read()
            .get_signed_inclusion_lists(slot, dependent_root, &[index, other])
            .is_empty()
    );
    let historical = types::SignedInclusionList {
        message: signed.message,
        signature: bls::Signature::empty(),
    };
    assert_eq!(
        tester
            .client
            .post_validator_inclusion_list(&historical, ForkName::Pq)
            .await
            .unwrap_err()
            .status(),
        Some(StatusCode::BAD_REQUEST)
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn native_complete_il_http_producer_json_ssz_errors_events_and_gossip() {
    use beacon_chain::{chain_config::PqProverConfig, test_utils::HARNESS_GENESIS_TIME};
    use types::{SignedInclusionListPq022, XmssSignatureV022};
    let mut spec = ForkName::Pq022.make_genesis_spec(ChainSpec::minimal());
    spec.consensus_profile = types::ConsensusProfile::Dependency8288Pq022Material;
    spec.pq_fork_version = [0x82, 0x88, 0, 4];
    spec.x_committee_counts = vec![1];
    spec.min_genesis_active_validator_count = 16;
    spec.min_genesis_time = 0;
    let keys: Vec<_> = (1..=16)
        .map(|i| xmss::v022::XmssSecretKey::from_pruned_seed(&[i + 0x60; 32], 321..=330).unwrap())
        .collect();
    let vrf = genesis::pq::VrfTree::from_seed(&[0xfa; 32]);
    let validators = keys
        .iter()
        .map(|key| state_processing::genesis::PqGenesisValidator {
            pubkey: key.public_key(),
            vrf_root: vrf.root(),
            withdrawal_credentials: Hash256::repeat_byte(4),
            balance: 32_000_000_000,
        })
        .collect();
    let header = execution_layer::test_utils::generate_genesis_header::<E>(&spec).unwrap();
    let state = state_processing::genesis::initialize_pq_genesis(
        header.block_hash().0,
        HARNESS_GENESIS_TIME,
        validators,
        Some(header),
        &spec,
    )
    .unwrap();
    let mut tester =
        http_api::test_utils::InteractiveTester::<E>::new_with_initializer_and_mutator(
            Some(spec.clone()),
            16,
            Some(Box::new(move |builder| {
                builder
                    .deterministic_keypairs(16)
                    .chain_config(ChainConfig {
                        pq_prover: Some(PqProverConfig::InProcess {
                            threads: 2,
                            allow_unbound_leaves: false,
                        }),
                        verify_envelope_payload_hash_on_cl: false,
                        ..ChainConfig::default()
                    })
                    .genesis_state_ephemeral_store(state)
                    .mock_execution_layer_with_profile()
            })),
            None,
            http_api::Config::default(),
            false,
            NodeCustodyType::Fullnode,
        )
        .await;

    use serde_json::json;
    use types::{NativeInclusionMaterial8288, NativeInclusionPackage8288};
    let slot = Slot::new(1);
    tester.harness.set_current_slot(slot);
    let chain = &tester.harness.chain;
    let server = &tester.harness.mock_execution_layer.as_ref().unwrap().server;
    let mut caps = execution_layer::test_utils::DEFAULT_ENGINE_CAPABILITIES;
    caps.new_payload_pq_il_v2 = true;
    caps.get_payload_v8 = true;
    caps.get_inclusion_list_pq_v1 = true;
    caps.verify_inclusion_list_pq_v1 = true;
    server.set_engine_capabilities(caps);
    chain
        .execution_layer
        .as_ref()
        .unwrap()
        .get_engine_capabilities(Some(Duration::ZERO))
        .await
        .unwrap();
    server.take_previous_request();
    let vectors: serde_json::Value = serde_json::from_str(include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../consensus/types/tests/fixtures/native-il-material/codec.json"
    )))
    .unwrap();
    // Real SDK signatures authenticate the complete original scope. The mock
    // EL verdict isolates HTTP/store authority boundaries; its opaque proof is
    // deliberately not represented as genuine EL cryptographic acceptance.
    let material: NativeInclusionMaterial8288 =
        serde_json::from_value(vectors[1]["material"].clone()).unwrap();
    let (committee, dependent_root) = chain
        .inclusion_list_committee(chain.genesis_block_root, slot)
        .unwrap();
    let index = committee[0];
    let domain = spec.get_domain(
        slot.epoch(E::slots_per_epoch()),
        Domain::InclusionListCommittee,
        &spec.fork_at_epoch(slot.epoch(E::slots_per_epoch())),
        chain.genesis_validators_root,
    );
    let message = types::InclusionList {
        slot,
        validator_index: index,
        dependent_root,
        transactions: material.decode().unwrap().transactions,
    };
    let signed = SignedInclusionListPq022 {
        message: message.clone(),
        signature: keys[index as usize]
            .sign(&message.signing_root(domain).0, 321)
            .unwrap(),
    };
    let package = NativeInclusionPackage8288::new(signed.clone(), material.clone()).unwrap();
    let mut events = chain
        .event_handler
        .as_ref()
        .unwrap()
        .subscribe_inclusion_list();
    assert_eq!(
        tester
            .client
            .get_validator_inclusion_list(slot, index, dependent_root)
            .await
            .unwrap_err()
            .status(),
        Some(StatusCode::BAD_REQUEST)
    );
    assert_eq!(
        tester
            .client
            .post_validator_native_inclusion_list_ssz(&signed)
            .await
            .unwrap_err()
            .status(),
        Some(StatusCode::BAD_REQUEST)
    );
    assert!(server.take_previous_request().is_none());
    server.push_method_response(
        "engine_getInclusionListPqV1",
        json!({"id":1,"jsonrpc":"2.0","result":material}),
    );
    let candidate = tester
        .client
        .get_validator_native_inclusion_candidate(
            slot,
            index,
            dependent_root,
            Duration::from_secs(10),
        )
        .await
        .unwrap()
        .data;
    assert_eq!(candidate.inclusion_list, message);
    assert_eq!(candidate.material, material);
    let request = server.take_previous_request().unwrap();
    assert_eq!(request["method"], "engine_getInclusionListPqV1");
    assert_eq!(
        request["params"][1],
        format!("0x{:x}", chain.native_il_target_timestamp(slot).unwrap())
    );
    assert!(
        chain
            .native_inclusion_material_snapshot(chain.genesis_block_root, slot, true)
            .unwrap()
            .materials
            .is_empty()
    );
    let mut invalid = package.clone();
    invalid.signed_inclusion_list.signature = XmssSignatureV022::empty();
    assert_eq!(
        tester
            .client
            .post_validator_native_inclusion_package(&invalid)
            .await
            .unwrap_err()
            .status(),
        Some(StatusCode::BAD_REQUEST)
    );
    assert!(server.take_previous_request().is_none());
    let mut url = tester.client.server().expose_full().clone();
    url.set_path("/eth/v1/validator/inclusion_list_package");
    invalid.signed_inclusion_list = signed.clone();
    invalid.signed_inclusion_list.message.transactions = types::ProgressiveTransactions::empty();
    let raw = reqwest::Client::new();
    let rejected = raw
        .post(url.clone())
        .header(eth2::CONSENSUS_VERSION_HEADER, "pq")
        .json(&json!({"data":invalid}))
        .send()
        .await
        .unwrap();
    assert_eq!(rejected.status(), StatusCode::BAD_REQUEST);
    // A genuine HTTP header-only probe proves rejection precedes body reads.
    // Sending MiB bytes after an early response can correctly break the client's
    // writer before it reads that response, so do not hide that race with sleeps.
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let response = tokio::time::timeout(Duration::from_secs(10), async {
        let mut socket = tokio::net::TcpStream::connect((url.host_str().unwrap(), url.port_or_known_default().unwrap())).await.unwrap();
        let request = format!("POST /eth/v1/validator/inclusion_list_package HTTP/1.1\r\nHost: localhost\r\nEth-Consensus-Version: pq\r\nContent-Type: application/octet-stream\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", types::MAX_NATIVE_IL_PACKAGE_JSON_BYTES + 1);
        socket.write_all(request.as_bytes()).await.unwrap();
        let mut response = Vec::new();
        socket.read_to_end(&mut response).await.unwrap();
        String::from_utf8(response).unwrap()
    }).await.unwrap();
    assert!(response.starts_with("HTTP/1.1 413"), "{response}");
    let held = (0..16)
        .map(|_| chain.reserve_native_il_ingress().unwrap())
        .collect::<Vec<_>>();
    assert_eq!(
        tester
            .client
            .post_validator_native_inclusion_package(&package)
            .await
            .unwrap_err()
            .status(),
        Some(StatusCode::INTERNAL_SERVER_ERROR)
    );
    drop(held);
    server.push_method_response(
        "engine_verifyInclusionListPqV1",
        json!({"id":1,"jsonrpc":"2.0","result":false}),
    );
    assert_eq!(
        tester
            .client
            .post_validator_native_inclusion_package(&package)
            .await
            .unwrap_err()
            .status(),
        Some(StatusCode::BAD_REQUEST)
    );
    server.push_method_response(
        "engine_verifyInclusionListPqV1",
        json!({"id":1,"jsonrpc":"2.0","error":{"code":-32603,"message":"SDK unavailable"}}),
    );
    assert_eq!(
        tester
            .client
            .post_validator_native_inclusion_package_ssz(&package, Duration::from_secs(10))
            .await
            .unwrap_err()
            .status(),
        Some(StatusCode::INTERNAL_SERVER_ERROR)
    );
    assert!(
        chain
            .native_inclusion_material_snapshot(chain.genesis_block_root, slot, true)
            .unwrap()
            .materials
            .is_empty()
    );
    assert!(!chain.inclusion_list_store.read().seen_two_valid_messages(
        slot,
        dependent_root,
        index
    ));
    assert!(events.recv().now_or_never().is_none());
    assert!(
        tester
            .network_rx
            .network_recv
            .recv()
            .now_or_never()
            .is_none()
    );
    server.push_method_response(
        "engine_verifyInclusionListPqV1",
        json!({"id":1,"jsonrpc":"2.0","result":true}),
    );
    tester
        .client
        .post_validator_native_inclusion_package_ssz(&package, Duration::from_secs(10))
        .await
        .unwrap();
    let event = tokio::time::timeout(Duration::from_secs(10), events.recv())
        .await
        .unwrap()
        .unwrap();
    assert!(matches!(event, EventKind::InclusionListPq022(event) if event.data == signed));
    let network = tokio::time::timeout(
        Duration::from_secs(10),
        tester.network_rx.network_recv.recv(),
    )
    .await
    .unwrap()
    .unwrap();
    assert!(
        matches!(network, network::NetworkMessage::Publish { messages } if messages.iter().any(|message| matches!(message, lighthouse_network::PubsubMessage::NativeInclusionPackage(value) if **value == package)))
    );
    server.push_method_response(
        "engine_verifyInclusionListPqV1",
        json!({"id":1,"jsonrpc":"2.0","result":true}),
    );
    tester
        .client
        .post_validator_native_inclusion_package(&package)
        .await
        .unwrap();
    assert!(events.recv().now_or_never().is_none());
    assert!(
        tester
            .network_rx
            .network_recv
            .recv()
            .now_or_never()
            .is_none()
    );
    let mut second = package.clone();
    second.signed_inclusion_list.signature = keys[index as usize]
        .sign(&message.signing_root(domain).0, 322)
        .unwrap();
    server.push_method_response(
        "engine_verifyInclusionListPqV1",
        json!({"id":1,"jsonrpc":"2.0","result":true}),
    );
    tester
        .client
        .post_validator_native_inclusion_package(&second)
        .await
        .unwrap();
    let event = tokio::time::timeout(Duration::from_secs(10), events.recv())
        .await
        .unwrap()
        .unwrap();
    assert!(
        matches!(event, EventKind::InclusionListPq022(event) if event.data == second.signed_inclusion_list)
    );
    let network = tokio::time::timeout(
        Duration::from_secs(10),
        tester.network_rx.network_recv.recv(),
    )
    .await
    .unwrap()
    .unwrap();
    assert!(
        matches!(network, network::NetworkMessage::Publish { messages } if messages.iter().any(|message| matches!(message, lighthouse_network::PubsubMessage::NativeInclusionPackage(value) if **value == second)))
    );
    assert!(
        !chain
            .inclusion_list_store
            .read()
            .seen_twice(slot, dependent_root, index)
    );
    assert!(
        chain
            .inclusion_list_store
            .read()
            .seen_two_valid_messages(slot, dependent_root, index)
    );
    let snapshot = chain
        .native_inclusion_material_snapshot(chain.genesis_block_root, slot, true)
        .unwrap();
    assert_eq!(snapshot.transactions.len(), 1);
    assert_eq!(snapshot.materials, vec![material]);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn native_coverage_http_json_ssz_authentication_publication_and_capacity() {
    use beacon_chain::{chain_config::PqProverConfig, test_utils::HARNESS_GENESIS_TIME};
    use ssz::Encode;
    use state_processing::AllCaches;
    let mut spec = ForkName::Pq022.make_genesis_spec(ChainSpec::minimal());
    spec.consensus_profile = types::ConsensusProfile::Dependency8288Pq022Material;
    spec.pq_fork_version = [0x82, 0x88, 0, 4];
    spec.x_committee_counts = vec![1];
    spec.min_genesis_active_validator_count = 16;
    spec.min_genesis_time = 0;
    let keys: Vec<_> = (1..=16)
        .map(|i| xmss::v022::XmssSecretKey::from_pruned_seed(&[i + 0x30; 32], 321..=340).unwrap())
        .collect();
    // No VRF proposal is produced here; genuine VRF production has its own gate.
    let validators = keys
        .iter()
        .map(|key| state_processing::genesis::PqGenesisValidator {
            pubkey: key.public_key(),
            vrf_root: Hash256::repeat_byte(9),
            withdrawal_credentials: Hash256::repeat_byte(4),
            balance: 32_000_000_000,
        })
        .collect();
    let header = execution_layer::test_utils::generate_genesis_header::<E>(&spec).unwrap();
    let state = state_processing::genesis::initialize_pq_genesis(
        header.block_hash().0,
        HARNESS_GENESIS_TIME,
        validators,
        Some(header),
        &spec,
    )
    .unwrap();
    let mut tester =
        http_api::test_utils::InteractiveTester::<E>::new_with_initializer_and_mutator(
            Some(spec.clone()),
            16,
            Some(Box::new(move |builder| {
                builder
                    .deterministic_keypairs(16)
                    .chain_config(ChainConfig {
                        pq_prover: Some(PqProverConfig::InProcess {
                            threads: 2,
                            allow_unbound_leaves: false,
                        }),
                        verify_envelope_payload_hash_on_cl: false,
                        ..Default::default()
                    })
                    .genesis_state_ephemeral_store(state)
                    .mock_execution_layer_with_profile()
            })),
            None,
            http_api::Config::default(),
            false,
            NodeCustodyType::Fullnode,
        )
        .await;
    let slot = Slot::new(1);
    tester.harness.set_current_slot(slot);
    let chain = &tester.harness.chain;
    let head = chain.canonical_head.cached_head();
    let parent = head.head_block_root();
    let (_, dependent_root) = chain
        .inclusion_list_committee(parent, Slot::new(0))
        .unwrap();
    let mut state = head.snapshot.beacon_state.clone();
    state.build_all_caches(&spec).unwrap();
    state_processing::state_advance::complete_state_advance(&mut state, None, slot, None, &spec)
        .unwrap();
    let proposer = state.get_beacon_proposer_index(slot, &spec).unwrap();
    let make = |bid: u8, leaf: u32| {
        let message = types::NativeILCoverage8288 {
            slot,
            proposer_index: proposer as u64,
            builder_index: types::consts::gloas::BUILDER_INDEX_SELF_BUILD,
            parent_block_root: parent,
            bid_root: Hash256::repeat_byte(bid),
            inclusion_list_slot: Slot::new(0),
            dependent_root,
            committee_bits: Default::default(),
            inclusion_list_roots: Default::default(),
        };
        let root = message.private_signing_root(
            state.fork().current_version,
            state.genesis_validators_root(),
        );
        types::SignedNativeILCoverage8288 {
            message,
            signature: keys[proposer].sign(&root.0, leaf).unwrap(),
        }
    };
    let mut url = tester.client.server().expose_full().clone();
    url.set_path("/eth/v1/validator/inclusion_list_coverage");
    let client = reqwest::Client::new();
    let signed = make(33, 321);
    let mut invalid = signed.clone();
    invalid.signature = types::XmssSignatureV022::empty();
    let request = |body| {
        client
            .post(url.clone())
            .header(eth2::CONSENSUS_VERSION_HEADER, "pq")
            .json(&serde_json::json!({"data":body}))
    };
    let rejected = request(&invalid).send().await.unwrap();
    assert_eq!(rejected.status(), StatusCode::BAD_REQUEST);
    assert!(
        chain
            .native_il_coverage_cache
            .get(slot, parent, signed.message.bid_root)
            .is_none()
    );
    let response = request(&signed).send().await.unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(
        response.json::<serde_json::Value>().await.unwrap()["data"],
        true
    );
    let publication = tester.network_rx.network_recv.recv().await.unwrap();
    assert!(
        matches!(publication,network::NetworkMessage::Publish { messages } if messages.iter().any(|value| matches!(value,lighthouse_network::PubsubMessage::NativeCoverage(value) if **value==signed)))
    );
    let duplicate = request(&signed).send().await.unwrap();
    assert_eq!(
        duplicate.json::<serde_json::Value>().await.unwrap()["data"],
        false
    );
    let ssz = make(34, 322);
    let response = client
        .post(url.clone())
        .header(eth2::CONSENSUS_VERSION_HEADER, "pq")
        .header(eth2::CONTENT_TYPE_HEADER, eth2::SSZ_CONTENT_TYPE_HEADER)
        .body(ssz.as_ssz_bytes())
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(
        chain
            .native_il_coverage_cache
            .get(slot, parent, ssz.message.bid_root)
            .unwrap()
            .signed()
            .as_ref(),
        &ssz
    );
    let _publication = tester.network_rx.network_recv.recv().await.unwrap();
    let held = (0..16)
        .map(|_| chain.reserve_native_coverage_ingress().unwrap())
        .collect::<Vec<_>>();
    assert_eq!(
        request(&make(35, 323)).send().await.unwrap().status(),
        StatusCode::INTERNAL_SERVER_ERROR
    );
    drop(held);
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let early=tokio::time::timeout(Duration::from_secs(3),async {
        let mut socket=tokio::net::TcpStream::connect((url.host_str().unwrap(),url.port_or_known_default().unwrap())).await.unwrap();
        socket.write_all(b"POST /eth/v1/validator/inclusion_list_coverage HTTP/1.1\r\nHost: localhost\r\nEth-Consensus-Version: pq\r\nContent-Type: application/json\r\nContent-Length: 8193\r\nConnection: close\r\n\r\n").await.unwrap();
        let mut response=Vec::new();socket.read_to_end(&mut response).await.unwrap();String::from_utf8(response).unwrap()
    }).await.unwrap();
    assert!(early.starts_with("HTTP/1.1 413"), "{early}");
    assert!(
        chain
            .native_builder_inclusion_view(parent, slot)
            .unwrap()
            .material
            .materials
            .is_empty()
    );
}
