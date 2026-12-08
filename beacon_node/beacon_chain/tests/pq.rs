#![cfg(all(feature = "spec-minimal", not(debug_assertions)))]

use beacon_chain::AvailabilityProcessingStatus;
use beacon_chain::payload_envelope_verification::EnvelopeError;
use beacon_chain::test_utils::{BeaconChainHarness, EphemeralHarnessType};
use eth2::types::EventKind;
use execution_layer::{
    NewPayloadRequest, NewPayloadRequestGloas, PayloadAttributes, PayloadParameters,
};
use fork_choice::ForkchoiceUpdateParameters;
use ssz::Encode;
use ssz_types::ProgressiveVariableList;
use state_processing::{
    ConsensusContext, VerifySignatures,
    common::get_attestation_participation_flag_indices,
    per_block_processing::{
        BlockSignatureStrategy, VerifyBlockRoot,
        errors::{AttestationInvalid, BlockProcessingError, HeaderInvalid, IntoWithIndex},
        per_block_processing, verify_attestation_for_block_inclusion,
    },
    pq::{LEAF_OFFSET_BEACON_PROPOSER, LEAF_OFFSET_PAYLOAD_ENVELOPE, slot_leaf_index},
    state_advance::complete_state_advance,
};
use std::sync::Arc;
use types::{consts::altair::TIMELY_HEAD_FLAG_INDEX, *};

type E = MinimalEthSpec;

#[tokio::test]
async fn pq_rpc_envelope_rejects_wrong_leaf_and_imports_concurrently() {
    let spec = Arc::new(ForkName::Pq.make_genesis_spec(E::default_spec()));
    let harness = BeaconChainHarness::<EphemeralHarnessType<E>>::builder(E::default())
        .spec(spec.clone())
        .pq_aggregate_transport(types::PqAggregateTransport::AnnouncePull)
        .deterministic_keypairs(E::slots_per_epoch() as usize)
        .fresh_ephemeral_store()
        .mock_execution_layer()
        .mock_execution_layer_all_payloads_valid()
        .build();
    let slot = Slot::new(1);
    let (contents, state) = harness
        .make_pq_block(harness.get_current_state(), slot, &[])
        .await;
    let root = contents.0.canonical_root();
    let signed = Arc::new(harness.make_pq_envelope(&contents.0, &state));
    let message = &signed.message;
    let domain = spec.get_domain(
        state.current_epoch(),
        Domain::BeaconBuilder,
        &state.fork(),
        state.genesis_validators_root(),
    );
    let leaf = slot_leaf_index(slot, LEAF_OFFSET_PAYLOAD_ENVELOPE).unwrap();
    let proposer_index = state.latest_block_header().proposer_index as usize;
    let sign = |leaf| {
        Arc::new(SignedExecutionPayloadEnvelopePq {
            signature: harness.sign_pq_test_message(
                proposer_index,
                leaf,
                message.signing_root(domain),
            ),
            message: message.clone(),
        })
    };
    harness.process_block(slot, root, contents).await.unwrap();
    let chain = &harness.chain;
    let mut gossip_events = chain
        .event_handler
        .as_ref()
        .unwrap()
        .subscribe_execution_payload_gossip();
    assert!(matches!(
        chain.verify_pq_envelope_for_rpc(sign(leaf + 1)).await,
        Err(EnvelopeError::BadSignature)
    ));
    let mut mismatched_requests = message.clone();
    mismatched_requests
        .execution_requests
        .voluntary_exits
        .push(VoluntaryExitRequest {
            pubkey: XmssPublicKey::from([42; 32]),
        })
        .unwrap();
    let mismatched_requests = Arc::new(SignedExecutionPayloadEnvelopePq {
        signature: harness.sign_pq_test_message(
            proposer_index,
            leaf,
            mismatched_requests.signing_root(domain),
        ),
        message: mismatched_requests,
    });
    assert!(matches!(
        chain.verify_pq_envelope_for_rpc(mismatched_requests).await,
        Err(EnvelopeError::EnvelopeProcessingError(
            state_processing::envelope_processing::EnvelopeProcessingError::ExecutionRequestsRootMismatch { .. }
        ))
    ));
    let (first, second) = tokio::join!(
        chain.verify_pq_envelope_for_rpc(signed.clone()),
        chain.verify_pq_envelope_for_rpc(signed.clone()),
    );
    let (first, second) = tokio::join!(
        chain.process_verified_pq_envelope(first.unwrap()),
        chain.process_verified_pq_envelope(second.unwrap()),
    );
    for result in [first, second] {
        assert!(
            matches!(result.unwrap(), AvailabilityProcessingStatus::Imported(_, imported) if imported == root)
        );
    }
    assert!(matches!(
        chain.verify_pq_envelope_for_rpc(signed.clone()).await,
        Err(EnvelopeError::EnvelopeAlreadySeen { .. })
    ));
    assert!(
        gossip_events.try_recv().is_err(),
        "RPC verification/import must not emit a gossip event"
    );
    assert_eq!(
        chain.get_rpc_payload_envelope(&root).unwrap().unwrap(),
        SignedExecutionPayloadEnvelope::Pq(Arc::unwrap_or_clone(signed)),
    );
}

