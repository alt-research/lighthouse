use super::*;
use crate::inclusion_list_verification::native_package::tests::setup;
use types::{NativeILCoverage8288, XmssSignatureV022, consts::gloas::BUILDER_INDEX_SELF_BUILD};

fn packet<T: BeaconChainTypes>(
    chain: &Arc<BeaconChain<T>>,
    keys: &[xmss::v022::XmssSecretKey],
    leaf: u32,
) -> Arc<SignedNativeILCoverage8288> {
    let slot = chain.slot_clock.now().unwrap();
    let head = chain.canonical_head.cached_head();
    let parent = head.head_block_root();
    let (_, dependent_root) = chain
        .inclusion_list_committee(parent, slot.saturating_sub(1u64))
        .unwrap();
    let mut state = head.snapshot.beacon_state.clone();
    state.build_all_caches(&chain.spec).unwrap();
    complete_state_advance(&mut state, None, slot, None, &chain.spec).unwrap();
    let proposer = state.get_beacon_proposer_index(slot, &chain.spec).unwrap();
    let message = NativeILCoverage8288 {
        slot,
        proposer_index: proposer as u64,
        builder_index: BUILDER_INDEX_SELF_BUILD,
        parent_block_root: parent,
        bid_root: Hash256::repeat_byte(33),
        inclusion_list_slot: slot.saturating_sub(1u64),
        dependent_root,
        committee_bits: Default::default(),
        inclusion_list_roots: Default::default(),
    };
    let root = message.private_signing_root(
        state.fork().current_version,
        state.genesis_validators_root(),
    );
    Arc::new(SignedNativeILCoverage8288 {
        message,
        signature: keys[proposer].sign(&root.0, leaf).unwrap(),
    })
}

#[tokio::test]
async fn native_coverage_gateway_resolves_stored_parent_and_keeps_assertions_separate() {
    let (harness, keys, _) = setup(true);
    let chain = harness.chain.clone();
    let signed = packet(&chain, &keys, 121);
    let message = signed.message.clone();
    let admit = |signed| {
        chain
            .admit_native_coverage(
                signed,
                chain.slot_clock.now_duration().unwrap(),
                chain.reserve_native_coverage_ingress().unwrap(),
            )
            .unwrap()
    };
    assert!(
        chain
            .verify_and_import_native_coverage(admit(signed.clone()))
            .await
            .unwrap()
    );
    assert!(
        !chain
            .verify_and_import_native_coverage(admit(signed.clone()))
            .await
            .unwrap()
    );
    assert_eq!(
        chain
            .native_il_coverage_cache
            .get(message.slot, message.parent_block_root, message.bid_root)
            .unwrap()
            .signed(),
        &signed
    );
    let view = chain
        .native_builder_inclusion_view(message.parent_block_root, message.slot)
        .unwrap();
    assert!(view.material.materials.is_empty());
    assert!(view.material.transactions.is_empty());
    assert!(
        chain
            .gossip_verified_payload_bid_cache
            .get_highest_bid(
                message.slot,
                crate::payload_bid_verification::payload_bid_cache::BidParent {
                    parent_block_hash: types::ExecutionBlockHash::zero(),
                    parent_block_root: message.parent_block_root
                }
            )
            .is_none()
    );
    let mut invalid = (*signed).clone();
    invalid.message.bid_root = Hash256::repeat_byte(34);
    invalid.signature = XmssSignatureV022::empty();
    assert!(matches!(
        chain
            .verify_and_import_native_coverage(admit(Arc::new(invalid)))
            .await,
        Err(NativeCoverageIngressError::Authentication(
            NativeCoverageError::InvalidSignature
        ))
    ));
    assert!(
        chain
            .native_il_coverage_cache
            .get(
                message.slot,
                message.parent_block_root,
                Hash256::repeat_byte(34)
            )
            .is_none()
    );
    let mut wrong_parent = (*signed).clone();
    wrong_parent.message.parent_block_root = Hash256::repeat_byte(99);
    assert!(matches!(
        chain
            .verify_and_import_native_coverage(admit(Arc::new(wrong_parent)))
            .await,
        Err(NativeCoverageIngressError::Unavailable(_))
    ));
    let mut wrong_dependency = (*signed).clone();
    wrong_dependency.message.dependent_root = Hash256::repeat_byte(99);
    assert!(matches!(
        chain
            .verify_and_import_native_coverage(admit(Arc::new(wrong_dependency)))
            .await,
        Err(NativeCoverageIngressError::Authentication(
            NativeCoverageError::Scope(_)
        ))
    ));
    let (other, _, _) = setup(true);
    let foreign = chain.reserve_native_coverage_ingress().unwrap();
    assert!(matches!(
        other.chain.admit_native_coverage(
            signed,
            chain.slot_clock.now_duration().unwrap(),
            foreign
        ),
        Err(NativeCoverageIngressError::Authentication(
            NativeCoverageError::Scope(_)
        ))
    ));
}

#[tokio::test]
async fn native_coverage_gateway_bounds_queue_and_rechecks_clock_after_wait() {
    let (harness, keys, _) = setup(true);
    let chain = harness.chain.clone();
    let signed = packet(&chain, &keys, 121);
    let mut reservations = Vec::new();
    for _ in 0..16 {
        reservations.push(chain.reserve_native_coverage_ingress().unwrap());
    }
    assert!(matches!(
        chain.reserve_native_coverage_ingress(),
        Err(NativeCoverageIngressError::Unavailable(_))
    ));
    drop(reservations);
    let pending = chain
        .admit_native_coverage(
            signed.clone(),
            chain.slot_clock.now_duration().unwrap(),
            chain.reserve_native_coverage_ingress().unwrap(),
        )
        .unwrap();
    let (_, work) = chain.inclusion_list_store.read().native_validation_limits();
    let busy = work.clone().acquire_many_owned(4).await.unwrap();
    let task_chain = chain.clone();
    let task =
        tokio::spawn(async move { task_chain.verify_and_import_native_coverage(pending).await });
    tokio::task::yield_now().await;
    harness.set_current_slot(Slot::new(4));
    drop(busy);
    assert!(matches!(
        task.await.unwrap(),
        Err(NativeCoverageIngressError::Unavailable(_))
    ));
    assert!(
        chain
            .native_il_coverage_cache
            .get(
                signed.message.slot,
                signed.message.parent_block_root,
                signed.message.bid_root
            )
            .is_none()
    );
    let mut restored = Vec::new();
    for _ in 0..16 {
        restored.push(chain.reserve_native_coverage_ingress().unwrap());
    }
    drop(restored);
    harness.set_current_slot(Slot::new(1));
    let pending = chain
        .admit_native_coverage(
            signed,
            chain.slot_clock.now_duration().unwrap(),
            chain.reserve_native_coverage_ingress().unwrap(),
        )
        .unwrap();
    let busy = work.acquire_many_owned(4).await.unwrap();
    let task_chain = chain.clone();
    let task =
        tokio::spawn(async move { task_chain.verify_and_import_native_coverage(pending).await });
    tokio::task::yield_now().await;
    task.abort();
    assert!(task.await.unwrap_err().is_cancelled());
    drop(busy);
    let mut restored = Vec::new();
    for _ in 0..16 {
        restored.push(chain.reserve_native_coverage_ingress().unwrap());
    }
}
