use super::super::{sign_request, tests::setup_with_genesis};
use super::*;
use eth2_keystore::PqRole;
use slashing_protection::xmss_signer_v022::Duty;

type E = MinimalEthSpec;

#[test]
fn native_builder_genesis_handshake_distinguishes_base_and_activated_fork_versions() {
    let (spec, input, _) = fixture(XmssPublicKey::from([0x31; 32]), Hash256::repeat_byte(0x97));
    assert_ne!(spec.genesis_fork_version, spec.pq_fork_version);
    let remote = eth2::types::GenesisData {
        genesis_validators_root: input.genesis_validators_root,
        genesis_time: 100,
        genesis_fork_version: spec.genesis_fork_version,
    };
    check_genesis_binding(&remote, &spec, input.genesis_validators_root, 100).unwrap();
    let mut changed = remote.clone();
    changed.genesis_fork_version = spec.pq_fork_version;
    assert!(check_genesis_binding(&changed, &spec, input.genesis_validators_root, 100).is_err());
    let mut changed = remote.clone();
    changed.genesis_validators_root = Hash256::repeat_byte(0x98);
    assert!(check_genesis_binding(&changed, &spec, input.genesis_validators_root, 100).is_err());
    assert!(check_genesis_binding(&remote, &spec, input.genesis_validators_root, 101).is_err());
}

#[test]
fn publication_window_keeps_previous_ptc_boundary_and_refuses_stale_signing_after_work() {
    let spec = ChainSpec::minimal().set_slot_duration_ms::<E>(12_000);
    let genesis = 10;
    let slot = Slot::new(7);
    let previous_start = slot_time_ms(&spec, genesis, Slot::new(6)).unwrap();
    let due = previous_start + spec.get_payload_attestation_due().as_millis();
    assert!(!publication_allowed_at(&spec, genesis, slot, due - 1).unwrap());
    assert!(publication_allowed_at(&spec, genesis, slot, due).unwrap());
    let end = slot_time_ms(&spec, genesis, Slot::new(8)).unwrap();
    assert!(publication_allowed_at(&spec, genesis, slot, end - 1).unwrap());
    // fsync/sign/post work can cross this exact boundary. Rechecking after it
    // must refuse an old bid even though its minimum PTC due has passed.
    assert!(!publication_allowed_at(&spec, genesis, slot, end).unwrap());
    assert!(!publication_allowed_at(&spec, genesis, slot, 9_999).unwrap());
    assert_eq!(slot_at_time(&spec, genesis, 9_999).unwrap(), None);
    assert!(!publication_allowed_at(&spec, genesis, Slot::new(0), 10_000).unwrap());
    let zero = spec.clone().set_slot_duration_ms::<E>(0);
    assert!(slot_at_time(&zero, genesis, 10_000).is_err());
    assert!(slot_at_time(&spec, genesis, u128::MAX).is_err());
}

#[tokio::test]
async fn late_job_for_same_slot_parent_cannot_remove_or_replace_its_successor() {
    let key = (Slot::new(7), Hash256::repeat_byte(1));
    let mut jobs = JoinSet::new();
    let old = jobs.spawn(async { 1 });
    let old_id = old.id();
    // Simulate an A -> B -> A parent reorg after the old task completed, before
    // its queued completion is consumed. Only the current ID owns the key.
    let notify = Arc::new(tokio::sync::Notify::new());
    let signal = notify.clone();
    let successor = jobs.spawn(async move {
        signal.notified().await;
        2
    });
    let new_id = successor.id();
    let mut pending = HashMap::from([(key, successor)]);
    let (id, result) = jobs.join_next_with_id().await.unwrap().unwrap();
    assert_eq!((id, result), (old_id, 1));
    assert!(!take_current_job(&mut pending, key, id));
    assert_eq!(pending[&key].id(), new_id);
    notify.notify_one();
    let (id, result) = jobs.join_next_with_id().await.unwrap().unwrap();
    assert_eq!((id, result), (new_id, 2));
    assert!(take_current_job(&mut pending, key, id));
    assert!(pending.is_empty());
}