#[tokio::test]
async fn pq_gossip_envelope_events_after_verification_before_import() {
    let spec = Arc::new(ForkName::Pq.make_genesis_spec(E::default_spec()));
    let harness = BeaconChainHarness::<EphemeralHarnessType<E>>::builder(E::default())
        .spec(spec.clone())
        .pq_aggregate_transport(types::PqAggregateTransport::AnnouncePull)
        .deterministic_keypairs(E::slots_per_epoch() as usize)
        .fresh_ephemeral_store()
        .mock_execution_layer()
        .mock_execution_layer_all_payloads_valid()
        .build();
    let slot = Slot::new(1);
    let (contents, state) = harness
        .make_pq_block(harness.get_current_state(), slot, &[])
        .await;
    let root = contents.0.canonical_root();
    let envelope = Arc::new(harness.make_pq_envelope(&contents.0, &state));
    let chain = &harness.chain;
    let events = chain.event_handler.as_ref().unwrap();
    let mut gossip_events = events.subscribe_execution_payload_gossip();
    let mut imported_events = events.subscribe_execution_payload();
    let mut available_events = events.subscribe_execution_payload_available();

    // A deferred envelope must not notify before its block is known.
    assert!(matches!(
        chain.verify_pq_envelope_for_gossip(envelope.clone()).await,
        Err(EnvelopeError::BlockRootUnknown { .. })
    ));
    assert!(gossip_events.try_recv().is_err());
    harness.process_block(slot, root, contents).await.unwrap();

    let mut invalid = envelope.as_ref().clone();
    let domain = spec.get_domain(
        state.current_epoch(),
        Domain::BeaconBuilder,
        &state.fork(),
        state.genesis_validators_root(),
    );
    invalid.signature = harness.sign_pq_test_message(
        state.latest_block_header().proposer_index as usize,
        slot_leaf_index(slot, LEAF_OFFSET_PAYLOAD_ENVELOPE).unwrap() + 1,
        invalid.message.signing_root(domain),
    );
    assert!(matches!(
        chain.verify_pq_envelope_for_gossip(Arc::new(invalid)).await,
        Err(EnvelopeError::BadSignature)
    ));
    assert!(gossip_events.try_recv().is_err());

    // RPC verification alone is not a gossip observation, and does not prevent a
    // subsequent genuine gossip observation before import from notifying.
    chain
        .verify_pq_envelope_for_rpc(envelope.clone())
        .await
        .unwrap();
    assert!(gossip_events.try_recv().is_err());
    let (first, second) = tokio::join!(
        chain.verify_pq_envelope_for_gossip(envelope.clone()),
        chain.verify_pq_envelope_for_gossip(envelope.clone()),
    );
    let ((Ok(first), Err(EnvelopeError::EnvelopeAlreadySeen { .. }))
    | (Err(EnvelopeError::EnvelopeAlreadySeen { .. }), Ok(first))) = (first, second)
    else {
        panic!("concurrent gossip must accept once and ignore the duplicate");
    };
    let EventKind::ExecutionPayloadGossip(event) = gossip_events.try_recv().unwrap() else {
        panic!("expected payload gossip event");
    };
    assert_eq!(event.slot, slot);
    assert_eq!(event.block_root, root);
    assert_eq!(event.block_hash, envelope.message.payload.block_hash);
    assert_eq!(event.builder_index, envelope.message.builder_index);
    assert!(
        gossip_events.try_recv().is_err(),
        "concurrent verification must notify once"
    );
    assert!(imported_events.try_recv().is_err());
    assert!(available_events.try_recv().is_err());

    // A repeated gossip is ignored. The verified wrapper remains importable,
    // and RPC remains a separate retry path until durable import.
    assert!(matches!(
        chain.verify_pq_envelope_for_gossip(envelope.clone()).await,
        Err(EnvelopeError::EnvelopeAlreadySeen { .. })
    ));
    chain
        .verify_pq_envelope_for_rpc(envelope.clone())
        .await
        .unwrap();
    assert!(gossip_events.try_recv().is_err());
    chain.process_verified_pq_envelope(first).await.unwrap();
    assert!(matches!(
        imported_events.try_recv().unwrap(),
        EventKind::ExecutionPayload(_)
    ));
    assert!(matches!(
        available_events.try_recv().unwrap(),
        EventKind::ExecutionPayloadAvailable(_)
    ));
    assert!(matches!(
        chain.verify_pq_envelope_for_gossip(envelope).await,
        Err(EnvelopeError::EnvelopeAlreadySeen { .. })
    ));
    assert!(gossip_events.try_recv().is_err());
}

