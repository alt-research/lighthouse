use super::*;
use crate::inclusion_list_verification::native_package::tests::setup_with_genesis_mutator;
use crate::test_utils::{BeaconChainHarness, EphemeralHarnessType};
use slot_clock::SlotClock;
use types::{
    Address, Builder, Domain, Epoch, EthSpec, MinimalEthSpec, ProposerPreferences,
    SignedProposerPreferencesPq022, SignedRoot,
};

type E = MinimalEthSpec;
type Harness = BeaconChainHarness<EphemeralHarnessType<E>>;

fn setup() -> (
    Harness,
    Vec<xmss::v022::XmssSecretKey>,
    Arc<types::ChainSpec>,
) {
    let key = xmss::v022::XmssSecretKey::from_pruned_seed(&[0x7a; 32], 501..=510).unwrap();
    setup_with_genesis_mutator(true, |state| {
        for version in [PAYLOAD_BUILDER_VERSION, PAYLOAD_BUILDER_VERSION + 1] {
            state
                .builders_mut()
                .unwrap()
                .push(Builder {
                    pubkey: key.public_key(),
                    version,
                    execution_address: Address::repeat_byte(0x42),
                    balance: 32_000_000_000,
                    deposit_epoch: Epoch::new(0),
                    withdrawable_epoch: Epoch::new(u64::MAX),
                })
                .unwrap();
        }
    })
}

fn preferences(harness: &Harness, keys: &[xmss::v022::XmssSecretKey], slot: Slot, leaf: u32) {
    let chain = &harness.chain;
    let parent = harness.head_block_root();
    let state = chain.native_parent_proposal_state(parent, slot).unwrap();
    let proposer = state.get_beacon_proposer_index(slot, &chain.spec).unwrap();
    let root = state
        .proposer_shuffling_decision_root_at_epoch(state.current_epoch(), parent, &chain.spec)
        .unwrap();
    let message = ProposerPreferences {
        proposal_slot: slot,
        validator_index: proposer as u64,
        dependent_root: root,
        fee_recipient: Address::repeat_byte(0x51),
        target_gas_limit: 30_000_000,
    };
    let domain = chain.spec.get_domain(
        slot.epoch(E::slots_per_epoch()),
        Domain::ProposerPreferences,
        &state.fork(),
        chain.genesis_validators_root,
    );
    let signed = SignedProposerPreferencesPq022 {
        signature: keys[proposer]
            .sign(&message.signing_root(domain).0, leaf)
            .unwrap(),
        message,
    };
    chain
        .verify_pq022_proposer_preferences_for_gossip(Arc::new(signed))
        .unwrap();
}

