use milhouse::{ProgressiveList, Vector};
use safe_arith::SafeArith;
use std::{
    collections::{BTreeMap, HashMap, HashSet},
    mem,
};
use types::{
    AggregationCommittees, BeaconState, BeaconStateError as Error, BeaconStatePq, ChainSpec,
    EthSpec, Fork,
};
use types::{
    Builder, BuilderPqRegistration, Validator, ValidatorPqRegistration, compute_legacy_vrf_root,
    compute_legacy_xmss_pubkey, encode_deposit_pubkey,
};

/// Transform a `Gloas` state into a `Pq` state.
///
/// Registrations belong to the EIP-8483 predecessor. The legacy Gloas profile has
/// no registrations, so its validators exit; fresh PQ genesis fills the PQ registry
/// only after constructing the empty post-fork state.
pub fn upgrade_to_pq<E: EthSpec>(
    pre_state: &mut BeaconState<E>,
    spec: &ChainSpec,
) -> Result<(), Error> {
    let post = upgrade_state_to_pq(pre_state, spec)?;

    *pre_state = post;

    Ok(())
}

pub fn upgrade_state_to_pq<E: EthSpec>(
    pre_state: &mut BeaconState<E>,
    spec: &ChainSpec,
) -> Result<BeaconState<E>, Error> {
    if let BeaconState::Eip8483(pre) = pre_state {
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
        let mut projected = super::eip8483::project_gloas(pre);
        return upgrade_state_to_pq_with_registrations(
            &mut projected,
            &validators,
            &builders,
            spec,
        );
    }
    upgrade_state_to_pq_with_registrations(pre_state, &[], &[], spec)
}

