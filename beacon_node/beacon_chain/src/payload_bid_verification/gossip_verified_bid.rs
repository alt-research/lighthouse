use parking_lot::Mutex;
use std::{collections::HashMap, sync::Arc, time::Duration};

use crate::{
    BeaconChain, BeaconChainTypes, BeaconStore, CachedHead, CanonicalHead,
    canonical_head::ForkChoiceReadGuard,
    observed_execution_payloads::ObservedExecutionPayloads,
    payload_bid_verification::{
        PayloadBidError,
        payload_bid_cache::{BidParent, GossipVerifiedPayloadBidCache},
    },
    proposer_preferences_verification::proposer_preference_cache::GossipVerifiedProposerPreferenceCache,
};
use educe::Educe;
use eth2::types::{EventKind, ForkVersionedResponse};
use proto_array::{Block as ProtoBlock, PayloadBlockHash};
use slot_clock::SlotClock;
use state_processing::{
    AllCaches,
    builder_deposits_cache::OnboardBuildersCache,
    signature_sets::{execution_payload_bid_signature_set, get_bls_builder_pubkey_from_state},
    state_advance::complete_state_advance,
};
use tracing::debug;
use types::{
    BeaconState, Builder, ChainSpec, Domain, EthSpec, ExecutionPayloadBidHeze,
    ExecutionPayloadBidRef, ExecutionRequestsGloas, ForkName, Hash256, SignedExecutionPayloadBid,
    SignedProposerPreferencesGloas, SignedProposerPreferencesPq, SignedRoot, Slot,
    consts::gloas::PAYLOAD_BUILDER_VERSION,
};

pub(crate) fn verify_bid_slot(bid_slot: Slot, current_slot: Slot) -> Result<(), PayloadBidError> {
    if bid_slot == current_slot || bid_slot == current_slot.saturating_add(1u64) {
        Ok(())
    } else {
        Err(PayloadBidError::InvalidBidSlot { bid_slot })
    }
}

// Slot-clock tolerance applies both before a slot begins and just after it ends.
// Preserve the ordinary current/next fast path and admit only the specified
// MAXIMUM_GOSSIP_CLOCK_DISPARITY window at either boundary.
pub(crate) fn verify_bid_slot_with_tolerance<C: SlotClock>(
    bid_slot: Slot,
    clock: &C,
    tolerance: Duration,
) -> Result<(), PayloadBidError> {
    let now_ms = clock
        .now_duration()
        .ok_or(PayloadBidError::UnableToReadSlot)?
        .as_millis();
    let start_ms = clock
        .start_of(bid_slot.saturating_sub(1_u64))
        .ok_or(PayloadBidError::UnableToReadSlot)?
        .as_millis();
    let end_ms = clock
        .start_of(bid_slot.saturating_add(1_u64))
        .ok_or(PayloadBidError::UnableToReadSlot)?
        .as_millis();
    let tolerance_ms = tolerance.as_millis();
    // is_current_slot(slot) || is_current_slot(slot - 1), inclusive at both ends.
    if now_ms + tolerance_ms >= start_ms && now_ms <= end_ms + tolerance_ms {
        Ok(())
    } else {
        Err(PayloadBidError::InvalidBidSlot { bid_slot })
    }
}

pub(crate) fn verify_pq_bid_ptc_deadline<C: SlotClock>(
    fork: ForkName,
    bid_slot: Slot,
    clock: &C,
    spec: &ChainSpec,
) -> Result<(), PayloadBidError> {
    if matches!(fork, ForkName::Pq | ForkName::Pq022) {
        let now = clock
            .now_duration()
            .ok_or(PayloadBidError::UnableToReadSlot)?;
        let previous_start = clock
            .start_of(bid_slot.saturating_sub(1_u64))
            .ok_or(PayloadBidError::UnableToReadSlot)?;
        if now < previous_start.saturating_add(spec.get_payload_attestation_due()) {
            return Err(PayloadBidError::InvalidBidSlot { bid_slot });
        }
    }
    Ok(())
}

fn verify_bid_payment_and_blobs<E: EthSpec>(
    bid: ExecutionPayloadBidRef<E>,
    spec: &ChainSpec,
) -> Result<(), PayloadBidError> {
    // Execution payments are used by off protocol builders. In protocol bids
    // should always have this value set to zero.
    if bid.execution_payment() != 0 {
        return Err(PayloadBidError::ExecutionPaymentNonZero {
            execution_payment: bid.execution_payment(),
        });
    }

    verify_bid_block_hash_not_parent(bid)?;

    verify_bid_blobs(bid, spec)
}

