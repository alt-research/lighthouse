use super::*;
use tree_hash::TreeHash;
use types::{
    Address, Builder, ConsensusProfile, Epoch, ExecutionPayloadBidGloas, NativeILCoverage8288,
    SignedExecutionPayloadBidPq022, Slot, XmssSignatureV022,
};

type E = types::MinimalEthSpec;
fn setup() -> (
    BeaconState<E>,
    ChainSpec,
    Vec<xmss::v022::XmssSecretKey>,
    xmss::v022::XmssSecretKey,
) {
    let mut spec = ForkName::Pq022.make_genesis_spec(ChainSpec::minimal());
    spec.consensus_profile = ConsensusProfile::Dependency8288Pq022Material;
    spec.pq_fork_version = [0x82, 0x88, 0, 4];
    spec.x_committee_counts = vec![1];
    spec.min_genesis_active_validator_count = 16;
    spec.min_genesis_time = 0;
    let keys = (0..16)
        .map(|i| xmss::v022::XmssSecretKey::from_pruned_seed(&[0x90 + i; 32], 121..=140).unwrap())
        .collect::<Vec<_>>();
    let validators = keys
        .iter()
        .map(|key| state_processing::genesis::PqGenesisValidator {
            pubkey: key.public_key(),
            vrf_root: Hash256::repeat_byte(1),
            withdrawal_credentials: Hash256::repeat_byte(3),
            balance: 32_000_000_000,
        })
        .collect();
    let header = execution_layer::test_utils::generate_genesis_header::<E>(&spec).unwrap();
    let mut state = state_processing::genesis::initialize_pq_genesis(
        header.block_hash().0,
        0,
        validators,
        Some(header),
        &spec,
    )
    .unwrap();
    state_processing::state_advance::complete_state_advance(
        &mut state,
        None,
        Slot::new(E::slots_per_epoch().saturating_mul(2)),
        None,
        &spec,
    )
    .unwrap();
    let builder = xmss::v022::XmssSecretKey::from_pruned_seed(&[0x71; 32], 421..=740).unwrap();
    state
        .builders_mut()
        .unwrap()
        .push(Builder {
            pubkey: builder.public_key(),
            version: PAYLOAD_BUILDER_VERSION,
            execution_address: Address::ZERO,
            balance: 32_000_000_000,
            deposit_epoch: Epoch::new(0),
            withdrawable_epoch: spec.far_future_epoch,
        })
        .unwrap();
    // This fixture exercises the normative finalized-epoch activity threshold;
    // it does not claim to run an actual finalization or registration lifecycle.
    state.finalized_checkpoint_mut().epoch = Epoch::new(1);
    (state, spec, keys, builder)
}
fn message(state: &BeaconState<E>, spec: &ChainSpec, builder_index: u64) -> NativeILCoverage8288 {
    NativeILCoverage8288 {
        slot: state.slot(),
        proposer_index: state.get_beacon_proposer_index(state.slot(), spec).unwrap() as u64,
        builder_index,
        parent_block_root: Hash256::repeat_byte(4),
        bid_root: Hash256::repeat_byte(5),
        inclusion_list_slot: state.slot().saturating_sub(1u64),
        dependent_root: Hash256::repeat_byte(6),
        committee_bits: Default::default(),
        inclusion_list_roots: Default::default(),
    }
}
fn context<'a>(
    state: &'a BeaconState<E>,
    spec: &'a ChainSpec,
    committee: &'a InclusionListCommittee<E>,
) -> NativeCoverageContext<'a, E> {
    NativeCoverageContext {
        proposal_state: state,
        spec,
        committee,
        parent_root: Hash256::repeat_byte(4),
        dependent_root: Hash256::repeat_byte(6),
    }
}
fn sign(
    message: NativeILCoverage8288,
    state: &BeaconState<E>,
    key: &xmss::v022::XmssSecretKey,
    leaf: u32,
) -> Arc<SignedNativeILCoverage8288> {
    let root = message.private_signing_root(
        state.fork().current_version,
        state.genesis_validators_root(),
    );
    Arc::new(SignedNativeILCoverage8288 {
        message,
        signature: key.sign(&root.0, leaf).unwrap(),
    })
}