/// Migrate complete typed pre-fork registries. Registration authentication is performed
/// when processing EIP-8483 requests; this routine follows the fork's reserved-key filter.
pub fn upgrade_state_to_pq_with_registrations<E: EthSpec>(
    pre_state: &mut BeaconState<E>,
    validator_registrations: &[ValidatorPqRegistration],
    builder_registrations: &[BuilderPqRegistration],
    spec: &ChainSpec,
) -> Result<BeaconState<E>, Error> {
    let epoch = pre_state.current_epoch();
    let pre = pre_state.as_gloas_mut()?;
    let legacy_validator_keys = pre
        .validators
        .iter()
        .map(|v| compute_legacy_xmss_pubkey(v.bls_pubkey()))
        .collect::<HashSet<_>>();
    let legacy_builder_keys = pre
        .builders
        .iter()
        .map(|v| compute_legacy_xmss_pubkey(v.bls_pubkey()))
        .collect::<HashSet<_>>();
    let mut registered_validators = BTreeMap::new();
    for registration in validator_registrations {
        let key = registration
            .pq_data
            .as_slice()
            .first_chunk::<32>()
            .copied()
            .ok_or(Error::InvalidPqRegistration)?;
        let root = registration
            .pq_data
            .as_slice()
            .last_chunk::<32>()
            .copied()
            .ok_or(Error::InvalidPqRegistration)?;
        let key = types::XmssPublicKey::from(key);
        if !legacy_validator_keys.contains(&key) {
            registered_validators.insert(
                registration.validator_index,
                (key, types::Hash256::from(root)),
            );
        }
    }
    let registered_builders = builder_registrations
        .iter()
        .filter(|r| !legacy_builder_keys.contains(&types::XmssPublicKey::from(r.pq_data.0)))
        .map(|r| (r.builder_pubkey, r.pq_data))
        .collect::<HashMap<_, _>>();
    let validators = pre
        .validators
        .iter()
        .enumerate()
        .map(|(i, v)| {
            let mut post: Validator = (**v).clone();
            if let Some(data) = registered_validators.get(&(i as u64)) {
                post.pubkey = data.0;
                post.vrf_root = data.1;
            } else {
                post.pubkey = compute_legacy_xmss_pubkey(v.bls_pubkey());
                post.vrf_root = compute_legacy_vrf_root(v.bls_pubkey());
                post.exit_epoch = post.exit_epoch.min(epoch);
                if !post.slashed {
                    post.withdrawable_epoch = post
                        .withdrawable_epoch
                        .min(epoch.safe_add(spec.unregistered_validator_withdrawability_delay)?);
                }
            }
            Ok(post)
        })
        .collect::<Result<Vec<_>, Error>>()?;
    let builders = pre
        .builders
        .iter()
        .map(|v| {
            let mut post: Builder = (**v).clone();
            if let Some(data) = registered_builders.get(v.bls_pubkey()) {
                post.pubkey = types::XmssPublicKey::from(data.0);
            } else {
                post.pubkey = compute_legacy_xmss_pubkey(v.bls_pubkey());
                post.withdrawable_epoch = post.withdrawable_epoch.min(epoch);
            }
            post
        })
        .collect::<Vec<_>>();
    let old_keys = pre
        .validators
        .iter()
        .enumerate()
        .map(|(i, v)| (*v.bls_pubkey(), i))
        .collect::<HashMap<_, _>>();
    let pending_deposits = pre
        .pending_deposits
        .iter()
        .map(|d| {
            let mut post = d.clone();
            if let Some(&i) = old_keys.get(&d.pubkey) {
                post.pubkey = encode_deposit_pubkey(
                    validators.get(i).ok_or(Error::UnknownValidator(i))?.pubkey,
                )
                .map_err(Error::BlsError)?;
            }
            Ok(post)
        })
        .collect::<Result<Vec<_>, Error>>()?;
    let total = pre
        .validators
        .iter()
        .filter(|v| v.is_active_at(epoch))
        .try_fold(0u64, |balance, v| balance.safe_add(v.effective_balance))?
        .max(spec.effective_balance_increment);
    let quorum = total
        .safe_div(E::slots_per_epoch())?
        .safe_mul(spec.builder_payment_threshold_numerator)?
        .safe_div(spec.builder_payment_threshold_denominator)?;
    let mut pending_withdrawals = pre.builder_pending_withdrawals.clone();
    let mut pending_payments = pre.builder_pending_payments.clone();
    for i in 0..pending_payments.len() {
        let payment = pending_payments
            .get(i)
            .ok_or(Error::InvalidBuilderPendingPaymentsIndex(i))?
            .clone();
        if payment.withdrawal.amount == 0 {
            continue;
        }
        let builder = pre
            .builders
            .get(payment.withdrawal.builder_index as usize)
            .ok_or(Error::UnknownBuilder(payment.withdrawal.builder_index))?;
        if !registered_builders.contains_key(builder.bls_pubkey()) {
            if payment.weight >= quorum {
                pending_withdrawals.push(payment.withdrawal.clone())?;
            }
            *pending_payments
                .get_mut(i)
                .ok_or(Error::InvalidBuilderPendingPaymentsIndex(i))? =
                types::BuilderPendingPayment::default();
        }
    }

    // Where possible, use something like `mem::take` to move fields from behind the &mut
    // reference. For other fields that don't have a good default value, use `clone`.
    //
    // Fixed size vectors get cloned because replacing them would require the same size
    // allocation as cloning.
    let mut post = BeaconState::Pq(BeaconStatePq {
        // Versioning
        genesis_time: pre.genesis_time,
        genesis_validators_root: pre.genesis_validators_root,
        slot: pre.slot,
        fork: Fork {
            previous_version: pre.fork.current_version,
            current_version: spec.pq_fork_version,
            epoch,
        },
        // History
        latest_block_header: pre.latest_block_header.clone(),
        block_roots: pre.block_roots.clone(),
        state_roots: pre.state_roots.clone(),
        historical_roots: mem::take(&mut pre.historical_roots),
        // Eth1
        eth1_data: pre.eth1_data.clone(),
        eth1_data_votes: mem::take(&mut pre.eth1_data_votes),
        eth1_deposit_index: pre.eth1_deposit_index,
        // Registry
        validators: ProgressiveList::try_from_iter(validators)?,
        balances: mem::take(&mut pre.balances),
        // Randomness
        randao_mixes: pre.randao_mixes.clone(),
        // Slashings
        slashings: pre.slashings.clone(),
        // Participation
        previous_epoch_participation: mem::take(&mut pre.previous_epoch_participation),
        current_epoch_participation: mem::take(&mut pre.current_epoch_participation),
        // Finality
        justification_bits: pre.justification_bits.clone(),
        previous_justified_checkpoint: pre.previous_justified_checkpoint,
        current_justified_checkpoint: pre.current_justified_checkpoint,
        finalized_checkpoint: pre.finalized_checkpoint,
        // Inactivity
        inactivity_scores: mem::take(&mut pre.inactivity_scores),
        // [Modified in Pq] The sync committees are removed.
        // Execution Bid
        latest_execution_payload_bid: pre.latest_execution_payload_bid.clone(),
        // Capella
        next_withdrawal_index: pre.next_withdrawal_index,
        next_withdrawal_validator_index: pre.next_withdrawal_validator_index,
        historical_summaries: pre.historical_summaries.clone(),
        // Electra
        deposit_requests_start_index: pre.deposit_requests_start_index,
        deposit_balance_to_consume: pre.deposit_balance_to_consume,
        exit_balance_to_consume: pre.exit_balance_to_consume,
        earliest_exit_epoch: pre.earliest_exit_epoch,
        consolidation_balance_to_consume: pre.consolidation_balance_to_consume,
        earliest_consolidation_epoch: pre.earliest_consolidation_epoch,
        pending_deposits: ProgressiveList::try_from_iter(pending_deposits)?,
        pending_partial_withdrawals: pre.pending_partial_withdrawals.clone(),
        pending_consolidations: pre.pending_consolidations.clone(),
        proposer_lookahead: mem::take(&mut pre.proposer_lookahead),
        // Gloas
        builders: ProgressiveList::try_from_iter(builders)?,
        next_withdrawal_builder_index: pre.next_withdrawal_builder_index,
        execution_payload_availability: pre.execution_payload_availability.clone(),
        builder_pending_payments: pending_payments,
        builder_pending_withdrawals: pending_withdrawals,
        latest_block_hash: pre.latest_block_hash,
        payload_expected_withdrawals: mem::take(&mut pre.payload_expected_withdrawals),
        ptc_window: pre.ptc_window.clone(),
        // Pq
        validator_preregistrations: ProgressiveList::empty(),
        builder_preregistrations: ProgressiveList::empty(),
        // Every slot of the window holds an empty list of aggregation committees. The spec fills
        // the window with `compute_aggregation_committees` for each epoch it covers.
        aggregation_committee_window: Vector::from_elem(AggregationCommittees::default())?,
        // Caches
        total_active_balance: pre.total_active_balance,
        progressive_balances_cache: mem::take(&mut pre.progressive_balances_cache),
        committee_caches: mem::take(&mut pre.committee_caches),
        pubkey_cache: Default::default(),
        exit_cache: mem::take(&mut pre.exit_cache),
        slashings_cache: mem::take(&mut pre.slashings_cache),
        epoch_cache: mem::take(&mut pre.epoch_cache),
    });

    post.drop_all_caches()?;
    for epoch in [
        types::RelativeEpoch::Previous,
        types::RelativeEpoch::Current,
        types::RelativeEpoch::Next,
    ] {
        post.drop_committee_cache(epoch)?;
    }
    if !post.validators().is_empty() {
        crate::pq::initialize_aggregation_committee_window(&mut post, spec)?;
    }
    Ok(post)
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloy_primitives::FixedBytes;
    use beacon_chain::test_utils::BeaconChainHarness;
    use ssz::{Decode, Encode};
    use std::sync::Arc;
    use tree_hash::TreeHash;
    use types::{Epoch, ForkName, Hash256, MinimalEthSpec, Slot};

    type E = MinimalEthSpec;

    #[test]
    fn independent_current_pyspec_migration_matches_complete_ssz_and_roots() {
        for (pre_bytes, validator_bytes, builder_bytes, post_bytes, post_root) in [
            (
                include_bytes!("../../tests/fixtures/pq-fork-0e087acf/mixed.legacy.ssz").as_slice(),
                include_bytes!(
                    "../../tests/fixtures/pq-fork-0e087acf/mixed.validator-registrations.ssz"
                )
                .as_slice(),
                include_bytes!(
                    "../../tests/fixtures/pq-fork-0e087acf/mixed.builder-registrations.ssz"
                )
                .as_slice(),
                include_bytes!("../../tests/fixtures/pq-fork-0e087acf/mixed.post.ssz").as_slice(),
                include_str!("../../tests/fixtures/pq-fork-0e087acf/mixed.post.root"),
            ),
            (
                include_bytes!("../../tests/fixtures/pq-fork-0e087acf/unregistered.legacy.ssz")
                    .as_slice(),
                include_bytes!(
                    "../../tests/fixtures/pq-fork-0e087acf/unregistered.validator-registrations.ssz"
                )
                .as_slice(),
                include_bytes!(
                    "../../tests/fixtures/pq-fork-0e087acf/unregistered.builder-registrations.ssz"
                )
                .as_slice(),
                include_bytes!("../../tests/fixtures/pq-fork-0e087acf/unregistered.post.ssz")
                    .as_slice(),
                include_str!("../../tests/fixtures/pq-fork-0e087acf/unregistered.post.root"),
            ),
        ] {
            let mut spec = ForkName::Gloas.make_genesis_spec(E::default_spec());
            let mut pre = BeaconState::<E>::from_ssz_bytes(pre_bytes, &spec).unwrap();
            assert_eq!(pre.as_ssz_bytes(), pre_bytes);
            let validators =
                Vec::<ValidatorPqRegistration>::from_ssz_bytes(validator_bytes).unwrap();
            let builders = Vec::<BuilderPqRegistration>::from_ssz_bytes(builder_bytes).unwrap();
            spec.pq_fork_epoch = Some(pre.current_epoch());
            let mut post =
                upgrade_state_to_pq_with_registrations(&mut pre, &validators, &builders, &spec)
                    .unwrap();
            assert_eq!(
                post.canonical_root().unwrap(),
                post_root.trim().parse::<Hash256>().unwrap()
            );
            assert_eq!(post.as_ssz_bytes(), post_bytes);
        }
    }

    #[test]
    fn actual_predecessor_state_matches_independent_fork_outputs() {
        for (pre_bytes, post_bytes, root) in [
            (
                include_bytes!("../../tests/fixtures/pq-fork-0e087acf/mixed.predecessor.ssz")
                    .as_slice(),
                include_bytes!("../../tests/fixtures/pq-fork-0e087acf/mixed.post.ssz").as_slice(),
                include_str!("../../tests/fixtures/pq-fork-0e087acf/mixed.post.root"),
            ),
            (
                include_bytes!(
                    "../../tests/fixtures/pq-fork-0e087acf/unregistered.predecessor.ssz"
                )
                .as_slice(),
                include_bytes!("../../tests/fixtures/pq-fork-0e087acf/unregistered.post.ssz")
                    .as_slice(),
                include_str!("../../tests/fixtures/pq-fork-0e087acf/unregistered.post.root"),
            ),
        ] {
            let predecessor = types::BeaconStateEip8483::<E>::from_ssz_bytes(pre_bytes).unwrap();
            assert_eq!(predecessor.as_ssz_bytes(), pre_bytes);
            let mut pre = BeaconState::Eip8483(predecessor);
            let mut spec = ForkName::Eip8483.make_genesis_spec(E::default_spec());
            spec.pq_fork_epoch = Some(pre.current_epoch());
            let mut post = upgrade_state_to_pq(&mut pre, &spec).unwrap();
            assert_eq!(
                post.canonical_root().unwrap(),
                root.trim().parse::<Hash256>().unwrap()
            );
            assert_eq!(post.as_ssz_bytes(), post_bytes);
        }
    }

    #[tokio::test]
    async fn typed_bls_migration_preserves_assignments_and_registered_identity() {
        let mut spec = ForkName::Gloas.make_genesis_spec(E::default_spec());
        let harness = BeaconChainHarness::builder(E::default())
            .spec(Arc::new(spec.clone()))
            .deterministic_keypairs(16)
            .fresh_ephemeral_store()
            .mock_execution_layer()
            .build();
        let mut pre = harness.get_current_state();
        // A realistic fork slot uses precomputed proposer/PTC assignments.
        *pre.slot_mut() = Slot::new(E::slots_per_epoch() * 2);
        pre.get_validator_mut(2).unwrap().slashed = true;
        pre.get_validator_mut(2).unwrap().withdrawable_epoch = Epoch::new(90);
        let keys = (0..3)
            .map(|i| *pre.get_bls_validator_pubkey_bytes(i).unwrap())
            .collect::<Vec<_>>();
        let mut data = [7u8; 64];
        data[32..].fill(8);
        let registrations = vec![ValidatorPqRegistration {
            validator_index: 0,
            pq_data: FixedBytes::from(data),
        }];
        let proposer = pre.proposer_lookahead().unwrap().as_ssz_bytes();
        let ptc = pre.ptc_window().unwrap().as_ssz_bytes();
        let bid_root = pre.latest_execution_payload_bid().unwrap().tree_hash_root();
        spec.pq_fork_epoch = Some(pre.current_epoch());
        let mut post =
            upgrade_state_to_pq_with_registrations(&mut pre, &registrations, &[], &spec).unwrap();
        let registered = post.get_validator(0).unwrap();
        assert_eq!(registered.pubkey, types::XmssPublicKey::from([7; 32]));
        assert_eq!(registered.vrf_root, Hash256::repeat_byte(8));
        assert_eq!(registered.exit_epoch, spec.far_future_epoch);
        let unregistered = post.get_validator(1).unwrap();
        assert_eq!(unregistered.pubkey, compute_legacy_xmss_pubkey(&keys[1]));
        assert_eq!(unregistered.vrf_root, compute_legacy_vrf_root(&keys[1]));
        assert_eq!(unregistered.exit_epoch, Epoch::new(2));
        assert_eq!(
            unregistered.withdrawable_epoch,
            Epoch::new(2) + spec.unregistered_validator_withdrawability_delay
        );
        assert_eq!(
            post.get_validator(2).unwrap().withdrawable_epoch,
            Epoch::new(90)
        );
        assert_eq!(post.proposer_lookahead().unwrap().as_ssz_bytes(), proposer);
        assert_eq!(post.ptc_window().unwrap().as_ssz_bytes(), ptc);
        assert_eq!(
            post.latest_execution_payload_bid()
                .unwrap()
                .tree_hash_root(),
            bid_root
        );
        assert!(post.get_bls_validator_pubkey_bytes(0).is_err());
        assert_eq!(
            post.get_validator_index(&types::XmssPublicKey::from([7; 32]))
                .unwrap(),
            Some(0)
        );
        assert_eq!(
            post.get_validator_index(&compute_legacy_xmss_pubkey(&keys[0]))
                .unwrap(),
            None
        );
        let root = post.canonical_root().unwrap();
        let bytes = post.as_ssz_bytes();
        let mut reloaded = BeaconState::<E>::from_ssz_bytes(&bytes, &spec).unwrap();
        assert_eq!(reloaded.canonical_root().unwrap(), root);
        assert_eq!(reloaded.as_ssz_bytes(), bytes);
    }

    #[tokio::test]
    async fn migration_renames_topups_and_settles_only_unregistered_quorum_payments() {
        let mut spec = ForkName::Gloas.make_genesis_spec(E::default_spec());
        let harness = BeaconChainHarness::builder(E::default())
            .spec(Arc::new(spec.clone()))
            .deterministic_keypairs(16)
            .fresh_ephemeral_store()
            .mock_execution_layer()
            .build();
        let mut pre = harness.get_current_state();
        let existing = *pre.get_bls_validator_pubkey_bytes(0).unwrap();
        let fresh = types::test_utils::generate_deterministic_keypair(100)
            .pk
            .compress();
        for key in [existing, fresh] {
            pre.pending_deposits_mut()
                .unwrap()
                .push(types::PendingDeposit {
                    pubkey: key,
                    withdrawal_credentials: Hash256::ZERO,
                    amount: 1,
                    signature: bls::SignatureBytes::empty(),
                    slot: Slot::new(0),
                })
                .unwrap();
        }
        for i in 0..2 {
            let key = types::test_utils::generate_deterministic_keypair(101 + i)
                .pk
                .compress();
            pre.add_builder_from_deposit(
                key,
                types::consts::gloas::PAYLOAD_BUILDER_VERSION,
                Hash256::ZERO,
                1,
                Slot::new(0),
                &spec,
            )
            .unwrap();
        }
        let registered_builder = *pre.get_bls_builder_pubkey_bytes(0).unwrap();
        let builder_records = [BuilderPqRegistration {
            builder_pubkey: registered_builder,
            pq_data: [42; 32].into(),
        }];
        let total = pre
            .validators()
            .iter()
            .try_fold(0u64, |balance, v| balance.safe_add(v.effective_balance))
            .unwrap();
        let quorum = total / E::slots_per_epoch() * spec.builder_payment_threshold_numerator
            / spec.builder_payment_threshold_denominator;
        let payment = |index, weight| types::BuilderPendingPayment {
            weight,
            proposer_index: 0,
            withdrawal: types::BuilderPendingWithdrawal {
                builder_index: index,
                amount: 10,
                fee_recipient: types::Address::repeat_byte(7),
            },
        };
        for (i, value) in [
            payment(0, quorum),
            payment(1, quorum),
            payment(1, quorum - 1),
        ]
        .into_iter()
        .enumerate()
        {
            *pre.builder_pending_payments_mut()
                .unwrap()
                .get_mut(i)
                .unwrap() = value;
        }
        let preserved = pre
            .builder_pending_payments()
            .unwrap()
            .get(0)
            .unwrap()
            .clone();
        let builder_key = *pre.get_bls_builder_pubkey_bytes(1).unwrap();
        let val_records = [ValidatorPqRegistration {
            validator_index: 0,
            pq_data: [9; 64].into(),
        }];
        spec.pq_fork_epoch = Some(Epoch::new(0));
        let post =
            upgrade_state_to_pq_with_registrations(&mut pre, &val_records, &builder_records, &spec)
                .unwrap();
        assert_eq!(
            post.pending_deposits().unwrap().get(0).unwrap().pubkey,
            encode_deposit_pubkey([9; 32].into()).unwrap()
        );
        assert_eq!(
            post.pending_deposits().unwrap().get(1).unwrap().pubkey,
            fresh
        );
        assert_eq!(
            post.get_builder(0).unwrap().pubkey,
            types::XmssPublicKey::from([42; 32])
        );
        assert_eq!(
            post.get_builder(0).unwrap().withdrawable_epoch,
            spec.far_future_epoch
        );
        assert_eq!(
            post.get_builder(1).unwrap().pubkey,
            compute_legacy_xmss_pubkey(&builder_key)
        );
        assert_eq!(
            post.get_builder(1).unwrap().withdrawable_epoch,
            Epoch::new(0)
        );
        assert_eq!(
            post.builder_pending_payments().unwrap().get(0).unwrap(),
            &preserved
        );
        assert_eq!(
            post.builder_pending_payments().unwrap().get(1).unwrap(),
            &types::BuilderPendingPayment::default()
        );
        assert_eq!(
            post.builder_pending_payments().unwrap().get(2).unwrap(),
            &types::BuilderPendingPayment::default()
        );
        assert_eq!(post.builder_pending_withdrawals().unwrap().len(), 1);
        assert_eq!(
            post.builder_pending_withdrawals()
                .unwrap()
                .get(0)
                .unwrap()
                .builder_index,
            1
        );
    }

    #[tokio::test]
    async fn reserved_legacy_key_registration_does_not_steal_identity() {
        let mut spec = ForkName::Gloas.make_genesis_spec(E::default_spec());
        let harness = BeaconChainHarness::builder(E::default())
            .spec(Arc::new(spec.clone()))
            .deterministic_keypairs(16)
            .fresh_ephemeral_store()
            .mock_execution_layer()
            .build();
        let mut state = harness.get_current_state();
        let victim = *state.get_bls_validator_pubkey_bytes(1).unwrap();
        let owner = *state.get_bls_validator_pubkey_bytes(0).unwrap();
        let mut data = [0; 64];
        data[..32].copy_from_slice(compute_legacy_xmss_pubkey(&victim).as_bytes());
        let records = [ValidatorPqRegistration {
            validator_index: 0,
            pq_data: data.into(),
        }];
        spec.pq_fork_epoch = Some(Epoch::new(0));
        let post =
            upgrade_state_to_pq_with_registrations(&mut state, &records, &[], &spec).unwrap();
        assert_eq!(
            post.get_validator(0).unwrap().pubkey,
            compute_legacy_xmss_pubkey(&owner)
        );
        assert_eq!(post.get_validator(0).unwrap().exit_epoch, Epoch::new(0));
    }
}