/// Reject a bid whose `block_hash` equals its `parent_block_hash`.
///
/// `process_execution_payload_bid` enforces this in `per_block_processing`, so every bid intake —
/// gossip *and* direct (builder-API) — must front-run it: a bid that fails only at block
/// processing has already won selection and costs the proposer the slot.
pub(crate) fn verify_bid_block_hash_not_parent<E: EthSpec>(
    bid: ExecutionPayloadBidRef<E>,
) -> Result<(), PayloadBidError> {
    if bid.block_hash() == bid.parent_block_hash() {
        return Err(PayloadBidError::BlockHashEqualsParentBlockHash {
            slot: bid.slot(),
            block_hash: bid.block_hash(),
        });
    }
    Ok(())
}

fn verify_bid_blobs<E: EthSpec>(
    bid: ExecutionPayloadBidRef<E>,
    spec: &ChainSpec,
) -> Result<(), PayloadBidError> {
    let max_blobs_per_block =
        spec.max_blobs_per_block(bid.slot().epoch(E::slots_per_epoch())) as usize;

    if bid.blob_kzg_commitments().len() > max_blobs_per_block {
        return Err(PayloadBidError::InvalidBlobKzgCommitments {
            max_blobs_per_block,
            blob_kzg_commitments_len: bid.blob_kzg_commitments().len(),
        });
    }

    Ok(())
}

/// Verify that a direct (builder-API) bid is consistent with the current chain state
/// and proposer preferences: the direct path's bundle of the shared bid checks.
///
/// The individual checks are shared with gossip, but this bundle's only caller is
/// [`verify_direct_bid`](crate::payload_bid_verification::direct_verified_bid::verify_direct_bid):
/// the gossip verifier applies the same helpers (`verify_bid_slot`, `verify_bid_blobs`,
/// `verify_bid_block_hash_not_parent`, `verify_bid_state_conditions`) piecewise, in gossip-spec
/// order, interleaved with gossip-only work (cache checks, the preferences lookup, fork-choice
/// rules). A check that must cover both intakes belongs in one of those shared helpers — adding
/// it only here leaves gossip uncovered.
pub(crate) fn verify_direct_bid_consistency<E: EthSpec>(
    bid: ExecutionPayloadBidRef<E>,
    current_slot: Slot,
    proposer_preferences: &SignedProposerPreferencesGloas,
    head_state: &BeaconState<E>,
    spec: &ChainSpec,
) -> Result<(), PayloadBidError> {
    verify_bid_slot(bid.slot(), current_slot)?;

    if bid.fee_recipient() != proposer_preferences.message.fee_recipient {
        return Err(PayloadBidError::InvalidFeeRecipient);
    }

    // Mirrors the consensus assert in `process_execution_payload_bid`. The gossip path applies
    // this earlier (via `verify_bid_payment_and_blobs`); repeating it here keeps the direct path
    // covered without depending on the gossip caller's composition.
    verify_bid_block_hash_not_parent(bid)?;

    verify_bid_blobs(bid, spec)?;

    verify_bid_state_conditions(bid, head_state, spec)
}

/// Verify the bid conditions that depend on the beacon `state`: the builder is a payload builder,
/// is active, and can cover the bid. These are exactly the state-dependent checks
/// `process_execution_payload_bid` re-applies in `per_block_processing`, and the only bid conditions
/// that can go stale between gossip verification and block production (e.g. the builder's balance
/// dropping). Re-running them against the production state lets bid selection drop a gossip bid that
/// has since become invalid, rather than committing to it and failing the whole block.
pub(crate) fn verify_bid_state_conditions<E: EthSpec>(
    bid: ExecutionPayloadBidRef<E>,
    head_state: &BeaconState<E>,
    spec: &ChainSpec,
) -> Result<(), PayloadBidError> {
    let builder_index = bid.builder_index();
    let builder_version = head_state
        .get_builder(builder_index)
        .map_err(|_| PayloadBidError::InvalidBuilder { builder_index })?
        .version;

    if builder_version != PAYLOAD_BUILDER_VERSION {
        return Err(PayloadBidError::InvalidBuilderVersion {
            builder_index,
            version: builder_version,
        });
    }

    let is_active_builder = head_state
        .is_active_builder(builder_index, spec)
        .map_err(|_| PayloadBidError::InvalidBuilder { builder_index })?;
    if !is_active_builder {
        return Err(PayloadBidError::InvalidBuilder { builder_index });
    }

    if !head_state.can_builder_cover_bid(builder_index, bid.value(), spec)? {
        return Err(PayloadBidError::BuilderCantCoverBid {
            builder_index,
            builder_bid: bid.value(),
        });
    }

    Ok(())
}