#[test]
fn native_builder_checks_real_blob_cells_and_every_original_cell_proof() {
    let kzg = kzg::Kzg::new_from_trusted_setup_no_precomp(&kzg::trusted_setup::get_trusted_setup())
        .unwrap();
    let (spec, input, contents) =
        fixture(XmssPublicKey::from([0x31; 32]), Hash256::repeat_byte(0x97));
    let mut plan = Plan::from_engine(&input, contents, &spec).unwrap();
    let blob = Blob::<E>::new(vec![0; E::bytes_per_blob()]).unwrap();
    let bytes: &[u8] = blob.as_ref();
    let bytes: kzg::KzgBlobRef<'_> = bytes.try_into().unwrap();
    let commitment = kzg.blob_to_kzg_commitment(bytes).unwrap();
    let (_, proofs) = kzg.compute_cells_and_proofs(bytes).unwrap();
    plan.bid.blob_kzg_commitments = vec![commitment].try_into().unwrap();
    plan.blobs = vec![blob].try_into().unwrap();
    plan.proofs = proofs.to_vec().try_into().unwrap();
    // This is a standalone blob tuple test, not a valid blob-transaction block.
    plan.verify_blob_data(&kzg).unwrap();
    let mut bad = plan.clone();
    bad.blobs[0][31] = 1;
    assert!(bad.verify_blob_data(&kzg).is_err());
    let mut bad = plan.clone();
    bad.proofs[0].0[0] ^= 1;
    assert!(bad.verify_blob_data(&kzg).is_err());
    let mut bad = plan.clone();
    bad.proofs = Default::default();
    assert!(bad.verify_blob_data(&kzg).is_err());
    let mut bad = plan.clone();
    bad.blobs = Default::default();
    assert!(bad.verify_blob_data(&kzg).is_err());
}

pub(super) fn fixture(
    key: XmssPublicKey,
    genesis: Hash256,
) -> (
    ChainSpec,
    NativeBuilderInputs8288,
    BlockProposalContentsGloas<E>,
) {
    let mut spec = ForkName::Pq022.make_genesis_spec(ChainSpec::minimal());
    spec.consensus_profile = ConsensusProfile::Dependency8288Pq022Material;
    spec.pq_fork_version = [0x82, 0x88, 0, 4];
    spec.deposit_chain_id = 1337;
    let input = NativeBuilderInputs8288 {
        consensus_profile: spec.consensus_profile,
        genesis_validators_root: genesis,
        fork: spec.fork_at_epoch(Epoch::new(0)),
        slot: Slot::new(7),
        proposer_index: 2,
        builder_index: 3,
        builder_pubkey: key,
        builder_execution_address: Address::repeat_byte(0x45),
        builder_active: true,
        builder_balance_gwei: 32_000_000_000,
        bid_value_gwei: 1,
        can_cover_bid: true,
        parent_exits_builder: false,
        builder_banned: false,
        highest_bid: None,
        parent_block_root: Hash256::repeat_byte(0x46),
        parent_block_hash: ExecutionBlockHash::repeat_byte(0x47),
        parent_is_full: false,
        parent_gas_limit: 30_000_000,
        safe_block_hash: ExecutionBlockHash::zero(),
        finalized_block_hash: ExecutionBlockHash::zero(),
        timestamp: 84,
        prev_randao: Hash256::repeat_byte(0x48),
        fee_recipient: Address::repeat_byte(0x51),
        target_gas_limit: 30_000_000,
        withdrawals: vec![],
        inclusion_list_slot: Slot::new(6),
        dependent_root: Hash256::repeat_byte(0x49),
        committee_bits: Default::default(),
        inclusion_list_roots: Default::default(),
        inclusion_list_transactions: ProgressiveTransactions::empty(),
        inclusion_list_materials: Default::default(),
    };
    let requests = ExecutionRequestsPq022::<E>::default();
    // Opaque bytes qualify local header/journal bindings only. These tests do
    // not assert an EL proof verdict or finalized builder registration.
    // Reuse an original mode5 wire vector byte-for-byte, including its keyed
    // nonce and zero-message/signature-hash dependency. Nonempty dependency
    // proof bytes are invalid for an empty-dependency payload.
    let vectors: serde_json::Value = serde_json::from_str(include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../beacon_node/execution_layer/tests/testdata/dependency8288/vectors.json"
    )))
    .unwrap();
    let raw = hex::decode(
        vectors["vectors"][0]["raw"]
            .as_str()
            .unwrap()
            .trim_start_matches("0x"),
    )
    .unwrap();
    let mut payload = ExecutionPayloadGloas::<E> {
        parent_hash: input.parent_block_hash,
        prev_randao: input.prev_randao,
        timestamp: input.timestamp,
        slot_number: input.slot,
        fee_recipient: input.builder_execution_address,
        gas_limit: input.target_gas_limit,
        dependency_proof: Some(vec![0x41].try_into().unwrap()),
        transactions: ProgressiveTransactions::new(vec![raw.try_into().unwrap()]).unwrap(),
        ..Default::default()
    };
    payload.block_hash = execution_layer::calculate_execution_block_hash_with_profile(
        ExecutionPayloadRef::Gloas(&payload),
        Some(input.parent_block_root),
        Some(ExecutionRequestsRef::Pq022(&requests)),
        spec.consensus_profile,
    )
    .unwrap()
    .0;
    let contents = BlockProposalContentsGloas {
        payload,
        payload_value: Uint256::from(1u64),
        blob_kzg_commitments: Default::default(),
        blobs_and_proofs: Default::default(),
        execution_requests: Default::default(),
        eip8483_requests: None,
        current_requests: Some(ExecutionRequests::Pq022(requests)),
        should_override_builder: false,
    };
    (spec, input, contents)
}

