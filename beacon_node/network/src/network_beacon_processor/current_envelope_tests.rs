//! Real native consensus authentication with a controlled, explicitly valid EL
//! response. These tests exercise network import completion, not EL execution.

use super::*;
use beacon_chain::{ChainConfig, chain_config::PqProverConfig, test_utils::HARNESS_GENESIS_TIME};
use enr::CombinedKey;
use execution_layer::test_utils::DEFAULT_ENGINE_CAPABILITIES;
use fork_choice::PayloadStatus;
use lighthouse_network::rpc::methods::{MetaData, MetaDataV4};
use lighthouse_network::types::EnrAttestationBitfield;

type E = MinimalEthSpec;
type T = EphemeralHarnessType<E>;

async fn native_gossip_completion(deferred: bool, corrupt: bool) {
    let mut spec = ForkName::Pq022.make_genesis_spec(ChainSpec::minimal());
    spec.consensus_profile = ConsensusProfile::Dependency8288Pq022Material;
    spec.pq_fork_version = [0x82, 0x88, 0, 4];
    spec.x_committee_counts = vec![1];
    spec.min_genesis_active_validator_count = 16;
    spec.min_genesis_time = 0;
    let spec = Arc::new(spec);
    let keys: Vec<_> = (1..=16)
        .map(|index| {
            xmss::v022::XmssSecretKey::from_pruned_seed(&[index + 0xb0; 32], 501..=510).unwrap()
        })
        .collect();
    let vrf = genesis::pq::VrfTree::from_seed(&[0xb1; 32]);
    let header = execution_layer::test_utils::generate_genesis_header::<E>(&spec).unwrap();
    let validators = keys
        .iter()
        .map(|key| state_processing::genesis::PqGenesisValidator {
            pubkey: key.public_key(),
            vrf_root: vrf.root(),
            withdrawal_credentials: Hash256::repeat_byte(3),
            balance: 32_000_000_000,
        })
        .collect();
    let state = state_processing::genesis::initialize_pq_genesis(
        header.block_hash().0,
        HARNESS_GENESIS_TIME,
        validators,
        Some(header),
        &spec,
    )
    .unwrap();
    let harness = BeaconChainHarness::<T>::builder(E::default())
        .spec(spec.clone())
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
        .build();
    let server = &harness.mock_execution_layer.as_ref().unwrap().server;
    let mut capabilities = DEFAULT_ENGINE_CAPABILITIES;
    capabilities.new_payload_pq_il_v1 = true;
    capabilities.new_payload_pq_il_v2 = true;
    capabilities.get_payload_v8 = true;
    capabilities.get_inclusion_list_pq_v1 = true;
    capabilities.verify_inclusion_list_pq_v1 = true;
    server.set_engine_capabilities(capabilities);
    server.execution_block_generator().set_generate_blobs(false);
    harness
        .chain
        .execution_layer
        .as_ref()
        .unwrap()
        .get_engine_capabilities(Some(Duration::ZERO))
        .await
        .unwrap();
    let slot = Slot::new(1);
    harness.set_current_slot(slot);
    let produced = harness
        .chain
        .produce_block_pq(
            slot,
            vrf.proof(slot).unwrap(),
            beacon_chain::graffiti_calculator::GraffitiSettings::Unspecified,
        )
        .await
        .unwrap();
    let proposer = produced.block.proposer_index() as usize;
    let domain = spec.get_domain(
        Epoch::new(0),
        Domain::BeaconProposer,
        &spec.fork_at_epoch(Epoch::new(0)),
        harness.chain.genesis_validators_root,
    );
    let signature = keys[proposer]
        .sign(&produced.block.signing_root(domain).0, 501)
        .unwrap();
    let block = Arc::new(SignedBeaconBlock::from_block(produced.block, signature).unwrap());
    let root = block.canonical_root();
    let Some(ExecutionPayloadEnvelope::Pq022(envelope)) = produced.envelope else {
        panic!("native envelope required")
    };
    let payload_hash = envelope.payload.block_hash;
    let envelope_domain = spec.get_domain(
        Epoch::new(0),
        Domain::BeaconBuilder,
        &spec.fork_at_epoch(Epoch::new(0)),
        harness.chain.genesis_validators_root,
    );
    let signature = keys[proposer]
        .sign(&envelope.signing_root(envelope_domain).0, 502)
        .unwrap();
    let envelope = Arc::new(SignedExecutionPayloadEnvelope::Pq022(
        SignedExecutionPayloadEnvelopePq022 {
            message: envelope,
            signature: if corrupt {
                XmssSignatureV022::empty()
            } else {
                signature
            },
        },
    ));
    server.push_method_response("engine_newPayloadPqIlV2", serde_json::json!({"jsonrpc":"2.0","id":1,
        "result":{"status":"VALID","latestValidHash":payload_hash,"validationError":null,"inclusionListSatisfied":true}}));
    let (network_tx, _network_rx) = mpsc::unbounded_channel();
    let (sync_tx, _sync_rx) = mpsc::unbounded_channel();
    let (work_tx, mut work_rx) = mpsc::channel(16);
    let enr = enr::Enr::builder()
        .build(&CombinedKey::generate_secp256k1())
        .unwrap();
    let metadata = MetaData::V4(MetaDataV4 {
        seq_number: 0,
        attnets: EnrAttestationBitfield::<E>::default(),
        custody_group_count: 0,
    });
    let network_globals = Arc::new(NetworkGlobals::new(
        enr,
        metadata,
        vec![],
        false,
        Arc::new(NetworkConfig::default()),
        spec,
    ));
    let processor = Arc::new(NetworkBeaconProcessor {
        beacon_processor_send: BeaconProcessorSend(work_tx),
        duplicate_cache: DuplicateCache::default(),
        chain: harness.chain.clone(),
        network_tx,
        sync_tx,
        network_globals,
        invalid_block_storage: InvalidBlockStorage::Disabled,
        executor: harness.runtime.task_executor.clone(),
    });
    if !deferred {
        harness
            .process_block(slot, root, (block.clone(), None))
            .await
            .unwrap();
    }
    processor
        .clone()
        .process_gossip_execution_payload_current(
            MessageId::from(vec![0xb1]),
            PeerId::random(),
            envelope,
            None,
        )
        .await;
    if deferred {
        let event = work_rx
            .try_recv()
            .expect("unknown-block envelope must be deferred");
        let Work::Reprocess(ReprocessQueueMessage::UnknownBlockForEnvelope(queued)) = event.work
        else {
            panic!("unknown-block retry required")
        };
        assert_eq!(queued.beacon_block_root, root);
        harness
            .process_block(slot, root, (block, None))
            .await
            .unwrap();
        queued.process_fn.await;
    }
    assert_eq!(harness.chain.head_beacon_block_root(), root);
    let imported = std::iter::from_fn(|| work_rx.try_recv().ok()).any(|event|
        matches!(event.work, Work::Reprocess(ReprocessQueueMessage::PayloadEnvelopeImported {block_root}) if block_root == root));
    if corrupt {
        assert!(
            !imported,
            "rejected envelope cannot release payload waiters"
        );
        assert_eq!(
            harness
                .chain
                .canonical_head
                .cached_head()
                .head_payload_status(),
            PayloadStatus::Empty
        );
    } else {
        assert!(
            imported,
            "actual imported envelope must release payload waiters"
        );
        assert_eq!(
            harness
                .chain
                .canonical_head
                .cached_head()
                .head_payload_status(),
            PayloadStatus::Full
        );
        assert!(
            harness
                .chain
                .canonical_head
                .fork_choice_read_lock()
                .should_build_on_full(
                    &root,
                    PayloadStatus::Full,
                    slot.saturating_add(1_u64),
                    &harness.chain.spec
                )
                .unwrap()
        );
        // Native PTC votes are no longer embedded in blocks. Retain the actual
        // authenticated message on SSE, including its carried leaf, and never
        // turn an invalid or duplicate message into an observation.
        let head = harness.chain.head_snapshot();
        let ptc = head
            .beacon_state
            .get_ptc(slot, &harness.chain.spec)
            .unwrap();
        let validator = ptc.0[0];
        let data = PayloadAttestationData {
            beacon_block_root: root,
            slot,
            payload_present: true,
            blob_data_available: true,
        };
        let domain = harness.chain.spec.get_domain(
            Epoch::new(0),
            Domain::PTCAttester,
            &head.beacon_state.fork(),
            harness.chain.genesis_validators_root,
        );
        let message = PayloadAttestationMessagePq022 {
            validator_index: validator as u64,
            signature: keys[validator]
                .sign(&data.signing_root(domain).0, 503)
                .unwrap(),
            data,
        };
        let mut events = harness
            .chain
            .event_handler
            .as_ref()
            .unwrap()
            .subscribe_payload_attestation_message();
        let mut invalid = message.clone();
        invalid.signature = XmssSignatureV022::empty();
        assert!(
            harness
                .chain
                .verify_pq022_payload_attestation(&invalid)
                .is_err()
        );
        assert!(events.try_recv().is_err());
        processor.process_gossip_payload_attestation_pq022(
            MessageId::from(vec![0xb2]),
            PeerId::random(),
            &message,
        );
        let event = events
            .try_recv()
            .expect("authenticated native PTC event required");
        assert_eq!(event.topic_name(), "payload_attestation_message");
        let eth2::types::EventKind::PayloadAttestationMessagePq022(event) = event else {
            panic!("original native PTC event required")
        };
        assert_eq!(event.version, ForkName::Pq022);
        assert_eq!(serde_json::to_value(&event).unwrap()["version"], "pq");
        assert_eq!(event.data, message);
        assert_eq!(event.data.signature.as_bytes().len(), 1556);
        processor.process_gossip_payload_attestation_pq022(
            MessageId::from(vec![0xb3]),
            PeerId::random(),
            &message,
        );
        assert!(events.try_recv().is_err());
    }
}

#[tokio::test]
async fn native_gossip_envelope_refreshes_full_head_and_payload_waiters() {
    native_gossip_completion(false, false).await;
}
#[tokio::test]
async fn deferred_native_gossip_envelope_refreshes_full_head_and_payload_waiters() {
    native_gossip_completion(true, false).await;
}
#[tokio::test]
async fn rejected_native_gossip_envelope_does_not_release_payload_waiters() {
    native_gossip_completion(false, true).await;
}