#[tokio::test]
async fn pq_rpc_duplicate_preserves_valid_verdict_in_both_orders() {
    use execution_layer::{PayloadStatusV1, PayloadStatusV1Status};

    let spec = Arc::new(ForkName::Pq.make_genesis_spec(E::default_spec()));
    let harness = BeaconChainHarness::<EphemeralHarnessType<E>>::builder(E::default())
        .spec(spec)
        .pq_aggregate_transport(types::PqAggregateTransport::AnnouncePull)
        .deterministic_keypairs(E::slots_per_epoch() as usize)
        .fresh_ephemeral_store()
        .mock_execution_layer()
        .build();
    let chain = &harness.chain;
    let mock = &harness.mock_execution_layer.as_ref().unwrap().server;
    let status = |status, latest_valid_hash| PayloadStatusV1 {
        status,
        latest_valid_hash,
        validation_error: None,
        inclusion_list_satisfied: None,
    };
    let syncing = status(PayloadStatusV1Status::Syncing, None);
    let verdict = |root| {
        chain
            .canonical_head
            .fork_choice_read_lock()
            .get_block_execution_status_assuming_full(&root)
            .unwrap()
            .unwrap()
    };
    let mut state = harness.get_current_state();
    let mut slot = Slot::new(1);
    for valid_first in [false, true] {
        let (parent, parent_state) = harness.make_pq_block(state, slot, &[]).await;
        let parent_root = parent.0.canonical_root();
        let parent_envelope = Arc::new(harness.make_pq_envelope(&parent.0, &parent_state));
        let parent_hash = parent_envelope.message.payload.block_hash;
        mock.set_payload_statuses(parent_hash, syncing.clone());
        harness
            .process_block(slot, parent_root, parent)
            .await
            .unwrap();
        let verified_parent = chain
            .verify_pq_envelope_for_rpc(parent_envelope)
            .await
            .unwrap();
        chain
            .process_verified_pq_envelope(verified_parent)
            .await
            .unwrap();
        assert!(verdict(parent_root).is_optimistic());

        slot += 1;
        let (child, child_state) = harness
            .make_pq_block_with_bid(
                parent_state,
                slot,
                &[],
                Some(parent_hash),
                Default::default(),
            )
            .await;
        let child_root = child.0.canonical_root();
        let child_envelope = Arc::new(harness.make_pq_envelope(&child.0, &child_state));
        let child_hash = child_envelope.message.payload.block_hash;
        // Keep FCU from promoting the branch independently of the duplicate envelope path.
        mock.set_fcu_payload_status(child_hash, syncing.clone());
        harness
            .process_block(slot, child_root, child)
            .await
            .unwrap();
        let (first, second) = tokio::join!(
            chain.verify_pq_envelope_for_rpc(child_envelope.clone()),
            chain.verify_pq_envelope_for_rpc(child_envelope.clone()),
        );
        let valid = status(PayloadStatusV1Status::Valid, Some(child_hash));
        let (first_status, second_status) = if valid_first {
            (valid, syncing.clone())
        } else {
            (syncing.clone(), valid)
        };
        mock.set_new_payload_status(child_hash, first_status);
        chain
            .process_verified_pq_envelope(first.unwrap())
            .await
            .unwrap();
        assert_eq!(verdict(child_root).is_valid(), valid_first);
        assert_eq!(verdict(child_root).is_optimistic(), !valid_first);
        mock.set_new_payload_status(child_hash, second_status);
        chain
            .process_verified_pq_envelope(second.unwrap())
            .await
            .unwrap();
        assert!(verdict(child_root).is_valid());
        assert!(verdict(parent_root).is_valid());
        assert_eq!(
            chain
                .get_rpc_payload_envelope(&child_root)
                .unwrap()
                .unwrap(),
            SignedExecutionPayloadEnvelope::Pq(Arc::unwrap_or_clone(child_envelope))
        );
        state = child_state;
        slot += 1;
    }
}

