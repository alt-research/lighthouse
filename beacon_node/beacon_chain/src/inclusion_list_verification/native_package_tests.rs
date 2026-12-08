use super::*;
use crate::{
    ChainConfig,
    chain_config::PqProverConfig,
    test_utils::{BeaconChainHarness, EphemeralHarnessType, HARNESS_GENESIS_TIME},
};
use execution_layer::test_utils::DEFAULT_ENGINE_CAPABILITIES;
use serde_json::json;
use types::{
    ChainSpec, ConsensusProfile, Domain, Epoch, ForkName, Hash256, InclusionList, MinimalEthSpec,
    SignedRoot, Slot, XmssSignatureV022,
};

type E = MinimalEthSpec;
type Harness = BeaconChainHarness<EphemeralHarnessType<E>>;
pub(crate) fn setup(full: bool) -> (Harness, Vec<xmss::v022::XmssSecretKey>, Arc<ChainSpec>) {
    setup_with_genesis_mutator(full, |_| {})
}
pub(crate) fn setup_with_genesis_mutator(
    full: bool,
    mutate: impl FnOnce(&mut types::BeaconState<E>),
) -> (Harness, Vec<xmss::v022::XmssSecretKey>, Arc<ChainSpec>) {
    let mut spec = ForkName::Pq022.make_genesis_spec(ChainSpec::minimal());
    if full {
        spec.consensus_profile = ConsensusProfile::Dependency8288Pq022Material;
        spec.pq_fork_version = [0x82, 0x88, 0, 4];
    }
    spec.x_committee_counts = vec![1];
    spec.min_genesis_active_validator_count = 16;
    spec.min_genesis_time = 0;
    spec.validate_consensus_profile().unwrap();
    let spec = Arc::new(spec);
    let keys = (1..=16)
        .map(|i| xmss::v022::XmssSecretKey::from_pruned_seed(&[i + 0xc0; 32], 121..=140).unwrap())
        .collect::<Vec<_>>();
    // This is an IL authentication test, not a VRF production qualification.
    let validators = keys
        .iter()
        .map(|key| state_processing::genesis::PqGenesisValidator {
            pubkey: key.public_key(),
            vrf_root: Hash256::repeat_byte(0xe9),
            withdrawal_credentials: Hash256::repeat_byte(3),
            balance: 32_000_000_000,
        })
        .collect();
    let header = execution_layer::test_utils::generate_genesis_header::<E>(&spec).unwrap();
    let mut state = state_processing::genesis::initialize_pq_genesis(
        header.block_hash().0,
        HARNESS_GENESIS_TIME,
        validators,
        Some(header),
        &spec,
    )
    .unwrap();
    mutate(&mut state);
    let harness = BeaconChainHarness::<EphemeralHarnessType<E>>::builder(E::default())
        .spec(spec.clone())
        .deterministic_keypairs(16)
        .chain_config(ChainConfig {
            pq_prover: Some(PqProverConfig::InProcess {
                threads: 2,
                allow_unbound_leaves: false,
            }),
            verify_envelope_payload_hash_on_cl: false,
            ..ChainConfig::default()
        })
        .genesis_state_ephemeral_store(state)
        .mock_execution_layer_with_profile()
        .build();
    harness.set_current_slot(Slot::new(1));
    let mut caps = DEFAULT_ENGINE_CAPABILITIES;
    caps.new_payload_pq_il_v1 = true;
    caps.new_payload_pq_il_v2 = true;
    caps.get_payload_v8 = true;
    caps.get_inclusion_list_pq_v1 = true;
    caps.verify_inclusion_list_pq_v1 = true;
    harness
        .mock_execution_layer
        .as_ref()
        .unwrap()
        .server
        .set_engine_capabilities(caps);
    (harness, keys, spec)
}
fn material() -> NativeInclusionMaterial8288 {
    // Deliberately opaque structural EL codec fixture. The EL verdict is
    // controlled in these gateway tests; genuine EL crypto is a separate gate.
    let vectors: serde_json::Value = serde_json::from_str(include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../consensus/types/tests/fixtures/native-il-material/codec.json"
    )))
    .unwrap();
    serde_json::from_value(vectors[1]["material"].clone()).unwrap()
}
fn response(valid: bool) -> serde_json::Value {
    json!({"id":1,"jsonrpc":"2.0","result":valid})
}
#[tokio::test]
async fn native_complete_gateway_real_signature_el_verdict_controls_seen_and_snapshots() {
    let (harness, keys, spec) = setup(true);
    let chain = &harness.chain;
    let server = &harness.mock_execution_layer.as_ref().unwrap().server;
    chain
        .execution_layer
        .as_ref()
        .unwrap()
        .get_engine_capabilities(Some(Duration::ZERO))
        .await
        .unwrap();
    server.take_previous_request();
    let slot = Slot::new(1);
    let (committee, root) = chain
        .inclusion_list_committee(harness.head_block_root(), slot)
        .unwrap();
    let index = committee[0];
    let material = material();
    let message = InclusionList {
        slot,
        validator_index: index,
        dependent_root: root,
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
    let package = NativeInclusionPackage8288::new(signed.clone(), material.clone()).unwrap();
    let seen = chain.slot_clock.now_duration().unwrap();
    assert!(
        chain
            .verify_native_inclusion_list_for_gossip(signed.clone(), seen)
            .is_err()
    );
    let mut invalid = package.clone();
    invalid.signed_inclusion_list.signature = XmssSignatureV022::empty();
    assert!(matches!(
        chain.verify_native_package_for_gossip(invalid, seen).await,
        Err(NativeILPackageError::Authentication(
            InclusionListVerificationError::InvalidSignature
        ))
    ));
    assert!(server.take_previous_request().is_none());
    let mut invalid = package.clone();
    invalid.signed_inclusion_list.message.transactions = types::ProgressiveTransactions::empty();
    assert!(matches!(
        chain.verify_native_package_for_gossip(invalid, seen).await,
        Err(NativeILPackageError::Scope(_))
    ));
    assert!(server.take_previous_request().is_none());
    server.push_method_response("engine_verifyInclusionListPqV1", response(false));
    assert!(matches!(
        chain
            .verify_native_package_for_gossip(package.clone(), seen)
            .await,
        Err(NativeILPackageError::InvalidDependencyProof)
    ));
    let request = server.take_previous_request().unwrap();
    assert_eq!(request["method"], "engine_verifyInclusionListPqV1");
    assert_eq!(request["params"][0], json!(material));
    assert_eq!(
        request["params"][1],
        format!(
            "0x{:x}",
            chain.slot_clock.start_of(slot + 1_u64).unwrap().as_secs()
        )
    );
    assert!(
        !chain
            .inclusion_list_store
            .read()
            .seen_two_valid_messages(slot, root, index)
    );
    assert!(
        chain
            .native_inclusion_material_snapshot(harness.head_block_root(), slot, true)
            .unwrap()
            .materials
            .is_empty()
    );
    server.push_method_response(
        "engine_verifyInclusionListPqV1",
        json!({"id":1,"jsonrpc":"2.0","error":{"code":-32603,"message":"verifier unavailable"}}),
    );
    assert!(matches!(
        chain
            .verify_native_package_for_gossip(package.clone(), seen)
            .await,
        Err(NativeILPackageError::LocalUnavailable(_))
    ));
    assert!(
        !chain
            .inclusion_list_store
            .read()
            .seen_two_valid_messages(slot, root, index)
    );
    server.push_method_response("engine_verifyInclusionListPqV1", response(true));
    let mut wrong_context = chain
        .verify_native_package_for_gossip(package.clone(), seen)
        .await
        .unwrap();
    wrong_context.genesis_validators_root = Hash256::repeat_byte(0x99);
    assert!(matches!(
        chain.import_native_package(wrong_context),
        Err(NativeILPackageError::Scope(_))
    ));
    assert!(
        chain
            .native_inclusion_material_snapshot(harness.head_block_root(), slot, true)
            .unwrap()
            .materials
            .is_empty()
    );
    server.push_method_response("engine_verifyInclusionListPqV1", response(true));
    let verified = chain
        .verify_native_package_for_gossip(package.clone(), seen)
        .await
        .unwrap();
    assert!(
        chain
            .native_inclusion_material_snapshot(harness.head_block_root(), slot, true)
            .unwrap()
            .materials
            .is_empty()
    );
    assert_eq!(
        chain.import_native_package(verified).unwrap(),
        InsertOutcome::New
    );
    let snapshot = chain
        .native_inclusion_material_snapshot(harness.head_block_root(), slot, true)
        .unwrap();
    assert_eq!(snapshot.transactions.len(), 1);
    assert_eq!(snapshot.materials, vec![material.clone()]);
    assert_eq!(
        snapshot.materials[0].decode().unwrap().transactions.len(),
        2
    );
    let proposer = chain
        .proposer_inclusion_lists(harness.head_block_root(), Slot::new(2))
        .unwrap();
    assert_eq!(proposer.materials, Some(vec![material.clone()]));
    assert_eq!(proposer.transactions.len(), 1);
    let second = NativeInclusionPackage8288::new(
        SignedInclusionListPq022 {
            signature: keys[index as usize]
                .sign(&message.signing_root(domain).0, 122)
                .unwrap(),
            message: message.clone(),
        },
        material.clone(),
    )
    .unwrap();
    server.push_method_response("engine_verifyInclusionListPqV1", response(true));
    let verified = chain
        .verify_native_package_for_gossip(second, seen)
        .await
        .unwrap();
    assert_eq!(
        chain.import_native_package(verified).unwrap(),
        InsertOutcome::SecondSignature
    );
    assert!(
        !chain
            .inclusion_list_store
            .read()
            .seen_twice(slot, root, index)
    );
    assert_eq!(
        chain
            .native_inclusion_material_snapshot(harness.head_block_root(), slot, true)
            .unwrap()
            .materials
            .len(),
        1
    );
    server.take_previous_request();
    let third = NativeInclusionPackage8288::new(
        SignedInclusionListPq022 {
            signature: keys[index as usize]
                .sign(&message.signing_root(domain).0, 124)
                .unwrap(),
            message,
        },
        material.clone(),
    )
    .unwrap();
    assert!(matches!(
        chain.verify_native_package_for_gossip(third, seen).await,
        Err(NativeILPackageError::Authentication(
            InclusionListVerificationError::AlreadySeenTwice { .. }
        ))
    ));
    assert!(server.take_previous_request().is_none());
    harness.set_current_slot(Slot::new(2));
    let other = committee
        .iter()
        .copied()
        .find(|member| *member != index)
        .unwrap();
    let seen = chain.slot_clock.now_duration().unwrap();
    let message = InclusionList {
        slot,
        validator_index: other,
        dependent_root: root,
        transactions: material.decode().unwrap().transactions,
    };
    let package = NativeInclusionPackage8288::new(
        SignedInclusionListPq022 {
            signature: keys[other as usize]
                .sign(&message.signing_root(domain).0, 121)
                .unwrap(),
            message,
        },
        material,
    )
    .unwrap();
    server.push_method_response("engine_verifyInclusionListPqV1", response(true));
    let verified = chain
        .verify_native_package_from_rpc(package, seen)
        .await
        .unwrap();
    assert_eq!(
        chain.import_native_package(verified).unwrap(),
        InsertOutcome::New
    );
    assert_eq!(
        chain
            .native_inclusion_material_snapshot(harness.head_block_root(), slot, true)
            .unwrap()
            .materials
            .len(),
        1
    );
    assert_eq!(
        chain
            .native_inclusion_material_snapshot(harness.head_block_root(), slot, false)
            .unwrap()
            .materials
            .len(),
        2
    );
}
#[tokio::test]
async fn native_complete_gateway_bounds_pending_work_and_cancellation_without_seen_mutation() {
    let (harness, keys, spec) = setup(true);
    let chain = &harness.chain;
    let slot = Slot::new(1);
    let (committee, root) = chain
        .inclusion_list_committee(harness.head_block_root(), slot)
        .unwrap();
    let index = committee[0];
    let material = material();
    let message = InclusionList {
        slot,
        validator_index: index,
        dependent_root: root,
        transactions: material.decode().unwrap().transactions,
    };
    let domain = spec.get_domain(
        Epoch::new(0),
        Domain::InclusionListCommittee,
        &spec.fork_at_epoch(Epoch::new(0)),
        chain.genesis_validators_root,
    );
    let package = NativeInclusionPackage8288::new(
        SignedInclusionListPq022 {
            signature: keys[index as usize]
                .sign(&message.signing_root(domain).0, 121)
                .unwrap(),
            message,
        },
        material,
    )
    .unwrap();
    let seen = chain.slot_clock.now_duration().unwrap();
    let (admissions, work) = chain.inclusion_list_store.read().native_validation_limits();
    let foreign = NativeILIngress {
        admission: Arc::new(tokio::sync::Semaphore::new(1))
            .try_acquire_owned()
            .unwrap(),
    };
    assert!(matches!(
        chain.admit_reserved_native_package_for_gossip(package.clone(), seen, foreign),
        Err(NativeILPackageError::Scope(_))
    ));
    assert_eq!(admissions.available_permits(), 16);
    let held = admissions.clone().try_acquire_many_owned(16).unwrap();
    assert!(matches!(
        chain
            .verify_native_package_for_gossip(package.clone(), seen)
            .await,
        Err(NativeILPackageError::LocalUnavailable(_))
    ));
    drop(held);
    let held = work.clone().try_acquire_many_owned(4).unwrap();
    assert!(
        tokio::time::timeout(
            Duration::from_millis(20),
            chain.verify_native_package_for_gossip(package, seen)
        )
        .await
        .is_err()
    );
    drop(held);
    assert_eq!(admissions.available_permits(), 16);
    assert_eq!(work.available_permits(), 4);
    assert!(
        !chain
            .inclusion_list_store
            .read()
            .seen_two_valid_messages(slot, root, index)
    );
}

#[tokio::test]
async fn native_complete_existing_arrival_keeps_extra_retained_slot_without_widening_fresh_rpc() {
    let (harness, keys, spec) = setup(true);
    let chain = &harness.chain;
    let slot = Slot::new(1);
    let (committee, root) = chain
        .inclusion_list_committee(harness.head_block_root(), slot)
        .unwrap();
    let index = committee[0];
    let material = material();
    let message = InclusionList {
        slot,
        validator_index: index,
        dependent_root: root,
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
        message,
    };
    let seen = chain.slot_clock.now_duration().unwrap();
    verify_arrival(chain, slot, seen, false).unwrap();
    let package = NativeInclusionPackage8288::new(signed.clone(), material.clone()).unwrap();
    let pending = chain
        .admit_native_package_for_gossip(package, seen)
        .unwrap();
    chain
        .execution_layer
        .as_ref()
        .unwrap()
        .get_engine_capabilities(Some(Duration::ZERO))
        .await
        .unwrap();
    harness.set_current_slot(slot + spec.min_slots_for_inclusion_lists_requests + 1_u64);
    assert!(matches!(
        verify_arrival(chain, slot, chain.slot_clock.now_duration().unwrap(), true),
        Err(NativeILPackageError::Authentication(
            InclusionListVerificationError::PastSlot { .. }
        ))
    ));
    assert!(
        authenticate_existing_arrival(chain, signed.clone(), seen)
            .unwrap()
            .is_timely
    );
    harness
        .mock_execution_layer
        .as_ref()
        .unwrap()
        .server
        .push_method_response("engine_verifyInclusionListPqV1", response(true));
    let verified = chain.verify_admitted_native_package(pending).await.unwrap();
    assert_eq!(
        chain.import_native_package(verified).unwrap(),
        InsertOutcome::New
    );
    assert_eq!(
        chain
            .native_inclusion_material_snapshot(harness.head_block_root(), slot, true)
            .unwrap()
            .materials,
        vec![material]
    );
    harness.set_current_slot(slot + spec.min_slots_for_inclusion_lists_requests + 2_u64);
    assert!(matches!(
        authenticate_existing_arrival(chain, signed, seen),
        Err(InclusionListVerificationError::PastSlot { .. })
    ));
    assert!(
        !chain
            .inclusion_list_store
            .read()
            .seen_two_valid_messages(slot, root, index)
    );
}

#[tokio::test]
async fn native_complete_producer_binds_next_slot_execution_head_scope_and_deadline() {
    let (harness, _, spec) = setup(true);
    let chain = &harness.chain;
    let server = &harness.mock_execution_layer.as_ref().unwrap().server;
    chain
        .execution_layer
        .as_ref()
        .unwrap()
        .get_engine_capabilities(Some(Duration::ZERO))
        .await
        .unwrap();
    server.take_previous_request();
    let slot = Slot::new(1);
    let (committee, root) = chain
        .inclusion_list_committee(harness.head_block_root(), slot)
        .unwrap();
    let index = committee[0];
    assert!(matches!(
        chain
            .produce_native_inclusion_candidate(slot, index, Hash256::repeat_byte(0xff))
            .await,
        Err(NativeILPackageError::Scope(_))
    ));
    assert!(matches!(
        chain.native_il_target_timestamp(Slot::new(u64::MAX)),
        Err(NativeILPackageError::Scope(_))
    ));
    assert!(server.take_previous_request().is_none());
    let material = material();
    server.push_method_response(
        "engine_getInclusionListPqV1",
        json!({"id":1,"jsonrpc":"2.0","result":material}),
    );
    let candidate = chain
        .produce_native_inclusion_candidate(slot, index, root)
        .await
        .unwrap();
    assert_eq!(candidate.material, material);
    assert_eq!(candidate.inclusion_list.slot, slot);
    assert_eq!(candidate.inclusion_list.validator_index, index);
    assert_eq!(candidate.inclusion_list.dependent_root, root);
    assert_eq!(candidate.inclusion_list.transactions.len(), 2);
    candidate.validate_scope().unwrap();
    let sent = server.take_previous_request().unwrap();
    assert_eq!(sent["method"], "engine_getInclusionListPqV1");
    assert_eq!(
        sent["params"][0],
        json!(chain.canonical_head.cached_head().head_hash().unwrap())
    );
    assert_eq!(
        sent["params"][1],
        format!("0x{:x}", chain.native_il_target_timestamp(slot).unwrap())
    );
    server.push_method_response(
        "engine_getInclusionListPqV1",
        json!({"id":1,"jsonrpc":"2.0","error":{"code":-32603,"message":"producer unavailable"}}),
    );
    assert!(matches!(
        chain
            .produce_native_inclusion_candidate(slot, index, root)
            .await,
        Err(NativeILPackageError::LocalUnavailable(_))
    ));
    chain
        .slot_clock
        .set_current_time(chain.slot_clock.start_of(slot).unwrap() + spec.get_inclusion_list_due());
    let calls = server.method_request_count("engine_getInclusionListPqV1");
    assert!(matches!(
        chain
            .produce_native_inclusion_candidate(slot, index, root)
            .await,
        Err(NativeILPackageError::LocalUnavailable(_))
    ));
    assert_eq!(
        server.method_request_count("engine_getInclusionListPqV1"),
        calls
    );
    assert!(
        chain
            .native_inclusion_material_snapshot(harness.head_block_root(), slot, true)
            .unwrap()
            .materials
            .is_empty()
    );
}
