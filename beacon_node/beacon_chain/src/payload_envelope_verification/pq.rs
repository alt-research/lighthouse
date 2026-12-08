use super::{
    AvailabilityPendingExecutedEnvelope, EnvelopeError, EnvelopeSource,
    load_snapshot_from_state_root,
};
use crate::{
    AvailabilityProcessingStatus, BeaconChain, BeaconChainError, BeaconChainTypes, BlockError,
    PayloadVerificationOutcome, metrics,
};
use eth2::types::{EventKind, SseExecutionPayloadGossip};
use execution_layer::{NewPayloadRequest, NewPayloadRequestGloas};
use slot_clock::SlotClock;
use ssz::Encode;
use state_processing::{
    envelope_processing::verify_pq_execution_payload_envelope,
    per_block_processing::deneb::kzg_commitment_to_versioned_hash,
};
use std::sync::Arc;
use store::DatabaseBlock;
use types::{
    EthSpec, ExecutionRequestsRef, ForkName, SignedBeaconBlock, SignedExecutionPayloadBid,
    SignedExecutionPayloadEnvelopePq,
};

pub struct VerifiedPqEnvelope<T: BeaconChainTypes> {
    envelope: Arc<SignedExecutionPayloadEnvelopePq<T::EthSpec>>,
    bid: Arc<SignedExecutionPayloadBid<T::EthSpec>>,
    pub block: Arc<SignedBeaconBlock<T::EthSpec>>,
}

impl<T: BeaconChainTypes> VerifiedPqEnvelope<T> {
    pub fn blob_commitment_count(&self) -> usize {
        self.bid.message().blob_kzg_commitments().len()
    }
}

impl<T: BeaconChainTypes> BeaconChain<T> {
    pub async fn verify_pq_envelope_for_gossip(
        self: &Arc<Self>,
        envelope: Arc<SignedExecutionPayloadEnvelopePq<T::EthSpec>>,
    ) -> Result<VerifiedPqEnvelope<T>, EnvelopeError> {
        self.verify_pq_envelope(envelope, EnvelopeSource::Gossip, true)
            .await
    }

    pub async fn verify_pq_envelope_for_rpc(
        self: &Arc<Self>,
        envelope: Arc<SignedExecutionPayloadEnvelopePq<T::EthSpec>>,
    ) -> Result<VerifiedPqEnvelope<T>, EnvelopeError> {
        self.verify_pq_envelope(envelope, EnvelopeSource::Rpc, true)
            .await
    }

    /// Initialize the abstract payload store used by consensus reference gossip cases.
    /// Some reference setup payloads intentionally have a zero execution block hash.
    /// This entry point is absent from production builds and cannot validate gossip.
    #[cfg(feature = "ef_tests")]
    pub async fn testing_verify_pq_reference_setup_envelope(
        self: &Arc<Self>,
        envelope: Arc<SignedExecutionPayloadEnvelopePq<T::EthSpec>>,
    ) -> Result<VerifiedPqEnvelope<T>, EnvelopeError> {
        if self.config.pq_prover != Some(crate::chain_config::PqProverConfig::Reference) {
            return Err(EnvelopeError::InternalError(
                "reference setup requires reference prover".into(),
            ));
        }
        self.verify_pq_envelope(envelope, EnvelopeSource::Rpc, false)
            .await
    }

