//! Real ERC-8519/SDK0.22 production signer integration. No mock signatures or
//! historical slot-leaf allocator enters these public duty methods.
use super::*;
use account_utils::{
    pq_validator_definitions::{PqValidatorDefinition, PqValidatorDefinitions},
    validator_definitions::ValidatorDefinitions,
};
use eth2_keystore::{PqAccountPath, PqAccountSeed, PqKdf, PqKeystore, PqRole};
use signing_method::PqValidatorIdentity;
use slashing_protection::{xmss_fence_v022::Binding, xmss_material_v022, xmss_provision_v022};
use slot_clock::TestingSlotClock;
use std::time::Duration;
use task_executor::test_utils::TestRuntime;
use tree_hash::TreeHash;
use types::{ExecutionPayloadGloas, ForkName, MainnetEthSpec};
use zeroize::Zeroizing;

#[tokio::test]
async fn native_aggregate_api_input_uses_fenced_signing_stream_and_rejects_old_family() {
    let dir = tempfile::tempdir().unwrap();
    let material = dir.path().join("material");
    std::fs::create_dir(&material).unwrap();
    let fences = dir.path().join("independent");
    std::fs::create_dir(&fences).unwrap();
    let account = PqAccountSeed::from_bytes([0xe8; 32]);
    let seed = account.xmss_seed().unwrap();
    let key = xmss::v022::XmssSecretKey::from_pruned_seed(&seed, 701..=720).unwrap();
    let public = key.public_key();
    xmss_material_v022::write_new(&material, &seed, &key).unwrap();
    let uuid = *PqKeystore::from_json_str(include_str!(
        "../../initialized_validators/src/pq_fixtures/erc8519-pbkdf2.json"
    ))
    .unwrap()
    .uuid();
    let keystore = PqKeystore::encrypt(
        &account,
        b"public-native-test-password",
        *public.as_bytes(),
        Some(PqAccountPath::new(1337, PqRole::Validator, 0).unwrap()),
        PqKdf::Pbkdf2,
        [0xe2; 32],
        [0xe3; 16],
        uuid,
    )
    .unwrap();
    let path = dir.path().join("keystore.json");
    std::fs::write(&path, keystore.to_json_string().unwrap()).unwrap();
    let definitions: PqValidatorDefinitions = vec![PqValidatorDefinition {
        enabled: true,
        xmss_public_key: public,
        description: String::new(),
        graffiti: None,
        suggested_fee_recipient: None,
        gas_limit: None,
        builder_proposals: None,
        builder_boost_factor: None,
        prefer_builder_proposals: None,
        voting_keystore_path: path,
        voting_keystore_password_path: None,
        voting_keystore_password: Some(Zeroizing::new("public-native-test-password".into())),
    }]
    .into();
    let mut validators = InitializedValidators::from_definitions(
        ValidatorDefinitions::open_or_create(dir.path()).unwrap(),
        dir.path().to_path_buf(),
        Default::default(),
    )
    .await
    .unwrap();
    validators.add_pq_validators(&definitions).await.unwrap();
    let db = SlashingDatabase::open_or_create(&dir.path().join("history.sqlite")).unwrap();
    let root = Hash256::with_last_byte(0xe9);
    let binding = Binding {
        genesis_validators_root: root,
        public_key: public,
        first_leaf: 701,
        last_leaf: 720,
    };
    let identity = PqValidatorIdentity::store_key_of(public);
    let mut spec = ForkName::Pq022.make_genesis_spec(MainnetEthSpec::default_spec());
    spec.deposit_chain_id = 1337;
    let spec = Arc::new(spec);
    let windows = dir.path().join("vrf-windows");
    std::fs::create_dir(&windows).unwrap();
    let config = Config {
        pq022_vrf_window_dir: Some(windows.clone()),
        pq022_material_dir: Some(material.clone()),
        pq022_fence_dir: Some(fences.clone()),
        ..Config::default()
    };
    let runtime = TestRuntime::default();
    let clock = TestingSlotClock::new(Slot::new(0), Duration::ZERO, Duration::from_secs(12));
    clock.set_slot(3);
    let store = Arc::new(LighthouseValidatorStore::<_, MainnetEthSpec>::new(
        validators,
        db.clone(),
        root,
        spec.clone(),
        None,
        clock.clone(),
        &config,
        runtime.task_executor.clone(),
    ));
    store.set_validator_index(&identity, 0);
    xmss_provision_v022::initialize_unused(&db, binding, &fences).unwrap();
    store.prepare_native_startup(vec![identity]).await.unwrap();
    let mut committee_bits = types::CommitteeBitsPq::<MainnetEthSpec>::default();
    committee_bits.set(0, true).unwrap();
    let types::Attestation::Pq022(empty) = types::Attestation::<MainnetEthSpec>::empty_for_signing(
        0,
        1,
        Slot::new(3),
        Hash256::ZERO,
        Default::default(),
        types::Checkpoint {
            epoch: Epoch::new(0),
            root,
        },
        false,
        &spec,
    )
    .unwrap() else {
        panic!("native attestation required")
    };
    let mut aggregation_bits = empty.aggregation_bits;
    aggregation_bits.set(0, true).unwrap();
    let response = eth2::types::PqAggregate::<MainnetEthSpec> {
        aggregate: types::AttestationPq {
            aggregation_bits: aggregation_bits.into_progressive(),
            committee_bits,
            data: types::AttestationData {
                slot: Slot::new(3),
                target: types::Checkpoint {
                    epoch: Epoch::new(0),
                    root,
                },
                ..Default::default()
            },
        },
        // This test verifies the real outer signature and history, not inner proof validity.
        proof: vec![0x12, 0x34].try_into().unwrap(),
    };
    let sign_batch = |fork| {
        let (aggregate, proof) = response.clone().into_parts(fork).unwrap();
        assert_eq!(
            aggregate.tree_hash_root(),
            response.aggregate.tree_hash_root()
        );
        assert_eq!(aggregate.num_set_aggregation_bits(), 1);
        assert!(aggregate.get_aggregation_bit(0).unwrap());
        vec![AggregateToSign {
            pubkey: identity,
            aggregator_index: 0,
            aggregate,
            authorization: AggregateAuthorization::Pq(proof),
        }]
    };
    use futures::StreamExt;
    let batches = store.sign_aggregate_and_proofs(sign_batch(ForkName::Pq022));
    futures::pin_mut!(batches);
    let batch = batches.next().await.unwrap().unwrap();
    assert_eq!(batch.len(), 1);
    let types::SignedAggregateAndProof::Pq022(signed) = &batch[0] else {
        panic!("native API input must select the native aggregate signer")
    };
    assert_eq!(signed.signature.leaf_index(), 701);
    let domain = store
        .signing_context(Domain::AggregateAndProof, Epoch::new(0))
        .domain_hash(&spec);
    assert!(xmss::v022::verify(
        &public,
        &signed.message.tree_hash_root().signing_root(domain).0,
        &signed.signature
    ));
    let retry = store.sign_aggregate_and_proofs(sign_batch(ForkName::Pq022));
    futures::pin_mut!(retry);
    assert_eq!(retry.next().await.unwrap().unwrap(), batch);
    assert_eq!(
        db.check_xmss_counter_history_v022(&identity, root, 701, 720, 702)
            .unwrap(),
        702
    );

    let old = store.sign_aggregate_and_proofs(sign_batch(ForkName::Pq));
    futures::pin_mut!(old);
    assert!(old.next().await.unwrap().unwrap().is_empty());
    let mut conflict = sign_batch(ForkName::Pq022);
    if let types::Attestation::Pq022(aggregate) = &mut conflict[0].aggregate {
        aggregate.data.beacon_block_root = Hash256::with_last_byte(0x99);
    }
    let conflict = store.sign_aggregate_and_proofs(conflict);
    futures::pin_mut!(conflict);
    assert!(conflict.next().await.unwrap().unwrap().is_empty());
    clock.set_slot(4);
    let expired = store.sign_aggregate_and_proofs(sign_batch(ForkName::Pq022));
    futures::pin_mut!(expired);
    assert!(expired.next().await.unwrap().unwrap().is_empty());
    assert_eq!(
        db.check_xmss_counter_history_v022(&identity, root, 701, 720, 702)
            .unwrap(),
        702
    );
}

