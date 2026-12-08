use beacon_chain::ChainConfig;
use beacon_chain::block_verification_types::RangeSyncBlock;
use beacon_chain::historical_blocks::HistoricalBlockError;
use beacon_chain::payload_envelope_verification::AvailableEnvelope;
use beacon_chain::test_utils::{BeaconChainHarness, EphemeralHarnessType};
use slot_clock::SlotClock;
use ssz::Encode;
use std::sync::Arc;
use types::*;

type E = MinimalEthSpec;
type Harness = BeaconChainHarness<EphemeralHarnessType<E>>;

fn envelope(
    harness: &Harness,
    block: &SignedBeaconBlock<E>,
    state: &BeaconState<E>,
    current: bool,
) -> SignedExecutionPayloadEnvelope<E> {
    let bid = block
        .message()
        .body()
        .signed_execution_payload_bid()
        .unwrap();
    let payload = ExecutionPayloadGloas {
        parent_hash: bid.message().parent_block_hash(),
        block_hash: bid.message().block_hash(),
        prev_randao: bid.message().prev_randao(),
        gas_limit: bid.message().gas_limit(),
        timestamp: state_processing::per_block_processing::compute_timestamp_at_slot(
            state,
            block.slot(),
            &harness.spec,
        )
        .unwrap(),
        slot_number: block.slot(),
        withdrawals: state
            .payload_expected_withdrawals()
            .unwrap()
            .iter()
            .cloned()
            .collect::<Vec<_>>()
            .try_into()
            .unwrap(),
        ..Default::default()
    };
    let domain = harness.spec.get_domain(
        block.message().epoch(),
        Domain::BeaconBuilder,
        &state.fork(),
        state.genesis_validators_root(),
    );
    let leaf = state_processing::pq::slot_leaf_index(
        block.slot(),
        state_processing::pq::LEAF_OFFSET_PAYLOAD_ENVELOPE,
    )
    .unwrap();
    let exit = VoluntaryExitRequest {
        pubkey: match state.validator_entry(0).unwrap() {
            ValidatorRegistryEntry::Pq(validator) => validator.pubkey,
            _ => panic!("PQ fixture registry"),
        },
    };
    if current {
        let mut execution_requests = ExecutionRequestsPqCurrent::<E>::default();
        execution_requests.voluntary_exits.push(exit).unwrap();
        let message = ExecutionPayloadEnvelopePqCurrent {
            payload,
            builder_index: bid.message().builder_index(),
            execution_requests,
            beacon_block_root: block.canonical_root(),
            parent_beacon_block_root: block.parent_root(),
        };
        // Current consensus authenticates the carried leaf, not a duty schedule.
        let signature = harness.sign_pq_test_message(
            block.message().proposer_index() as usize,
            leaf + 10_000,
            message.signing_root(domain),
        );
        SignedExecutionPayloadEnvelope::PqCurrent(SignedExecutionPayloadEnvelopePqCurrent {
            message,
            signature,
        })
    } else {
        let mut execution_requests = ExecutionRequestsPq::<E>::default();
        execution_requests.voluntary_exits.push(exit).unwrap();
        let message = ExecutionPayloadEnvelopePq {
            payload,
            builder_index: bid.message().builder_index(),
            execution_requests,
            beacon_block_root: block.canonical_root(),
            parent_beacon_block_root: block.parent_root(),
        };
        let signature = harness.sign_pq_test_message(
            block.message().proposer_index() as usize,
            leaf,
            message.signing_root(domain),
        );
        SignedExecutionPayloadEnvelope::Pq(SignedExecutionPayloadEnvelopePq { message, signature })
    }
}

