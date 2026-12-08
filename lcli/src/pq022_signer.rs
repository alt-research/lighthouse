//! Offline native SDK0.22 provisioning. Keystore/cache creation never initializes
//! signing history; unused history initialization is a separate explicit command.
use clap::{Arg, ArgAction, ArgMatches, Command};
use eth2_keystore::{PqAccountPath, PqAccountSeed, PqKdf, PqKeystore, PqRole};
use eth2_network_config::Eth2NetworkConfig;
use ring::rand::{SecureRandom, SystemRandom};
use slashing_protection::{
    SlashingDatabase, xmss_fence_v022::Binding, xmss_material_v022, xmss_provision_v022,
};
use std::{
    fs::{self, File, OpenOptions},
    io::{Read, Write},
    path::Path,
};
use types::{EthSpec, Hash256, XmssPublicKey};
use xmss::v022::{SDK_REVISION, XmssSecretKey};
use zeroize::Zeroizing;

fn required(command: Command, names: &[&'static str]) -> Command {
    names.iter().fold(command, |command, &name| {
        command.arg(
            Arg::new(name)
                .long(name)
                .required(true)
                .action(ArgAction::Set),
        )
    })
}
pub fn keygen_cli() -> Command {
    required(Command::new("pq022-keygen").about("Create a new ERC-8519 key and authenticated SDK0.22 public cache for a private pruned-key genesis; does not initialize signing history"),
        &["master-seed-file","chain-id","role","account","password-file","output-dir","first-leaf","last-leaf"])
        .arg(Arg::new("private-vrf-prefix").long("private-vrf-prefix").action(ArgAction::SetTrue).help("Create the explicit bounded private validator VRF prefix and public slot-zero branch; builders cannot use this"))
        .arg(Arg::new("private-pruned-keys").long("private-pruned-keys").required(true).action(ArgAction::SetTrue).help("Explicit private genesis key parameters; not a canonical full-tree public key"))
}
pub fn init_cli() -> Command {
    required(Command::new("pq022-init-signer").about("Initialize a never-used native signer DB and independent fence; cannot recover or reset a used key"),
        &["keystore","password-file","material-dir","slashing-protection-db","fence-root","genesis-validators-root"])
        .arg(Arg::new("confirm-unused").long("confirm-unused").required(true).action(ArgAction::SetTrue))
}
fn value<'a>(matches: &'a ArgMatches, name: &str) -> Result<&'a str, String> {
    matches
        .get_one::<String>(name)
        .map(String::as_str)
        .ok_or_else(|| format!("missing {name}"))
}
fn number<T: std::str::FromStr>(matches: &ArgMatches, name: &str) -> Result<T, String> {
    value(matches, name)?
        .parse()
        .map_err(|_| format!("invalid {name}"))
}
fn write_new(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let mut options = OpenOptions::new();
    options.create_new(true).write(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file = options.open(path).map_err(|e| e.to_string())?;
    file.write_all(bytes)
        .and_then(|()| file.sync_all())
        .map_err(|e| e.to_string())
}

#[allow(clippy::too_many_arguments)]
pub(super) fn create_key(
    master: &[u8],
    password: &[u8],
    chain_id: u64,
    role: PqRole,
    account: u64,
    output: &Path,
    first: u32,
    last: u32,
    private_vrf: bool,
) -> Result<serde_json::Value, String> {
    if output.try_exists().map_err(|e| e.to_string())? {
        return Err("new output directory required; never overwrite key material".into());
    }
    if private_vrf && role != PqRole::Validator {
        return Err("a builder has no VRF tree".into());
    }
    let path = PqAccountPath::new(chain_id, role, account).map_err(|e| e.to_string())?;
    let account_seed = PqAccountSeed::derive(master, &path).map_err(|e| e.to_string())?;
    let seed = account_seed.xmss_seed().map_err(|e| e.to_string())?;
    let key = XmssSecretKey::from_pruned_seed(&seed, first..=last)
        .map_err(|e| format!("native private key generation: {e:?}"))?;
    let random = SystemRandom::new();
    let mut salt = [0; 32];
    let mut iv = [0; 16];
    random
        .fill(&mut salt)
        .and_then(|()| random.fill(&mut iv))
        .map_err(|_| "OS random source unavailable")?;
    let keystore = PqKeystore::encrypt(
        &account_seed,
        password,
        *key.public_key().as_bytes(),
        Some(path),
        PqKdf::Scrypt,
        salt,
        iv,
        uuid::Uuid::new_v4(),
    )
    .map_err(|e| e.to_string())?;
    // An interrupted output remains visibly incomplete and is never overwritten.
    let mut directory = fs::DirBuilder::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        directory.mode(0o700);
    }
    directory
        .create(output)
        .map_err(|e| format!("new output directory required: {e}"))?;
    xmss_material_v022::write_new(output, &seed, &key)?;
    write_new(
        &output.join("keystore.json"),
        keystore
            .to_json_string()
            .map_err(|e| e.to_string())?
            .as_bytes(),
    )?;
    let mut manifest = serde_json::json!({"profile":"sdk022-private-pruned-key-v1","sdk_revision":SDK_REVISION,"chain_id":chain_id,"role":if role==PqRole::Validator {"validator"} else {"builder"},"account":account,"public_key":key.public_key(),"first_leaf":first,"last_leaf":last,"signing_history_initialized":false});
    if private_vrf {
        let vrf_seed = account_seed.vrf_seed().map_err(|e| e.to_string())?;
        let tree = genesis::pq::VrfTree::from_seed(&vrf_seed);
        let proof = tree
            .proof(types::Slot::new(0))
            .map_err(|e| format!("{e:?}"))?;
        let mut record = Vec::with_capacity(36 + 31 * 32);
        record.extend_from_slice(tree.root().as_slice());
        record.extend_from_slice(&0u32.to_le_bytes());
        for sibling in proof.iter().skip(1) {
            record.extend_from_slice(sibling.as_slice());
        }
        write_new(&output.join("private-prefix.vrf"), &record)?;
        manifest["vrf_root"] = serde_json::json!(tree.root());
        manifest["vrf_profile"] = serde_json::json!("private-zero-padded-prefix-2^20-slots-v1");
        manifest["vrf_slot_limit_exclusive"] = serde_json::json!(genesis::pq::POPULATED_LEAVES);
    }
    write_new(
        &output.join("public.json"),
        &serde_json::to_vec_pretty(&manifest).map_err(|e| e.to_string())?,
    )?;
    File::open(output)
        .and_then(|f| f.sync_all())
        .map_err(|e| e.to_string())?;
    if let Some(parent) = output.parent() {
        File::open(parent)
            .and_then(|f| f.sync_all())
            .map_err(|e| e.to_string())?;
    }
    Ok(manifest)
}