    async fn verify_pq_envelope(
        self: &Arc<Self>,
        envelope: Arc<SignedExecutionPayloadEnvelopePq<T::EthSpec>>,
        source: EnvelopeSource,
        verify_payload_hash: bool,
    ) -> Result<VerifiedPqEnvelope<T>, EnvelopeError> {
        let chain = Arc::clone(self);
        let observed = self.slot_clock.now_duration();
        self.task_executor.spawn_blocking_handle(move || {
            let message = &envelope.message;
            let block_root = message.beacon_block_root;
            let slot = message.payload.slot_number;
            if chain.canonical_head.block_failed_consensus(&block_root) {
                return Err(EnvelopeError::BlockFailedConsensus { block_root });
            }
            let finalized = chain.canonical_head.fork_choice_read_lock().finalized_checkpoint().epoch.start_slot(T::EthSpec::slots_per_epoch());
            if source == EnvelopeSource::Gossip && slot < finalized {
                return Err(EnvelopeError::PriorToFinalization { payload_slot: slot, latest_finalized_slot: finalized });
            }
            let proto_block = chain.canonical_head.fork_choice_read_lock().get_block(&block_root)
                .ok_or(EnvelopeError::BlockRootUnknown { block_root })?;
            if (source == EnvelopeSource::Rpc && proto_block.payload_received)
                || (source == EnvelopeSource::Gossip && chain.observed_payload_envelopes
                    .envelope_has_been_observed(proto_block.slot, block_root, message.builder_index)) {
                return Err(EnvelopeError::EnvelopeAlreadySeen { block_root, builder_index: message.builder_index });
            }
            let Some(DatabaseBlock::Full(SignedBeaconBlock::Pq(block))) = chain.store.try_get_full_block(&block_root)? else {
                return Err(EnvelopeError::from(BeaconChainError::MissingBeaconBlock(block_root)));
            };
            if chain.spec.fork_name_at_slot::<T::EthSpec>(slot) != ForkName::Pq || slot != block.message.slot {
                return Err(EnvelopeError::SlotMismatch { block: block.message.slot, envelope: slot });
            }
            if source == EnvelopeSource::Gossip {
                let bid = &block.message.body.signed_execution_payload_bid.message;
                super::gossip_verified_envelope::verify_payload_transaction_count(
                    message.payload.transactions.len(),
                    bid.gas_limit,
                    chain.pq_parent_payload_gas_limit(block_root)?,
                )?;
            }
            let snapshot = load_snapshot_from_state_root::<T>(block_root, block.message.state_root, &chain.store)?;
            state_processing::per_block_processing::verify_pq_execution_request_list_lengths(&message.execution_requests)
                .map_err(|error| EnvelopeError::InvalidPqExecutionRequests(format!("{error:?}")))?;
            let _signature_timer = metrics::start_timer(&metrics::PQ_XMSS_VERIFY_SECONDS);
            verify_pq_execution_payload_envelope(&snapshot.pre_state, &envelope, snapshot.state_root, &chain.spec)?;
            drop(_signature_timer);
            let bid = Arc::new(SignedExecutionPayloadBid::Pq(block.message.body.signed_execution_payload_bid.clone()));
            let request = payload_request::<T::EthSpec>(&envelope, &bid);
            if verify_payload_hash && (chain.config.verify_envelope_payload_hash_on_cl || chain.execution_layer.is_none()) {
                // Gossip requires the block hash, not full transaction decoding. The
                // EL (or no-EL optimistic import below) retains execution checks.
                let result = if source == EnvelopeSource::Gossip {
                    request.verify_payload_block_hash()
                } else {
                    request.perform_optimistic_sync_verifications(ForkName::Pq)
                };
                result.map_err(|error| EnvelopeError::InvalidPayloadHash(format!("{error:?}")))?;
            }
            // The shared pending/storage path retains the exact PQ authentication
            // separately from the common payload header and body.
            if envelope.ssz_bytes_len() > chain.config.max_network_size {
                return Err(EnvelopeError::OperationListTooLong {
                    kind: "pq_envelope_bytes",
                    length: envelope.ssz_bytes_len(),
                    max: chain.config.max_network_size,
                });
            }
            if source == EnvelopeSource::Gossip && !chain.observed_payload_envelopes
                .observe_envelope_identity(slot, block_root, message.builder_index) {
                return Err(EnvelopeError::EnvelopeAlreadySeen { block_root, builder_index: message.builder_index });
            }
            if source == EnvelopeSource::Gossip {
                chain.observed_execution_payloads.insert(message.payload.block_hash, message.payload.gas_limit);
            }
            if source == EnvelopeSource::Gossip && let Some(timestamp) = observed {
                chain.envelope_times_cache.write().set_time_observed(block_root, slot, timestamp, None);
            }
            if source == EnvelopeSource::Gossip && let Some(timestamp) = chain.slot_clock.now_duration() {
                chain.envelope_times_cache.write().set_time_consensus_verified(block_root, slot, timestamp);
            }
            // Notify only after all gossip checks pass, before execution/import. The shared
            // observation cache is pruned at finalization and suppresses concurrent/retried
            // notifications without preventing an otherwise valid import retry.
            if source == EnvelopeSource::Gossip
                && let Some(event_handler) = chain.event_handler.as_ref()
                && event_handler.has_execution_payload_gossip_subscribers()
            {
                event_handler.register(EventKind::ExecutionPayloadGossip(SseExecutionPayloadGossip {
                    slot,
                    builder_index: message.builder_index,
                    block_hash: message.payload.block_hash,
                    block_root,
                }));
            }
            Ok(VerifiedPqEnvelope { envelope, bid, block: Arc::new(SignedBeaconBlock::Pq(block)) })
        }, "pq_verify_envelope")
            .ok_or(BeaconChainError::RuntimeShutdown)?
            .await.map_err(BeaconChainError::TokioJoin)?
    }