#[tokio::test]
async fn pq_reference_chain_finalizes_and_rejects_bad_authentication() {
    let spec = ForkName::Pq.make_genesis_spec(E::default_spec());
    let validator_count = E::slots_per_epoch() as usize;
    let harness = BeaconChainHarness::<EphemeralHarnessType<E>>::builder(E::default())
        .spec(spec.into())
        .pq_aggregate_transport(types::PqAggregateTransport::AnnouncePull)
        .deterministic_keypairs(validator_count)
        .fresh_ephemeral_store()
        .mock_execution_layer()
        .build();

    let validators = (0..validator_count).collect::<Vec<_>>();
    let mut state = harness.get_current_state();
    assert!(matches!(
        harness.chain.check_genesis_execution_payload_is_correct().await.unwrap(),
        beacon_chain::bellatrix_readiness::GenesisExecutionPayloadStatus::Correct(hash)
            if hash == *state.latest_block_hash().unwrap()
    ));
    assert_mock_engine_pq_requests(&harness, &state).await;
    // Optional, explicit export for an independent pinned consensus-specs replay.
    let replay_dir = std::env::var_os("PQ_CHAIN_REPLAY_DIR").map(std::path::PathBuf::from);
    if let Some(dir) = &replay_dir {
        std::fs::create_dir_all(dir).unwrap();
        std::fs::write(dir.join("genesis.ssz"), state.as_ssz_bytes()).unwrap();
    }
    let end = E::slots_per_epoch() * 5;
    for slot in (1..=end).map(Slot::new) {
        let (root, next_state) = harness
            .add_attested_block_at_slot(slot, state, &validators)
            .await
            .unwrap();
        assert_eq!(harness.head_block_root(), Hash256::from(root));
        if let Some(dir) = &replay_dir {
            let Some(store::DatabaseBlock::Full(block)) = harness
                .chain
                .store
                .try_get_full_block(&Hash256::from(root))
                .unwrap()
            else {
                panic!("replay export requires a full block");
            };
            std::fs::write(dir.join(format!("block_{slot}.ssz")), block.as_ssz_bytes()).unwrap();
            std::fs::write(
                dir.join(format!("state_{slot}.ssz")),
                next_state.as_ssz_bytes(),
            )
            .unwrap();
        }
        state = next_state;
        if slot == Slot::new(1) {
            check_pq_gossip(&harness, &state, slot);
        }
    }
    assert_eq!(state.finalized_checkpoint().epoch, Epoch::new(3));
    // All 40 blocks independently replayed with real XMSS using consensus-specs
    // 66f143ec87da07452e3059b0954584014043125e; see replay-node.py.
    assert_eq!(
        state.canonical_root().unwrap(),
        "0xa205283b0e1090556c959d7001433d1d9bfd24405d6025074b2e78640feebecd"
            .parse::<Hash256>()
            .unwrap(),
    );
    assert_eq!(
        harness.get_current_state().finalized_checkpoint(),
        state.finalized_checkpoint(),
    );

    let slot = Slot::new(end + 1);
    let ((signed, _), _) = harness
        .make_pq_block(state.clone(), slot, &validators)
        .await;
    complete_state_advance(&mut state, None, slot, None, &harness.spec).unwrap();
    state.build_caches(&harness.spec).unwrap();
    let SignedBeaconBlock::Pq(block) = &*signed else {
        panic!("expected a PQ block");
    };
    let leaf = slot_leaf_index(slot, LEAF_OFFSET_BEACON_PROPOSER).unwrap();
    let apply = |signed: &SignedBeaconBlock<E>| {
        per_block_processing(
            &mut state.clone(),
            signed,
            BlockSignatureStrategy::VerifyIndividual,
            VerifyBlockRoot::True,
            &mut ConsensusContext::new(slot),
            &harness.spec,
        )
    };

    assert_eq!(apply(&signed), Ok(()));
    let wrong_leaf =
        harness.sign_pq_block(BeaconBlock::Pq(block.message.clone()), &state, leaf + 1);
    assert_eq!(
        apply(&wrong_leaf),
        Err(BlockProcessingError::HeaderInvalid {
            reason: HeaderInvalid::ProposalSignatureInvalid
        }),
    );

    let mut bad_proof = block.message.clone();
    bad_proof.body.proof[10] ^= 1;
    let bad_proof = harness.sign_pq_block(BeaconBlock::Pq(bad_proof), &state, leaf);
    assert_eq!(
        apply(&bad_proof),
        Err(BlockProcessingError::InvalidAttestationProof),
    );

    let mut bad_vrf = block.message.clone();
    bad_vrf.body.randao_reveal[0] = Hash256::repeat_byte(0xde);
    let bad_vrf = harness.sign_pq_block(BeaconBlock::Pq(bad_vrf), &state, leaf);
    assert_eq!(
        apply(&bad_vrf),
        Err(BlockProcessingError::RandaoSignatureInvalid),
    );

    let attestation = block.message.body.attestations[0].clone();
    let mut early = attestation.clone();
    early.data.slot += 1;
    let mut context = ConsensusContext::new(slot);
    let result = verify_attestation_for_block_inclusion(
        &state,
        AttestationRef::Pq(&early),
        &mut context,
        VerifySignatures::False,
        &harness.spec,
    );
    let reason: BlockProcessingError = result
        .err()
        .expect("early attestation rejected")
        .into_with_index(0);
    assert!(matches!(
        reason,
        BlockProcessingError::AttestationInvalid {
            reason: AttestationInvalid::IncludedTooEarly { delay: 2, .. },
            ..
        }
    ));

    let flags = |delay| {
        get_attestation_participation_flag_indices(
            &state,
            &attestation.data,
            Some(state.latest_block_header().slot),
            delay,
            &harness.spec,
        )
        .unwrap()
    };
    assert!(flags(2).contains(&TIMELY_HEAD_FLAG_INDEX));
    assert!(!flags(3).contains(&TIMELY_HEAD_FLAG_INDEX));
}