pub fn keygen(matches: &ArgMatches) -> Result<(), String> {
    if !matches.get_flag("private-pruned-keys") {
        return Err("explicit private pruned-key genesis required".into());
    }
    let mut master = Zeroizing::new(Vec::new());
    File::open(value(matches, "master-seed-file")?)
        .and_then(|f| f.take(65).read_to_end(&mut master))
        .map_err(|e| e.to_string())?;
    if master.len() != 64 {
        return Err("master seed file must contain exactly 64 binary bytes from an independent secure entropy source".into());
    }
    let password = account_utils::read_password(value(matches, "password-file")?)
        .map_err(|e| e.to_string())?;
    let role = match value(matches, "role")? {
        "validator" => PqRole::Validator,
        "builder" => PqRole::Builder,
        _ => return Err("role must be validator or builder".into()),
    };
    let output = std::env::current_dir()
        .map_err(|e| e.to_string())?
        .join(value(matches, "output-dir")?);
    let result = create_key(
        &master,
        password.as_bytes(),
        number(matches, "chain-id")?,
        role,
        number(matches, "account")?,
        &output,
        number(matches, "first-leaf")?,
        number(matches, "last-leaf")?,
        matches.get_flag("private-vrf-prefix"),
    )?;
    println!(
        "{}",
        serde_json::to_string(&result).map_err(|e| e.to_string())?
    );
    Ok(())
}