#[test]
fn native_il_coverage_real_carried_leaf_roles_scope_and_chain() {
    let (state, spec, keys, builder) = setup();
    let committee: InclusionListCommittee<E> = (0..16).collect::<Vec<_>>().try_into().unwrap();
    let ctx = context(&state, &spec, &committee);
    let external = sign(message(&state, &spec, 0), &state, &builder, 421);
    assert_ne!(
        u64::from(external.signature.leaf_index()),
        state.slot().as_u64()
    );
    let verified = VerifiedNativeILCoverage::authenticate(external.clone(), &ctx).unwrap();
    assert_eq!(verified.signed(), &external);
    let own = message(&state, &spec, BUILDER_INDEX_SELF_BUILD);
    let proposer = own.proposer_index as usize;
    let self_signed = sign(own.clone(), &state, &keys[proposer], 121);
    assert!(VerifiedNativeILCoverage::authenticate(self_signed, &ctx).is_ok());
    let wrong_role = sign(own, &state, &builder, 422);
    assert!(matches!(
        VerifiedNativeILCoverage::authenticate(wrong_role, &ctx),
        Err(NativeCoverageError::InvalidSignature)
    ));
    let validator_external = sign(message(&state, &spec, 0), &state, &keys[proposer], 122);
    assert!(matches!(
        VerifiedNativeILCoverage::authenticate(validator_external, &ctx),
        Err(NativeCoverageError::InvalidSignature)
    ));
    for field in 0..5 {
        let mut altered = (*external).clone();
        match field {
            0 => altered.message.parent_block_root = Hash256::repeat_byte(8),
            1 => altered.message.dependent_root = Hash256::repeat_byte(8),
            2 => altered.message.proposer_index = (altered.message.proposer_index + 1) % 16,
            3 => {
                altered.message.slot = Slot::new(2);
                altered.message.inclusion_list_slot = Slot::new(1);
            }
            _ => altered.message.bid_root = Hash256::repeat_byte(8),
        }
        assert!(VerifiedNativeILCoverage::authenticate(Arc::new(altered), &ctx).is_err());
    }
    let mut another_chain = state.clone();
    *another_chain.genesis_validators_root_mut() = Hash256::repeat_byte(8);
    assert!(
        VerifiedNativeILCoverage::authenticate(
            external.clone(),
            &context(&another_chain, &spec, &committee)
        )
        .is_err()
    );
    let mut inactive = state.clone();
    inactive.finalized_checkpoint_mut().epoch = Epoch::new(0);
    assert!(
        VerifiedNativeILCoverage::authenticate(
            external.clone(),
            &context(&inactive, &spec, &committee)
        )
        .is_err()
    );
    let mut exited = state.clone();
    exited
        .builders_mut()
        .unwrap()
        .get_mut(0)
        .unwrap()
        .withdrawable_epoch = Epoch::new(3);
    assert!(
        VerifiedNativeILCoverage::authenticate(
            external.clone(),
            &context(&exited, &spec, &committee)
        )
        .is_err()
    );
    let mut wrong_version = state.clone();
    wrong_version
        .builders_mut()
        .unwrap()
        .get_mut(0)
        .unwrap()
        .version = PAYLOAD_BUILDER_VERSION.saturating_add(1);
    assert!(
        VerifiedNativeILCoverage::authenticate(
            external,
            &context(&wrong_version, &spec, &committee)
        )
        .is_err()
    );
}