#[tokio::test]
async fn native_public_duties_share_global_counter_and_refuse_conflicting_retries() {
    let dir = tempfile::tempdir().unwrap();
    let material = dir.path().join("material");
    std::fs::create_dir(&material).unwrap();
    let fences = dir.path().join("independent");
    std::fs::create_dir(&fences).unwrap();
    let account = PqAccountSeed::from_bytes([0xe1; 32]);
    let seed = account.xmss_seed().unwrap();
    let key = xmss::v022::XmssSecretKey::from_pruned_seed(&seed, 513..=560).unwrap();
    let public = key.public_key();
    xmss_material_v022::write_new(&material, &seed, &key).unwrap();
    let uuid = *PqKeystore::from_json_str(include_str!(
        "../../initialized_validators/src/pq_fixtures/erc8519-pbkdf2.json"
    ))
    .unwrap()
    .uuid();
    let keystore = PqKeystore::encrypt(
        &account,
        b"public-native-test-password",
        *public.as_bytes(),
        Some(PqAccountPath::new(1337, PqRole::Validator, 0).unwrap()),
        PqKdf::Pbkdf2,
        [0xe2; 32],
        [0xe3; 16],
        uuid,
    )
    .unwrap();
    let path = dir.path().join("keystore.json");
    std::fs::write(&path, keystore.to_json_string().unwrap()).unwrap();
    let definitions: PqValidatorDefinitions = vec![PqValidatorDefinition {
        enabled: true,
        xmss_public_key: public,
        description: String::new(),
        graffiti: None,
        suggested_fee_recipient: None,
        gas_limit: None,
        builder_proposals: None,
        builder_boost_factor: None,
        prefer_builder_proposals: None,
        voting_keystore_path: path,
        voting_keystore_password_path: None,
        voting_keystore_password: Some(Zeroizing::new("public-native-test-password".into())),
    }]
    .into();
    let mut validators = InitializedValidators::from_definitions(
        ValidatorDefinitions::open_or_create(dir.path()).unwrap(),
        dir.path().to_path_buf(),
        Default::default(),
    )
    .await
    .unwrap();
    validators.add_pq_validators(&definitions).await.unwrap();
    let db = SlashingDatabase::open_or_create(&dir.path().join("history.sqlite")).unwrap();
    let root = Hash256::with_last_byte(0xe4);
    let binding = Binding {
        genesis_validators_root: root,
        public_key: public,
        first_leaf: 513,
        last_leaf: 560,
    };
    let identity = PqValidatorIdentity::store_key_of(public);
    let mut spec = ForkName::Pq022.make_genesis_spec(MainnetEthSpec::default_spec());
    spec.deposit_chain_id = 1337;
    let spec = Arc::new(spec);
    let windows = dir.path().join("vrf-windows");
    std::fs::create_dir(&windows).unwrap();
    let config = Config {
        pq022_vrf_window_dir: Some(windows.clone()),
        pq022_material_dir: Some(material.clone()),
        pq022_fence_dir: Some(fences.clone()),
        ..Config::default()
    };
    let runtime = TestRuntime::default();
    let clock = TestingSlotClock::new(Slot::new(0), Duration::ZERO, Duration::from_secs(12));
    clock.set_slot(3);
    let store = Arc::new(LighthouseValidatorStore::<_, MainnetEthSpec>::new(
        validators,
        db.clone(),
        root,
        spec.clone(),
        None,
        clock.clone(),
        &config,
        runtime.task_executor.clone(),
    ));
    store.set_validator_index(&identity, 0);
    let data = PayloadAttestationData {
        beacon_block_root: Hash256::with_last_byte(3),
        slot: Slot::new(3),
        payload_present: true,
        blob_data_available: true,
    };
    assert!(
        store
            .sign_pq022_payload_attestation(identity, data.clone())
            .await
            .is_err()
    );
    assert!(store.prepare_native_startup(vec![identity]).await.is_err());
    xmss_provision_v022::initialize_unused(&db, binding.clone(), &fences).unwrap();
    store.prepare_native_startup(vec![identity]).await.unwrap();
    // Idempotent preparation must retain the already locked shared session.
    store.prepare_native_startup(vec![identity]).await.unwrap();
    let ptc = store
        .sign_pq022_payload_attestation(identity, data.clone())
        .await
        .unwrap();
    assert_eq!(ptc.signature.leaf_index(), 513);
    let domain = store
        .signing_context(Domain::PTCAttester, Epoch::new(0))
        .domain_hash(&spec);
    assert!(xmss::v022::verify(
        &public,
        &data.signing_root(domain).0,
        &ptc.signature
    ));
    assert_eq!(
        store
            .sign_pq022_payload_attestation(identity, data.clone())
            .await
            .unwrap()
            .signature,
        ptc.signature
    );
    let mut conflicting = data.clone();
    conflicting.payload_present = false;
    assert!(
        store
            .sign_pq022_payload_attestation(identity, conflicting)
            .await
            .is_err()
    );
    let preferences = ProposerPreferences {
        dependent_root: Hash256::with_last_byte(4),
        proposal_slot: Slot::new(4),
        validator_index: 0,
        fee_recipient: Address::ZERO,
        target_gas_limit: 30_000_000,
    };
    let signed = store
        .sign_pq022_proposer_preferences(identity, preferences.clone())
        .await
        .unwrap();
    assert_eq!(signed.signature.leaf_index(), 514);
    let mut conflict = preferences.clone();
    conflict.target_gas_limit += 1;
    assert!(
        store
            .sign_pq022_proposer_preferences(identity, conflict)
            .await
            .is_err()
    );
    let mut reorg = preferences.clone();
    reorg.dependent_root = Hash256::with_last_byte(5);
    assert_eq!(
        store
            .sign_pq022_proposer_preferences(identity, reorg)
            .await
            .unwrap()
            .signature
            .leaf_index(),
        515
    );
    let mut wrong = preferences.clone();
    wrong.validator_index = 1;
    assert!(
        store
            .sign_pq022_proposer_preferences(identity, wrong)
            .await
            .is_err()
    );
    let mut block = BeaconBlock::<MainnetEthSpec, FullPayload<MainnetEthSpec>>::empty(&spec);
    *block.slot_mut() = Slot::new(3);
    let signed_block = store
        .sign_abstract_block(identity, block.clone(), Slot::new(3))
        .await
        .unwrap();
    let types::SignedBeaconBlock::Pq022(signed_block) = signed_block else {
        panic!("native block required")
    };
    assert_eq!(signed_block.signature.leaf_index(), 516);
    let mut conflict = block.clone();
    *conflict.state_root_mut() = Hash256::with_last_byte(9);
    assert!(
        store
            .sign_abstract_block(identity, conflict, Slot::new(3))
            .await
            .is_err()
    );
    let payload = ExecutionPayloadGloas {
        slot_number: Slot::new(3),
        ..Default::default()
    };
    let envelope = types::ExecutionPayloadEnvelopePq022 {
        payload,
        execution_requests: Default::default(),
        builder_index: types::consts::gloas::BUILDER_INDEX_SELF_BUILD,
        beacon_block_root: block.canonical_root(),
        parent_beacon_block_root: Hash256::ZERO,
    };
    let signed = store
        .sign_pq022_execution_payload_envelope(identity, envelope.clone())
        .await
        .unwrap();
    assert_eq!(signed.signature.leaf_index(), 517);
    let mut conflict = envelope.clone();
    conflict.parent_beacon_block_root = Hash256::with_last_byte(8);
    assert!(
        store
            .sign_pq022_execution_payload_envelope(identity, conflict)
            .await
            .is_err()
    );
    let mut external = envelope.clone();
    external.builder_index = 0;
    assert!(
        store
            .sign_pq022_execution_payload_envelope(identity, external)
            .await
            .is_err()
    );
    let message = types::InclusionList {
        slot: Slot::new(3),
        validator_index: 0,
        dependent_root: Hash256::with_last_byte(6),
        transactions: vec![vec![0x7f, 1].try_into().unwrap()].try_into().unwrap(),
    };
    let il = store
        .sign_pq022_inclusion_list(identity, message.clone())
        .await
        .unwrap();
    assert_eq!(il.signature.leaf_index(), 518);
    let domain = store
        .signing_context(Domain::InclusionListCommittee, Epoch::new(0))
        .domain_hash(&spec);
    assert!(xmss::v022::verify(
        &public,
        &message.signing_root(domain).0,
        &il.signature
    ));
    assert_eq!(
        store
            .sign_pq022_inclusion_list(identity, message.clone())
            .await
            .unwrap()
            .signature,
        il.signature
    );
    let mut conflicting = message.clone();
    conflicting.transactions = vec![vec![0x7f, 2].try_into().unwrap()].try_into().unwrap();
    assert!(
        store
            .sign_pq022_inclusion_list(identity, conflicting)
            .await
            .is_err()
    );
    let mut reorg = message.clone();
    reorg.dependent_root = Hash256::with_last_byte(7);
    assert_eq!(
        store
            .sign_pq022_inclusion_list(identity, reorg)
            .await
            .unwrap()
            .signature
            .leaf_index(),
        519
    );
    let mut invalid = message.clone();
    invalid.transactions = Default::default();
    assert!(
        store
            .sign_pq022_inclusion_list(identity, invalid)
            .await
            .is_err()
    );
    let mut invalid = message;
    invalid.validator_index = 1;
    assert!(
        store
            .sign_pq022_inclusion_list(identity, invalid)
            .await
            .is_err()
    );
    clock.set_slot(4);
    assert!(
        store
            .sign_pq022_payload_attestation(identity, data)
            .await
            .is_err()
    );
    assert_eq!(
        db.check_xmss_counter_history_v022(&identity, root, 513, 560, 520)
            .unwrap(),
        520
    );
    // The old fixed-leaf path must fail rather than signing with this native key.
    assert!(
        store
            .sign_pq_payload_attestation(
                identity,
                PayloadAttestationData {
                    beacon_block_root: Hash256::ZERO,
                    slot: Slot::new(4),
                    payload_present: true,
                    blob_data_available: true
                }
            )
            .await
            .is_err()
    );
    assert_eq!(
        db.check_xmss_counter_history_v022(&identity, root, 513, 560, 520)
            .unwrap(),
        520
    );
    // Open both sides of the2^20 boundary under one immutable root using the
    // actual preparation coordinators and the public RANDAO producer. Other
    // upper subtrees here are synthetic public test anchors, not a full-tree KAT.
    let vrf_seed = account.vrf_seed().unwrap();
    let width = genesis::pq::POPULATED_LEAVES;
    let (vrf_root, records) = two_window_public_records(&vrf_seed);
    for (first, record) in records {
        std::fs::write(windows.join(format!("{vrf_root:x}-{first}.vrf")), record).unwrap();
    }
    assert!(store.set_pq_vrf_root(identity, vrf_root));
    assert!(!store.set_pq_vrf_root(identity, Hash256::repeat_byte(0xff)));
    clock.set_slot(width - 1);
    store.update_pq_proposer_hints(
        Slot::new(width - 1).epoch(MainnetEthSpec::slots_per_epoch()),
        vec![(Slot::new(width - 1), identity)],
    );
    store.start_pq_vrf_preparation();
    store.warm_pq_vrf(identity).await;
    for slot in [width - 1, width, width + 1] {
        clock.set_slot(slot);
        let proof = tokio::time::timeout(
            Duration::from_secs(20),
            store.randao_vrf_proof(identity, Slot::new(slot)),
        )
        .await
        .unwrap()
        .unwrap();
        assert_eq!(
            proof[0],
            state_processing::pq::compute_vrf_secret(&vrf_seed, slot)
        );
        assert!(state_processing::pq::is_valid_vrf_proof(
            &proof,
            Slot::new(slot),
            vrf_root
        ));
    }
    assert!(
        store
            .randao_vrf_proof(
                identity,
                Slot::new(1 << state_processing::pq::VRF_TREE_DEPTH)
            )
            .await
            .is_err()
    );
    // VRF windows never allocate, reset or otherwise change XMSS history.
    assert_eq!(
        db.check_xmss_counter_history_v022(&identity, root, 513, 560, 520)
            .unwrap(),
        520
    );
}