    /// Follow the beacon branch to the closest full ancestor, as specified by
    /// get_max_payload_gas_limit. A hash-only cache can contain payloads from a
    /// different branch, or collide at the synthetic zero-hash trusted anchor.
    pub(super) fn pq_parent_payload_gas_limit(
        &self,
        block_root: types::Hash256,
    ) -> Result<Option<u64>, EnvelopeError> {
        let fork_choice = self.canonical_head.fork_choice_read_lock();
        let mut block = fork_choice
            .get_block(&block_root)
            .ok_or(EnvelopeError::BlockRootUnknown { block_root })?;
        while let Some(parent) = block
            .parent_root
            .and_then(|root| fork_choice.get_block(&root))
        {
            if block.execution_payload_parent_hash.is_some()
                && block.execution_payload_parent_hash == parent.execution_payload_block_hash
            {
                if let Some(summary) = self.store.get_payload_envelope_summary(&parent.root)? {
                    return Ok(Some(summary.payload_header.gas_limit));
                }
                // The trusted anchor's body can be unavailable. Only a payload
                // known to belong to this full ancestor can supply a bound.
                return Ok(parent
                    .execution_payload_block_hash
                    .and_then(|hash| self.observed_execution_payloads.get_parent_gas_limit(hash)));
            }
            block = parent;
        }
        Ok(None)
    }

    pub async fn process_verified_pq_envelope(
        self: &Arc<Self>,
        verified: VerifiedPqEnvelope<T>,
    ) -> Result<AvailabilityProcessingStatus, BlockError> {
        let (envelope, bid) = self.execute_pq_envelope(verified).await?;
        self.check_envelope_availability_and_import(envelope, &bid)
            .await
    }

    pub(super) async fn execute_pq_envelope(
        self: &Arc<Self>,
        verified: VerifiedPqEnvelope<T>,
    ) -> Result<
        (
            AvailabilityPendingExecutedEnvelope<T::EthSpec>,
            Arc<SignedExecutionPayloadBid<T::EthSpec>>,
        ),
        EnvelopeError,
    > {
        let VerifiedPqEnvelope { envelope, bid, .. } = verified;
        let message = &envelope.message;
        let block_root = message.beacon_block_root;
        let slot = message.payload.slot_number;
        let request = payload_request::<T::EthSpec>(&envelope, &bid);
        if self.execution_layer.is_none() {
            request
                .perform_optimistic_sync_verifications(ForkName::Pq)
                .map_err(|error| EnvelopeError::InvalidPayloadHash(format!("{error:?}")))?;
        }
        let status = crate::execution_payload::notify_new_payload(
            self,
            slot,
            request,
            pq_measurement::cl_global().map(|_| {
                pq_measurement::cl::envelope_object(
                    slot.as_u64(),
                    message.builder_index,
                    format!("{block_root:#x}"),
                    format!("{:#x}", message.payload.block_hash.0),
                )
            }),
        )
        .await
        .map_err(EnvelopeError::from)?;
        if let Some(timestamp) = self.slot_clock.now_duration() {
            self.envelope_times_cache
                .write()
                .set_time_executed(block_root, slot, timestamp);
        }
        let (projected, auth) = Arc::unwrap_or_clone(envelope).into_projection();
        Ok((
            AvailabilityPendingExecutedEnvelope {
                envelope: Arc::new(projected),
                pq_auth: Some(Arc::new(auth)),
                eip8483_requests: None,
                current_auth: None,
                block_root,
                payload_verification_outcome: PayloadVerificationOutcome {
                    payload_verification_status: status,
                },
            },
            bid,
        ))
    }
}

fn payload_request<'a, E: EthSpec>(
    envelope: &'a SignedExecutionPayloadEnvelopePq<E>,
    bid: &'a SignedExecutionPayloadBid<E>,
) -> NewPayloadRequest<'a, E> {
    NewPayloadRequest::Gloas(NewPayloadRequestGloas {
        native_inclusion_list_materials: None,
        native_inclusion_list_transactions: None,
        execution_payload: &envelope.message.payload,
        versioned_hashes: bid
            .message()
            .blob_kzg_commitments()
            .iter()
            .map(kzg_commitment_to_versioned_hash)
            .collect(),
        parent_beacon_block_root: envelope.message.parent_beacon_block_root,
        execution_requests: ExecutionRequestsRef::Pq(&envelope.message.execution_requests),
    })
}