/// Returns `true` if the bid builds on the parent's full payload and that payload carries an exit
/// request for the bid's builder.
pub(crate) fn parent_payload_exits_builder<T: BeaconChainTypes>(
    bid: ExecutionPayloadBidRef<T::EthSpec>,
    parent_block: &ProtoBlock,
    head_state: &BeaconState<T::EthSpec>,
    store: &BeaconStore<T>,
) -> Result<bool, PayloadBidError> {
    if parent_block.execution_payload_block_hash != Some(bid.parent_block_hash()) {
        return Ok(false);
    }

    let builder = head_state.get_builder(bid.builder_index())?;
    // Only the execution requests are needed, and the summary survives payload body pruning.
    let parent_summary = store
        .get_payload_envelope_summary(&bid.parent_block_root())
        .map_err(|e| {
            PayloadBidError::InternalError(format!("failed to load parent payload summary: {e:?}"))
        })?
        .ok_or(PayloadBidError::ParentExecutionPayloadUnknown {
            parent_block_hash: bid.parent_block_hash(),
        })?;

    Ok(builder_exit_requested_for_fork(
        builder,
        &parent_summary.execution_requests,
        head_state.fork_name_unchecked(),
    ))
}

pub(crate) fn builder_exit_requested<E: EthSpec>(
    builder: &Builder,
    execution_requests: &ExecutionRequestsGloas<E>,
) -> bool {
    execution_requests.builder_exits.iter().any(|request| {
        types::compute_deposit_pubkey(&request.pubkey) == builder.pubkey
            && request.source_address == builder.execution_address
    })
}

/// Native request processing and PQ gossip identify a builder by the final
///32 bytes, irrespective of the legacy48-byte request prefix. Preserve the old
/// BLS mapping for non-PQ forks.
pub(crate) fn builder_exit_requested_for_fork<E: EthSpec>(
    builder: &Builder,
    execution_requests: &ExecutionRequestsGloas<E>,
    fork: ForkName,
) -> bool {
    if !fork.pq_enabled() {
        return builder_exit_requested(builder, execution_requests);
    }
    execution_requests.builder_exits.iter().any(|request| {
        request
            .pubkey
            .as_serialized()
            .split_last_chunk::<32>()
            .is_some_and(|(_, key)| types::XmssPublicKey::from(*key) == builder.pubkey)
            && request.source_address == builder.execution_address
    })
}

/// Checks if `bid` is compatible with the head branch
pub(crate) fn is_bid_compatible_with_head<T: BeaconChainTypes>(
    cached_head: &CachedHead<T::EthSpec>,
    fork_choice_read: &ForkChoiceReadGuard<'_, T>,
    bid: ExecutionPayloadBidRef<'_, T::EthSpec>,
    spec: &ChainSpec,
) -> Result<bool, PayloadBidError> {
    let head_block_root = cached_head.head_block_root();

    let head_block = fork_choice_read
        .get_block(&head_block_root)
        .ok_or_else(|| {
            PayloadBidError::InternalError(format!(
                "head block {head_block_root:?} not found in fork choice"
            ))
        })?;

    // TODO(post-gloas) this can be removed after the gloas fork
    let head_is_pre_gloas = !spec
        .fork_name_at_slot::<T::EthSpec>(head_block.slot)
        .gloas_enabled();

    let builds_on_parent_block = Some(bid.parent_block_root()) == head_block.parent_root;
    let builds_on_parent_payload = if head_is_pre_gloas {
        head_block
            .parent_root
            .and_then(|parent_root| fork_choice_read.get_block(&parent_root))
            .is_some_and(|parent| {
                parent.block_hash() == PayloadBlockHash::Hash(bid.parent_block_hash())
            })
    } else {
        head_block.execution_payload_parent_hash == Some(bid.parent_block_hash())
    };

    if builds_on_parent_block && builds_on_parent_payload {
        if !spec.consensus_profile.is_historical()
            || spec.fork_name_at_slot::<T::EthSpec>(bid.slot()) == ForkName::Pq
        {
            // Gloas p2p-interface@2f2bf712 (inherited by current Heze/EIP-8483/PQ)
            // and the selected historical PQ profile permit only a next-slot
            // head re-org when it was late or its proposer equivocated.
            let proto = fork_choice_read.proto_array().core_proto_array();
            let head_node = proto
                .indices
                .get(&head_block_root)
                .and_then(|index| proto.nodes.get(*index))
                .ok_or_else(|| PayloadBidError::InternalError("missing head proto node".into()))?;
            let head_late = head_node
                .block_timeliness_attestation_threshold()
                .is_ok_and(|timely| !timely);
            let proposer_equivocation = fork_choice_read
                .proto_array()
                .is_proposer_equivocation(head_block_root);
            return Ok(head_block.slot.saturating_add(1_u64) == bid.slot()
                && (head_late || proposer_equivocation));
        }
        return Ok(true);
    }

    if bid.parent_block_root() != head_block.root {
        return Ok(false);
    }

    let builds_on_head_payload =
        head_block.block_hash() == PayloadBlockHash::Hash(bid.parent_block_hash());

    if head_is_pre_gloas {
        return Ok(builds_on_head_payload);
    }

    if fork_choice_read
        .should_build_on_full(
            &head_block_root,
            cached_head.head_payload_status(),
            bid.slot(),
            spec,
        )
        .map_err(|e| {
            PayloadBidError::InternalError(format!("should_build_on_full failed: {e:?}"))
        })?
    {
        return Ok(builds_on_head_payload);
    }

    Ok(builds_on_parent_payload)
}

