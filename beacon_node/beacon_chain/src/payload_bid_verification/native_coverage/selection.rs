//! Actual covered-bid selection. Authentication of a claim never substitutes
//! for independent bid validation or the complete current original-material view.
use super::super::{
    direct_verified_bid::verify_direct_bid,
    gossip_verified_bid::{
        builder_exit_requested_for_fork, verify_bid_slot_with_tolerance, verify_pq_bid_ptc_deadline,
    },
    payload_bid_cache::BidParent,
};
use super::*;
use crate::{BeaconChain, BeaconChainTypes, inclusion_list_store::NativeILBuilderView};
use tree_hash::TreeHash;
use types::{
    ExecutionBlockHash, ExecutionRequestsGloas, ProposerPreferences, SignedProposerPreferencesGloas,
};

/// Preferences here must come from the independently authenticated native cache.
/// The legacy wrapper is only an argument projection for shared consistency
/// checks: its BLS signature is never used to grant any preference authority.
#[allow(clippy::too_many_arguments)]
pub(crate) fn verify_covered_native_candidate<E: EthSpec>(
    signed_bid: &SignedExecutionPayloadBid<E>,
    coverage_cache: &NativeCoverageCache,
    context: &NativeCoverageContext<'_, E>,
    view: &NativeILBuilderView,
    preferences: &ProposerPreferences,
    execution_parent: ExecutionBlockHash,
    parent_gas_limit: u64,
    parent_requests: &ExecutionRequestsGloas<E>,
) -> Result<(), NativeCoverageError> {
    let bid = signed_bid.message();
    if bid.builder_index() == BUILDER_INDEX_SELF_BUILD || bid.execution_payment() != 0 {
        return Err(NativeCoverageError::Scope(
            "native gossip candidate role/payment",
        ));
    }
    let proposer = context
        .proposal_state
        .get_beacon_proposer_index(context.proposal_state.slot(), context.spec)
        .map_err(|error| NativeCoverageError::State(format!("selection proposer: {error:?}")))?;
    if preferences.proposal_slot != context.proposal_state.slot()
        || preferences.validator_index != proposer as u64
    {
        return Err(NativeCoverageError::Scope("selection preference duty"));
    }
    let coverage = coverage_cache
        .get(bid.slot(), context.parent_root, bid.tree_hash_root())
        .ok_or(NativeCoverageError::Scope(
            "native candidate has no authenticated coverage",
        ))?;
    if !view.matches_claim(&coverage.signed().message) {
        return Err(NativeCoverageError::Scope(
            "native candidate does not cover current complete originals",
        ));
    }
    coverage.verify_bound_bid(signed_bid, context)?;
    let projected = SignedProposerPreferencesGloas {
        message: preferences.clone(),
        signature: bls::Signature::empty(),
    };
    verify_direct_bid(
        signed_bid,
        context.proposal_state.slot(),
        execution_parent,
        context.parent_root,
        parent_gas_limit,
        &Default::default(),
        &projected,
        context.proposal_state,
        context.spec,
    )
    .map_err(NativeCoverageError::Bid)?;
    let builder = context
        .proposal_state
        .get_builder(bid.builder_index())
        .map_err(|error| NativeCoverageError::State(format!("selection builder: {error:?}")))?;
    if builder_exit_requested_for_fork(
        builder,
        parent_requests,
        context.proposal_state.fork_name_unchecked(),
    ) {
        return Err(NativeCoverageError::Scope(
            "selected parent exits the builder",
        ));
    }
    Ok(())
}

impl<T: BeaconChainTypes> BeaconChain<T> {
    /// Called on a blocking production worker with the actual selected parent
    /// advanced to the duty slot. Missing local evidence yields no external bid.
    pub(crate) fn select_native_covered_bid(
        &self,
        state: &BeaconState<T::EthSpec>,
        parent_root: Hash256,
        execution_parent: types::ExecutionBlockHash,
        parent_requests: &ExecutionRequestsGloas<T::EthSpec>,
        only: Option<&Arc<SignedExecutionPayloadBid<T::EthSpec>>>,
    ) -> Result<Option<Arc<SignedExecutionPayloadBid<T::EthSpec>>>, NativeCoverageError> {
        if !self.spec.consensus_profile.requires_native_il_materials()
            || state.fork_name_unchecked() != ForkName::Pq022
        {
            return Ok(None);
        }
        let slot = state.slot();
        verify_bid_slot_with_tolerance(
            slot,
            &self.slot_clock,
            self.spec.maximum_gossip_clock_disparity(),
        )
        .map_err(NativeCoverageError::Bid)?;
        verify_pq_bid_ptc_deadline(ForkName::Pq022, slot, &self.slot_clock, &self.spec)
            .map_err(NativeCoverageError::Bid)?;
        self.native_coverage_parent(slot, parent_root)
            .map_err(|error| NativeCoverageError::State(format!("selection parent: {error:?}")))?;
        let preferences_root = state
            .proposer_shuffling_decision_root_at_epoch(
                state.current_epoch(),
                parent_root,
                &self.spec,
            )
            .map_err(|error| {
                NativeCoverageError::State(format!("selection preferences dependency: {error:?}"))
            })?;
        let Some(preferences) = self
            .pq022_proposer_preferences
            .lock()
            .get(&(slot, preferences_root))
            .cloned()
        else {
            return Ok(None);
        };
        let Some(parent_gas_limit) = self
            .known_parent_execution_gas_limit(execution_parent, parent_root)
            .map_err(|error| {
                NativeCoverageError::State(format!("parent execution gas: {error:?}"))
            })?
        else {
            return Ok(None);
        };
        let view = self
            .native_builder_inclusion_view(parent_root, slot)
            .map_err(|error| {
                NativeCoverageError::State(format!("selection material view: {error:?}"))
            })?;
        let (committee, dependent_root) = self
            .inclusion_list_committee(parent_root, view.inclusion_list_slot)
            .map_err(|error| {
                NativeCoverageError::State(format!("selection committee: {error:?}"))
            })?;
        let context = NativeCoverageContext {
            proposal_state: state,
            parent_root,
            dependent_root,
            committee: &committee,
            spec: &self.spec,
        };
        let candidates = match only {
            Some(bid) => vec![bid.clone()],
            None => self.gossip_verified_payload_bid_cache.native_candidates(
                slot,
                BidParent {
                    parent_block_hash: execution_parent,
                    parent_block_root: parent_root,
                },
            ),
        };
        for bid in candidates {
            if verify_covered_native_candidate(
                &bid,
                &self.native_il_coverage_cache,
                &context,
                &view,
                &preferences.message,
                execution_parent,
                parent_gas_limit,
                parent_requests,
            )
            .is_ok()
            {
                let builder =
                    state
                        .get_builder(bid.message().builder_index())
                        .map_err(|error| {
                            NativeCoverageError::State(format!("selection builder: {error:?}"))
                        })?;
                if !self.circuit_breaker.is_banned(&builder.pubkey, state, slot) {
                    return Ok(Some(bid));
                }
            }
        }
        Ok(None)
    }
}
