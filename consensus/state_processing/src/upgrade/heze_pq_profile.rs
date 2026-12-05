//! Explicit adapters for the immutable Heze-based profile, never persisted as a selected-profile state.
//! Historical Gloas/FOCIL/PQ types and roots remain independent of these wire values.
use crate::per_block_processing::errors::BlockProcessingError;
use safe_arith::SafeArith;
use tree_hash::TreeHash;
use types::profiles::heze_pq::{
    BeaconStateEip8483Wire, BeaconStateHezeWire, BeaconStatePqWire, ExecutionRequestsEip8483Wire,
    ExecutionRequestsPqWire,
};
use types::{
    BeaconState, BeaconStateError, BeaconStateGloas, ChainSpec, DepositData, EthSpec, Fork,
    PendingDeposit,
};
use types::{Epoch, ExecutionBlockHash, ExecutionPayloadBidGloas};

pub fn upgrade_to_heze<E: EthSpec>(
    pre: &BeaconStateGloas<E>,
    fork_version: [u8; 4],
) -> BeaconStateHezeWire<E> {
    BeaconStateHezeWire {
        genesis_time: pre.genesis_time,
        genesis_validators_root: pre.genesis_validators_root,
        slot: pre.slot,
        fork: Fork {
            previous_version: pre.fork.current_version,
            current_version: fork_version,
            epoch: pre.slot.epoch(E::slots_per_epoch()),
        },
        latest_block_header: pre.latest_block_header.clone(),
        block_roots: pre.block_roots.clone(),
        state_roots: pre.state_roots.clone(),
        historical_roots: pre.historical_roots.clone(),
        validators: pre.validators.clone(),
        balances: pre.balances.clone(),
        randao_mixes: pre.randao_mixes.clone(),
        slashings: pre.slashings.clone(),
        previous_epoch_participation: pre.previous_epoch_participation.clone(),
        current_epoch_participation: pre.current_epoch_participation.clone(),
        justification_bits: pre.justification_bits.clone(),
        previous_justified_checkpoint: pre.previous_justified_checkpoint,
        current_justified_checkpoint: pre.current_justified_checkpoint,
        finalized_checkpoint: pre.finalized_checkpoint,
        inactivity_scores: pre.inactivity_scores.clone(),
        current_sync_committee: pre.current_sync_committee.clone(),
        next_sync_committee: pre.next_sync_committee.clone(),
        latest_block_hash: pre.latest_block_hash,
        next_withdrawal_index: pre.next_withdrawal_index,
        next_withdrawal_validator_index: pre.next_withdrawal_validator_index,
        historical_summaries: pre.historical_summaries.clone(),
        deposit_balance_to_consume: pre.deposit_balance_to_consume,
        exit_balance_to_consume: pre.exit_balance_to_consume,
        earliest_exit_epoch: pre.earliest_exit_epoch,
        consolidation_balance_to_consume: pre.consolidation_balance_to_consume,
        earliest_consolidation_epoch: pre.earliest_consolidation_epoch,
        pending_deposits: pre.pending_deposits.clone(),
        pending_partial_withdrawals: pre.pending_partial_withdrawals.clone(),
        pending_consolidations: pre.pending_consolidations.clone(),
        proposer_lookahead: pre.proposer_lookahead.clone(),
        builders: pre.builders.clone(),
        next_withdrawal_builder_index: pre.next_withdrawal_builder_index,
        execution_payload_availability: pre.execution_payload_availability.clone(),
        builder_pending_payments: pre.builder_pending_payments.clone(),
        builder_pending_withdrawals: pre.builder_pending_withdrawals.clone(),
        latest_execution_payload_bid: pre.latest_execution_payload_bid.clone(),
        payload_expected_withdrawals: pre.payload_expected_withdrawals.clone(),
        ptc_window: pre.ptc_window.clone(),
    }
}