pub type PqPreferenceCache = Mutex<HashMap<(Slot, Hash256), Arc<SignedProposerPreferencesPq>>>;
pub type Pq022PreferenceCache =
    Mutex<HashMap<(Slot, Hash256), Arc<types::SignedProposerPreferencesPq022>>>;

type InclusionListBitsCheck<'a, E> =
    dyn Fn(&ExecutionPayloadBidHeze<E>) -> Result<bool, PayloadBidError> + 'a;

pub struct GossipVerificationContext<'a, T: BeaconChainTypes> {
    pub canonical_head: &'a CanonicalHead<T>,
    pub observed_execution_payloads: &'a ObservedExecutionPayloads,
    pub gossip_verified_payload_bid_cache: &'a GossipVerifiedPayloadBidCache<T::EthSpec>,
    pub gossip_verified_proposer_preferences_cache: &'a GossipVerifiedProposerPreferenceCache,
    pub pq_proposer_preferences: Option<&'a PqPreferenceCache>,
    pub pq022_proposer_preferences: Option<&'a Pq022PreferenceCache>,
    pub slot_clock: &'a T::SlotClock,
    pub spec: &'a ChainSpec,
    pub store: &'a BeaconStore<T>,
    pub check_inclusion_list_bits: &'a InclusionListBitsCheck<'a, T::EthSpec>,
    pub builder_onboarding_cache: Option<&'a OnboardBuildersCache>,
}

/// A wrapper around a `SignedExecutionPayloadBid` that indicates it has been approved for re-gossiping on
/// the p2p network.
#[derive(Educe)]
#[educe(Debug(bound = "E: EthSpec"), Clone(bound = "E: EthSpec"))]
pub struct GossipVerifiedPayloadBid<E: EthSpec> {
    pub signed_bid: Arc<SignedExecutionPayloadBid<E>>,
}