#[test]
fn native_typed_builder_plan_binds_payload_preferences_requests_and_fresh_material_scope() {
    let (spec, input, contents) =
        fixture(XmssPublicKey::from([0x31; 32]), Hash256::repeat_byte(0x97));
    let plan = Plan::from_engine(&input, contents, &spec).unwrap();
    assert!(plan.matches_inputs(&input));
    assert_eq!(plan.bid.fee_recipient, input.fee_recipient);
    assert_eq!(plan.payload.fee_recipient, input.builder_execution_address);
    assert_ne!(plan.bid.fee_recipient, plan.payload.fee_recipient);
    for mutate in [
        |i: &mut NativeBuilderInputs8288| i.builder_active = false,
        |i: &mut NativeBuilderInputs8288| i.parent_exits_builder = true,
        |i: &mut NativeBuilderInputs8288| i.builder_banned = true,
        |i: &mut NativeBuilderInputs8288| i.can_cover_bid = false,
        |i: &mut NativeBuilderInputs8288| i.parent_block_root = Hash256::repeat_byte(0x71),
        |i: &mut NativeBuilderInputs8288| {
            i.parent_block_hash = ExecutionBlockHash::repeat_byte(0x72)
        },
        |i: &mut NativeBuilderInputs8288| i.parent_gas_limit = 50_000_000,
        |i: &mut NativeBuilderInputs8288| i.target_gas_limit = 40_000_000,
        |i: &mut NativeBuilderInputs8288| i.dependent_root = Hash256::repeat_byte(0x73),
        |i: &mut NativeBuilderInputs8288| i.inclusion_list_roots[0] = Hash256::repeat_byte(0x74),
        |i: &mut NativeBuilderInputs8288| i.proposer_index += 1,
        |i: &mut NativeBuilderInputs8288| i.builder_index += 1,
        |i: &mut NativeBuilderInputs8288| i.timestamp += 1,
        |i: &mut NativeBuilderInputs8288| i.fee_recipient = Address::ZERO,
        |i: &mut NativeBuilderInputs8288| i.builder_execution_address = Address::ZERO,
    ] {
        let mut changed = input.clone();
        mutate(&mut changed);
        assert!(!plan.matches_inputs(&changed));
    }
    for mutate in [
        |p: &mut Plan<E>| p.payload.timestamp += 1,
        |p: &mut Plan<E>| p.payload.dependency_proof = None,
        |p: &mut Plan<E>| p.bid.execution_requests_root = Hash256::ZERO,
        |p: &mut Plan<E>| p.coverage.bid_root = Hash256::ZERO,
        |p: &mut Plan<E>| p.bid.execution_payment = 1,
    ] {
        let mut changed = plan.clone();
        mutate(&mut changed);
        assert!(changed.validate(&spec).is_err());
    }
}