#[test]
fn native_il_coverage_bid_binding_rechecks_real_signature_balance_and_branch() {
    let (state, spec, _, builder) = setup();
    let committee: InclusionListCommittee<E> = (0..16).collect::<Vec<_>>().try_into().unwrap();
    let ctx = context(&state, &spec, &committee);
    let mut claim = message(&state, &spec, 0);
    let message = ExecutionPayloadBidGloas::<E> {
        slot: claim.slot,
        parent_block_root: claim.parent_block_root,
        builder_index: 0,
        block_hash: types::ExecutionBlockHash::from_root(Hash256::repeat_byte(14)),
        value: 1,
        ..Default::default()
    };
    claim.bid_root = message.tree_hash_root();
    // Coverage may arrive first. Its verification never creates or inserts a bid.
    let coverage =
        VerifiedNativeILCoverage::authenticate(sign(claim, &state, &builder, 421), &ctx).unwrap();
    let domain = spec.get_domain(
        state.current_epoch(),
        Domain::BeaconBuilder,
        &state.fork(),
        state.genesis_validators_root(),
    );
    let unsigned = SignedExecutionPayloadBid::Pq022(SignedExecutionPayloadBidPq022 {
        message,
        signature: XmssSignatureV022::empty(),
    });
    let mut bid = unsigned.clone();
    let signature = builder
        .sign(&bid.message().signing_root(domain).0, 422)
        .unwrap();
    if let SignedExecutionPayloadBid::Pq022(native) = &mut bid {
        native.signature = signature;
    }
    assert!(coverage.verify_bound_bid(&bid, &ctx).is_ok());
    assert!(matches!(
        coverage.verify_bound_bid(&unsigned, &ctx),
        Err(NativeCoverageError::InvalidSignature)
    ));
    let mut depleted = state.clone();
    depleted.builders_mut().unwrap().get_mut(0).unwrap().balance = spec.min_deposit_amount;
    assert!(matches!(
        coverage.verify_bound_bid(&bid, &context(&depleted, &spec, &committee)),
        Err(NativeCoverageError::Bid(_))
    ));
    let mut other_parent = context(&state, &spec, &committee);
    other_parent.parent_root = Hash256::repeat_byte(12);
    assert!(coverage.verify_bound_bid(&bid, &other_parent).is_err());
    let mut changed = bid.clone();
    if let SignedExecutionPayloadBid::Pq022(native) = &mut changed {
        native.message.execution_requests_root = Hash256::repeat_byte(13);
    }
    assert!(coverage.verify_bound_bid(&changed, &ctx).is_err());
}

#[test]
fn native_il_coverage_cache_bounds_authentic_claims_without_overwrite_or_replay() {
    let (state, spec, _, builder) = setup();
    let committee: InclusionListCommittee<E> = (0..16).collect::<Vec<_>>().try_into().unwrap();
    let ctx = context(&state, &spec, &committee);
    let cache = NativeCoverageCache::new(
        state.genesis_validators_root(),
        state.fork().current_version,
    );
    let mut first = None;
    for index in 0..MAX_NATIVE_COVERAGE_SIDECARS {
        let mut message = message(&state, &spec, 0);
        let mut bytes = [0u8; 32];
        bytes[..8].copy_from_slice(&(index as u64 + 1).to_le_bytes());
        message.bid_root = Hash256::from(bytes);
        let authenticated = VerifiedNativeILCoverage::authenticate(
            sign(message, &state, &builder, 421 + index as u32),
            &ctx,
        )
        .unwrap();
        assert_eq!(cache.observe(authenticated.clone(), state.slot()), Ok(true));
        if index == 0 {
            first = Some(authenticated);
        }
    }
    let first = first.unwrap();
    let key = &first.signed().message;
    assert_eq!(cache.observe(first.clone(), state.slot()), Ok(false));
    let mut extra = message(&state, &spec, 0);
    extra.bid_root = Hash256::repeat_byte(99);
    let extra =
        VerifiedNativeILCoverage::authenticate(sign(extra, &state, &builder, 700), &ctx).unwrap();
    assert_eq!(
        cache.observe(extra, state.slot()),
        Err(NativeCoverageCacheError::Capacity)
    );
    assert!(
        cache
            .get(key.slot, key.parent_block_root, key.bid_root)
            .is_some()
    );
    let mut conflicting = key.clone();
    conflicting.committee_bits.set(0, true).unwrap();
    conflicting.inclusion_list_roots[0] = Hash256::repeat_byte(8);
    let conflicting =
        VerifiedNativeILCoverage::authenticate(sign(conflicting, &state, &builder, 701), &ctx)
            .unwrap();
    assert_eq!(
        cache.observe(conflicting, state.slot()),
        Err(NativeCoverageCacheError::ConflictingClaim)
    );
    assert_eq!(
        cache
            .get(key.slot, key.parent_block_root, key.bid_root)
            .unwrap()
            .signed(),
        first.signed()
    );
    let other = NativeCoverageCache::new(Hash256::repeat_byte(99), state.fork().current_version);
    assert_eq!(
        other.observe(first.clone(), state.slot()),
        Err(NativeCoverageCacheError::WrongChain)
    );
    cache.prune(state.slot().saturating_add(1u64));
    assert!(
        cache
            .get(key.slot, key.parent_block_root, key.bid_root)
            .is_none()
    );
    assert_eq!(
        cache.observe(first, state.slot()),
        Err(NativeCoverageCacheError::OutsideWindow)
    );
}