impl<E: EthSpec> GossipVerifiedPayloadBid<E> {
    pub fn new<T>(
        signed_bid: Arc<SignedExecutionPayloadBid<T::EthSpec>>,
        ctx: &GossipVerificationContext<'_, T>,
    ) -> Result<Self, PayloadBidError>
    where
        T: BeaconChainTypes<EthSpec = E>,
    {
        // Ensure the bid is the correct structure for the fork at `bid.slot()`.
        signed_bid
            .fork_name(ctx.spec)
            .map_err(PayloadBidError::InconsistentFork)?;

        let bid_slot = signed_bid.message().slot();
        let bid_parent = BidParent::from_bid(signed_bid.message());
        let bid_parent_block_root = signed_bid.message().parent_block_root();
        let bid_value = signed_bid.message().value();
        verify_bid_slot_with_tolerance(
            bid_slot,
            ctx.slot_clock,
            ctx.spec.maximum_gossip_clock_disparity(),
        )?;

        verify_pq_bid_ptc_deadline(
            signed_bid
                .fork_name(ctx.spec)
                .map_err(PayloadBidError::InconsistentFork)?,
            bid_slot,
            ctx.slot_clock,
            ctx.spec,
        )?;

        // TODO(gloas): Extract into `bid_value_over_threshold` on the bid cache and potentially
        // make this more sophisticated than just a <= check.
        if let Some(cached_bid) = ctx
            .gossip_verified_payload_bid_cache
            .get_highest_bid(bid_slot, bid_parent)
            && bid_value <= cached_bid.message().value()
        {
            return Err(PayloadBidError::BidValueBelowCached {
                cached_value: cached_bid.message().value(),
                incoming_value: bid_value,
            });
        }

        let cached_head = ctx.canonical_head.cached_head();

        // Check the descendant rule before the bid fields that follow it in the gossip spec. Delay
        // reporting an unknown parent until after those fields have been checked.
        let fork_choice = ctx.canonical_head.fork_choice_read_lock();
        let parent_block = fork_choice.get_block(&bid_parent_block_root);
        if let Some(parent_block) = parent_block.as_ref()
            && bid_slot <= parent_block.slot
        {
            return Err(PayloadBidError::BidNotDescendantOfParent {
                bid_slot,
                parent_slot: parent_block.slot,
            });
        }

        verify_bid_payment_and_blobs(signed_bid.message(), ctx.spec)?;

        let parent_block = parent_block.ok_or(PayloadBidError::ParentBlockRootUnknown {
            parent_block_root: bid_parent_block_root,
        })?;
        drop(fork_choice);

        let fork_choice = ctx.canonical_head.fork_choice_read_lock();

        // TODO(gloas) should we reprocess a dropped bid when the head changes to its parent?
        if !is_bid_compatible_with_head(&cached_head, &fork_choice, signed_bid.message(), ctx.spec)?
        {
            return Err(PayloadBidError::BidNotCompatibleWithHead {
                parent_block_root: bid_parent_block_root,
            });
        }

        drop(fork_choice);

        // Builder authority belongs to the bid's parent branch, not necessarily
        // the current head. A head-parent bid may refer to different balances,
        // pending withdrawals or registry entries.
        let loaded_parent_state;
        let parent_state = if bid_parent_block_root == cached_head.head_block_root() {
            &cached_head.snapshot.beacon_state
        } else {
            let (_, state) = ctx
                .store
                .get_advanced_hot_state(
                    bid_parent_block_root,
                    parent_block.slot,
                    parent_block.state_root,
                )
                .map_err(|error| {
                    PayloadBidError::InternalError(format!("parent bid state: {error:?}"))
                })?
                .ok_or(PayloadBidError::ParentBlockRootUnknown {
                    parent_block_root: bid_parent_block_root,
                })?;
            loaded_parent_state = state;
            &loaded_parent_state
        };
        let proposal_epoch = bid_slot.epoch(T::EthSpec::slots_per_epoch());
        if proposal_epoch
            > parent_state
                .current_epoch()
                .saturating_add(ctx.spec.min_seed_lookahead)
        {
            return Err(PayloadBidError::InvalidBidSlot { bid_slot });
        }
        let expected_randao = *parent_state.get_randao_mix(parent_state.current_epoch())?;
        // Resolve preferences on the same parent branch as builder authority.
        let dependent_root = parent_state.proposer_shuffling_decision_root_at_epoch(
            proposal_epoch,
            bid_parent_block_root,
            ctx.spec,
        )?;

        let preferences = if matches!(signed_bid.as_ref(), SignedExecutionPayloadBid::Pq022(_)) {
            ctx.pq022_proposer_preferences.and_then(|cache| {
                cache
                    .lock()
                    .get(&(bid_slot, dependent_root))
                    .map(|signed| signed.message.clone())
            })
        } else if matches!(signed_bid.as_ref(), SignedExecutionPayloadBid::Pq(_)) {
            ctx.pq_proposer_preferences.and_then(|cache| {
                cache
                    .lock()
                    .get(&(bid_slot, dependent_root))
                    .map(|signed| signed.message.clone())
            })
        } else {
            ctx.gossip_verified_proposer_preferences_cache
                .get_preferences(&bid_slot, dependent_root)
                .map(|signed| signed.message.clone())
        };
        let Some(proposer_preferences) = preferences else {
            return Err(PayloadBidError::NoProposerPreferences { slot: bid_slot });
        };

        if signed_bid.message().fee_recipient() != proposer_preferences.fee_recipient {
            return Err(PayloadBidError::InvalidFeeRecipient);
        }

        let parent_hash = signed_bid.message().parent_block_hash();
        // Locally imported native payloads are known execution parents even
        // when pubsub does not loop our own RPC publication back to this node.
        // Do not change Seen/deduplication, trust bid gas, or walk history here.
        let known_gas = if ctx.spec.consensus_profile.requires_native_il_materials() {
            match ctx
                .observed_execution_payloads
                .get_parent_gas_limit(parent_hash)
            {
                Some(gas) => Some(gas),
                None => ctx
                    .store
                    .get_execution_payload_gas_limit(parent_hash)
                    .map_err(|error| {
                        PayloadBidError::InternalError(format!("parent payload index: {error:?}"))
                    })?,
            }
        } else {
            ctx.observed_execution_payloads.get_gas_limit(parent_hash)
        };
        let parent_gas_limit = known_gas.ok_or(PayloadBidError::ParentExecutionPayloadUnknown {
            parent_block_hash: signed_bid.message().parent_block_hash(),
        })?;
        if !is_gas_limit_target_compatible(
            parent_gas_limit,
            signed_bid.message().gas_limit(),
            proposer_preferences.target_gas_limit,
        )? {
            return Err(PayloadBidError::InvalidGasLimit);
        }

        // [REJECT] `bid.prev_randao` is the correct RANDAO mix -- i.e. validate that
        // `bid.prev_randao == get_randao_mix(parent_state, get_current_epoch(parent_state))`
        if signed_bid.message().prev_randao() != expected_randao {
            return Err(PayloadBidError::InvalidPrevRandao { slot: bid_slot });
        }

        let mut bid_state = parent_state.clone();
        bid_state.build_all_caches(ctx.spec).map_err(|error| {
            PayloadBidError::InternalError(format!("parent bid caches: {error:?}"))
        })?;
        complete_state_advance(
            &mut bid_state,
            None,
            bid_slot,
            ctx.builder_onboarding_cache,
            ctx.spec,
        )
        .map_err(|error| {
            PayloadBidError::InternalError(format!("advance parent bid state: {error:?}"))
        })?;
        let proposal_state = &bid_state;

        verify_bid_state_conditions(signed_bid.message(), proposal_state, ctx.spec)?;
        let bid_limit = proposal_state.builder_bid_limit(signed_bid.message().builder_index())?;
        if ctx.gossip_verified_payload_bid_cache.builder_bid_count(
            &bid_slot,
            bid_parent,
            signed_bid.message().builder_index(),
        ) >= bid_limit
        {
            return Err(PayloadBidError::BuilderAlreadySeen {
                builder_index: signed_bid.message().builder_index(),
                slot: bid_slot,
            });
        }

        if parent_payload_exits_builder::<T>(
            signed_bid.message(),
            &parent_block,
            proposal_state,
            ctx.store,
        )? {
            return Err(PayloadBidError::BuilderExitPending {
                builder_index: signed_bid.message().builder_index(),
            });
        }

        if let ExecutionPayloadBidRef::Heze(bid) = signed_bid.message()
            && !(ctx.check_inclusion_list_bits)(bid)?
        {
            return Err(PayloadBidError::MissingInclusionListBits);
        }

        if let SignedExecutionPayloadBid::Pq(signed) = signed_bid.as_ref() {
            let builder = proposal_state.get_builder(signed.message.builder_index)?;
            let domain = ctx.spec.get_domain(
                proposal_epoch,
                Domain::BeaconBuilder,
                &proposal_state.fork(),
                proposal_state.genesis_validators_root(),
            );
            let leaf = u64::from(signed.signature.leaf_index());
            if (proposal_state.fork_name_unchecked() != ForkName::PqCurrent
                && !state_processing::pq::is_builder_bid_leaf_index(leaf))
                || !state_processing::pq::verify_state_signature(
                    proposal_state,
                    &builder.pubkey,
                    leaf,
                    signed_bid.message().signing_root(domain),
                    &signed.signature,
                )
            {
                return Err(PayloadBidError::BadSignature);
            }
        } else if let SignedExecutionPayloadBid::Pq022(signed) = signed_bid.as_ref() {
            let builder = proposal_state.get_builder(signed.message.builder_index)?;
            let domain = ctx.spec.get_domain(
                proposal_epoch,
                Domain::BeaconBuilder,
                &proposal_state.fork(),
                proposal_state.genesis_validators_root(),
            );
            if proposal_state.fork_name_unchecked() != ForkName::Pq022
                || !state_processing::pq::verify_signature_v022(
                    &builder.pubkey,
                    signed_bid.message().signing_root(domain),
                    &signed.signature,
                )
            {
                return Err(PayloadBidError::BadSignature);
            }
        } else {
            execution_payload_bid_signature_set(
                proposal_state,
                |i| get_bls_builder_pubkey_from_state(proposal_state, i),
                signed_bid.to_ref(),
                ctx.spec,
            )
            .map_err(|_| PayloadBidError::BadSignature)?
            .ok_or(PayloadBidError::BadSignature)?
            .verify()
            .then_some(())
            .ok_or(PayloadBidError::BadSignature)?;
        }

        let gossip_verified_bid = GossipVerifiedPayloadBid { signed_bid };

        ctx.gossip_verified_payload_bid_cache
            .observe_bid_with_limit(gossip_verified_bid.clone(), bid_limit)?;

        Ok(gossip_verified_bid)
    }
}