pub fn upgrade_to_eip8483<E: EthSpec>(
    pre: &BeaconStateHezeWire<E>,
    fork_version: [u8; 4],
) -> BeaconStateEip8483Wire<E> {
    BeaconStateEip8483Wire {
        genesis_time: pre.genesis_time,
        genesis_validators_root: pre.genesis_validators_root,
        slot: pre.slot,
        fork: Fork {
            previous_version: pre.fork.current_version,
            current_version: fork_version,
            epoch: pre.slot.epoch(E::slots_per_epoch()),
        },
        latest_block_header: pre.latest_block_header.clone(),
        block_roots: pre.block_roots.clone(),
        state_roots: pre.state_roots.clone(),
        historical_roots: pre.historical_roots.clone(),
        validators: pre.validators.clone(),
        balances: pre.balances.clone(),
        randao_mixes: pre.randao_mixes.clone(),
        slashings: pre.slashings.clone(),
        previous_epoch_participation: pre.previous_epoch_participation.clone(),
        current_epoch_participation: pre.current_epoch_participation.clone(),
        justification_bits: pre.justification_bits.clone(),
        previous_justified_checkpoint: pre.previous_justified_checkpoint,
        current_justified_checkpoint: pre.current_justified_checkpoint,
        finalized_checkpoint: pre.finalized_checkpoint,
        inactivity_scores: pre.inactivity_scores.clone(),
        current_sync_committee: pre.current_sync_committee.clone(),
        next_sync_committee: pre.next_sync_committee.clone(),
        latest_block_hash: pre.latest_block_hash,
        next_withdrawal_index: pre.next_withdrawal_index,
        next_withdrawal_validator_index: pre.next_withdrawal_validator_index,
        historical_summaries: pre.historical_summaries.clone(),
        deposit_balance_to_consume: pre.deposit_balance_to_consume,
        exit_balance_to_consume: pre.exit_balance_to_consume,
        earliest_exit_epoch: pre.earliest_exit_epoch,
        consolidation_balance_to_consume: pre.consolidation_balance_to_consume,
        earliest_consolidation_epoch: pre.earliest_consolidation_epoch,
        pending_deposits: pre.pending_deposits.clone(),
        pending_partial_withdrawals: pre.pending_partial_withdrawals.clone(),
        pending_consolidations: pre.pending_consolidations.clone(),
        proposer_lookahead: pre.proposer_lookahead.clone(),
        builders: pre.builders.clone(),
        next_withdrawal_builder_index: pre.next_withdrawal_builder_index,
        execution_payload_availability: pre.execution_payload_availability.clone(),
        builder_pending_payments: pre.builder_pending_payments.clone(),
        builder_pending_withdrawals: pre.builder_pending_withdrawals.clone(),
        latest_execution_payload_bid: pre.latest_execution_payload_bid.clone(),
        payload_expected_withdrawals: pre.payload_expected_withdrawals.clone(),
        ptc_window: pre.ptc_window.clone(),
        validator_pq_registrations: Default::default(),
        builder_pq_registrations: Default::default(),
    }
}