#[test]
fn native_il_coverage_direct_builder_path_uses_real_native_signature() {
    use crate::payload_bid_verification::direct_verified_bid::verify_direct_bid;
    let (state, spec, _, builder) = setup();
    let parent = state.latest_execution_payload_bid().unwrap().block_hash();
    let root = Hash256::repeat_byte(4);
    let message = ExecutionPayloadBidGloas::<E> {
        slot: state.slot(),
        parent_block_root: root,
        parent_block_hash: parent,
        block_hash: types::ExecutionBlockHash::from_root(Hash256::repeat_byte(14)),
        builder_index: 0,
        value: 1,
        gas_limit: 30_000_000,
        prev_randao: *state.get_randao_mix(state.current_epoch()).unwrap(),
        ..Default::default()
    };
    let preferences = types::SignedProposerPreferencesGloas {
        message: types::ProposerPreferences {
            proposal_slot: state.slot(),
            fee_recipient: Address::ZERO,
            target_gas_limit: 30_000_000,
            ..Default::default()
        },
        signature: bls::Signature::empty(),
    };
    let domain = spec.get_domain(
        state.current_epoch(),
        Domain::BeaconBuilder,
        &state.fork(),
        state.genesis_validators_root(),
    );
    let mut bid = SignedExecutionPayloadBid::Pq022(SignedExecutionPayloadBidPq022 {
        message,
        signature: XmssSignatureV022::empty(),
    });
    let signature = builder
        .sign(&bid.message().signing_root(domain).0, 710)
        .unwrap();
    if let SignedExecutionPayloadBid::Pq022(native) = &mut bid {
        native.signature = signature;
    }
    let check = |bid: &SignedExecutionPayloadBid<E>| {
        verify_direct_bid(
            bid,
            state.slot(),
            parent,
            root,
            30_000_000,
            &eth2::types::BuilderPubkeys::default(),
            &preferences,
            &state,
            &spec,
        )
    };
    assert!(check(&bid).is_ok());
    let mut unsigned = bid.clone();
    if let SignedExecutionPayloadBid::Pq022(native) = &mut unsigned {
        native.signature = XmssSignatureV022::empty();
    }
    assert!(matches!(
        check(&unsigned),
        Err(super::super::PayloadBidError::BadSignature)
    ));
    let mut altered = bid.clone();
    if let SignedExecutionPayloadBid::Pq022(native) = &mut altered {
        native.message.value += 1;
    }
    assert!(matches!(
        check(&altered),
        Err(super::super::PayloadBidError::BadSignature)
    ));
    let mut wrong_branch = bid.clone();
    if let SignedExecutionPayloadBid::Pq022(native) = &mut wrong_branch {
        native.message.parent_block_root = Hash256::repeat_byte(15);
    }
    assert!(matches!(
        check(&wrong_branch),
        Err(super::super::PayloadBidError::InvalidParentBlockRoot { .. })
    ));
}

