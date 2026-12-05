//! Offline EIP-8483 builder PoP. ERC-8519 recovery requires the original complete
//! signing database; a keystore or BLS interchange alone never grants readiness.
use bls::PublicKeyBytes;
use clap::{Arg, ArgAction, ArgMatches, Command};
use eth2_keystore::{PqAccountPath, PqKeystore, PqRole};
use slashing_protection::SlashingDatabase;
use std::path::Path;
use types::{Hash256, encode_deposit_pubkey};
use xmss::{XmssSecretKey, registration};

pub fn cli() -> Command {
    let mut command = Command::new("pq-builder-registration-pop")
        .about("Sign a builder registration at leaf zero using an ERC-8519 keystore and its complete signing history. Stop its other signer first.");
    for name in [
        "keystore",
        "password-file",
        "slashing-protection-db",
        "chain-id",
        "genesis-validators-root",
        "bls-pubkey",
    ] {
        command = command.arg(
            Arg::new(name)
                .long(name)
                .required(true)
                .action(ArgAction::Set),
        );
    }
    command.arg(Arg::new("initialize-unused").long("initialize-unused").action(ArgAction::SetTrue)
        .help("Assert this key has never signed. Not a recovery option; existing leaf reservations cannot be erased."))
}

fn sign(
    keystore_path: &Path,
    password: &[u8],
    database_path: &Path,
    chain_id: u64,
    genesis_root: Hash256,
    bls_pubkey: PublicKeyBytes,
    initialize_unused: bool,
) -> Result<serde_json::Value, String> {
    if xmss::FAKE_CRYPTO {
        return Err("registration PoP requires real leanXMSS".into());
    }
    PqAccountPath::new(chain_id, PqRole::Builder, 0).map_err(|error| error.to_string())?;
    bls_pubkey
        .decompress()
        .map_err(|error| format!("invalid BLS key: {error:?}"))?;
    let path = keystore_path
        .canonicalize()
        .map_err(|error| error.to_string())?;
    let filename = path
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or("invalid keystore filename")?;
    // Use the same lock name as the validator client, never a separate lock domain.
    let _lock = lockfile::Lockfile::new(path.with_file_name(format!("{filename}.lock")))
        .map_err(|error| format!("keystore is unavailable: {error:?}"))?;
    let keystore = PqKeystore::from_json_file(&path).map_err(|error| error.to_string())?;
    if let Some(account) = keystore.path() {
        if account.chain_id() != chain_id || account.role() != PqRole::Builder {
            return Err("keystore network or role differs from the builder registration".into());
        }
    }
    // Checking history precedes decryption and key expansion. No backup is labelled fresh implicitly.
    let database = if initialize_unused {
        SlashingDatabase::open_or_create(database_path)
    } else {
        SlashingDatabase::open(database_path)
    }
    .map_err(|error| format!("signing history unavailable: {error:?}"))?;
    let advertised = xmss::XmssPublicKey::from(*keystore.pubkey());
    let store_key =
        encode_deposit_pubkey(advertised).map_err(|error| format!("invalid key: {error:?}"))?;
    if initialize_unused {
        database
            .register_validator(store_key)
            .map_err(|error| format!("history registration: {error:?}"))?;
        database
            .initialize_unused_xmss_keys(&[store_key], genesis_root)
            .map_err(|error| format!("unused-key assertion refused: {error:?}"))?;
    }
    database
        .check_xmss_signing_histories(&[store_key], genesis_root)
        .map_err(|error| format!("signing history refused: {error:?}"))?;
    let account_seed = keystore
        .decrypt(password)
        .map_err(|error| error.to_string())?;
    let seed = account_seed
        .xmss_seed()
        .map_err(|error| error.to_string())?;
    let key = XmssSecretKey::from_seed(&seed);
    if key.public_key() != advertised {
        return Err("decrypted key differs from the ERC-8519 public key".into());
    }
    let mut chain = [0; 32];
    chain[24..].copy_from_slice(&chain_id.to_be_bytes());
    let message = registration::message(&chain, &bls_pubkey.serialize(), &advertised);
    database
        .with_transaction(|transaction| {
            database.check_xmss_signing_history(transaction, &store_key, genesis_root)?;
            database.reserve_xmss_leaf(
                transaction,
                &store_key,
                registration::REGISTRATION_LEAF,
                Hash256::from(message),
            )
        })
        .map_err(|error| format!("leaf-zero reservation refused: {error:?}"))?;
    // The committed reservation survives a crash or any subsequent signing failure.
    let signature = key
        .sign(&message, registration::REGISTRATION_LEAF)
        .map_err(|error| format!("PoP signing: {error:?}"))?;
    let mut calldata = bls_pubkey.serialize().to_vec();
    calldata.extend_from_slice(advertised.as_bytes());
    calldata.extend_from_slice(signature.as_bytes());
    Ok(serde_json::json!({
        "chain_id": chain_id, "genesis_validators_root": format!("{genesis_root:#x}"),
        "bls_pubkey": format!("0x{}", hex::encode(bls_pubkey.serialize())),
        "pq_data": format!("0x{}", hex::encode(advertised.as_bytes())),
        "message": format!("0x{}", hex::encode(message)),
        "signature": format!("0x{}", hex::encode(signature.as_bytes())),
        "calldata": format!("0x{}", hex::encode(calldata)),
    }))
}

