//! Exact current-profile envelope admission; native requests and signatures remain intact.
use super::{
    AvailabilityPendingExecutedEnvelope, EnvelopeError, EnvelopeSource,
    load_snapshot_from_state_root,
};
use crate::{
    AvailabilityProcessingStatus, BeaconChain, BeaconChainError, BeaconChainTypes, BlockError,
    PayloadVerificationOutcome,
};
use eth2::types::{EventKind, SseExecutionPayloadGossip};
use execution_layer::{NewPayloadRequest, NewPayloadRequestGloas};
use slot_clock::SlotClock;
use ssz::Encode;
use state_processing::{
    envelope_processing::verify_current_execution_payload_envelope,
    per_block_processing::deneb::kzg_commitment_to_versioned_hash,
};
use std::sync::Arc;
use store::DatabaseBlock;
use types::{
    EthSpec, SignedBeaconBlock, SignedExecutionPayloadBid, SignedExecutionPayloadEnvelope,
};

pub struct VerifiedCurrentEnvelope<T: BeaconChainTypes> {
    envelope: Arc<SignedExecutionPayloadEnvelope<T::EthSpec>>,
    bid: Arc<SignedExecutionPayloadBid<T::EthSpec>>,
    pub block: Arc<SignedBeaconBlock<T::EthSpec>>,
}

impl<T: BeaconChainTypes> VerifiedCurrentEnvelope<T> {
    pub fn blob_commitment_count(&self) -> usize {
        self.bid.message().blob_kzg_commitments().len()
    }
}

impl<T: BeaconChainTypes> BeaconChain<T> {
    pub async fn verify_current_envelope_for_gossip(
        self: &Arc<Self>,
        envelope: Arc<SignedExecutionPayloadEnvelope<T::EthSpec>>,
    ) -> Result<VerifiedCurrentEnvelope<T>, EnvelopeError> {
        self.verify_current_envelope(envelope, EnvelopeSource::Gossip, true)
            .await
    }

    pub async fn verify_current_envelope_for_rpc(
        self: &Arc<Self>,
        envelope: Arc<SignedExecutionPayloadEnvelope<T::EthSpec>>,
    ) -> Result<VerifiedCurrentEnvelope<T>, EnvelopeError> {
        self.verify_current_envelope(envelope, EnvelopeSource::Rpc, true)
            .await
    }