#[test]
fn native_coverage_cold_leases_bound_duplicates_cooldown_cancel_and_pruning() {
    use std::time::{Duration, Instant};
    let (state, spec, _, builder) = setup();
    let committee: InclusionListCommittee<E> = (0..16).collect::<Vec<_>>().try_into().unwrap();
    let ctx = context(&state, &spec, &committee);
    let verified = VerifiedNativeILCoverage::authenticate(
        sign(message(&state, &spec, 0), &state, &builder, 421),
        &ctx,
    )
    .unwrap();
    let claim = verified.signed().message.clone();
    let cache = NativeCoverageCache::new(
        state.genesis_validators_root(),
        state.fork().current_version,
    );
    let key = (claim.slot, claim.parent_block_root, claim.bid_root);
    let begin = |now| cache.begin_cold_fetch(key.0, key.1, key.2, now);
    let now = Instant::now();
    assert!(begin(now).is_none()); // unauthenticated claims cannot allocate work
    assert_eq!(cache.observe(verified.clone(), state.slot()), Ok(true));
    let lease = begin(now).unwrap();
    assert_eq!(lease.signed().message, claim);
    assert!(begin(now + Duration::from_secs(20)).is_none());
    drop(lease); // canceled receiver/task releases in-flight work
    assert!(begin(now + Duration::from_millis(999)).is_none());
    let lease = begin(now + Duration::from_secs(1)).unwrap();
    assert_eq!(cache.observe(verified.clone(), state.slot()), Ok(false));
    assert!(begin(now + Duration::from_secs(2)).is_none());
    cache.prune(state.slot().saturating_add(1u64));
    drop(lease); // pruning cannot let an old lease clear a replacement claim
    assert_eq!(
        cache.observe(verified, state.slot()),
        Err(NativeCoverageCacheError::OutsideWindow)
    );
    assert!(begin(now + Duration::from_secs(3)).is_none());
}

