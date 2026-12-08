//! Bounded private native builder snapshots. Reading these inputs never creates
//! an IL, bid or execution verdict, and does not consume any XMSS signing leaf.
use super::gloas::get_parent_withdrawals;
use crate::payload_bid_verification::{
    gossip_verified_bid::{builder_exit_requested_for_fork, verify_bid_slot_with_tolerance},
    native_coverage::{NativeCoverageError, ingress::NativeCoverageIngressError},
};
use crate::{BeaconChain, BeaconChainTypes};
use eth2::native_builder::{NativeBuilderInputs8288, NativeBuilderObservedBid8288};
use std::{sync::Arc, time::Duration};
use tree_hash::TreeHash;
use types::{ForkName, Hash256, Slot, consts::gloas::PAYLOAD_BUILDER_VERSION};

type Error = NativeCoverageIngressError;
#[cfg(test)]
mod tests;
fn unavailable(message: impl Into<String>) -> Error {
    Error::Unavailable(message.into())
}
fn local(context: &str, error: impl std::fmt::Debug) -> Error {
    unavailable(format!("native builder {context}: {error:?}"))
}

impl<T: BeaconChainTypes> BeaconChain<T> {
    fn native_builder_parent_choice(&self, parent: Hash256, slot: Slot) -> Result<bool, Error> {
        self.native_coverage_parent(slot, parent)?;
        let head = self.canonical_head.cached_head();
        let fork_choice = self.canonical_head.fork_choice_read_lock();
        let status = if parent == head.head_block_root() {
            head.head_payload_status()
        } else {
            fork_choice
                .get_canonical_payload_status(&parent, &self.spec)
                .map_err(|error| local("parent payload status", error))?
        };
        fork_choice
            .should_build_on_full(&parent, status, slot, &self.spec)
            .map_err(|error| local("parent payload choice", error))
    }

