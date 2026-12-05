//! Explicit EIP-8483 predecessor for the pinned Gloas-based 66f143ec/0e087acf profile.
//! The newer Heze-based 2f2bf7128c profile needs its own gapped state schema.
use types::{
    BeaconState, BeaconStateEip8483, BeaconStateError as Error, BeaconStateGloas, ChainSpec,
    EthSpec, Fork,
};

pub fn upgrade_to_eip8483<E: EthSpec>(
    state: &mut BeaconState<E>,
    spec: &ChainSpec,
) -> Result<(), Error> {
    let post = upgrade_state_to_eip8483(state, spec)?;
    *state = post;
    Ok(())
}

pub fn upgrade_state_to_eip8483<E: EthSpec>(
    state: &BeaconState<E>,
    spec: &ChainSpec,
) -> Result<BeaconState<E>, Error> {
    let pre = state.as_gloas()?;
    Ok(BeaconState::Eip8483(BeaconStateEip8483 {
        genesis_time: pre.genesis_time.clone(),
        genesis_validators_root: pre.genesis_validators_root.clone(),
        slot: pre.slot.clone(),
        fork: Fork {
            previous_version: pre.fork.current_version,
            current_version: spec.eip8483_fork_version,
            epoch: state.current_epoch(),
        },
        latest_block_header: pre.latest_block_header.clone(),
        block_roots: pre.block_roots.clone(),
        state_roots: pre.state_roots.clone(),
        historical_roots: pre.historical_roots.clone(),
        eth1_data: pre.eth1_data.clone(),
        eth1_data_votes: pre.eth1_data_votes.clone(),
        eth1_deposit_index: pre.eth1_deposit_index.clone(),
        validators: pre.validators.clone(),
        balances: pre.balances.clone(),
        randao_mixes: pre.randao_mixes.clone(),
        slashings: pre.slashings.clone(),
        previous_epoch_participation: pre.previous_epoch_participation.clone(),
        current_epoch_participation: pre.current_epoch_participation.clone(),
        justification_bits: pre.justification_bits.clone(),
        previous_justified_checkpoint: pre.previous_justified_checkpoint.clone(),
        current_justified_checkpoint: pre.current_justified_checkpoint.clone(),
        finalized_checkpoint: pre.finalized_checkpoint.clone(),
        inactivity_scores: pre.inactivity_scores.clone(),
        current_sync_committee: pre.current_sync_committee.clone(),
        next_sync_committee: pre.next_sync_committee.clone(),
        latest_execution_payload_bid: pre.latest_execution_payload_bid.clone(),
        next_withdrawal_index: pre.next_withdrawal_index.clone(),
        next_withdrawal_validator_index: pre.next_withdrawal_validator_index.clone(),
        historical_summaries: pre.historical_summaries.clone(),
        deposit_requests_start_index: pre.deposit_requests_start_index.clone(),
        deposit_balance_to_consume: pre.deposit_balance_to_consume.clone(),
        exit_balance_to_consume: pre.exit_balance_to_consume.clone(),
        earliest_exit_epoch: pre.earliest_exit_epoch.clone(),
        consolidation_balance_to_consume: pre.consolidation_balance_to_consume.clone(),
        earliest_consolidation_epoch: pre.earliest_consolidation_epoch.clone(),
        pending_deposits: pre.pending_deposits.clone(),
        pending_partial_withdrawals: pre.pending_partial_withdrawals.clone(),
        pending_consolidations: pre.pending_consolidations.clone(),
        proposer_lookahead: pre.proposer_lookahead.clone(),
        builders: pre.builders.clone(),
        next_withdrawal_builder_index: pre.next_withdrawal_builder_index.clone(),
        execution_payload_availability: pre.execution_payload_availability.clone(),
        builder_pending_payments: pre.builder_pending_payments.clone(),
        builder_pending_withdrawals: pre.builder_pending_withdrawals.clone(),
        latest_block_hash: pre.latest_block_hash.clone(),
        payload_expected_withdrawals: pre.payload_expected_withdrawals.clone(),
        ptc_window: pre.ptc_window.clone(),
        total_active_balance: pre.total_active_balance.clone(),
        progressive_balances_cache: pre.progressive_balances_cache.clone(),
        committee_caches: pre.committee_caches.clone(),
        pubkey_cache: pre.pubkey_cache.clone(),
        exit_cache: pre.exit_cache.clone(),
        slashings_cache: pre.slashings_cache.clone(),
        epoch_cache: pre.epoch_cache.clone(),
        validator_pq_registrations: Default::default(),
        builder_pq_registrations: Default::default(),
    }))
}