impl<T: BeaconChainTypes> BeaconChain<T> {
    /// Build a `GossipVerificationContext` from this `BeaconChain` for `GossipVerifiedPayloadBid`.
    fn payload_bid_gossip_verification_context<'a>(
        &'a self,
        check_inclusion_list_bits: &'a InclusionListBitsCheck<'a, T::EthSpec>,
    ) -> GossipVerificationContext<'a, T> {
        GossipVerificationContext {
            canonical_head: &self.canonical_head,
            observed_execution_payloads: &self.observed_execution_payloads,
            gossip_verified_payload_bid_cache: &self.gossip_verified_payload_bid_cache,
            gossip_verified_proposer_preferences_cache: &self
                .gossip_verified_proposer_preferences_cache,
            pq_proposer_preferences: Some(&self.pq_proposer_preferences),
            pq022_proposer_preferences: Some(&self.pq022_proposer_preferences),
            slot_clock: &self.slot_clock,
            spec: &self.spec,
            store: &self.store,
            check_inclusion_list_bits,
            builder_onboarding_cache: self.builder_onboarding_cache.as_deref(),
        }
    }

    /// Returns `Ok(GossipVerifiedPayloadBid)` if the supplied `bid` should be forwarded onto the
    /// gossip network and cached.
    ///
    /// ## Errors
    ///
    /// Returns an `Err` if the given bid was invalid, or an error was encountered during verification.
    pub fn verify_payload_bid_for_gossip(
        &self,
        bid: Arc<SignedExecutionPayloadBid<T::EthSpec>>,
    ) -> Result<GossipVerifiedPayloadBid<T::EthSpec>, PayloadBidError> {
        let slot = bid.message().slot();
        let parent_block_root = bid.message().parent_block_root();
        let parent_block_hash = bid.message().parent_block_hash();

        let check_inclusion_list_bits = |bid: &ExecutionPayloadBidHeze<T::EthSpec>| {
            self.is_inclusion_list_bits_inclusive(
                bid.parent_block_root,
                bid.slot.saturating_sub(1u64),
                &bid.inclusion_list_bits,
                true,
            )
            .map_err(|e| PayloadBidError::InternalError(format!("inclusion list view: {e:?}")))
        };
        let ctx = self.payload_bid_gossip_verification_context(&check_inclusion_list_bits);
        match GossipVerifiedPayloadBid::new(bid, &ctx) {
            Ok(verified) => {
                if self.spec.consensus_profile.requires_native_il_materials()
                    && matches!(
                        verified.signed_bid.as_ref(),
                        SignedExecutionPayloadBid::Pq022(_)
                    )
                    && !self
                        .gossip_verified_payload_bid_cache
                        .retain_native_candidate(verified.clone())
                {
                    debug!(%slot, "Native bid auxiliary history full; canonical gossip acceptance retained");
                }
                debug!(
                    %slot,
                    %parent_block_hash,
                    %parent_block_root,
                    "Successfully verified gossip payload bid"
                );

                if let Some(event_handler) = self.event_handler.as_ref()
                    && event_handler.has_execution_payload_bid_subscribers()
                {
                    event_handler.register(EventKind::ExecutionPayloadBid(Box::new(
                        ForkVersionedResponse {
                            version: self
                                .spec
                                .consensus_profile
                                .wire_fork(self.spec.fork_name_at_slot::<T::EthSpec>(slot)),
                            metadata: Default::default(),
                            data: (*verified.signed_bid).clone(),
                        },
                    )));
                }

                Ok(verified)
            }
            Err(e) => {
                debug!(
                    error = e.to_string(),
                    %slot,
                    %parent_block_hash,
                    %parent_block_root,
                    "Rejected gossip payload bid"
                );
                Err(e)
            }
        }
    }
}