fn check_pq_gossip(
    harness: &BeaconChainHarness<EphemeralHarnessType<E>>,
    state: &BeaconState<E>,
    slot: Slot,
) {
    use beacon_chain::attestation_verification::Error;
    use pq_prover::{ProverBackend, ReferenceBackend};
    use state_processing::pq::{self, LEAF_OFFSET_AGGREGATE_AND_PROOF};
    use tree_hash::TreeHash;

    let chain = &harness.chain;
    let committee = state.get_beacon_committee(slot, 0).unwrap();
    let index = *committee.committee.first().unwrap();
    let Attestation::Pq(mut attestation) = chain.produce_unaggregated_attestation(slot, 0).unwrap()
    else {
        panic!("expected PQ attestation");
    };
    attestation.aggregation_bits.set(0, true).unwrap();
    let statement =
        pq::attestation_statement(state, &attestation.data, &[index as u64], &harness.spec)
            .unwrap();
    let message = Hash256::from(statement.message);
    let mut single = SingleAttestationPq {
        committee_index: 0,
        attester_index: index as u64,
        data: attestation.data.clone(),
        signature: harness.sign_pq_test_message(index, statement.leaf_index + 1, message),
    };
    assert!(matches!(
        chain.verify_unaggregated_attestation_for_gossip(
            &SingleAttestation::Pq(single.clone()),
            None,
        ),
        Err(Error::InvalidSignature)
    ));
    single.signature = harness.sign_pq_test_message(index, statement.leaf_index, message);
    let single_message = SingleAttestation::Pq(single.clone());
    let verified = chain
        .verify_unaggregated_attestation_for_gossip(&single_message, None)
        .unwrap();
    let subnet = verified.subnet_id();
    assert!(u64::from(subnet) < harness.spec.attestation_subnet_count_pq);
    assert!(matches!(
        chain.verify_unaggregated_attestation_for_gossip(&single_message, None),
        Err(Error::PriorAttestationKnown { .. })
    ));

    let proof = ReferenceBackend
        .prove(&[statement], &[vec![single.signature]])
        .unwrap();
    let aggregate = AggregateAndProofPq {
        aggregator_index: index as u64,
        aggregate: attestation,
        proof: proof.into_bytes().try_into().unwrap(),
    };
    let proposer_domain = harness.spec.get_domain(
        state.current_epoch(),
        Domain::AggregateAndProof,
        &state.fork(),
        state.genesis_validators_root(),
    );
    let leaf = pq::slot_leaf_index(slot, LEAF_OFFSET_AGGREGATE_AND_PROOF).unwrap();
    // [Modified in EIP-8529] The aggregator signs the header, which commits to the chunks of the
    // proof.
    let sign = |message: AggregateAndProofPq<E>, validator: usize, leaf: u64| {
        let root = AggregateHeader::from_aggregate_and_proof(&message)
            .tree_hash_root()
            .signing_root(proposer_domain);
        SignedAggregateAndProof::Pq(SignedAggregateAndProofPq {
            message,
            signature: harness.sign_pq_test_message(validator, leaf, root),
        })
    };
    let signed_header = |aggregate: &SignedAggregateAndProof<E>| {
        let SignedAggregateAndProof::Pq(aggregate) = aggregate else {
            panic!("expected PQ aggregate");
        };
        SignedAggregateHeader::from_signed_aggregate_and_proof(aggregate)
    };
    // What can be told from the header is told from it alone, before any of the proof is known.
    let mut bad_committee = aggregate.clone();
    bad_committee.aggregate.committee_bits.set(1, true).unwrap();
    let bad_committee = sign(bad_committee, index, leaf);
    assert!(matches!(
        chain.verify_aggregate_header_for_gossip(&signed_header(&bad_committee)),
        Err(Error::NotExactlyOneCommitteeBitSet(2))
    ));
    assert!(matches!(
        chain.verify_aggregated_attestation_for_gossip(&bad_committee),
        Err(Error::NotExactlyOneCommitteeBitSet(2))
    ));
    let outsider = (0..state.validators().len())
        .find(|candidate| !committee.committee.contains(candidate))
        .unwrap();
    let mut bad_aggregator = aggregate.clone();
    bad_aggregator.aggregator_index = outsider as u64;
    let bad_aggregator = sign(bad_aggregator, outsider, leaf);
    assert!(matches!(
        chain.verify_aggregate_header_for_gossip(&signed_header(&bad_aggregator)),
        Err(Error::AggregatorNotInCommittee { .. })
    ));
    assert!(matches!(
        chain.verify_aggregated_attestation_for_gossip(&bad_aggregator),
        Err(Error::AggregatorNotInCommittee { .. })
    ));
    let bad_leaf = sign(aggregate.clone(), index, leaf + 1);
    assert!(matches!(
        chain.verify_aggregate_header_for_gossip(&signed_header(&bad_leaf)),
        Err(Error::InvalidSignature)
    ));
    assert!(matches!(
        chain.verify_aggregated_attestation_for_gossip(&bad_leaf),
        Err(Error::InvalidSignature)
    ));
    let mut wrong_target = aggregate.clone();
    wrong_target.aggregate.data.target.epoch += 1;
    assert!(matches!(
        chain.verify_aggregate_header_for_gossip(&signed_header(&sign(wrong_target, index, leaf))),
        Err(Error::InvalidTargetEpoch { .. })
    ));
    let mut no_attesters = aggregate.clone();
    no_attesters
        .aggregate
        .aggregation_bits
        .set(0, false)
        .unwrap();
    assert!(matches!(
        chain.verify_aggregate_header_for_gossip(&signed_header(&sign(no_attesters, index, leaf))),
        Err(Error::EmptyAggregationBitfield)
    ));
    let mut wrong_bits = aggregate.clone();
    wrong_bits.aggregate.aggregation_bits =
        ssz::ProgressiveBitList::with_capacity(committee.committee.len() + 1);
    wrong_bits.aggregate.aggregation_bits.set(0, true).unwrap();
    assert!(matches!(
        chain.verify_aggregate_header_for_gossip(&signed_header(&sign(wrong_bits, index, leaf))),
        Err(Error::Invalid(_))
    ));
    // The signature is over the header: one over the `AggregateAndProof`, as before EIP-8529,
    // is invalid.
    let aggregate_and_proof_root = aggregate.tree_hash_root().signing_root(proposer_domain);
    let signed_aggregate_and_proof = SignedAggregateAndProof::Pq(SignedAggregateAndProofPq {
        message: aggregate.clone(),
        signature: harness.sign_pq_test_message(index, leaf, aggregate_and_proof_root),
    });
    assert!(matches!(
        chain.verify_aggregate_header_for_gossip(&signed_header(&signed_aggregate_and_proof)),
        Err(Error::InvalidSignature)
    ));
    assert!(matches!(
        chain.verify_aggregated_attestation_for_gossip(&signed_aggregate_and_proof),
        Err(Error::InvalidSignature)
    ));

    // A proof that is invalid, or not the one the header commits to, is only found once it is
    // complete: the header itself is valid.
    let mut bad_proof = aggregate.clone();
    bad_proof.proof[0] ^= 1;
    let bad_proof = sign(bad_proof, index, leaf);
    assert!(
        chain
            .verify_aggregate_header_for_gossip(&signed_header(&bad_proof))
            .is_ok()
    );
    assert!(matches!(
        chain.verify_aggregated_attestation_for_gossip(&bad_proof),
        Err(Error::InvalidSignature)
    ));
    let mut other_proof = aggregate.clone();
    other_proof.proof[0] ^= 1;
    let other_proof = SignedAggregateAndProof::Pq(
        signed_header(&sign(aggregate.clone(), index, leaf))
            .into_signed_aggregate_and_proof(other_proof.proof),
    );
    assert!(matches!(
        chain.verify_aggregated_attestation_for_gossip(&other_proof),
        Err(Error::InvalidSignature)
    ));

    // Before a node holds a header, all it checks of an aggregate is that its aggregator is one
    // of the slot.
    assert_eq!(
        chain.is_pq_aggregator_at_slot(slot, index as u64),
        Some(true)
    );
    let non_aggregator = (0..state.validators().len() as u64)
        .find(|candidate| !pq::is_aggregator_at_slot(state, slot, *candidate).unwrap())
        .unwrap();
    assert_eq!(
        chain.is_pq_aggregator_at_slot(slot, non_aggregator),
        Some(false)
    );
    // The head state doesn't know the aggregators beyond its lookahead.
    let beyond_lookahead = slot + E::slots_per_epoch() * 3;
    assert_eq!(
        chain.is_pq_aggregator_at_slot(beyond_lookahead, index as u64),
        None
    );

    let aggregate = sign(aggregate, index, leaf);
    assert!(
        chain
            .verify_aggregate_header_for_gossip(&signed_header(&aggregate))
            .is_ok()
    );
    // Verifying the header observed nothing, so the aggregate is new.
    let verified = chain
        .verify_aggregated_attestation_for_gossip(&aggregate)
        .unwrap();
    chain.add_to_block_inclusion_pool(verified).unwrap();
    assert_eq!(chain.op_pool.pq_attestation_candidates(slot).len(), 1);
}