/// An in-memory adapter for the shared migration algorithm. Never persist this projection
/// or use its root as the predecessor's commitment; all registries retain their full BLS keys.
pub(super) fn project_gloas<E: EthSpec>(pre: &BeaconStateEip8483<E>) -> BeaconState<E> {
    BeaconState::Gloas(BeaconStateGloas {
        genesis_time: pre.genesis_time.clone(),
        genesis_validators_root: pre.genesis_validators_root.clone(),
        slot: pre.slot.clone(),
        fork: pre.fork.clone(),
        latest_block_header: pre.latest_block_header.clone(),
        block_roots: pre.block_roots.clone(),
        state_roots: pre.state_roots.clone(),
        historical_roots: pre.historical_roots.clone(),
        eth1_data: pre.eth1_data.clone(),
        eth1_data_votes: pre.eth1_data_votes.clone(),
        eth1_deposit_index: pre.eth1_deposit_index.clone(),
        validators: pre.validators.clone(),
        balances: pre.balances.clone(),
        randao_mixes: pre.randao_mixes.clone(),
        slashings: pre.slashings.clone(),
        previous_epoch_participation: pre.previous_epoch_participation.clone(),
        current_epoch_participation: pre.current_epoch_participation.clone(),
        justification_bits: pre.justification_bits.clone(),
        previous_justified_checkpoint: pre.previous_justified_checkpoint.clone(),
        current_justified_checkpoint: pre.current_justified_checkpoint.clone(),
        finalized_checkpoint: pre.finalized_checkpoint.clone(),
        inactivity_scores: pre.inactivity_scores.clone(),
        current_sync_committee: pre.current_sync_committee.clone(),
        next_sync_committee: pre.next_sync_committee.clone(),
        latest_execution_payload_bid: pre.latest_execution_payload_bid.clone(),
        next_withdrawal_index: pre.next_withdrawal_index.clone(),
        next_withdrawal_validator_index: pre.next_withdrawal_validator_index.clone(),
        historical_summaries: pre.historical_summaries.clone(),
        deposit_requests_start_index: pre.deposit_requests_start_index.clone(),
        deposit_balance_to_consume: pre.deposit_balance_to_consume.clone(),
        exit_balance_to_consume: pre.exit_balance_to_consume.clone(),
        earliest_exit_epoch: pre.earliest_exit_epoch.clone(),
        consolidation_balance_to_consume: pre.consolidation_balance_to_consume.clone(),
        earliest_consolidation_epoch: pre.earliest_consolidation_epoch.clone(),
        pending_deposits: pre.pending_deposits.clone(),
        pending_partial_withdrawals: pre.pending_partial_withdrawals.clone(),
        pending_consolidations: pre.pending_consolidations.clone(),
        proposer_lookahead: pre.proposer_lookahead.clone(),
        builders: pre.builders.clone(),
        next_withdrawal_builder_index: pre.next_withdrawal_builder_index.clone(),
        execution_payload_availability: pre.execution_payload_availability.clone(),
        builder_pending_payments: pre.builder_pending_payments.clone(),
        builder_pending_withdrawals: pre.builder_pending_withdrawals.clone(),
        latest_block_hash: pre.latest_block_hash.clone(),
        payload_expected_withdrawals: pre.payload_expected_withdrawals.clone(),
        ptc_window: pre.ptc_window.clone(),
        total_active_balance: pre.total_active_balance.clone(),
        progressive_balances_cache: pre.progressive_balances_cache.clone(),
        committee_caches: pre.committee_caches.clone(),
        pubkey_cache: pre.pubkey_cache.clone(),
        exit_cache: pre.exit_cache.clone(),
        slashings_cache: pre.slashings_cache.clone(),
        epoch_cache: pre.epoch_cache.clone(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::per_block_processing::{
        errors::BlockProcessingError, process_parent_execution_payload,
    };
    use ssz::Encode;
    use tree_hash::TreeHash;
    use types::{
        BeaconBlock, ExecutionBlockHash, ExecutionRequestsEip8483, ForkName, MinimalEthSpec, Slot,
    };
    type E = MinimalEthSpec;

    fn predecessor() -> (BeaconState<E>, ChainSpec) {
        let mut spec = ForkName::Gloas.make_genesis_spec(E::default_spec());
        let pre = BeaconState::<E>::from_ssz_bytes(
            include_bytes!("../../tests/fixtures/eip8483-fork-66f143ec/pre.ssz"),
            &spec,
        )
        .unwrap();
        spec.eip8483_fork_epoch = Some(pre.current_epoch());
        (pre, spec)
    }

    #[test]
    fn independent_selected_upgrade_preserves_complete_bytes_and_parent_bid() {
        let (pre, spec) = predecessor();
        let bid_root = pre.latest_execution_payload_bid().unwrap().tree_hash_root();
        let mut post = upgrade_state_to_eip8483(&pre, &spec).unwrap();
        assert_eq!(
            post.as_ssz_bytes(),
            include_bytes!("../../tests/fixtures/eip8483-fork-66f143ec/post.ssz")
        );
        assert_eq!(
            post.latest_execution_payload_bid()
                .unwrap()
                .tree_hash_root(),
            bid_root
        );
        let bytes = post.as_ssz_bytes();
        let mut reloaded = BeaconState::<E>::from_ssz_bytes(&bytes, &spec).unwrap();
        assert_eq!(
            post.canonical_root().unwrap(),
            reloaded.canonical_root().unwrap()
        );
        assert_eq!(reloaded.as_ssz_bytes(), bytes);
    }

    #[test]
    fn first_full_parent_checks_the_original_five_list_commitment() {
        let (pre, spec) = predecessor();
        let mut state = upgrade_state_to_eip8483(&pre, &spec).unwrap();
        let mut block =
            BeaconBlock::<E>::empty(&ForkName::Eip8483.make_genesis_spec(E::default_spec()));
        *block.slot_mut() = state.slot();
        block
            .as_eip8483_mut()
            .unwrap()
            .body
            .signed_execution_payload_bid
            .message
            .parent_block_hash = state.latest_execution_payload_bid().unwrap().block_hash();
        assert_ne!(
            ExecutionRequestsEip8483::<E>::default().tree_hash_root(),
            state
                .latest_execution_payload_bid()
                .unwrap()
                .execution_requests_root()
        );
        process_parent_execution_payload(&mut state, block.to_ref(), &spec).unwrap();
        assert_eq!(
            *state.latest_block_hash().unwrap(),
            ExecutionBlockHash::repeat_byte(0x42)
        );
        assert!(
            state
                .execution_payload_availability()
                .unwrap()
                .get(15)
                .unwrap()
        );
    }

    #[test]
    fn pre_fork_commitment_rejects_registration_injection_before_mutation() {
        let (pre, spec) = predecessor();
        let mut state = upgrade_state_to_eip8483(&pre, &spec).unwrap();
        let mut block =
            BeaconBlock::<E>::empty(&ForkName::Eip8483.make_genesis_spec(E::default_spec()));
        *block.slot_mut() = state.slot();
        let key = *state.get_bls_validator_pubkey_bytes(0).unwrap();
        let body = &mut block.as_eip8483_mut().unwrap().body;
        body.signed_execution_payload_bid.message.parent_block_hash =
            state.latest_execution_payload_bid().unwrap().block_hash();
        body.parent_execution_requests.validator_pq_registrations =
            ssz_types::ProgressiveVariableList::new(vec![types::ValidatorPqRegistrationRequest {
                source_address: types::Address::ZERO,
                validator_pubkey: key,
                pq_data: Default::default(),
            }])
            .unwrap();
        let before = state.as_ssz_bytes();
        assert_eq!(
            process_parent_execution_payload(&mut state, block.to_ref(), &spec),
            Err(BlockProcessingError::NonEmptyParentExecutionRequests)
        );
        assert_eq!(state.as_ssz_bytes(), before);
    }

    #[test]
    fn actual_exit_paths_remove_only_their_own_registrations() {
        use crate::{
            AllCaches, common::initiate_validator_exit,
            per_block_processing::process_operations::process_builder_exit_requests,
        };
        let (pre, spec) = predecessor();
        let mut state = upgrade_state_to_eip8483(&pre, &spec).unwrap();
        state.build_all_caches(&spec).unwrap();
        state.finalized_checkpoint_mut().epoch = types::Epoch::new(1);
        let builder_key = *state.get_bls_builder_pubkey_bytes(0).unwrap();
        let other_builder_key = *state.get_bls_builder_pubkey_bytes(1).unwrap();
        let address = state.get_builder(0).unwrap().execution_address;
        let predecessor = state.as_eip8483_mut().unwrap();
        for index in [0, 1] {
            predecessor
                .validator_pq_registrations
                .push(types::ValidatorPqRegistration {
                    validator_index: index,
                    pq_data: Default::default(),
                })
                .unwrap();
        }
        for key in [builder_key, other_builder_key] {
            predecessor
                .builder_pq_registrations
                .push(types::BuilderPqRegistration {
                    builder_pubkey: key,
                    pq_data: Default::default(),
                })
                .unwrap();
        }
        initiate_validator_exit(&mut state, 0, &spec).unwrap();
        process_builder_exit_requests(
            &mut state,
            &[types::BuilderExitRequest {
                source_address: address,
                pubkey: builder_key,
            }],
            &spec,
        )
        .unwrap();
        let predecessor = state.as_eip8483().unwrap();
        assert_eq!(predecessor.validator_pq_registrations.len(), 1);
        assert_eq!(
            predecessor
                .validator_pq_registrations
                .get(0)
                .unwrap()
                .validator_index,
            1
        );
        assert_eq!(predecessor.builder_pq_registrations.len(), 1);
        assert_eq!(
            predecessor
                .builder_pq_registrations
                .get(0)
                .unwrap()
                .builder_pubkey,
            other_builder_key
        );
        assert_ne!(
            predecessor.validators.get(0).unwrap().exit_epoch,
            spec.far_future_epoch
        );
        assert_ne!(
            predecessor.builders.get(0).unwrap().withdrawable_epoch,
            spec.far_future_epoch
        );
    }

    #[test]
    fn post_fork_parent_requires_the_extended_commitment() {
        let (pre, spec) = predecessor();
        let mut state = upgrade_state_to_eip8483(&pre, &spec).unwrap();
        *state.slot_mut() = Slot::new(17);
        state
            .as_eip8483_mut()
            .unwrap()
            .latest_execution_payload_bid
            .slot = Slot::new(16);
        state.latest_block_header_mut().slot = Slot::new(16);
        let mut block =
            BeaconBlock::<E>::empty(&ForkName::Eip8483.make_genesis_spec(E::default_spec()));
        *block.slot_mut() = state.slot();
        block
            .as_eip8483_mut()
            .unwrap()
            .body
            .signed_execution_payload_bid
            .message
            .parent_block_hash = state.latest_execution_payload_bid().unwrap().block_hash();
        assert!(matches!(
            process_parent_execution_payload(&mut state, block.to_ref(), &spec),
            Err(BlockProcessingError::ExecutionRequestsRootMismatch { .. })
        ));
        state
            .as_eip8483_mut()
            .unwrap()
            .latest_execution_payload_bid
            .execution_requests_root = ExecutionRequestsEip8483::<E>::default().tree_hash_root();
        process_parent_execution_payload(&mut state, block.to_ref(), &spec).unwrap();
    }
}