/// Check if `gas_limit` is compatible with `target_gas_limit` under the
/// EIP-1559 transition rule from `parent_gas_limit`.
pub fn is_gas_limit_target_compatible(
    parent_gas_limit: u64,
    gas_limit: u64,
    target_gas_limit: u64,
) -> Result<bool, PayloadBidError> {
    let max_gas_limit_difference = (parent_gas_limit / 1024)
        .max(1)
        .checked_sub(1)
        .ok_or(PayloadBidError::InvalidGasLimit)?;
    let min_gas_limit = parent_gas_limit
        .checked_sub(max_gas_limit_difference)
        .ok_or(PayloadBidError::InvalidGasLimit)?;
    let max_gas_limit = parent_gas_limit
        .checked_add(max_gas_limit_difference)
        .ok_or(PayloadBidError::InvalidGasLimit)?;

    if target_gas_limit >= min_gas_limit && target_gas_limit <= max_gas_limit {
        Ok(gas_limit == target_gas_limit)
    } else if target_gas_limit > max_gas_limit {
        Ok(gas_limit == max_gas_limit)
    } else {
        Ok(gas_limit == min_gas_limit)
    }
}

#[cfg(test)]
mod tests {
    use super::{is_gas_limit_target_compatible, verify_bid_slot};
    use types::Slot;

    use crate::payload_bid_verification::PayloadBidError;