    fn native_builder_snapshot(
        &self,
        slot: Slot,
        builder_index: u64,
        bid_value_gwei: u64,
        parent: Hash256,
    ) -> Result<NativeBuilderInputs8288, Error> {
        verify_bid_slot_with_tolerance(
            slot,
            &self.slot_clock,
            self.spec.maximum_gossip_clock_disparity(),
        )
        .map_err(|error| local("slot window", error))?;
        if slot == Slot::new(0) || !self.spec.consensus_profile.requires_native_il_materials() {
            return Err(NativeCoverageError::ProfileRequired.into());
        }
        let state = self.native_parent_proposal_state(parent, slot)?;
        if state.fork_name_unchecked() != ForkName::Pq022 {
            return Err(NativeCoverageError::ProfileRequired.into());
        }
        let parent_is_full = self.native_builder_parent_choice(parent, slot)?;
        let parent_bid = state
            .latest_execution_payload_bid()
            .map_err(|error| local("parent bid", error))?;
        let parent_block_hash = if parent_is_full {
            parent_bid.block_hash()
        } else {
            parent_bid.parent_block_hash()
        };
        let parent_gas_limit = self
            .known_parent_execution_gas_limit(parent_block_hash, parent)
            .map_err(|error| local("parent execution gas", error))?
            .ok_or_else(|| unavailable("native builder parent execution gas unavailable"))?;
        let parent_envelope = if parent_is_full {
            self.store
                .get_payload_envelope_summary(&parent)
                .map_err(|error| local("parent envelope", error))?
                .map(Arc::new)
        } else {
            None
        };
        if parent_is_full && parent != self.genesis_block_root && parent_envelope.is_none() {
            return Err(unavailable(
                "native builder full parent envelope unavailable",
            ));
        }
        let withdrawals = get_parent_withdrawals(
            self,
            &state,
            parent,
            parent_block_hash,
            parent_envelope.clone(),
        )
        .map_err(|error| local("withdrawals", error))?;
        let preferences_root = state
            .proposer_shuffling_decision_root_at_epoch(state.current_epoch(), parent, &self.spec)
            .map_err(|error| local("preferences dependency", error))?;
        let preferences = self
            .pq022_proposer_preferences
            .lock()
            .get(&(slot, preferences_root))
            .cloned()
            .ok_or_else(|| unavailable("native builder preferences unavailable"))?;
        let proposer_index = state
            .get_beacon_proposer_index(slot, &self.spec)
            .map_err(|error| local("proposer", error))? as u64;
        if preferences.message.validator_index != proposer_index
            || preferences.message.dependent_root != preferences_root
        {
            return Err(NativeCoverageError::Scope("native builder preference scope").into());
        }
        let builder = state
            .get_builder(builder_index)
            .map_err(|_| unavailable("native builder is not registered"))?;
        if builder.version != PAYLOAD_BUILDER_VERSION {
            return Err(
                NativeCoverageError::Scope("native builder is not a payload builder").into(),
            );
        }
        let parent_exits_builder = if let Some(envelope) = parent_envelope.as_ref() {
            let requests = self
                .load_current_parent_requests(parent, envelope, ForkName::Pq022)
                .map_err(|error| local("parent requests", error))?;
            let types::ExecutionRequests::Pq022(requests) = requests else {
                return Err(unavailable("native builder parent request schema"));
            };
            builder_exit_requested_for_fork(builder, &requests.common_requests(), ForkName::Pq022)
        } else {
            false
        };
        let view = self
            .native_builder_inclusion_view(parent, slot)
            .map_err(|error| local("complete IL view", error))?;
        let transactions = types::ProgressiveTransactions::new(view.material.transactions)
            .map_err(|error| local("IL transactions", error))?;
        let materials = view
            .material
            .materials
            .try_into()
            .map_err(|error| local("IL material count", error))?;
        let parameters = self
            .canonical_head
            .cached_head()
            .forkchoice_update_parameters();
        let highest_bid = self
            .gossip_verified_payload_bid_cache
            .get_highest_bid(
                slot,
                crate::payload_bid_verification::payload_bid_cache::BidParent {
                    parent_block_hash,
                    parent_block_root: parent,
                },
            )
            .map(|bid| NativeBuilderObservedBid8288 {
                builder_index: bid.message().builder_index(),
                value_gwei: bid.message().value(),
                bid_root: bid.message().tree_hash_root(),
            });
        let timestamp = state_processing::per_block_processing::compute_timestamp_at_slot(
            &state, slot, &self.spec,
        )
        .map_err(|error| local("timestamp", error))?;
        Ok(NativeBuilderInputs8288 {
            consensus_profile: self.spec.consensus_profile,
            genesis_validators_root: state.genesis_validators_root(),
            fork: state.fork().clone(),
            slot,
            proposer_index,
            builder_index,
            builder_pubkey: builder.pubkey,
            builder_execution_address: builder.execution_address,
            builder_active: state
                .is_active_builder(builder_index, &self.spec)
                .map_err(|error| local("builder activity", error))?,
            builder_balance_gwei: builder.balance,
            bid_value_gwei,
            can_cover_bid: state
                .can_builder_cover_bid(builder_index, bid_value_gwei, &self.spec)
                .map_err(|error| local("builder collateral", error))?,
            parent_exits_builder,
            builder_banned: self
                .circuit_breaker
                .is_banned(&builder.pubkey, &state, slot),
            highest_bid,
            parent_block_root: parent,
            parent_block_hash,
            parent_is_full,
            parent_gas_limit,
            safe_block_hash: parameters.justified_hash.unwrap_or_default(),
            finalized_block_hash: parameters.finalized_hash.unwrap_or_default(),
            timestamp,
            prev_randao: *state
                .get_randao_mix(state.current_epoch())
                .map_err(|error| local("randao", error))?,
            fee_recipient: preferences.message.fee_recipient,
            target_gas_limit: preferences.message.target_gas_limit,
            withdrawals,
            inclusion_list_slot: view.inclusion_list_slot,
            dependent_root: view.dependent_root,
            committee_bits: view.committee_bits,
            inclusion_list_roots: view.inclusion_list_roots,
            inclusion_list_transactions: transactions,
            inclusion_list_materials: materials,
        })
    }