    async fn verify_current_envelope(
        self: &Arc<Self>,
        envelope: Arc<SignedExecutionPayloadEnvelope<T::EthSpec>>,
        source: EnvelopeSource,
        verify_payload_hash: bool,
    ) -> Result<VerifiedCurrentEnvelope<T>, EnvelopeError> {
        let chain = Arc::clone(self);
        let observed = self.slot_clock.now_duration();
        self.task_executor
            .spawn_blocking_handle(
                move || {
                    let (projected, auth) = envelope
                        .as_ref()
                        .clone()
                        .into_current_projection()
                        .map_err(|_| {
                            EnvelopeError::InvalidEip8483ExecutionRequests(
                                "current profile required".into(),
                            )
                        })?;
                    let fork = auth.fork_name();
                    let message = &projected.message;
                    let block_root = message.beacon_block_root;
                    let slot = message.payload.slot_number;
                    if chain.canonical_head.block_failed_consensus(&block_root) {
                        return Err(EnvelopeError::BlockFailedConsensus { block_root });
                    }
                    let finalized = chain
                        .canonical_head
                        .fork_choice_read_lock()
                        .finalized_checkpoint()
                        .epoch
                        .start_slot(T::EthSpec::slots_per_epoch());
                    if source == EnvelopeSource::Gossip && slot < finalized {
                        return Err(EnvelopeError::PriorToFinalization {
                            payload_slot: slot,
                            latest_finalized_slot: finalized,
                        });
                    }
                    let proto_block = chain
                        .canonical_head
                        .fork_choice_read_lock()
                        .get_block(&block_root)
                        .ok_or(EnvelopeError::BlockRootUnknown { block_root })?;
                    if (source == EnvelopeSource::Rpc && proto_block.payload_received)
                        || (source == EnvelopeSource::Gossip
                            && chain.observed_payload_envelopes.envelope_has_been_observed(
                                proto_block.slot,
                                block_root,
                                message.builder_index,
                            ))
                    {
                        return Err(EnvelopeError::EnvelopeAlreadySeen {
                            block_root,
                            builder_index: message.builder_index,
                        });
                    }
                    let Some(DatabaseBlock::Full(block)) =
                        chain.store.try_get_full_block(&block_root)?
                    else {
                        return Err(EnvelopeError::from(BeaconChainError::MissingBeaconBlock(
                            block_root,
                        )));
                    };
                    if chain.spec.fork_name_at_slot::<T::EthSpec>(slot) != fork
                        || block.fork_name_unchecked() != fork
                        || slot != block.slot()
                    {
                        return Err(EnvelopeError::SlotMismatch {
                            block: block.slot(),
                            envelope: slot,
                        });
                    }
                    if source == EnvelopeSource::Gossip {
                        let bid = block
                            .message()
                            .body()
                            .signed_execution_payload_bid()?
                            .message();
                        super::gossip_verified_envelope::verify_payload_transaction_count(
                            message.payload.transactions.len(),
                            bid.gas_limit(),
                            chain.pq_parent_payload_gas_limit(block_root)?,
                        )?;
                    }
                    let snapshot = load_snapshot_from_state_root::<T>(
                        block_root,
                        block.state_root(),
                        &chain.store,
                    )?;

                    verify_current_execution_payload_envelope(
                        &snapshot.pre_state,
                        &envelope,
                        state_processing::VerifySignatures::True,
                        snapshot.state_root,
                        &chain.spec,
                    )?;
                    let bid = Arc::new(
                        block
                            .message()
                            .body()
                            .signed_execution_payload_bid()?
                            .clone_as_signed_execution_payload_bid(),
                    );
                    let request = payload_request::<T::EthSpec>(&envelope, &bid);
                    if verify_payload_hash
                        && (chain.config.verify_envelope_payload_hash_on_cl
                            || chain.execution_layer.is_none())
                    {
                        // Gossip requires the block hash, not full transaction decoding. The
                        // EL (or no-EL optimistic import below) retains execution checks.
                        let result = if source == EnvelopeSource::Gossip {
                            request.verify_payload_block_hash_with_profile(
                                chain.spec.consensus_profile,
                            )
                        } else {
                            request.perform_optimistic_sync_verifications_with_profile(
                                fork,
                                chain.spec.consensus_profile,
                            )
                        };
                        result.map_err(|error| {
                            EnvelopeError::InvalidPayloadHash(format!("{error:?}"))
                        })?;
                    }
                    // The shared pending/storage path retains the exact EIP-8483 requests
                    // separately from the common payload header and body.
                    if envelope.ssz_bytes_len() > chain.config.max_network_size {
                        return Err(EnvelopeError::OperationListTooLong {
                            kind: "current_envelope_bytes",
                            length: envelope.ssz_bytes_len(),
                            max: chain.config.max_network_size,
                        });
                    }
                    if source == EnvelopeSource::Gossip
                        && !chain.observed_payload_envelopes.observe_envelope_identity(
                            slot,
                            block_root,
                            message.builder_index,
                        )
                    {
                        return Err(EnvelopeError::EnvelopeAlreadySeen {
                            block_root,
                            builder_index: message.builder_index,
                        });
                    }
                    if source == EnvelopeSource::Gossip {
                        chain
                            .observed_execution_payloads
                            .insert(message.payload.block_hash, message.payload.gas_limit);
                    }
                    // PTC timeliness concerns the first valid arrival over any
                    // transport (current Gloas validator specification). RPC
                    // recovery still does not consume gossip deduplication or
                    // seed the gossip-only execution-payload observation map.
                    if let Some(timestamp) = observed {
                        chain
                            .envelope_times_cache
                            .write()
                            .set_time_observed(block_root, slot, timestamp, None);
                    }
                    if let Some(timestamp) = chain.slot_clock.now_duration() {
                        chain
                            .envelope_times_cache
                            .write()
                            .set_time_consensus_verified(block_root, slot, timestamp);
                    }
                    // Notify only after all gossip checks pass, before execution/import. The shared
                    // observation cache is pruned at finalization and suppresses concurrent/retried
                    // notifications without preventing an otherwise valid import retry.
                    if source == EnvelopeSource::Gossip
                        && let Some(event_handler) = chain.event_handler.as_ref()
                        && event_handler.has_execution_payload_gossip_subscribers()
                    {
                        event_handler.register(EventKind::ExecutionPayloadGossip(
                            SseExecutionPayloadGossip {
                                slot,
                                builder_index: message.builder_index,
                                block_hash: message.payload.block_hash,
                                block_root,
                            },
                        ));
                    }
                    Ok(VerifiedCurrentEnvelope {
                        envelope,
                        bid,
                        block: Arc::new(block),
                    })
                },
                "current_verify_envelope",
            )
            .ok_or(BeaconChainError::RuntimeShutdown)?
            .await
            .map_err(BeaconChainError::TokioJoin)?
    }