async fn assert_mock_engine_pq_requests(
    harness: &BeaconChainHarness<EphemeralHarnessType<E>>,
    state: &BeaconState<E>,
) {
    let mock = &harness.mock_execution_layer.as_ref().unwrap().server;
    let parent_hash = *state.latest_block_hash().unwrap();
    let parent_root = harness.head_block_root();
    let deposit = DepositRequest {
        pubkey: encode_deposit_pubkey(state.get_validator(0).unwrap().pubkey).unwrap(),
        withdrawal_credentials: Hash256::repeat_byte(0x02),
        amount: harness.spec.effective_balance_increment,
        signature: bls::SignatureBytes::empty(),
        index: 0,
    };
    {
        let mut generator = mock.execution_block_generator();
        generator.set_generate_blobs(false);
        generator.set_next_execution_requests(ExecutionRequests::Pq(ExecutionRequestsPq {
            deposits: ProgressiveVariableList::new(vec![deposit.clone()]).unwrap(),
            ..Default::default()
        }));
    }
    let timestamp = state.genesis_time() + harness.spec.get_slot_duration().as_secs();
    let attributes = PayloadAttributes::new(
        timestamp,
        *state.get_randao_mix(state.current_epoch()).unwrap(),
        Address::ZERO,
        Some(vec![]),
        Some(parent_root),
        Some(1),
        Some(30_000_000),
        None,
    );
    let layer = harness.chain.execution_layer.as_ref().unwrap();
    let proposal = layer
        .get_payload_gloas(PayloadParameters {
            parent_hash,
            parent_gas_limit: None,
            proposer_gas_limit: None,
            payload_attributes: &attributes,
            forkchoice_update_params: &ForkchoiceUpdateParameters {
                head_root: parent_root,
                head_hash: Some(parent_hash),
                justified_hash: Some(parent_hash),
                finalized_hash: Some(parent_hash),
            },
            current_fork: ForkName::Pq,
        })
        .await
        .expect("PQ uses the Gloas Engine API methods");
    assert_eq!(&*proposal.execution_requests.deposits, &[deposit]);
    assert_eq!(
        mock.take_previous_request().unwrap()["method"],
        "engine_getPayloadV6"
    );
    let result = layer
        .notify_new_payload(NewPayloadRequest::Gloas(NewPayloadRequestGloas {
            native_inclusion_list_materials: None,
            native_inclusion_list_transactions: None,
            execution_payload: &proposal.payload,
            versioned_hashes: Vec::new(),
            parent_beacon_block_root: parent_root,
            execution_requests: types::ExecutionRequestsRef::Pq(
                &(&proposal.execution_requests).into(),
            ),
        }))
        .await
        .unwrap();
    assert_eq!(result, execution_layer::PayloadStatus::Valid);
    assert_eq!(
        mock.take_previous_request().unwrap()["method"],
        "engine_newPayloadV5"
    );
}