#[test]
fn native_coverage_selection_rechecks_current_materials_parent_preferences_and_exit() {
    use super::selection::verify_covered_native_candidate;
    use crate::inclusion_list_store::{NativeILBuilderView, NativeILMaterialSnapshot};
    let (state, spec, _, builder) = setup();
    let committee: InclusionListCommittee<E> = (0..16).collect::<Vec<_>>().try_into().unwrap();
    let ctx = context(&state, &spec, &committee);
    let cache = NativeCoverageCache::new(
        state.genesis_validators_root(),
        state.fork().current_version,
    );
    let parent = state.latest_execution_payload_bid().unwrap().block_hash();
    let preferences = types::ProposerPreferences {
        proposal_slot: state.slot(),
        validator_index: message(&state, &spec, 0).proposer_index,
        dependent_root: Hash256::repeat_byte(0x31),
        target_gas_limit: 30_000_000,
        ..Default::default()
    };
    let view = NativeILBuilderView {
        inclusion_list_slot: state.slot().saturating_sub(1u64),
        dependent_root: ctx.dependent_root,
        committee_bits: Default::default(),
        inclusion_list_roots: Default::default(),
        material: NativeILMaterialSnapshot {
            transactions: vec![],
            materials: vec![],
        },
    };
    let requests = types::ExecutionRequestsGloas::<E>::default();
    let bid_domain = spec.get_domain(
        state.current_epoch(),
        Domain::BeaconBuilder,
        &state.fork(),
        state.genesis_validators_root(),
    );
    let make_bid = |value, leaf| {
        let message = ExecutionPayloadBidGloas::<E> {
            slot: state.slot(),
            parent_block_hash: parent,
            parent_block_root: ctx.parent_root,
            block_hash: types::ExecutionBlockHash::from_root(Hash256::repeat_byte(
                value as u8 + 10,
            )),
            prev_randao: *state.get_randao_mix(state.current_epoch()).unwrap(),
            gas_limit: 30_000_000,
            builder_index: 0,
            value,
            ..Default::default()
        };
        let signature = builder
            .sign(&message.tree_hash_root().signing_root(bid_domain).0, leaf)
            .unwrap();
        SignedExecutionPayloadBid::Pq022(SignedExecutionPayloadBidPq022 { message, signature })
    };
    let low = make_bid(1, 421);
    let high = make_bid(2, 423);
    let install = |bid: &SignedExecutionPayloadBid<E>, leaf| {
        let mut claim = message(&state, &spec, 0);
        claim.bid_root = bid.message().tree_hash_root();
        let verified =
            VerifiedNativeILCoverage::authenticate(sign(claim, &state, &builder, leaf), &ctx)
                .unwrap();
        cache.observe(verified, state.slot()).unwrap();
    };
    let valid = |bid,
                 view: &NativeILBuilderView,
                 preferences: &types::ProposerPreferences,
                 requests: &types::ExecutionRequestsGloas<E>| {
        verify_covered_native_candidate(
            bid,
            &cache,
            &ctx,
            view,
            preferences,
            parent,
            30_000_000,
            requests,
        )
    };
    install(&low, 422);
    // An uncovered higher bid cannot shadow an earlier covered native candidate.
    let candidates = [&high, &low];
    assert_eq!(
        candidates
            .iter()
            .find(|bid| valid(bid, &view, &preferences, &requests).is_ok())
            .unwrap()
            .message()
            .value(),
        1
    );
    install(&high, 424);
    assert_eq!(
        candidates
            .iter()
            .find(|bid| valid(bid, &view, &preferences, &requests).is_ok())
            .unwrap()
            .message()
            .value(),
        2
    );
    // Simulate a newer trusted store snapshot; unknown proof roots remain only
    // assertions. This prepared-state test grants no IL material authority.
    let mut newer = view.clone();
    newer.committee_bits.set(0, true).unwrap();
    newer.inclusion_list_roots[0] = Hash256::repeat_byte(0x72);
    assert!(valid(&high, &newer, &preferences, &requests).is_err());
    let mut changed_preferences = preferences.clone();
    changed_preferences.fee_recipient = Address::repeat_byte(9);
    assert!(valid(&high, &view, &changed_preferences, &requests).is_err());
    changed_preferences = preferences.clone();
    changed_preferences.target_gas_limit = 40_000_000;
    assert!(valid(&high, &view, &changed_preferences, &requests).is_err());
    changed_preferences = preferences.clone();
    changed_preferences.validator_index = (changed_preferences.validator_index + 1) % 16;
    assert!(valid(&high, &view, &changed_preferences, &requests).is_err());
    assert!(
        verify_covered_native_candidate(
            &high,
            &cache,
            &ctx,
            &view,
            &preferences,
            types::ExecutionBlockHash::from_root(Hash256::repeat_byte(99)),
            30_000_000,
            &requests
        )
        .is_err()
    );
    let mut exiting = requests.clone();
    exiting
        .builder_exits
        .push(types::BuilderExitRequest {
            source_address: state.get_builder(0).unwrap().execution_address,
            pubkey: types::encode_deposit_pubkey(builder.public_key()).unwrap(),
        })
        .unwrap();
    assert!(valid(&high, &view, &preferences, &exiting).is_err());
    let mut prefixed = exiting.builder_exits[0].pubkey.as_serialized().to_vec();
    prefixed[0] = 1;
    exiting.builder_exits[0].pubkey = bls::PublicKeyBytes::deserialize(&prefixed).unwrap();
    assert!(valid(&high, &view, &preferences, &exiting).is_err());
    assert!(
        !super::super::gossip_verified_bid::builder_exit_requested(
            state.get_builder(0).unwrap(),
            &exiting
        ),
        "historical BLS mapping remains distinct"
    );
    exiting.builder_exits[0].source_address = Address::repeat_byte(0x99);
    assert!(valid(&high, &view, &preferences, &exiting).is_ok());

    let mut depleted = state.clone();
    depleted.builders_mut().unwrap().get_mut(0).unwrap().balance = spec.min_deposit_amount;
    assert!(
        verify_covered_native_candidate(
            &high,
            &cache,
            &context(&depleted, &spec, &committee),
            &view,
            &preferences,
            parent,
            30_000_000,
            &requests
        )
        .is_err()
    );
    let mut invalid = high.clone();
    if let SignedExecutionPayloadBid::Pq022(native) = &mut invalid {
        native.signature = XmssSignatureV022::empty();
    }
    assert!(matches!(
        valid(&invalid, &view, &preferences, &requests),
        Err(NativeCoverageError::InvalidSignature)
    ));
}