    pub async fn process_verified_current_envelope(
        self: &Arc<Self>,
        verified: VerifiedCurrentEnvelope<T>,
    ) -> Result<AvailabilityProcessingStatus, BlockError> {
        let (envelope, bid) = self.execute_current_envelope(verified).await?;
        self.check_envelope_availability_and_import(envelope, &bid)
            .await
    }

    pub(super) async fn execute_current_envelope(
        self: &Arc<Self>,
        verified: VerifiedCurrentEnvelope<T>,
    ) -> Result<
        (
            AvailabilityPendingExecutedEnvelope<T::EthSpec>,
            Arc<SignedExecutionPayloadBid<T::EthSpec>>,
        ),
        EnvelopeError,
    > {
        let VerifiedCurrentEnvelope { envelope, bid, .. } = verified;
        let (projected, auth) = envelope
            .as_ref()
            .clone()
            .into_current_projection()
            .map_err(|_| {
                EnvelopeError::InvalidEip8483ExecutionRequests("current profile required".into())
            })?;
        let fork = auth.fork_name();
        let message = &projected.message;
        let block_root = message.beacon_block_root;
        let slot = message.payload.slot_number;
        let mut request = payload_request::<T::EthSpec>(&envelope, &bid);
        if fork == types::ForkName::Pq022 {
            let parent_root = envelope.parent_beacon_block_root();
            let list_slot = slot.saturating_sub(1_u64);
            let is_trusted_anchor = slot <= self.store.get_anchor_info().anchor_slot
                && block_root
                    == self
                        .canonical_head
                        .cached_head()
                        .finalized_checkpoint()
                        .root;
            if self.spec.consensus_profile.requires_native_il_materials() {
                let snapshot = if is_trusted_anchor {
                    crate::inclusion_list_store::NativeILMaterialSnapshot {
                        transactions: Vec::new(),
                        materials: Vec::new(),
                    }
                } else {
                    let chain = self.clone();
                    self.spawn_blocking_handle(
                        move || {
                            chain.native_inclusion_material_snapshot(parent_root, list_slot, true)
                        },
                        "native_envelope_complete_il_snapshot",
                    )
                    .await??
                };
                if let NewPayloadRequest::Gloas(base) = &mut request {
                    base.native_inclusion_list_transactions = Some(
                        types::ProgressiveTransactions::new(snapshot.transactions)
                            .map_err(BeaconChainError::from)?,
                    );
                    base.native_inclusion_list_materials = Some(snapshot.materials);
                }
            } else {
                let transactions = if is_trusted_anchor {
                    Vec::new()
                } else {
                    let chain = self.clone();
                    self.spawn_blocking_handle(
                        move || chain.get_inclusion_list_transactions(parent_root, list_slot, true),
                        "native_envelope_inclusion_list_transactions",
                    )
                    .await??
                };
                if let NewPayloadRequest::Gloas(base) = &mut request {
                    base.native_inclusion_list_transactions = Some(
                        types::ProgressiveTransactions::new(transactions)
                            .map_err(BeaconChainError::from)?,
                    );
                }
            }
        }
        if self.execution_layer.is_none() {
            request
                .perform_optimistic_sync_verifications_with_profile(
                    fork,
                    self.spec.consensus_profile,
                )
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
        let (projected, auth) = Arc::unwrap_or_clone(envelope)
            .into_current_projection()
            .map_err(|_| {
                EnvelopeError::InvalidEip8483ExecutionRequests("current profile required".into())
            })?;
        Ok((
            AvailabilityPendingExecutedEnvelope {
                envelope: Arc::new(projected),
                pq_auth: None,
                eip8483_requests: None,
                current_auth: Some(Arc::new(auth)),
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
    envelope: &'a SignedExecutionPayloadEnvelope<E>,
    bid: &'a SignedExecutionPayloadBid<E>,
) -> NewPayloadRequest<'a, E> {
    NewPayloadRequest::Gloas(NewPayloadRequestGloas {
        native_inclusion_list_materials: None,
        native_inclusion_list_transactions: None,
        execution_payload: envelope.payload(),
        versioned_hashes: bid
            .message()
            .blob_kzg_commitments()
            .iter()
            .map(kzg_commitment_to_versioned_hash)
            .collect(),
        parent_beacon_block_root: envelope.parent_beacon_block_root(),
        execution_requests: envelope.execution_requests(),
    })
}