/// Exercise the predecessor through real production, BLS admission and persistent native reads.
/// This does not reuse the legacy harness's five-list envelope projection or change PQ vectors.
#[tokio::test]
async fn eip8483_native_full_parents_keep_bls_authentication_and_registration_schema() {
    use beacon_chain::ProduceBlockVerification;
    use beacon_chain::graffiti_calculator::GraffitiSettings;
    use tree_hash::TreeHash;

    let spec = Arc::new(ForkName::Eip8483.make_genesis_spec(E::default_spec()));
    let harness = BeaconChainHarness::<EphemeralHarnessType<E>>::builder(E::default())
        .spec(spec.clone())
        .deterministic_keypairs(E::slots_per_epoch() as usize)
        .with_genesis_state_builder(|builder| {
            builder.set_withdrawal_credentials_fn(Box::new(|_, _, spec| {
                let mut credentials = [0; 32];
                credentials[0] = spec.compounding_withdrawal_prefix_byte;
                credentials[12..].fill(51);
                Hash256::from(credentials)
            }))
        })
        .genesis_builders(vec![0], 64_000_000_000)
        .fresh_ephemeral_store()
        .mock_execution_layer()
        .mock_execution_layer_all_payloads_valid()
        .build();
    harness
        .mock_execution_layer
        .as_ref()
        .unwrap()
        .server
        .execution_block_generator()
        .set_generate_blobs(false);
    for number in 1..=3 {
        let slot = Slot::new(number);
        harness.set_current_slot(slot);
        let mut state = harness.get_current_state();
        complete_state_advance(&mut state, None, slot, None, &spec).unwrap();
        state.build_caches(&spec).unwrap();
        let proposer = state.get_beacon_proposer_index(slot, &spec).unwrap();
        let randao = harness.sign_randao_reveal(&state, proposer, slot);
        let mut requests = ExecutionRequestsEip8483::<E>::default();
        requests
            .builder_pq_registrations
            .push(BuilderPqRegistrationRequest {
                source_address: state.get_builder(0).unwrap().execution_address,
                builder_pubkey: harness.validator_keypairs[0].pk.compress(),
                pq_data: [number as u8; 32].into(),
            })
            .unwrap();
        let mut validator_data = [number as u8 + 10; 64];
        validator_data[32..].fill(number as u8 + 20);
        requests
            .validator_pq_registrations
            .push(ValidatorPqRegistrationRequest {
                source_address: Address::repeat_byte(51),
                validator_pubkey: harness.validator_keypairs[0].pk.compress(),
                pq_data: validator_data.into(),
            })
            .unwrap();
        // Invalid ownership requests still travel under the exact commitment, but
        // must not alter either registry when the subsequent FULL parent is applied.
        requests
            .validator_pq_registrations
            .push(ValidatorPqRegistrationRequest {
                source_address: Address::repeat_byte(52),
                validator_pubkey: harness.validator_keypairs[1].pk.compress(),
                pq_data: [250; 64].into(),
            })
            .unwrap();
        requests
            .builder_pq_registrations
            .push(BuilderPqRegistrationRequest {
                source_address: Address::repeat_byte(53),
                builder_pubkey: harness.validator_keypairs[0].pk.compress(),
                pq_data: [251; 32].into(),
            })
            .unwrap();
        harness
            .mock_execution_layer
            .as_ref()
            .unwrap()
            .server
            .execution_block_generator()
            .set_next_execution_requests(ExecutionRequests::Eip8483(requests));
        let (block, post_state, _, _, _, _) =
            Box::pin(harness.chain.produce_block_with_verification_gloas(
                randao,
                slot,
                GraffitiSettings::Unspecified,
                ProduceBlockVerification::VerifyRandao,
                eth2::types::BuilderConfig::empty(),
            ))
            .await
            .unwrap();
        assert!(matches!(block, BeaconBlock::Eip8483(_)));
        let block = Arc::new(
            block
                .sign(
                    &harness.validator_keypairs[proposer].sk,
                    &post_state.fork(),
                    post_state.genesis_validators_root(),
                    &spec,
                )
                .unwrap(),
        );
        let root = block.canonical_root();
        let ExecutionPayloadEnvelope::Eip8483(message) = harness
            .chain
            .pending_payload_envelopes
            .read()
            .get_native_by_block_root(root)
            .unwrap()
        else {
            panic!("native predecessor envelope missing")
        };
        let committed_root = block
            .message()
            .body()
            .signed_execution_payload_bid()
            .unwrap()
            .message()
            .execution_requests_root();
        assert_eq!(committed_root, message.execution_requests.tree_hash_root());
        assert_ne!(
            committed_root,
            message
                .execution_requests
                .common_requests()
                .tree_hash_root()
        );
        let domain = spec.get_domain(
            post_state.current_epoch(),
            Domain::BeaconBuilder,
            &post_state.fork(),
            post_state.genesis_validators_root(),
        );
        let signature = harness.validator_keypairs[proposer]
            .sk
            .sign(message.signing_root(domain));
        let envelope = SignedExecutionPayloadEnvelopeEip8483 { message, signature };
        harness
            .process_block(slot, root, (block, None))
            .await
            .unwrap();
        let verified = harness
            .chain
            .verify_eip8483_envelope_for_rpc(Arc::new(envelope.clone()))
            .await
            .unwrap();
        assert!(
            matches!(harness.chain.process_verified_eip8483_envelope(verified).await.unwrap(),
            AvailabilityProcessingStatus::Imported(imported_slot, imported_root) if imported_slot == slot && imported_root == root)
        );
        harness.chain.recompute_head_at_current_slot().await;
        assert_eq!(
            harness
                .chain
                .get_rpc_payload_envelope(&root)
                .unwrap()
                .unwrap(),
            SignedExecutionPayloadEnvelope::Eip8483(envelope)
        );
        let native = harness
            .chain
            .store
            .get_eip8483_payload_envelope_summary(&root)
            .unwrap()
            .unwrap();
        assert_eq!(native.execution_requests.tree_hash_root(), committed_root);
        let current = harness.get_current_state();
        assert_eq!(current.fork_name_unchecked(), ForkName::Eip8483);
        let predecessor = current.as_eip8483().unwrap();
        if number == 1 {
            assert!(predecessor.validator_pq_registrations.is_empty());
            assert!(predecessor.builder_pq_registrations.is_empty());
        } else {
            assert_eq!(predecessor.validator_pq_registrations.len(), 1);
            assert_eq!(predecessor.builder_pq_registrations.len(), 1);
            let validator = predecessor.validator_pq_registrations.get(0).unwrap();
            assert_eq!(validator.validator_index, 0);
            let mut expected = [number as u8 + 9; 64];
            expected[32..].fill(number as u8 + 19);
            assert_eq!(validator.pq_data.as_slice(), expected);
            let builder = predecessor.builder_pq_registrations.get(0).unwrap();
            assert_eq!(
                builder.builder_pubkey,
                harness.validator_keypairs[0].pk.compress()
            );
            assert_eq!(builder.pq_data.as_slice(), [number as u8 - 1; 32]);
        }

        assert_eq!(
            current
                .get_bls_validator_pubkey_bytes(proposer)
                .unwrap()
                .serialize()
                .len(),
            48
        );
    }
}

#[path = "pq_historical_backfill.rs"]
mod historical_backfill;