pub fn run(matches: &ArgMatches) -> Result<(), String> {
    let value = |name: &str| {
        matches
            .get_one::<String>(name)
            .map(String::as_str)
            .ok_or_else(|| format!("missing {name}"))
    };
    let password =
        account_utils::read_password(value("password-file")?).map_err(|error| error.to_string())?;
    let result = sign(
        Path::new(value("keystore")?),
        password.as_bytes(),
        Path::new(value("slashing-protection-db")?),
        value("chain-id")?
            .parse()
            .map_err(|error| format!("invalid chain ID: {error}"))?,
        value("genesis-validators-root")?
            .parse()
            .map_err(|error| format!("invalid genesis root: {error:?}"))?,
        value("bls-pubkey")?
            .parse()
            .map_err(|error| format!("invalid BLS key: {error:?}"))?,
        matches.get_flag("initialize-unused"),
    )?;
    println!(
        "{}",
        serde_json::to_string(&result).map_err(|error| error.to_string())?
    );
    Ok(())
}

#[cfg(all(test, not(feature = "fake_crypto")))]
mod tests {
    use super::*;
    use eth2_keystore::{PqAccountSeed, PqKdf};
    use xmss::XmssSignature;

    #[test]
    fn builder_pop_requires_checked_role_key_and_complete_recovery_history() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("builder.json");
        let database = directory.path().join("signing.sqlite");
        let account = PqAccountSeed::from_bytes([94; 32]);
        let secret = XmssSecretKey::from_seed(&account.xmss_seed().unwrap());
        let public_key = secret.public_key();
        let keystore = PqKeystore::encrypt(
            &account,
            b"test-password",
            *public_key.as_bytes(),
            Some(PqAccountPath::new(1337, PqRole::Builder, 0).unwrap()),
            PqKdf::Pbkdf2,
            [2; 32],
            [3; 16],
            uuid::Uuid::from_u128(17),
        )
        .unwrap();
        let json = keystore.to_json_string().unwrap();
        std::fs::write(&path, &json).unwrap();
        let bls = bls::Keypair::random().pk.compress();
        let root = Hash256::repeat_byte(6);
        assert!(sign(&path, b"test-password", &database, 1337, root, bls, false).is_err());
        let result = sign(&path, b"test-password", &database, 1337, root, bls, true).unwrap();
        let signature_bytes = hex::decode(
            result["signature"]
                .as_str()
                .unwrap()
                .trim_start_matches("0x"),
        )
        .unwrap();
        let signature = XmssSignature::from_bytes(&signature_bytes).unwrap();
        let mut chain = [0; 32];
        chain[24..].copy_from_slice(&1337_u64.to_be_bytes());
        assert!(registration::verify_pop(
            &chain,
            &bls.serialize(),
            &public_key,
            &signature
        ));
        assert_eq!(
            hex::decode(
                result["calldata"]
                    .as_str()
                    .unwrap()
                    .trim_start_matches("0x")
            )
            .unwrap()
            .len(),
            2484
        );
        assert_eq!(signature.leaf_index(), 0);
        assert_eq!(
            sign(&path, b"test-password", &database, 1337, root, bls, false).unwrap(),
            result
        );
        assert!(
            sign(
                &path,
                b"test-password",
                &database,
                1337,
                root,
                bls::Keypair::random().pk.compress(),
                false
            )
            .is_err()
        );
        assert!(sign(&path, b"test-password", &database, 1, root, bls, false).is_err());
        assert!(
            sign(
                &path,
                b"test-password",
                &database,
                1337,
                Hash256::ZERO,
                bls,
                false
            )
            .is_err()
        );
        assert!(sign(&path, b"wrong-password", &database, 1337, root, bls, false).is_err());
        // A complete offline copy restores the original leaf reservation; a keystore alone does not.
        let restored = directory.path().join("restored.sqlite");
        std::fs::copy(&database, &restored).unwrap();
        assert_eq!(
            sign(&path, b"test-password", &restored, 1337, root, bls, false).unwrap(),
            result
        );
        let empty = directory.path().join("empty.sqlite");
        SlashingDatabase::create(&empty).unwrap();
        assert!(sign(&path, b"test-password", &empty, 1337, root, bls, false).is_err());
        // The same lock path prevents this offline tool from competing with the VC.
        let lock = lockfile::Lockfile::new(path.with_file_name("builder.json.lock")).unwrap();
        assert!(sign(&path, b"test-password", &database, 1337, root, bls, false).is_err());
        drop(lock);
        let mut wrong = serde_json::from_str::<serde_json::Value>(&json).unwrap();
        wrong["path"] = serde_json::json!("m/5326/3600/1337/0/0");
        std::fs::write(&path, serde_json::to_vec(&wrong).unwrap()).unwrap();
        assert!(sign(&path, b"test-password", &database, 1337, root, bls, false).is_err());
        wrong["path"] = serde_json::json!("m/5326/3600/1337/1/0");
        wrong["pubkey"] = serde_json::json!(hex::encode([5; 32]));
        std::fs::write(&path, serde_json::to_vec(&wrong).unwrap()).unwrap();
        assert!(
            sign(
                &path,
                b"test-password",
                &directory.path().join("wrong-key.sqlite"),
                1337,
                root,
                bls,
                true
            )
            .unwrap_err()
            .contains("decrypted key differs")
        );
    }
}