pub fn init<E: EthSpec>(network: Eth2NetworkConfig, matches: &ArgMatches) -> Result<(), String> {
    if !matches.get_flag("confirm-unused") {
        return Err("explicit unused-key assertion required".into());
    }
    let spec = network.chain_spec::<E>()?;
    if !spec.consensus_profile.is_pq022() {
        return Err("native signer initialization requires the SDK0.22 genesis profile".into());
    }
    let genesis: Hash256 = value(matches, "genesis-validators-root")?
        .parse()
        .map_err(|_| "invalid genesis validators root")?;
    let actual = network
        .genesis_validators_root::<E>()?
        .ok_or("create the native network genesis before signer initialization")?;
    if actual != genesis {
        return Err("genesis validators root differs from the supplied network genesis".into());
    }
    let keystore_path = Path::new(value(matches, "keystore")?)
        .canonicalize()
        .map_err(|e| e.to_string())?;
    let filename = keystore_path
        .file_name()
        .and_then(|v| v.to_str())
        .ok_or("invalid keystore filename")?;
    let _lock = lockfile::Lockfile::new(keystore_path.with_file_name(format!("{filename}.lock")))
        .map_err(|e| format!("stop the existing signer before initialization: {e:?}"))?;
    let keystore = PqKeystore::from_json_file(&keystore_path).map_err(|e| e.to_string())?;
    let path = keystore
        .path()
        .ok_or("explicit ERC-8517 account path required")?;
    if path.chain_id() != spec.deposit_chain_id {
        return Err("keystore chain differs from the native network".into());
    }
    let material = Path::new(value(matches, "material-dir")?)
        .canonicalize()
        .map_err(|e| e.to_string())?;
    let fences = Path::new(value(matches, "fence-root")?)
        .canonicalize()
        .map_err(|e| e.to_string())?;
    let db_path = Path::new(value(matches, "slashing-protection-db")?);
    let db_parent = db_path
        .parent()
        .ok_or("database parent required")?
        .canonicalize()
        .map_err(|e| e.to_string())?;
    if fences.starts_with(&material)
        || fences.starts_with(&db_parent)
        || fences.starts_with(keystore_path.parent().ok_or("keystore parent required")?)
    {
        return Err(
            "fence must be outside keystore, material and database snapshot directories".into(),
        );
    }
    let password = account_utils::read_password(value(matches, "password-file")?)
        .map_err(|e| e.to_string())?;
    let account = keystore
        .decrypt(password.as_bytes())
        .map_err(|e| e.to_string())?;
    let seed = account.xmss_seed().map_err(|e| e.to_string())?;
    let public_key = XmssPublicKey::from(*keystore.pubkey());
    let key = xmss_material_v022::load(&material, &seed, public_key)?;
    let range = key.leaf_range();
    let db = SlashingDatabase::open_or_create(db_path)
        .map_err(|e| format!("native DB unavailable: {e:?}"))?;
    xmss_provision_v022::initialize_unused(
        &db,
        Binding {
            genesis_validators_root: genesis,
            public_key,
            first_leaf: *range.start(),
            last_leaf: *range.end(),
        },
        &fences,
    )?;
    println!(
        "{}",
        serde_json::json!({"public_key":public_key,"genesis_validators_root":genesis,"initialized_unused":true})
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn native_keygen_creates_checked_private_material_without_signing_history() {
        let directory = tempfile::tempdir().unwrap();
        let output = directory.path().join("new-key");
        let manifest = create_key(
            &[0xf1; 64],
            b"public-test-password",
            1337,
            PqRole::Builder,
            0,
            &output,
            27,
            31,
            false,
        )
        .unwrap();
        assert_eq!(manifest["signing_history_initialized"], false);
        let keystore = PqKeystore::from_json_file(&output.join("keystore.json")).unwrap();
        assert_eq!(keystore.path().unwrap().role(), PqRole::Builder);
        let account = keystore.decrypt(b"public-test-password").unwrap();
        let seed = account.xmss_seed().unwrap();
        let key = xmss_material_v022::load(&output, &seed, XmssPublicKey::from(*keystore.pubkey()))
            .unwrap();
        assert_eq!(key.leaf_range(), 27..=31);
        let original = fs::read(output.join("keystore.json")).unwrap();
        assert!(
            create_key(
                &[0xf1; 64],
                b"other",
                1337,
                PqRole::Builder,
                0,
                &output,
                27,
                31,
                false,
            )
            .is_err()
        );
        assert_eq!(fs::read(output.join("keystore.json")).unwrap(), original);
        assert!(!output.join("history.sqlite").exists());
        assert!(
            create_key(
                &[0; 64],
                b"public-test-password",
                0,
                PqRole::Validator,
                0,
                &directory.path().join("bad"),
                27,
                31,
                false,
            )
            .is_err()
        );
        assert!(!directory.path().join("bad").exists());
    }
    #[test]
    fn native_validator_keygen_emits_only_public_bounded_vrf_state() {
        let directory = tempfile::tempdir().unwrap();
        let output = directory.path().join("validator");
        let manifest = create_key(
            &[0xf4; 64],
            b"public-test-password",
            1337,
            PqRole::Validator,
            0,
            &output,
            63,
            70,
            true,
        )
        .unwrap();
        let keystore = PqKeystore::from_json_file(&output.join("keystore.json")).unwrap();
        let account = keystore.decrypt(b"public-test-password").unwrap();
        let record = fs::read(output.join("private-prefix.vrf")).unwrap();
        assert_eq!(record.len(), 36 + 31 * 32);
        assert_eq!(&record[32..36], &[0; 4]);
        let root = Hash256::from_slice(&record[..32]);
        assert_eq!(manifest["vrf_root"], serde_json::json!(root));
        assert_eq!(manifest["vrf_slot_limit_exclusive"], 1 << 20);
        let branch =
            std::array::from_fn(|i| Hash256::from_slice(&record[36 + i * 32..68 + i * 32]));
        let seed = account.vrf_seed().unwrap();
        let tree =
            genesis::pq::VrfTree::from_private_slot_zero_state(&seed, root, &branch).unwrap();
        assert!(genesis::pq::VrfTree::from_slot_zero_state(&seed, root, &branch).is_err());
        assert!(state_processing::pq::is_valid_vrf_proof(
            &tree.proof(types::Slot::new(58)).unwrap(),
            types::Slot::new(58),
            root
        ));
        let builder = directory.path().join("builder");
        assert!(
            create_key(
                &[0xf4; 64],
                b"public-test-password",
                1337,
                PqRole::Builder,
                0,
                &builder,
                63,
                70,
                true
            )
            .is_err()
        );
        assert!(!builder.exists());
    }

    #[test]
    fn native_cli_requires_explicit_private_and_unused_assertions() {
        assert!(keygen_cli().try_get_matches_from(["pq022-keygen"]).is_err());
        assert!(
            init_cli()
                .try_get_matches_from(["pq022-init-signer"])
                .is_err()
        );
    }
}