#[tokio::test]
async fn native_builder_inputs_actual_parent_authenticated_preferences_and_inactive_role() {
    let (harness, keys, spec) = setup();
    let chain = &harness.chain;
    let parent = harness.head_block_root();
    let slot = Slot::new(1);
    assert!(
        chain
            .native_builder_inputs(slot, 0, 1, Some(parent))
            .await
            .is_err()
    );
    preferences(&harness, &keys, slot, 121);
    let (inputs, lease) = chain
        .native_builder_inputs(slot, 0, 1, Some(parent))
        .await
        .unwrap();
    assert_eq!(inputs.parent_block_root, parent);
    assert_eq!(
        inputs.genesis_validators_root,
        chain.genesis_validators_root
    );
    assert_eq!(inputs.fork.current_version, spec.pq_fork_version);
    assert_eq!(inputs.slot, slot);
    assert_eq!(inputs.builder_index, 0);
    assert_eq!(inputs.bid_value_gwei, 1);
    assert!(!inputs.builder_active);
    assert!(!inputs.builder_eligible());
    assert_eq!(inputs.builder_balance_gwei, 32_000_000_000);
    assert_eq!(inputs.builder_execution_address, Address::repeat_byte(0x42));
    assert_eq!(
        inputs.parent_gas_limit,
        chain
            .canonical_head
            .cached_head()
            .snapshot
            .beacon_state
            .latest_execution_payload_bid()
            .unwrap()
            .gas_limit()
    );
    assert_eq!(inputs.fee_recipient, Address::repeat_byte(0x51));
    assert_eq!(inputs.target_gas_limit, 30_000_000);
    assert_eq!(
        inputs.timestamp,
        chain.slot_clock.start_of(slot).unwrap().as_secs()
    );
    assert_eq!(inputs.inclusion_list_slot, Slot::new(0));
    assert!(inputs.inclusion_list_transactions.is_empty());
    assert!(inputs.inclusion_list_materials.is_empty());
    assert!(inputs.highest_bid.is_none());
    assert!(chain.check_native_builder_input_scope(&inputs).is_ok());
    drop(lease);
    assert!(
        chain
            .native_builder_inputs(slot, 2, 1, Some(parent))
            .await
            .is_err()
    );
    assert!(matches!(
        chain.native_builder_inputs(slot, 1, 1, Some(parent)).await,
        Err(Error::Authentication(NativeCoverageError::Scope(_)))
    ));
    assert!(
        chain
            .native_builder_inputs(slot, 0, 1, Some(Hash256::repeat_byte(0xaa)))
            .await
            .is_err()
    );
    let mut foreign = inputs.clone();
    foreign.genesis_validators_root = Hash256::repeat_byte(0x55);
    assert!(chain.check_native_builder_input_scope(&foreign).is_err());
    foreign = inputs.clone();
    foreign.fork.current_version = [1; 4];
    assert!(chain.check_native_builder_input_scope(&foreign).is_err());
    // Reading inputs neither registers nor activates the genesis fixture builder.
    assert_eq!(
        chain
            .canonical_head
            .cached_head()
            .snapshot
            .beacon_state
            .finalized_checkpoint()
            .epoch,
        Epoch::new(0)
    );
    harness.set_current_slot(Slot::new(4));
    assert!(chain.check_native_builder_input_scope(&inputs).is_err());
}

#[tokio::test]
async fn native_builder_inputs_precompute_before_ptc_and_own_separate_response_capacity() {
    let (harness, keys, _) = setup();
    let chain = &harness.chain;
    let slot = Slot::new(2);
    preferences(&harness, &keys, slot, 121);
    // Current clock is exactly slot 1, before its PTC due. Snapshot preparation
    // for slot 2 is allowed; the unchanged bid/coverage publication gate is not.
    let mut leases = Vec::new();
    for _ in 0..4 {
        let (inputs, lease) = chain.native_builder_inputs(slot, 0, 1, None).await.unwrap();
        assert_eq!(inputs.slot, slot);
        assert!(!inputs.builder_eligible());
        leases.push(lease);
    }
    assert!(chain.native_builder_inputs(slot, 0, 1, None).await.is_err());
    let mut ingress = Vec::new();
    for _ in 0..16 {
        ingress.push(chain.reserve_native_coverage_ingress().unwrap());
    }
    assert!(chain.reserve_native_coverage_ingress().is_err());
    drop(ingress);
    drop(leases);
    let (_, lease) = chain.native_builder_inputs(slot, 0, 1, None).await.unwrap();
    drop(lease);
}

#[tokio::test]
async fn native_builder_inputs_queue_cancellation_and_stale_clock_release_admission() {
    let (harness, keys, _) = setup();
    let chain = harness.chain.clone();
    let slot = Slot::new(1);
    preferences(&harness, &keys, slot, 121);
    let (_, workers) = chain.inclusion_list_store.read().native_validation_limits();
    let busy = workers.clone().acquire_many_owned(4).await.unwrap();
    let pending_chain = chain.clone();
    let task =
        tokio::spawn(async move { pending_chain.native_builder_inputs(slot, 0, 1, None).await });
    tokio::task::yield_now().await;
    task.abort();
    assert!(task.await.unwrap_err().is_cancelled());
    drop(busy);
    let (_, lease) = chain.native_builder_inputs(slot, 0, 1, None).await.unwrap();
    drop(lease);
    let busy = workers.acquire_many_owned(4).await.unwrap();
    let pending_chain = chain.clone();
    let task =
        tokio::spawn(async move { pending_chain.native_builder_inputs(slot, 0, 1, None).await });
    tokio::task::yield_now().await;
    harness.set_current_slot(Slot::new(4));
    drop(busy);
    assert!(task.await.unwrap().is_err());
    let leases: Vec<_> = (0..4)
        .map(|_| {
            chain
                .native_il_coverage_cache
                .reserve_builder_inputs()
                .unwrap()
        })
        .collect();
    assert!(
        chain
            .native_il_coverage_cache
            .reserve_builder_inputs()
            .is_err()
    );
    drop(leases);
}