    /// Recheck only the snapshot's chain/slot/parent scope. This grants no
    /// builder, material or EL authority. Call on a blocking worker.
    pub fn check_native_builder_input_scope(
        &self,
        inputs: &NativeBuilderInputs8288,
    ) -> Result<(), Error> {
        if !self.spec.consensus_profile.requires_native_il_materials()
            || inputs.consensus_profile != self.spec.consensus_profile
            || inputs.genesis_validators_root != self.genesis_validators_root
            || inputs.fork.current_version != self.spec.pq_fork_version
        {
            return Err(NativeCoverageError::Scope("native builder input chain/fork").into());
        }
        verify_bid_slot_with_tolerance(
            inputs.slot,
            &self.slot_clock,
            self.spec.maximum_gossip_clock_disparity(),
        )
        .map_err(|error| local("fresh input window", error))?;
        if self.native_builder_parent_choice(inputs.parent_block_root, inputs.slot)?
            != inputs.parent_is_full
        {
            return Err(unavailable("native builder parent payload choice changed"));
        }
        Ok(())
    }

    /// Precomputation may start before PTC due; bid/coverage publication still
    /// follows the unchanged PTC admission gate. An inactive builder is reported
    /// honestly and the signer must wait for actual finalized activation.
    pub async fn native_builder_inputs(
        self: &Arc<Self>,
        slot: Slot,
        builder_index: u64,
        bid_value_gwei: u64,
        parent: Option<Hash256>,
    ) -> Result<(NativeBuilderInputs8288, tokio::sync::OwnedSemaphorePermit), Error> {
        if !self.spec.consensus_profile.requires_native_il_materials() || slot == Slot::new(0) {
            return Err(NativeCoverageError::ProfileRequired.into());
        }
        let admission = self
            .native_il_coverage_cache
            .reserve_builder_inputs()
            .map_err(|_| unavailable("native builder input capacity"))?;
        let (_, workers) = self.inclusion_list_store.read().native_validation_limits();
        let work = tokio::time::timeout(Duration::from_secs(8), workers.acquire_owned())
            .await
            .map_err(|_| unavailable("native builder input queue deadline"))?
            .map_err(|_| unavailable("native builder input worker closed"))?;
        let chain = self.clone();
        let snapshot = self.spawn_blocking_handle(
            move || {
                let _work = work;
                let parent =
                    parent.unwrap_or_else(|| chain.canonical_head.cached_head().head_block_root());
                let inputs =
                    chain.native_builder_snapshot(slot, builder_index, bid_value_gwei, parent)?;
                Ok::<_, Error>((inputs, admission))
            },
            "native_builder_inputs",
        );
        let (inputs, admission) = tokio::time::timeout(Duration::from_secs(8), snapshot)
            .await
            .map_err(|_| unavailable("native builder input work deadline"))?
            .map_err(|error| local("input worker task", error))??;
        // No state/IL-store locks survive the worker or an await. A stale branch
        // or changed FULL/EMPTY choice cannot masquerade as current build input.
        let chain = self.clone();
        let parent = inputs.parent_block_root;
        let expected = inputs.parent_is_full;
        let freshness = self.spawn_blocking_handle(
            move || {
                verify_bid_slot_with_tolerance(
                    slot,
                    &chain.slot_clock,
                    chain.spec.maximum_gossip_clock_disparity(),
                )
                .map_err(|error| local("fresh input window", error))?;
                if chain.native_builder_parent_choice(parent, slot)? != expected {
                    return Err(unavailable("native builder parent payload choice changed"));
                }
                Ok::<_, Error>(admission)
            },
            "native_builder_inputs_freshness",
        );
        let admission = tokio::time::timeout(Duration::from_secs(8), freshness)
            .await
            .map_err(|_| unavailable("native builder freshness deadline"))?
            .map_err(|error| local("fresh input task", error))??;
        // The HTTP response retains this lease inside its owned Bytes until the
        // last transport clone is dropped, including slow/canceled readers.
        Ok((inputs, admission))
    }
}