async fn run_backfill(current: bool, prune_payloads: bool) {
    let fork = if current {
        ForkName::PqCurrent
    } else {
        ForkName::Pq
    };
    let spec = Arc::new(fork.make_genesis_spec(E::default_spec()));
    let source = Harness::builder(E::default())
        .spec(spec.clone())
        .deterministic_keypairs(8)
        .fresh_ephemeral_store()
        .mock_execution_layer()
        .mock_execution_layer_all_payloads_valid()
        .build();
    let genesis = source.get_current_state();
    let exit = VoluntaryExitRequest {
        pubkey: match genesis.validator_entry(0).unwrap() {
            ValidatorRegistryEntry::Pq(validator) => validator.pubkey,
            _ => panic!("PQ fixture registry"),
        },
    };
    let requests = if current {
        let mut requests = ExecutionRequestsPqCurrent::<E>::default();
        requests.voluntary_exits.push(exit).unwrap();
        ExecutionRequests::PqCurrent(requests)
    } else {
        let mut requests = ExecutionRequestsPq::<E>::default();
        requests.voluntary_exits.push(exit).unwrap();
        ExecutionRequests::Pq(requests)
    };
    let (mut first, state1) = source
        .make_pq_block_with_bid_and_requests(
            genesis.clone(),
            Slot::new(1),
            &[],
            None,
            Default::default(),
            Some(requests.clone()),
        )
        .await;
    if current {
        let root = first.0.canonical_root();
        let domain = source.spec.get_domain(
            Epoch::new(0),
            Domain::BeaconProposer,
            &state1.fork(),
            state1.genesis_validators_root(),
        );
        let index = first.0.message().proposer_index() as usize;
        let leaf = state_processing::pq::slot_leaf_index(
            Slot::new(1),
            state_processing::pq::LEAF_OFFSET_BEACON_PROPOSER,
        )
        .unwrap()
            + 20_000;
        let mut block = first.0.as_ref().clone();
        if let SignedBeaconBlock::PqCurrent(block) = &mut block {
            block.signature = source.sign_pq_test_message(index, leaf, root.signing_root(domain));
        }
        first.0 = Arc::new(block);
    }
    let first_envelope = envelope(&source, &first.0, &state1, current);
    let first_hash = first_envelope.payload().block_hash;
    let (second, state2) = source
        .make_pq_block_with_bid_and_requests(
            state1,
            Slot::new(2),
            &[],
            Some(first_hash),
            Default::default(),
            Some(requests.clone()),
        )
        .await;
    let second_envelope = envelope(&source, &second.0, &state2, current);
    let (anchor, state8) = source
        .make_pq_block_with_bid_and_requests(
            state2,
            Slot::new(8),
            &[],
            Some(second_envelope.payload().block_hash),
            Default::default(),
            Some(requests.clone()),
        )
        .await;
    let checkpoint = anchor.0.as_ref().clone();
    let clock = slot_clock::TestingSlotClock::new(
        Slot::new(0),
        std::time::Duration::from_secs(source.chain.genesis_time),
        spec.get_slot_duration(),
    );
    clock.set_slot(8);
    let checkpoint_store = Arc::new(
        store::HotColdDB::<E, store::MemoryStore, store::MemoryStore>::open_ephemeral(
            store::StoreConfig {
                prune_payloads,
                ..Default::default()
            },
            spec.clone(),
        )
        .unwrap(),
    );
    let target = Harness::builder(E::default())
        .spec(spec)
        .testing_slot_clock(clock)
        .deterministic_keypairs(8)
        .fresh_ephemeral_store()
        .override_store_mutator(Box::new(move |builder| {
            builder
                .store(checkpoint_store.clone())
                .weak_subjectivity_state(state8, checkpoint.clone(), None, genesis.clone())
                .unwrap()
        }))
        .chain_config(ChainConfig {
            verify_envelope_payload_hash_on_cl: false,
            ..Default::default()
        })
        .mock_execution_layer()
        .mock_execution_layer_all_payloads_valid()
        .build();
    let chain = &target.chain;
    let initial_anchor = chain.store.get_anchor_info();
    assert_eq!(initial_anchor.oldest_block_slot, Slot::new(8));
    let make_batch = |bad_proposal: bool, bad_envelope: bool, wrong_leaf: bool| {
        let mut blocks = Vec::new();
        for (original, native) in [(&first.0, &first_envelope), (&second.0, &second_envelope)] {
            let mut block = original.as_ref().clone();
            let mut native = native.clone();
            if bad_proposal && block.slot() == Slot::new(1) {
                match &mut block {
                    SignedBeaconBlock::Pq(b) => b.signature = XmssSignature::empty(),
                    SignedBeaconBlock::PqCurrent(b) => b.signature = XmssSignature::empty(),
                    SignedBeaconBlock::Pq022(b) => b.signature = types::XmssSignatureV022::empty(),
                    _ => panic!("PQ fixture"),
                }
            }
            if bad_envelope && block.slot() == Slot::new(1) {
                match &mut native {
                    SignedExecutionPayloadEnvelope::Pq(e) => e.signature = XmssSignature::empty(),
                    SignedExecutionPayloadEnvelope::PqCurrent(e) => {
                        e.signature = XmssSignature::empty()
                    }
                    SignedExecutionPayloadEnvelope::Pq022(e) => {
                        e.signature = types::XmssSignatureV022::empty()
                    }
                    _ => panic!("PQ fixture"),
                }
            }
            if wrong_leaf
                && block.slot() == Slot::new(1)
                && let SignedExecutionPayloadEnvelope::Pq(envelope) = &mut native
            {
                let domain = source.spec.get_domain(
                    Epoch::new(0),
                    Domain::BeaconBuilder,
                    &source.spec.fork_at_epoch(Epoch::new(0)),
                    source.chain.genesis_validators_root,
                );
                let leaf = state_processing::pq::slot_leaf_index(
                    block.slot(),
                    state_processing::pq::LEAF_OFFSET_PAYLOAD_ENVELOPE,
                )
                .unwrap()
                    + 30_000;
                envelope.signature = source.sign_pq_test_message(
                    block.message().proposer_index() as usize,
                    leaf,
                    envelope.message.signing_root(domain),
                );
            }
            let bid = block
                .message()
                .body()
                .signed_execution_payload_bid()
                .unwrap();
            let available = AvailableEnvelope::from_rpc::<EphemeralHarnessType<E>>(
                Arc::new(native),
                vec![],
                bid,
                &chain.custody_context,
            )
            .unwrap();
            blocks.push(
                RangeSyncBlock::new_gloas(block.canonical_root(), Arc::new(block), Some(available))
                    .unwrap(),
            );
        }
        blocks
    };
    // A stale/foreign registry must never authenticate a root-chained peer batch.
    // Swap only disposable in-memory test caches, then restore before accepting history.
    let mut foreign_keys = types::test_utils::generate_deterministic_keypairs(16);
    let foreign_keys = foreign_keys.split_off(8);
    let wrong_registry = Harness::builder(E::default())
        .spec(source.spec.clone())
        .keypairs(foreign_keys)
        .fresh_ephemeral_store()
        .mock_execution_layer()
        .mock_execution_layer_all_payloads_valid()
        .build();
    let mut foreign_cache =
        beacon_chain::validator_pubkey_cache::ValidatorPubkeyCache::load_from_store(
            wrong_registry.chain.store.clone(),
        )
        .unwrap();
    target.swap_validator_pubkey_cache_for_testing(&mut foreign_cache);
    let wrong_registry_result =
        chain.import_historical_block_batch(make_batch(false, false, false));
    target.swap_validator_pubkey_cache_for_testing(&mut foreign_cache);
    assert!(
        matches!(
            wrong_registry_result,
            Err(HistoricalBlockError::InvalidEnvelope { .. })
                | Err(HistoricalBlockError::InvalidSignature)
        ),
        "unexpected foreign registry result: {wrong_registry_result:?}"
    );
    assert_eq!(chain.store.get_anchor_info(), initial_anchor);
    let empty_store = Arc::new(
        store::HotColdDB::<E, store::MemoryStore, store::MemoryStore>::open_ephemeral(
            store::StoreConfig::default(),
            source.spec.clone(),
        )
        .unwrap(),
    );
    let mut empty_cache =
        beacon_chain::validator_pubkey_cache::ValidatorPubkeyCache::load_from_store(empty_store)
            .unwrap();
    target.swap_validator_pubkey_cache_for_testing(&mut empty_cache);
    let missing_registry_result =
        chain.import_historical_block_batch(make_batch(false, false, false));
    target.swap_validator_pubkey_cache_for_testing(&mut empty_cache);
    assert!(
        matches!(
            missing_registry_result,
            Err(HistoricalBlockError::MissingProposerPubkey { .. })
        ),
        "unexpected missing registry result: {missing_registry_result:?}"
    );
    assert_eq!(chain.store.get_anchor_info(), initial_anchor);
    let invalid_proposal = chain.import_historical_block_batch(make_batch(true, false, false));
    assert!(
        matches!(
            invalid_proposal,
            Err(HistoricalBlockError::InvalidSignature)
        ),
        "unexpected proposer verification result: {invalid_proposal:?}"
    );
    assert_eq!(chain.store.get_anchor_info(), initial_anchor);
    assert!(
        chain
            .store
            .get_blinded_block(&first.0.canonical_root())
            .unwrap()
            .is_none()
    );
    assert!(matches!(
        chain.import_historical_block_batch(make_batch(false, true, false)),
        Err(HistoricalBlockError::InvalidEnvelope { .. })
    ));
    assert_eq!(chain.store.get_anchor_info(), initial_anchor);
    if !current {
        assert!(matches!(
            chain.import_historical_block_batch(make_batch(false, false, true)),
            Err(HistoricalBlockError::InvalidEnvelope { .. })
        ));
        assert_eq!(chain.store.get_anchor_info(), initial_anchor);
    }
    let mut disconnected = make_batch(false, false, false);
    disconnected.remove(1);
    assert!(matches!(
        chain.import_historical_block_batch(disconnected),
        Err(HistoricalBlockError::MismatchedBlockRoot { .. })
    ));
    assert_eq!(chain.store.get_anchor_info(), initial_anchor);
    assert_eq!(
        chain
            .import_historical_block_batch(make_batch(false, false, false))
            .unwrap(),
        2
    );
    assert_eq!(
        chain.store.get_anchor_info().oldest_block_slot,
        Slot::new(0)
    );
    for (block, original) in [(&first.0, &first_envelope), (&second.0, &second_envelope)] {
        let root = block.canonical_root();
        if prune_payloads {
            assert!(
                chain
                    .store
                    .get_payload_envelope_summary(&root)
                    .unwrap()
                    .is_some()
            );
            match original {
                SignedExecutionPayloadEnvelope::Pq(original) => {
                    let (_, auth) = original.clone().into_projection();
                    assert_eq!(
                        chain
                            .store
                            .get_pq_payload_envelope_auth(&root)
                            .unwrap()
                            .unwrap()
                            .as_ssz_bytes(),
                        auth.as_ssz_bytes()
                    );
                }
                _ => {
                    let (_, auth) = original.clone().into_current_projection().unwrap();
                    assert_eq!(
                        chain
                            .store
                            .get_current_payload_envelope_auth(&root)
                            .unwrap()
                            .unwrap()
                            .as_ssz_bytes(),
                        auth.as_ssz_bytes()
                    );
                }
            }
        } else {
            let restored = chain.get_rpc_payload_envelope(&root).unwrap().unwrap();
            assert_eq!(
                restored.as_ssz_bytes(),
                original.as_ssz_bytes(),
                "native authentication or request schema lost during historical storage"
            );
        }
    }
}

#[tokio::test]
async fn historical_pq_backfill_checks_scheduled_signatures_and_retains_authentication() {
    run_backfill(false, false).await;
}
#[tokio::test]
async fn current_pq_backfill_checks_carried_leaf_and_retains_authentication() {
    run_backfill(true, false).await;
}

#[tokio::test]
async fn historical_pq_backfill_retains_authentication_when_payloads_are_pruned() {
    run_backfill(false, true).await;
}
#[tokio::test]
async fn current_pq_backfill_retains_authentication_when_payloads_are_pruned() {
    run_backfill(true, true).await;
}