#[tokio::test]
async fn native_builder_inputs_keep_late_verified_originals_and_unsigned_committee_roots() {
    use tree_hash::TreeHash;
    use types::{InclusionList, NativeInclusionPackage8288, SignedInclusionListPq022};
    let (harness, keys, spec) = setup();
    let chain = &harness.chain;
    let parent = harness.head_block_root();
    let proposal = Slot::new(2);
    preferences(&harness, &keys, proposal, 122);
    let (empty, lease) = chain
        .native_builder_inputs(proposal, 0, 1, Some(parent))
        .await
        .unwrap();
    assert!(empty.inclusion_list_materials.is_empty());
    drop(lease);
    let vectors: serde_json::Value = serde_json::from_str(include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../consensus/types/tests/fixtures/native-il-material/codec.json"
    )))
    .unwrap();
    let material: types::NativeInclusionMaterial8288 =
        serde_json::from_value(vectors[1]["material"].clone()).unwrap();
    let il_slot = Slot::new(1);
    let (committee, dependent_root) = chain.inclusion_list_committee(parent, il_slot).unwrap();
    let index = committee[0];
    let message = InclusionList {
        slot: il_slot,
        validator_index: index,
        dependent_root,
        transactions: material.decode().unwrap().transactions,
    };
    let domain = spec.get_domain(
        Epoch::new(0),
        Domain::InclusionListCommittee,
        &spec.fork_at_epoch(Epoch::new(0)),
        chain.genesis_validators_root,
    );
    let signed = SignedInclusionListPq022 {
        signature: keys[index as usize]
            .sign(&message.signing_root(domain).0, 121)
            .unwrap(),
        message: message.clone(),
    };
    let package = NativeInclusionPackage8288::new(signed, material.clone()).unwrap();
    // The original is imported after its timely deadline. Builder preparation
    // must still cover it. EL crypto here is explicitly a controlled gateway
    // verdict; the XMSS signature and committee authentication are genuine.
    harness.set_current_slot(proposal);
    let server = &harness.mock_execution_layer.as_ref().unwrap().server;
    chain
        .execution_layer
        .as_ref()
        .unwrap()
        .get_engine_capabilities(Some(Duration::ZERO))
        .await
        .unwrap();
    server.push_method_response(
        "engine_verifyInclusionListPqV1",
        serde_json::json!({"id":1,"jsonrpc":"2.0","result":true}),
    );
    let verified = chain
        .verify_native_package_from_rpc(package, chain.slot_clock.now_duration().unwrap())
        .await
        .unwrap();
    assert_eq!(
        chain.import_native_package(verified).unwrap(),
        crate::inclusion_list_store::InsertOutcome::New
    );
    let (inputs, _lease) = chain
        .native_builder_inputs(proposal, 0, 1, Some(parent))
        .await
        .unwrap();
    assert_eq!(inputs.inclusion_list_slot, il_slot);
    assert_eq!(inputs.dependent_root, dependent_root);
    // The original signed IL deliberately repeats a transaction. Engine build
    // input is a deduplicated union, while the complete material and unsigned
    // IL root must retain the original two-entry statement byte for byte.
    assert_eq!(message.transactions.len(), 2);
    assert_eq!(inputs.inclusion_list_transactions.len(), 1);
    assert_eq!(
        inputs.inclusion_list_transactions[0],
        message.transactions[0]
    );
    assert_eq!(inputs.inclusion_list_materials.as_ref(), &[material]);
    for (position, member) in committee.iter().enumerate() {
        assert_eq!(
            inputs.committee_bits.get(position).unwrap(),
            *member == index
        );
        assert_eq!(
            inputs.inclusion_list_roots[position],
            if *member == index {
                message.tree_hash_root()
            } else {
                Hash256::ZERO
            }
        );
    }
    assert!(!inputs.builder_eligible());
}