/// Run the existing authenticated-registration migration against an explicit temporary
/// metadata projection, then return only the native gapped profile value. The projection
/// is neither stored nor used as the profile's SSZ commitment.
pub fn upgrade_to_pq<E: EthSpec>(
    pre: &BeaconStateEip8483Wire<E>,
    spec: &ChainSpec,
) -> Result<BeaconStatePqWire<E>, BeaconStateError> {
    let mut projected = project_gloas(pre);
    let validators = pre
        .validator_pq_registrations
        .iter()
        .cloned()
        .collect::<Vec<_>>();
    let builders = pre
        .builder_pq_registrations
        .iter()
        .cloned()
        .collect::<Vec<_>>();
    let mut post = super::pq::upgrade_state_to_pq_with_registrations(
        &mut projected,
        &validators,
        &builders,
        spec,
    )?;
    // Settle list/vector mutations before exposing a cache-free wire commitment.
    post.apply_pending_mutations()?;
    let post = post.as_pq()?;
    Ok(BeaconStatePqWire {
        genesis_time: post.genesis_time,
        genesis_validators_root: post.genesis_validators_root,
        slot: post.slot,
        fork: post.fork,
        latest_block_header: post.latest_block_header.clone(),
        block_roots: post.block_roots.clone(),
        state_roots: post.state_roots.clone(),
        historical_roots: post.historical_roots.clone(),
        validators: post.validators.clone(),
        balances: post.balances.clone(),
        randao_mixes: post.randao_mixes.clone(),
        slashings: post.slashings.clone(),
        previous_epoch_participation: post.previous_epoch_participation.clone(),
        current_epoch_participation: post.current_epoch_participation.clone(),
        justification_bits: post.justification_bits.clone(),
        previous_justified_checkpoint: post.previous_justified_checkpoint,
        current_justified_checkpoint: post.current_justified_checkpoint,
        finalized_checkpoint: post.finalized_checkpoint,
        inactivity_scores: post.inactivity_scores.clone(),
        latest_block_hash: post.latest_block_hash,
        next_withdrawal_index: post.next_withdrawal_index,
        next_withdrawal_validator_index: post.next_withdrawal_validator_index,
        historical_summaries: post.historical_summaries.clone(),
        deposit_balance_to_consume: post.deposit_balance_to_consume,
        exit_balance_to_consume: post.exit_balance_to_consume,
        earliest_exit_epoch: post.earliest_exit_epoch,
        consolidation_balance_to_consume: post.consolidation_balance_to_consume,
        earliest_consolidation_epoch: post.earliest_consolidation_epoch,
        pending_deposits: post.pending_deposits.clone(),
        pending_partial_withdrawals: post.pending_partial_withdrawals.clone(),
        pending_consolidations: post.pending_consolidations.clone(),
        proposer_lookahead: post.proposer_lookahead.clone(),
        builders: post.builders.clone(),
        next_withdrawal_builder_index: post.next_withdrawal_builder_index,
        execution_payload_availability: post.execution_payload_availability.clone(),
        builder_pending_payments: post.builder_pending_payments.clone(),
        builder_pending_withdrawals: post.builder_pending_withdrawals.clone(),
        latest_execution_payload_bid: post.latest_execution_payload_bid.clone(),
        payload_expected_withdrawals: post.payload_expected_withdrawals.clone(),
        ptc_window: post.ptc_window.clone(),
        validator_preregistrations: post.validator_preregistrations.clone(),
        builder_preregistrations: post.builder_preregistrations.clone(),
        aggregation_committee_window: post.aggregation_committee_window.clone(),
    })
}

/// Apply EIP-8365 admission in the explicit Heze profile. The pending queue's
/// churn/dequeue lifecycle is handled separately; the submission slot does not
/// grandfather a new validator with BLS withdrawal credentials.
pub fn apply_pending_deposit<E: EthSpec>(
    state: &mut BeaconStateHezeWire<E>,
    deposit: &PendingDeposit,
    spec: &ChainSpec,
) -> Result<(), BeaconStateError> {
    // Full BLS identity is required: projected metadata is not a deposit key.
    let existing = state
        .validators
        .iter()
        .position(|validator| validator.bls_pubkey() == &deposit.pubkey);
    let data = DepositData {
        pubkey: deposit.pubkey,
        withdrawal_credentials: deposit.withdrawal_credentials,
        amount: deposit.amount,
        signature: deposit.signature.clone(),
    };
    if existing.is_none()
        && (deposit.withdrawal_credentials.as_slice().first()
            == Some(&spec.bls_withdrawal_prefix_byte)
            || crate::per_block_processing::is_valid_deposit_signature(&data, spec).is_err())
    {
        return Ok(());
    }

    // Reuse the native legacy registry insertion and parallel-array updates.
    // This temporary projection is never persisted or used as a commitment.
    let mut projected = project_gloas(&upgrade_to_eip8483(state, state.fork.current_version));
    *projected.fork_mut() = state.fork;
    if let Some(index) = existing {
        projected
            .get_balance_mut(index)?
            .safe_add_assign(deposit.amount)?;
    } else {
        projected.add_validator_from_deposit(&data, deposit.amount, spec)?;
    }
    projected.apply_pending_mutations()?;
    let mut post = upgrade_to_heze(projected.as_gloas()?, state.fork.current_version);
    post.fork = state.fork;
    *state = post;
    Ok(())
}

