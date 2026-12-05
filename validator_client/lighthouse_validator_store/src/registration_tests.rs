//! Real-keystore, durable leaf-zero registration signing controls.
use super::*;
use account_utils::{
    pq_validator_definitions::{PqValidatorDefinition, PqValidatorDefinitions},
    validator_definitions::ValidatorDefinitions,
};
use eth2_keystore::{PqAccountPath, PqAccountSeed, PqKdf, PqKeystore, PqRole};
use initialized_validators::InitializedValidators;
use signing_method::PqValidatorIdentity;
use slashing_protection::SlashingDatabase;
use slot_clock::TestingSlotClock;
use std::time::Duration;
use task_executor::test_utils::TestRuntime;
use types::{MainnetEthSpec, XmssPublicKey};
use zeroize::Zeroizing;

#[tokio::test]
async fn registration_pop_requires_history_and_keeps_leaf_zero_after_restart() {
    let dir = tempfile::tempdir().unwrap();
    let account = PqAccountSeed::from_bytes([0x87; 32]);
    let seed = account.xmss_seed().unwrap();
    let xmss =
        tokio::task::spawn_blocking(move || xmss::XmssSecretKey::from_seed(&seed).public_key())
            .await
            .unwrap();
    let path = PqAccountPath::new(1337, PqRole::Validator, 0).unwrap();
    let original = PqKeystore::from_json_str(include_str!(
        "../../initialized_validators/src/pq_fixtures/erc8519-pbkdf2.json"
    ))
    .unwrap();
    let keystore = PqKeystore::encrypt(
        &account,
        b"public-test-password",
        *xmss.as_bytes(),
        Some(path),
        PqKdf::Pbkdf2,
        [1; 32],
        [2; 16],
        *original.uuid(),
    )
    .unwrap();
    let keystore_path = dir.path().join("keystore.json");
    std::fs::write(&keystore_path, keystore.to_json_string().unwrap()).unwrap();
    let definitions: PqValidatorDefinitions = vec![PqValidatorDefinition {
        enabled: true,
        xmss_public_key: xmss,
        description: String::new(),
        graffiti: None,
        suggested_fee_recipient: None,
        gas_limit: None,
        builder_proposals: None,
        builder_boost_factor: None,
        prefer_builder_proposals: None,
        voting_keystore_path: keystore_path,
        voting_keystore_password_path: None,
        voting_keystore_password: Some(Zeroizing::new("public-test-password".into())),
    }]
    .into();
    let local_key = PqValidatorIdentity::store_key_of(xmss);
    let bls = bls::Keypair::random().pk.compress();
    let other_bls = bls::Keypair::random().pk.compress();
    let root = Hash256::with_last_byte(0x84);
    let runtime = TestRuntime::default();
    let database_path = dir.path().join("history.sqlite");
    let mut spec = MainnetEthSpec::default_spec();
    spec.deposit_chain_id = 1337;
    let spec = Arc::new(spec);
    let open = || async {
        let bls_definitions = ValidatorDefinitions::open_or_create(dir.path()).unwrap();
        let mut validators = InitializedValidators::from_definitions(
            bls_definitions,
            dir.path().to_path_buf(),
            Default::default(),
        )
        .await
        .unwrap();
        validators.add_pq_validators(&definitions).await.unwrap();
        let db = SlashingDatabase::open_or_create(&database_path).unwrap();
        db.register_validator(local_key).unwrap();
        LighthouseValidatorStore::<_, MainnetEthSpec>::new(
            validators,
            db,
            root,
            spec.clone(),
            None,
            TestingSlotClock::new(types::Slot::new(0), Duration::ZERO, Duration::from_secs(12)),
            &Config::default(),
            runtime.task_executor.clone(),
        )
    };
    let store = open().await;
    assert!(store.sign_registration_pop(local_key, bls).await.is_err());
    store
        .slashing_protection
        .initialize_unused_xmss_keys(&[local_key], root)
        .unwrap();
    if xmss::FAKE_CRYPTO {
        assert!(store.sign_registration_pop(local_key, bls).await.is_err());
        return;
    }
    let (pk, signature) = store.sign_registration_pop(local_key, bls).await.unwrap();
    assert_eq!(pk, xmss);
    let mut chain = [0; 32];
    chain[24..].copy_from_slice(&1337u64.to_be_bytes());
    assert!(xmss::registration::verify_pop(
        &chain,
        &bls.serialize(),
        &pk,
        &signature
    ));
    assert!(
        store
            .sign_registration_pop(local_key, other_bls)
            .await
            .is_err()
    );
    let (_, retry) = store.sign_registration_pop(local_key, bls).await.unwrap();
    assert_eq!(signature, retry);
    // Duty signing and registration use the same permanent leaf record.
    assert!(
        store
            .slashing_protection
            .with_transaction(|txn| store.slashing_protection.reserve_xmss_leaf(
                txn,
                &local_key,
                0,
                Hash256::with_last_byte(0x99)
            ))
            .is_err()
    );
    drop(store);
    let backup = dir.path().join("offline-backup.sqlite");
    std::fs::copy(&database_path, &backup).unwrap();
    std::fs::copy(&backup, &database_path).unwrap();
    let store = open().await;
    let (_, retry) = store.sign_registration_pop(local_key, bls).await.unwrap();
    assert_eq!(signature, retry);
    assert!(
        store
            .sign_registration_pop(local_key, other_bls)
            .await
            .is_err()
    );
    // Recovered readiness is tied to the original genesis, independently of
    // the chain ID already included in the signed message.
    assert!(
        store
            .slashing_protection
            .check_xmss_signing_histories(&[local_key], Hash256::with_last_byte(0x85))
            .is_err()
    );
    assert_ne!(pk, XmssPublicKey::from([0; 32]));
}
