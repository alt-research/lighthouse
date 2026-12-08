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
use types::{ExecutionPayloadGloas, ForkName, MainnetEthSpec};
use zeroize::Zeroizing;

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
    let config = Config {
        pq022_material_dir: Some(material.clone()),
        pq022_fence_dir: Some(fences.clone()),
        ..Config::default()
    };
    let runtime = TestRuntime::default();
    let clock = TestingSlotClock::new(Slot::new(0), Duration::ZERO, Duration::from_secs(12));
    clock.set_slot(3);
    let store = LighthouseValidatorStore::<_, MainnetEthSpec>::new(
        validators,
        db.clone(),
        root,
        spec.clone(),
        None,
        clock.clone(),
        &config,
        runtime.task_executor.clone(),
    );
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
    let mut payload = ExecutionPayloadGloas::default();
    payload.slot_number = Slot::new(3);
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
}