/// Validate only the deferred request commitment for the explicit current PQ
/// profile. Applying the parent's execution effects remains a separate step.
pub fn validate_parent_execution_requests<E: EthSpec>(
    requests: &ExecutionRequestsPqWire<E>,
    parent_bid: &ExecutionPayloadBidGloas<E>,
    child_parent_hash: ExecutionBlockHash,
    pq_fork_epoch: Epoch,
) -> Result<(), BlockProcessingError> {
    if child_parent_hash != parent_bid.block_hash {
        let empty = requests.deposits.is_empty()
            && requests.withdrawals.is_empty()
            && requests.consolidations.is_empty()
            && requests.builder_deposits.is_empty()
            && requests.builder_exits.is_empty()
            && requests.validator_pq_registrations.is_empty()
            && requests.builder_pq_registrations.is_empty()
            && requests.validator_preregistrations.is_empty()
            && requests.builder_preregistrations.is_empty()
            && requests.voluntary_exits.is_empty();
        return if empty {
            Ok(())
        } else {
            Err(BlockProcessingError::NonEmptyParentExecutionRequests)
        };
    }
    let found = if parent_bid.slot.epoch(E::slots_per_epoch()) < pq_fork_epoch {
        if !requests.validator_preregistrations.is_empty()
            || !requests.builder_preregistrations.is_empty()
            || !requests.voluntary_exits.is_empty()
        {
            return Err(BlockProcessingError::NonEmptyParentExecutionRequests);
        }
        // These concrete common request types have identical SSZ layouts in
        // both profiles. Retain registrations 5/6 in the predecessor root.
        ExecutionRequestsEip8483Wire::<E> {
            deposits: requests.deposits.clone(),
            withdrawals: requests.withdrawals.clone(),
            consolidations: requests.consolidations.clone(),
            builder_deposits: requests.builder_deposits.clone(),
            builder_exits: requests.builder_exits.clone(),
            validator_pq_registrations: requests.validator_pq_registrations.clone(),
            builder_pq_registrations: requests.builder_pq_registrations.clone(),
        }
        .tree_hash_root()
    } else {
        requests.tree_hash_root()
    };
    if found != parent_bid.execution_requests_root {
        return Err(BlockProcessingError::ExecutionRequestsRootMismatch {
            expected: parent_bid.execution_requests_root,
            found,
        });
    }
    Ok(())
}