#[test]
fn actual_builder_role_session_preregistration_bid_coverage_and_envelope_recover_one_counter() {
    let (_directory, paths, genesis) =
        setup_with_genesis(PqRole::Builder, |_| Hash256::repeat_byte(0x97));
    let journal_dir = paths
        .material
        .parent()
        .unwrap()
        .join("public-builder-plans");
    let mut session = open_session(&paths, genesis, 1337, Kind::Builder).unwrap();
    let prereg =
        sign_request(&session, Kind::Builder, Some(Hash256::repeat_byte(2)), None).unwrap();
    assert_eq!(prereg["leaf_index"], 42);
    let key = session.signer.public_key();
    let (spec, input, contents) = fixture(key, genesis);
    let plan = Plan::from_engine(&input, contents, &spec).unwrap();
    let identity = Identity {
        profile: spec.consensus_profile,
        genesis_validators_root: genesis,
        public_key: key,
        chain_id: 1337,
        builder_index: input.builder_index,
        fork_version: spec.pq_fork_version,
    };
    let mut journal =
        BuilderJournal::open(&journal_dir, identity.clone(), &mut session.signer).unwrap();
    assert!(plan.candidate_capacity(&journal).unwrap());
    let candidate = plan.commit(&mut journal, None).unwrap();
    let mut observed = input.clone();
    observed.highest_bid = Some(eth2::native_builder::NativeBuilderObservedBid8288 {
        builder_index: input.builder_index,
        value_gwei: input.bid_value_gwei,
        bid_root: plan.bid.tree_hash_root(),
    });
    assert!(auction_available(&observed, &journal).unwrap());
    observed.highest_bid.as_mut().unwrap().bid_root = Hash256::repeat_byte(0x71);
    assert!(auction_available(&observed, &journal).is_err());
    observed.highest_bid.as_mut().unwrap().builder_index += 1;
    assert!(!auction_available(&observed, &journal).unwrap());
    observed.highest_bid.as_mut().unwrap().value_gwei = 0;
    assert!(auction_available(&observed, &journal).unwrap());
    let bid = plan.signed_bid(&journal, &candidate, &spec).unwrap();
    let coverage = plan.signed_coverage(&journal, &candidate).unwrap();
    let selected = plan
        .commit(&mut journal, Some(Hash256::repeat_byte(0x61)))
        .unwrap();
    let envelope = plan.signed_envelope(&journal, &selected, &spec).unwrap();
    assert_eq!(bid.signature.leaf_index(), 43);
    assert_eq!(coverage.signature.leaf_index(), 44);
    assert_eq!(
        envelope
            .signed_execution_payload_envelope
            .signature
            .leaf_index(),
        45
    );
    let domain = spec.get_domain(
        plan.bid.slot.epoch(E::slots_per_epoch()),
        Domain::BeaconBuilder,
        &plan.fork,
        genesis,
    );
    assert!(xmss::v022::verify(
        &key,
        &ExecutionPayloadBidRef::Gloas(&bid.message)
            .signing_root(domain)
            .0,
        &bid.signature
    ));
    assert!(xmss::v022::verify(
        &key,
        &coverage
            .message
            .private_signing_root(spec.pq_fork_version, genesis)
            .0,
        &coverage.signature
    ));
    assert!(xmss::v022::verify(
        &key,
        &envelope
            .signed_execution_payload_envelope
            .message
            .signing_root(domain)
            .0,
        &envelope.signed_execution_payload_envelope.signature
    ));
    let mut wrong = plan.clone();
    wrong.bid.value += 1;
    assert!(wrong.signed_bid(&journal, &candidate, &spec).is_err());
    assert!(plan.signed_envelope(&journal, &candidate, &spec).is_err());
    assert!(
        journal
            .sign_plan(&candidate, Duty::VoluntaryExit, Hash256::repeat_byte(4))
            .is_err()
    );
    let candidate_id = candidate.id();
    let selected_id = selected.id();
    drop(journal);
    drop(session);
    let mut session = open_session(&paths, genesis, 1337, Kind::Builder).unwrap();
    let journal = BuilderJournal::open(&journal_dir, identity, &mut session.signer).unwrap();
    validate_retained::<E>(&journal, &spec).unwrap();
    let candidate = journal.load(candidate_id).unwrap();
    let selected = journal.load(selected_id).unwrap();
    let plan = Plan::<E>::restore(&candidate, &journal, &spec).unwrap();
    assert_eq!(plan.signed_bid(&journal, &candidate, &spec).unwrap(), bid);
    assert_eq!(
        plan.signed_coverage(&journal, &candidate).unwrap(),
        coverage
    );
    assert_eq!(
        plan.signed_envelope(&journal, &selected, &spec).unwrap(),
        envelope
    );
}