    #[test]
    fn test_invalid_bid_slot_too_old() {
        let current_slot = Slot::new(10);

        let result = verify_bid_slot(Slot::new(5), current_slot);
        assert!(matches!(
            result,
            Err(PayloadBidError::InvalidBidSlot { .. })
        ));
    }

    #[test]
    fn test_invalid_bid_slot_too_far_ahead() {
        let current_slot = Slot::new(10);

        let result = verify_bid_slot(Slot::new(12), current_slot);
        assert!(matches!(
            result,
            Err(PayloadBidError::InvalidBidSlot { .. })
        ));
    }

    #[test]
    fn test_is_gas_limit_target_compatible_increase_within_limit() {
        assert!(is_gas_limit_target_compatible(60_000_000, 60_000_100, 60_000_100).unwrap());
    }

    #[test]
    fn test_is_gas_limit_target_compatible_increase_exceeding_limit() {
        // max_diff = 60_000_000 / 1024 - 1 = 58_592
        // max_gas_limit = 60_000_000 + 58_592 = 60_058_592
        assert!(is_gas_limit_target_compatible(60_000_000, 60_058_592, 100_000_000).unwrap());
    }

    #[test]
    fn test_is_gas_limit_target_compatible_increase_exceeding_off_by_one() {
        assert!(!is_gas_limit_target_compatible(60_000_000, 60_058_593, 100_000_000).unwrap());
    }

    #[test]
    fn test_is_gas_limit_target_compatible_decrease_within_limit() {
        assert!(is_gas_limit_target_compatible(60_000_000, 59_999_990, 59_999_990).unwrap());
    }

    #[test]
    fn test_is_gas_limit_target_compatible_decrease_exceeding_limit() {
        // min_gas_limit = 60_000_000 - 58_592 = 59_941_408
        assert!(is_gas_limit_target_compatible(60_000_000, 59_941_408, 30_000_000).unwrap());
    }

    #[test]
    fn test_is_gas_limit_target_compatible_target_equals_parent() {
        assert!(is_gas_limit_target_compatible(60_000_000, 60_000_000, 60_000_000).unwrap());
    }

    #[test]
    fn test_is_gas_limit_target_compatible_parent_underflows() {
        // parent=1023: max(1023/1024, 1) - 1 = max(0, 1) - 1 = 0, no change allowed
        assert!(is_gas_limit_target_compatible(1023, 1023, 60_000_000).unwrap());
    }
}

#[cfg(test)]
mod bid_clock_boundary_tests {
    use super::*;
    use slot_clock::TestingSlotClock;
    #[test]
    fn native_and_legacy_pq_bid_begin_at_previous_slot_ptc_deadline() {
        let clock = TestingSlotClock::new(
            Slot::new(0),
            Duration::from_secs(100),
            Duration::from_secs(12),
        );
        let spec = types::MinimalEthSpec::default_spec();
        let bid = Slot::new(10);
        let due = clock.start_of(bid - 1).unwrap() + spec.get_payload_attestation_due();
        for fork in [ForkName::Pq, ForkName::Pq022] {
            clock.set_current_time(due - Duration::from_nanos(1));
            assert!(matches!(
                verify_pq_bid_ptc_deadline(fork, bid, &clock, &spec),
                Err(PayloadBidError::InvalidBidSlot { .. })
            ));
            for time in [due, due + Duration::from_nanos(1)] {
                clock.set_current_time(time);
                assert!(verify_pq_bid_ptc_deadline(fork, bid, &clock, &spec).is_ok());
            }
        }
        clock.set_current_time(due - Duration::from_secs(1));
        for fork in [ForkName::Gloas, ForkName::Heze, ForkName::PqCurrent] {
            assert!(verify_pq_bid_ptc_deadline(fork, bid, &clock, &spec).is_ok());
        }
    }

    #[test]
    fn current_or_next_slot_has_inclusive_disparity_endpoints() {
        let clock = TestingSlotClock::new(
            Slot::new(0),
            Duration::from_secs(100),
            Duration::from_secs(12),
        );
        let bid = Slot::new(10);
        let tolerance = Duration::from_millis(500);
        let start = clock.start_of(bid - 1).unwrap();
        let end = clock.start_of(bid + 1).unwrap();
        for time in [start - tolerance, end + tolerance] {
            clock.set_current_time(time);
            assert!(verify_bid_slot_with_tolerance(bid, &clock, tolerance).is_ok());
        }
        for time in [
            start - tolerance - Duration::from_millis(1),
            end + tolerance + Duration::from_millis(1),
        ] {
            clock.set_current_time(time);
            assert!(matches!(
                verify_bid_slot_with_tolerance(bid, &clock, tolerance),
                Err(PayloadBidError::InvalidBidSlot { .. })
            ));
        }
    }
}