/// Independently assemble the complete two lower windows and a common test-only
/// upper anchor. This does not call VrfTree's window builder or loader.
fn two_window_public_records(seed: &[u8; 32]) -> (Hash256, Vec<(u64, Vec<u8>)>) {
    use genesis::pq::POPULATED_LEAVES;
    use state_processing::pq::{compute_vrf_leaf, compute_vrf_secret, hash_vrf_node};
    fn lower(seed: &[u8; 32], first: u64) -> (Hash256, Vec<Hash256>) {
        let mut nodes: Vec<_> = (first..first + POPULATED_LEAVES)
            .map(|slot| compute_vrf_leaf(&compute_vrf_secret(seed, slot).0, slot))
            .collect();
        let mut branch = Vec::new();
        while nodes.len() > 1 {
            branch.push(nodes[1]);
            nodes = nodes
                .as_chunks::<2>()
                .0
                .iter()
                .map(|pair| hash_vrf_node(pair[0], pair[1]))
                .collect();
        }
        (nodes[0], branch)
    }
    let (left, mut left_branch) = lower(seed, 0);
    let (right, mut right_branch) = lower(seed, POPULATED_LEAVES);
    left_branch.push(right);
    right_branch.push(left);
    let upper: Vec<_> = (0..10).map(|i| Hash256::repeat_byte(0xa0 + i)).collect();
    let root = upper
        .iter()
        .fold(hash_vrf_node(left, right), |node, sibling| {
            hash_vrf_node(node, *sibling)
        });
    let records = [(0, left_branch), (POPULATED_LEAVES, right_branch)]
        .into_iter()
        .map(|(first, mut branch)| {
            branch.extend_from_slice(&upper);
            assert_eq!(branch.len(), state_processing::pq::VRF_TREE_DEPTH);
            let mut bytes = Vec::with_capacity(1028);
            bytes.extend_from_slice(root.as_slice());
            bytes.extend_from_slice(&(first as u32).to_le_bytes());
            for sibling in branch {
                bytes.extend_from_slice(sibling.as_slice());
            }
            assert_eq!(bytes.len(), 1028);
            (first, bytes)
        })
        .collect();
    (root, records)
}