fn project_gloas<E: EthSpec>(pre: &BeaconStateEip8483Wire<E>) -> BeaconState<E> {
    BeaconState::Gloas(BeaconStateGloas {
        genesis_time: pre.genesis_time,
        genesis_validators_root: pre.genesis_validators_root,
        slot: pre.slot,
        fork: pre.fork,
        latest_block_header: pre.latest_block_header.clone(),
        block_roots: pre.block_roots.clone(),
        state_roots: pre.state_roots.clone(),
        historical_roots: pre.historical_roots.clone(),
        eth1_data: Default::default(),
        eth1_data_votes: Default::default(),
        eth1_deposit_index: Default::default(),
        validators: pre.validators.clone(),
        balances: pre.balances.clone(),
        randao_mixes: pre.randao_mixes.clone(),
        slashings: pre.slashings.clone(),
        previous_epoch_participation: pre.previous_epoch_participation.clone(),
        current_epoch_participation: pre.current_epoch_participation.clone(),
        justification_bits: pre.justification_bits.clone(),
        previous_justified_checkpoint: pre.previous_justified_checkpoint,
        current_justified_checkpoint: pre.current_justified_checkpoint,
        finalized_checkpoint: pre.finalized_checkpoint,
        inactivity_scores: pre.inactivity_scores.clone(),
        current_sync_committee: pre.current_sync_committee.clone(),
        next_sync_committee: pre.next_sync_committee.clone(),
        latest_block_hash: pre.latest_block_hash,
        next_withdrawal_index: pre.next_withdrawal_index,
        next_withdrawal_validator_index: pre.next_withdrawal_validator_index,
        historical_summaries: pre.historical_summaries.clone(),
        deposit_requests_start_index: Default::default(),
        deposit_balance_to_consume: pre.deposit_balance_to_consume,
        exit_balance_to_consume: pre.exit_balance_to_consume,
        earliest_exit_epoch: pre.earliest_exit_epoch,
        consolidation_balance_to_consume: pre.consolidation_balance_to_consume,
        earliest_consolidation_epoch: pre.earliest_consolidation_epoch,
        pending_deposits: pre.pending_deposits.clone(),
        pending_partial_withdrawals: pre.pending_partial_withdrawals.clone(),
        pending_consolidations: pre.pending_consolidations.clone(),
        proposer_lookahead: pre.proposer_lookahead.clone(),
        builders: pre.builders.clone(),
        next_withdrawal_builder_index: pre.next_withdrawal_builder_index,
        execution_payload_availability: pre.execution_payload_availability.clone(),
        builder_pending_payments: pre.builder_pending_payments.clone(),
        builder_pending_withdrawals: pre.builder_pending_withdrawals.clone(),
        latest_execution_payload_bid: pre.latest_execution_payload_bid.clone(),
        payload_expected_withdrawals: pre.payload_expected_withdrawals.clone(),
        ptc_window: pre.ptc_window.clone(),
        total_active_balance: Default::default(),
        committee_caches: Default::default(),
        progressive_balances_cache: Default::default(),
        pubkey_cache: Default::default(),
        exit_cache: Default::default(),
        slashings_cache: Default::default(),
        epoch_cache: Default::default(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use ssz::{Decode, Encode};
    use types::profiles::heze_pq::*;
    use types::{ForkName, Hash256, MinimalEthSpec};
    type E = MinimalEthSpec;

    fn assert_wire<T: Decode + Encode + TreeHash>(bytes: &[u8], expected_root: &str) -> T {
        let value = T::from_ssz_bytes(bytes).unwrap();
        assert_eq!(value.as_ssz_bytes(), bytes);
        assert_eq!(
            value.tree_hash_root(),
            expected_root.trim().parse::<Hash256>().unwrap()
        );
        value
    }

    #[test]
    fn current_pq_parent_commitments_match_independent_acceptance() {
        let directory = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/pq-parent-2f2bf7128c");
        let manifest: serde_json::Value = serde_json::from_str(include_str!(
            "../../tests/fixtures/pq-parent-2f2bf7128c/manifest.json"
        ))
        .unwrap();
        assert_eq!(manifest["cases"].as_object().unwrap().len(), 9);
        for (name, case) in manifest["cases"].as_object().unwrap() {
            let read = |suffix: &str| {
                std::fs::read(directory.join(format!("{name}.{suffix}.ssz"))).unwrap()
            };
            let requests = assert_wire::<ExecutionRequestsPqWire<E>>(
                &read("requests"),
                case["requests"]["root"].as_str().unwrap(),
            );
            let parent = assert_wire::<ExecutionPayloadBidGloas<E>>(
                &read("bid"),
                case["bid"]["root"].as_str().unwrap(),
            );
            let result = validate_parent_execution_requests(
                &requests,
                &parent,
                case["child_parent_hash"].as_str().unwrap().parse().unwrap(),
                Epoch::new(manifest["pq_fork_epoch"].as_u64().unwrap()),
            );
            assert_eq!(
                result.is_ok(),
                case["accepted"].as_bool().unwrap(),
                "{name}: {result:?}"
            );
            if name.contains("wrong-") {
                assert!(matches!(
                    result,
                    Err(BlockProcessingError::ExecutionRequestsRootMismatch { .. })
                ));
            } else if !case["accepted"].as_bool().unwrap() {
                assert!(matches!(
                    result,
                    Err(BlockProcessingError::NonEmptyParentExecutionRequests)
                ));
            }
        }
    }

    #[test]
    fn heze_deposit_admission_matches_independent_real_bls_states() {
        macro_rules! admission_case {
            ($name:literal) => {{
                let mut state = assert_wire::<BeaconStateHezeWire<E>>(
                    include_bytes!(concat!(
                        "../../tests/fixtures/heze-deposit-2f2bf7128c/",
                        $name,
                        ".pre.ssz"
                    )),
                    include_str!(concat!(
                        "../../tests/fixtures/heze-deposit-2f2bf7128c/",
                        $name,
                        ".pre.root"
                    )),
                );
                let deposit = assert_wire::<PendingDeposit>(
                    include_bytes!(concat!(
                        "../../tests/fixtures/heze-deposit-2f2bf7128c/",
                        $name,
                        ".deposit.ssz"
                    )),
                    include_str!(concat!(
                        "../../tests/fixtures/heze-deposit-2f2bf7128c/",
                        $name,
                        ".deposit.root"
                    )),
                );
                let expected = assert_wire::<BeaconStateHezeWire<E>>(
                    include_bytes!(concat!(
                        "../../tests/fixtures/heze-deposit-2f2bf7128c/",
                        $name,
                        ".post.ssz"
                    )),
                    include_str!(concat!(
                        "../../tests/fixtures/heze-deposit-2f2bf7128c/",
                        $name,
                        ".post.root"
                    )),
                );
                apply_pending_deposit(&mut state, &deposit, &E::default_spec()).unwrap();
                assert_eq!(state.as_ssz_bytes(), expected.as_ssz_bytes(), "{}", $name);
                assert_eq!(
                    state.tree_hash_root(),
                    expected.tree_hash_root(),
                    "{}",
                    $name
                );
            }};
        }
        admission_case!("new-bls-before-fork");
        admission_case!("existing-bls-invalid-signature");
        admission_case!("new-execution-valid");
        admission_case!("new-execution-invalid");
        admission_case!("new-compounding-valid");
    }

    #[test]
    fn heze_based_migration_matches_complete_independent_states_and_roots() {
        let spec = ForkName::Pq.make_genesis_spec(E::default_spec());
        macro_rules! state_case {
            ($name:literal) => {
                (
                    $name,
                    include_bytes!(concat!(
                        "../../tests/fixtures/heze-pq-2f2bf7128c/",
                        $name,
                        ".gloas.ssz"
                    ))
                    .as_slice(),
                    include_bytes!(concat!(
                        "../../tests/fixtures/heze-pq-2f2bf7128c/",
                        $name,
                        ".heze.ssz"
                    ))
                    .as_slice(),
                    include_bytes!(concat!(
                        "../../tests/fixtures/heze-pq-2f2bf7128c/",
                        $name,
                        ".eip8483.ssz"
                    ))
                    .as_slice(),
                    include_bytes!(concat!(
                        "../../tests/fixtures/heze-pq-2f2bf7128c/",
                        $name,
                        ".pq.ssz"
                    ))
                    .as_slice(),
                    [
                        include_str!(concat!(
                            "../../tests/fixtures/heze-pq-2f2bf7128c/",
                            $name,
                            ".gloas.root"
                        )),
                        include_str!(concat!(
                            "../../tests/fixtures/heze-pq-2f2bf7128c/",
                            $name,
                            ".heze.root"
                        )),
                        include_str!(concat!(
                            "../../tests/fixtures/heze-pq-2f2bf7128c/",
                            $name,
                            ".eip8483.root"
                        )),
                        include_str!(concat!(
                            "../../tests/fixtures/heze-pq-2f2bf7128c/",
                            $name,
                            ".pq.root"
                        )),
                    ],
                )
            };
        }
        for (label, gloas_bytes, heze_bytes, eip_bytes, pq_bytes, roots) in
            [state_case!("mixed"), state_case!("unregistered")]
        {
            let gloas = assert_wire::<BeaconStateGloas<E>>(gloas_bytes, roots[0]);
            let expected_heze = assert_wire::<BeaconStateHezeWire<E>>(heze_bytes, roots[1]);
            let actual_heze = upgrade_to_heze(&gloas, expected_heze.fork.current_version);
            assert_eq!(actual_heze.as_ssz_bytes(), heze_bytes);
            assert_eq!(actual_heze.tree_hash_root(), expected_heze.tree_hash_root());
            let expected_eip = assert_wire::<BeaconStateEip8483Wire<E>>(eip_bytes, roots[2]);
            let mut actual_eip =
                upgrade_to_eip8483(&actual_heze, expected_eip.fork.current_version);
            // Registration authorization is independently covered by the selected-profile
            // admission tests; these exact records exercise the latest migration's data path.
            actual_eip.validator_pq_registrations = expected_eip.validator_pq_registrations.clone();
            actual_eip.builder_pq_registrations = expected_eip.builder_pq_registrations.clone();
            assert_eq!(actual_eip.as_ssz_bytes(), eip_bytes);
            assert_eq!(actual_eip.tree_hash_root(), expected_eip.tree_hash_root());
            let expected_pq = assert_wire::<BeaconStatePqWire<E>>(pq_bytes, roots[3]);
            let actual_pq = upgrade_to_pq(&actual_eip, &spec).unwrap();
            assert_eq!(actual_pq.as_ssz_bytes(), pq_bytes, "{label}");
            assert_eq!(
                actual_pq.tree_hash_root(),
                expected_pq.tree_hash_root(),
                "{label}"
            );
            assert_eq!(
                actual_pq.latest_execution_payload_bid,
                gloas.latest_execution_payload_bid
            );
        }
    }

    #[test]
    fn heze_based_wire_shapes_preserve_registration_lists_and_gapped_proof_roots() {
        macro_rules! check {
            ($ty:ty, $name:literal) => {
                assert_wire::<$ty>(
                    include_bytes!(concat!(
                        "../../tests/fixtures/heze-pq-2f2bf7128c/",
                        $name,
                        ".ssz"
                    )),
                    include_str!(concat!(
                        "../../tests/fixtures/heze-pq-2f2bf7128c/",
                        $name,
                        ".root"
                    )),
                )
            };
        }
        let requests = check!(ExecutionRequestsPqWire<E>, "pq-requests");
        assert_eq!(requests.validator_pq_registrations.len(), 1);
        assert_eq!(requests.builder_pq_registrations.len(), 1);
        assert!(types::ExecutionRequestsPq::<E>::from_ssz_bytes(&requests.as_ssz_bytes()).is_err());
        let indexed = check!(IndexedAttestationPqWire<E>, "pq-indexed-attestation");
        let retained =
            types::IndexedAttestationPq::<E>::from_ssz_bytes(&indexed.as_ssz_bytes()).unwrap();
        assert_ne!(indexed.tree_hash_root(), retained.tree_hash_root());
        check!(AttesterSlashingPqWire<E>, "pq-attester-slashing");
        check!(BeaconBlockBodyPqWire<E>, "pq-body");
        check!(BeaconBlockBodyHezeWire<E>, "heze-body");
        check!(BeaconBlockBodyEip8483Wire<E>, "eip8483-body");
    }
}
