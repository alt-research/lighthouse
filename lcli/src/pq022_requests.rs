//! Fenced native preregistration/exit production for our explicit fresh genesis.
//! Contract addresses and Keccak domain are private EL choices, not upstream
//! assignments. No raw-seed or untracked-leaf signing path is exposed here.
use alloy_primitives::keccak256;
use clap::{Arg, ArgAction, ArgMatches, Command};
use eth2_keystore::{PqKeystore, PqRole};
use eth2_network_config::Eth2NetworkConfig;
use slashing_protection::{
    SlashingDatabase,
    xmss_fence_v022::{Binding, FileCounterFence},
    xmss_material_v022,
    xmss_signer_v022::{Duty, FencedXmssSigner},
};
use std::{
    fs::{self, File, OpenOptions},
    io::Write,
    path::{Path, PathBuf},
};
use types::{EthSpec, Hash256, XmssPublicKey};

pub mod builder;

const PROFILE: &str = "pq780d3d1f-xmss022-v1";
const DOMAIN_LABEL: &[u8] = b"eth2030 private pq780d3d1f request ownership sdk022 v1";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Validator,
    Builder,
    Exit,
}
impl Kind {
    fn parse(value: &str) -> Result<Self, String> {
        match value {
            "validator-preregistration" => Ok(Self::Validator),
            "builder-preregistration" => Ok(Self::Builder),
            "voluntary-exit" => Ok(Self::Exit),
            _ => Err("invalid request kind".into()),
        }
    }
    fn label(self) -> &'static str {
        match self {
            Self::Validator => "validator-preregistration",
            Self::Builder => "builder-preregistration",
            Self::Exit => "voluntary-exit",
        }
    }
    fn role(self) -> PqRole {
        if self == Self::Builder {
            PqRole::Builder
        } else {
            PqRole::Validator
        }
    }
    fn tag(self) -> u8 {
        match self {
            Self::Validator => 7,
            Self::Builder => 8,
            Self::Exit => 9,
        }
    }
    fn duty(self) -> Duty {
        match self {
            Self::Validator => Duty::ValidatorPreregistration,
            Self::Builder => Duty::BuilderPreregistration,
            Self::Exit => Duty::VoluntaryExit,
        }
    }
    fn address(self) -> [u8; 20] {
        let mut a = [0; 20];
        a[18] = 0x81;
        a[19] = 0xb7 + self.tag() - 7;
        a
    }
}

pub fn cli() -> Command {
    let mut command=Command::new("pq022-sign-request").about("Sign our native SDK022 preregistration or validator exit using existing complete signing history and its independent fence; never initializes or resets history");
    for name in [
        "kind",
        "keystore",
        "password-file",
        "material-dir",
        "slashing-protection-db",
        "fence-root",
        "output",
    ] {
        command = command.arg(
            Arg::new(name)
                .long(name)
                .required(true)
                .action(ArgAction::Set),
        );
    }
    for name in ["withdrawal-credentials", "vrf-root"] {
        command = command.arg(Arg::new(name).long(name).action(ArgAction::Set));
    }
    command
}
fn value<'a>(matches: &'a ArgMatches, name: &str) -> Result<&'a str, String> {
    matches
        .get_one::<String>(name)
        .map(String::as_str)
        .ok_or_else(|| format!("missing {name}"))
}
fn word(matches: &ArgMatches, name: &str) -> Result<Option<Hash256>, String> {
    matches
        .get_one::<String>(name)
        .map(|v| v.parse().map_err(|_| format!("invalid {name}")))
        .transpose()
}

fn record(
    kind: Kind,
    key: XmssPublicKey,
    credentials: Option<Hash256>,
    vrf: Option<Hash256>,
) -> Result<Vec<u8>, String> {
    let mut out = key.as_bytes().to_vec();
    match kind {
        Kind::Validator => {
            let credentials =
                credentials.ok_or("validator preregistration requires withdrawal credentials")?;
            let vrf =
                vrf.ok_or("validator preregistration requires its fixed registered VRF root")?;
            if vrf == Hash256::ZERO {
                return Err("honest validator preregistration requires a nonzero VRF root".into());
            }
            out.extend_from_slice(credentials.as_slice());
            out.extend_from_slice(vrf.as_slice());
        }
        Kind::Builder => {
            if vrf.is_some() {
                return Err("a builder request has no VRF root".into());
            }
            out.extend_from_slice(
                credentials
                    .ok_or("builder preregistration requires withdrawal credentials")?
                    .as_slice(),
            );
        }
        Kind::Exit => {
            if credentials.is_some() || vrf.is_some() {
                return Err("voluntary exit signs only the validator public key".into());
            }
        }
    }
    Ok(out)
}
fn ownership_message(kind: Kind, chain_id: u64, record: &[u8]) -> Result<Hash256, String> {
    if chain_id == 0
        || record.len()
            != match kind {
                Kind::Validator => 96,
                Kind::Builder => 64,
                Kind::Exit => 32,
            }
    {
        return Err("invalid native ownership statement".into());
    }
    let mut input = Vec::with_capacity(96 + record.len());
    input.extend_from_slice(keccak256(DOMAIN_LABEL).as_slice());
    let mut chain = [0; 32];
    chain[24..].copy_from_slice(&chain_id.to_be_bytes());
    input.extend_from_slice(&chain);
    input.extend_from_slice(&[0; 12]);
    input.extend_from_slice(&kind.address());
    input.extend_from_slice(record);
    Ok(Hash256::from_slice(keccak256(input).as_slice()))
}

fn sign_request(
    session: &Session,
    kind: Kind,
    credentials: Option<Hash256>,
    vrf: Option<Hash256>,
) -> Result<serde_json::Value, String> {
    let signer = &session.signer;
    let role = session.role;
    let chain_id = session.chain_id;
    if role != kind.role() {
        return Err("request kind differs from the configured ERC8517 key role".into());
    }
    let key = signer.public_key();
    let record = record(kind, key, credentials, vrf)?;
    let message = ownership_message(kind, chain_id, &record)?;
    // A key has one preregistration binding per role. Changed credentials/VRF
    // require a new key, since anyone can replay the old binding after expiry.
    // Exact retries deterministically reuse their already reserved leaf/signature.
    let signature = signer
        .sign_duty(kind.duty(), Hash256::from_slice(key.as_bytes()), message)
        .map_err(|e| format!("native signing refused: {e:?}"))?;
    let mut calldata = record.clone();
    calldata.extend_from_slice(signature.as_bytes());
    Ok(
        serde_json::json!({"profile":PROFILE,"sdk_revision":xmss::v022::SDK_REVISION,"genesis_validators_root":session.genesis,"kind":kind.label(),"request_tag":kind.tag(),"chain_id":chain_id,"to":format!("0x{}",hex::encode(kind.address())),"public_key":key,"record":format!("0x{}",hex::encode(record)),"message":message,"signature":format!("0x{}",hex::encode(signature.as_bytes())),"leaf_index":signature.leaf_index(),"calldata":format!("0x{}",hex::encode(calldata))}),
    )
}

struct Paths {
    keystore: PathBuf,
    password: PathBuf,
    material: PathBuf,
    history: PathBuf,
    fences: PathBuf,
}
struct Session {
    _keystore_lock: lockfile::Lockfile,
    signer: FencedXmssSigner,
    role: PqRole,
    chain_id: u64,
    genesis: Hash256,
}
fn open_session(
    paths: &Paths,
    genesis: Hash256,
    chain_id: u64,
    kind: Kind,
) -> Result<Session, String> {
    let keystore_path = paths.keystore.canonicalize().map_err(|e| e.to_string())?;
    let filename = keystore_path
        .file_name()
        .and_then(|v| v.to_str())
        .ok_or("invalid keystore filename")?;
    let lock = lockfile::Lockfile::new(keystore_path.with_file_name(format!("{filename}.lock")))
        .map_err(|e| format!("another signer holds this keystore: {e:?}"))?;
    let keystore = PqKeystore::from_json_file(&keystore_path).map_err(|e| e.to_string())?;
    let path = keystore
        .path()
        .ok_or("explicit ERC8517 account path required")?;
    if path.chain_id() != chain_id || path.role() != kind.role() {
        return Err("keystore chain/role differs from the native request network or duty".into());
    }
    let material = paths.material.canonicalize().map_err(|e| e.to_string())?;
    let fences = paths.fences.canonicalize().map_err(|e| e.to_string())?;
    let history = paths
        .history
        .canonicalize()
        .map_err(|e| format!("restore existing native signing history: {e}"))?;
    let history_parent = history.parent().ok_or("history parent required")?;
    if fences.starts_with(&material)
        || fences.starts_with(history_parent)
        || fences.starts_with(keystore_path.parent().ok_or("keystore parent required")?)
    {
        return Err("fence must be independently retained outside material, keystore and history snapshot directories".into());
    }
    let password = account_utils::read_password(&paths.password).map_err(|e| e.to_string())?;
    let account = keystore
        .decrypt(password.as_bytes())
        .map_err(|e| e.to_string())?;
    let seed = account.xmss_seed().map_err(|e| e.to_string())?;
    let key = xmss_material_v022::load(&material, &seed, XmssPublicKey::from(*keystore.pubkey()))?;
    let range = key.leaf_range();
    let binding = Binding {
        genesis_validators_root: genesis,
        public_key: key.public_key(),
        first_leaf: *range.start(),
        last_leaf: *range.end(),
    };
    let fence = FileCounterFence::open(&fences.join(format!("{}", binding.public_key)), binding)?;
    let db = SlashingDatabase::open(&history)
        .map_err(|e| format!("restore complete native signing history: {e:?}"))?;
    let signer = FencedXmssSigner::open(db, key, genesis, fence)
        .map_err(|e| format!("native retained session refused: {e:?}"))?;
    Ok(Session {
        _keystore_lock: lock,
        signer,
        role: path.role(),
        chain_id,
        genesis,
    })
}

pub fn run<E: EthSpec>(network: Eth2NetworkConfig, matches: &ArgMatches) -> Result<(), String> {
    let spec = network.chain_spec::<E>()?;
    spec.validate_consensus_profile()?;
    if !spec.consensus_profile.is_pq022() {
        return Err("native request signing requires our explicit SDK022 consensus profile".into());
    }
    if !matches!(
        network.genesis_state_source,
        eth2_network_config::GenesisStateSource::IncludedBytes
    ) {
        return Err("offline native request signing requires the actual local genesis.ssz, not only URL metadata".into());
    }
    let genesis = network
        .genesis_validators_root::<E>()?
        .ok_or("load the actual native genesis before request signing")?;
    if genesis == Hash256::ZERO {
        return Err("native genesis validators root must be nonzero".into());
    }
    let kind = Kind::parse(value(matches, "kind")?)?;
    let credentials = word(matches, "withdrawal-credentials")?;
    let vrf = word(matches, "vrf-root")?;
    let paths = Paths {
        keystore: value(matches, "keystore")?.into(),
        password: value(matches, "password-file")?.into(),
        material: value(matches, "material-dir")?.into(),
        history: value(matches, "slashing-protection-db")?.into(),
        fences: value(matches, "fence-root")?.into(),
    };
    let output = Path::new(value(matches, "output")?);
    if fs::symlink_metadata(output).is_ok() {
        return Err(
            "new output file required; existing request output is never overwritten".into(),
        );
    }
    let session = open_session(&paths, genesis, spec.deposit_chain_id, kind)?;
    let result = sign_request(&session, kind, credentials, vrf)?;
    let mut options = OpenOptions::new();
    options.create_new(true).write(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file = options
        .open(output)
        .map_err(|e| format!("signature reservation retained; request output failed: {e}"))?;
    file.write_all(&serde_json::to_vec_pretty(&result).map_err(|e| e.to_string())?)
        .and_then(|()| file.write_all(b"\n"))
        .and_then(|()| file.sync_all())
        .map_err(|e| format!("signature reservation retained; request output failed: {e}"))?;
    let parent = output
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    File::open(parent)
        .and_then(|f| f.sync_all())
        .map_err(|e| e.to_string())?;
    println!(
        "{}",
        serde_json::json!({"output":output,"public_key":session.signer.public_key(),"kind":kind.label(),"leaf_index":result["leaf_index"],"profile":PROFILE})
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use slashing_protection::xmss_provision_v022;
    use xmss::v022::{XmssSecretKey, XmssSignature};

    fn setup(role: PqRole) -> (tempfile::TempDir, Paths, Hash256) {
        setup_with_genesis(role, |_| Hash256::repeat_byte(0x97))
    }
    pub(super) fn setup_with_genesis(
        role: PqRole,
        make_genesis: impl FnOnce(XmssPublicKey) -> Hash256,
    ) -> (tempfile::TempDir, Paths, Hash256) {
        let directory = tempfile::tempdir().unwrap();
        let material = directory.path().join("material");
        crate::pq022_signer::create_key(
            &[0xe1; 64],
            b"public-test-password",
            1337,
            role,
            0,
            &material,
            42,
            51,
            false,
        )
        .unwrap();
        let password = directory.path().join("password");
        fs::write(&password, b"public-test-password\n").unwrap();
        let history_dir = directory.path().join("history");
        fs::create_dir(&history_dir).unwrap();
        let fences = directory.path().join("independent-fences");
        fs::create_dir(&fences).unwrap();
        let paths = Paths {
            keystore: material.join("keystore.json"),
            password,
            material,
            history: history_dir.join("history.sqlite"),
            fences,
        };
        let key = load_key(&paths);
        let genesis = make_genesis(key.public_key());
        let db = SlashingDatabase::open_or_create(&paths.history).unwrap();
        xmss_provision_v022::initialize_unused(
            &db,
            Binding {
                genesis_validators_root: genesis,
                public_key: key.public_key(),
                first_leaf: 42,
                last_leaf: 51,
            },
            &paths.fences,
        )
        .unwrap();
        drop(db);
        (directory, paths, genesis)
    }
    pub(super) fn load_key(paths: &Paths) -> XmssSecretKey {
        let keystore = PqKeystore::from_json_file(&paths.keystore).unwrap();
        let account = keystore.decrypt(b"public-test-password").unwrap();
        xmss_material_v022::load(
            &paths.material,
            &account.xmss_seed().unwrap(),
            XmssPublicKey::from(*keystore.pubkey()),
        )
        .unwrap()
    }
    pub(super) fn verify(result: &serde_json::Value, key: XmssPublicKey) -> XmssSignature {
        let message: Hash256 = result["message"].as_str().unwrap().parse().unwrap();
        let signature = XmssSignature::from_bytes(
            &hex::decode(
                result["signature"]
                    .as_str()
                    .unwrap()
                    .strip_prefix("0x")
                    .unwrap(),
            )
            .unwrap(),
        )
        .unwrap();
        assert!(xmss::v022::verify(&key, &message.0, &signature));
        assert_eq!(
            u64::from(signature.leaf_index()),
            result["leaf_index"].as_u64().unwrap()
        );
        let mut calldata = hex::decode(
            result["record"]
                .as_str()
                .unwrap()
                .strip_prefix("0x")
                .unwrap(),
        )
        .unwrap();
        calldata.extend_from_slice(signature.as_bytes());
        assert_eq!(result["calldata"], format!("0x{}", hex::encode(calldata)));
        signature
    }

    #[test]
    fn native_request_messages_match_independent_go_domains_and_all_roles() {
        assert_eq!(
            hex::encode(keccak256(DOMAIN_LABEL)),
            "a5c13b333ec71f7ef83b77cb73f0fe733006e6cdfd5514aa9b1526a62c2d5afd"
        );
        // Filled from the independent EL Go ownership helper, not a Rust hash fixture.
        for (kind, size, expected) in [
            (
                Kind::Validator,
                96,
                "cc22166bde618e89e0da915d364e0bc5c5677fcd7952eb62862e40464b5438dd",
            ),
            (
                Kind::Builder,
                64,
                "88397c47df3e2bcecc8396b47bba22c94edfe552b1e6ddccc0e8d42cad151dc0",
            ),
            (
                Kind::Exit,
                32,
                "a15da822a2f5e319e6add59ebf9a66c5ea50df880604d9234a44d4a989f05fbc",
            ),
        ] {
            let bytes: Vec<_> = (1..=size).map(|i| i as u8).collect();
            let message = ownership_message(kind, 1337, &bytes).unwrap();
            assert_eq!(hex::encode(message.as_slice()), expected);
            assert_ne!(message, ownership_message(kind, 1338, &bytes).unwrap());
            assert!(ownership_message(kind, 0, &bytes).is_err());
            assert!(ownership_message(kind, 1337, &bytes[..size - 1]).is_err());
        }
    }

    #[test]
    fn native_request_production_shares_counter_freezes_binding_and_keeps_exact_retries() {
        let (_directory, paths, genesis) = setup(PqRole::Validator);
        let session = open_session(&paths, genesis, 1337, Kind::Validator).unwrap();
        let credentials = Some(Hash256::repeat_byte(2));
        let vrf = Some(Hash256::repeat_byte(3));
        let first = sign_request(&session, Kind::Validator, credentials, vrf).unwrap();
        assert_eq!(first["leaf_index"], 42);
        assert_eq!(first["to"], "0x00000000000000000000000000000000000081b7");
        verify(&first, session.signer.public_key());
        assert_eq!(
            first,
            sign_request(&session, Kind::Validator, credentials, vrf).unwrap()
        );
        assert!(
            sign_request(
                &session,
                Kind::Validator,
                Some(Hash256::repeat_byte(4)),
                vrf
            )
            .is_err()
        );
        assert!(
            sign_request(
                &session,
                Kind::Validator,
                credentials,
                Some(Hash256::repeat_byte(4))
            )
            .is_err()
        );
        let exit = sign_request(&session, Kind::Exit, None, None).unwrap();
        assert_eq!(exit["leaf_index"], 43);
        verify(&exit, session.signer.public_key());
        assert_eq!(exit["to"], "0x00000000000000000000000000000000000081b9");
        let il = session
            .signer
            .sign_duty(
                Duty::InclusionList,
                Hash256::with_last_byte(7),
                Hash256::with_last_byte(8),
            )
            .unwrap();
        assert_eq!(il.leaf_index(), 44);
        assert!(open_session(&paths, genesis, 1337, Kind::Validator).is_err());
        drop(session);
        let restored = open_session(&paths, genesis, 1337, Kind::Validator).unwrap();
        assert_eq!(
            first,
            sign_request(&restored, Kind::Validator, credentials, vrf).unwrap()
        );
        assert_eq!(
            exit,
            sign_request(&restored, Kind::Exit, None, None).unwrap()
        );
        let after = restored
            .signer
            .sign_duty(
                Duty::InclusionList,
                Hash256::with_last_byte(9),
                Hash256::with_last_byte(10),
            )
            .unwrap();
        assert_eq!(after.leaf_index(), 45);
    }

    #[test]
    fn native_request_session_enforces_builder_role_chain_history_and_independent_fence() {
        let (_directory, paths, genesis) = setup(PqRole::Builder);
        assert!(open_session(&paths, genesis, 1338, Kind::Builder).is_err());
        assert!(open_session(&paths, genesis, 1337, Kind::Validator).is_err());
        assert!(open_session(&paths, Hash256::repeat_byte(0x98), 1337, Kind::Builder).is_err());
        let session = open_session(&paths, genesis, 1337, Kind::Builder).unwrap();
        let key = session.signer.public_key();
        let credentials = Some(Hash256::repeat_byte(3));
        assert!(sign_request(&session, Kind::Exit, None, None).is_err());
        assert!(
            sign_request(
                &session,
                Kind::Builder,
                credentials,
                Some(Hash256::repeat_byte(4))
            )
            .is_err()
        );
        let result = sign_request(&session, Kind::Builder, credentials, None).unwrap();
        assert_eq!(result["leaf_index"], 42);
        assert_eq!(result["to"], "0x00000000000000000000000000000000000081b8");
        verify(&result, key);
        assert_eq!(
            session
                .signer
                .sign_duty(
                    Duty::ExecutionPayloadBid,
                    Hash256::with_last_byte(1),
                    Hash256::with_last_byte(2)
                )
                .unwrap()
                .leaf_index(),
            43
        );
        drop(session);
        let fence = paths.fences.join(format!("{key}")).join("counter.json");
        let retained = fence.with_extension("retained");
        fs::rename(&fence, &retained).unwrap();
        assert!(open_session(&paths, genesis, 1337, Kind::Builder).is_err());
        assert!(!fence.exists());
        fs::rename(&retained, &fence).unwrap();
        let history = paths.history.with_extension("retained");
        fs::rename(&paths.history, &history).unwrap();
        assert!(open_session(&paths, genesis, 1337, Kind::Builder).is_err());
        assert!(!paths.history.exists());
        fs::rename(&history, &paths.history).unwrap();
        let restored = open_session(&paths, genesis, 1337, Kind::Builder).unwrap();
        assert_eq!(
            restored
                .signer
                .sign_duty(
                    Duty::ExecutionPayloadBid,
                    Hash256::with_last_byte(3),
                    Hash256::with_last_byte(4)
                )
                .unwrap()
                .leaf_index(),
            44
        );
    }
}

#[cfg(test)]
mod cli_path_tests {
    use super::*;
    use eth2_network_config::{GenesisStateBytes, GenesisStateSource};
    use ssz::Encode;
    use types::{
        ChainSpec, Config, ExecutionBlockHash, ExecutionPayloadHeader, ExecutionPayloadHeaderFulu,
        ForkName, MinimalEthSpec,
    };
    fn native_network() -> (Eth2NetworkConfig, Hash256) {
        type E = MinimalEthSpec;
        let mut spec = ForkName::Pq022.make_genesis_spec(ChainSpec::minimal());
        spec.x_committee_counts = vec![1];
        spec.min_genesis_active_validator_count = 8;
        spec.min_genesis_time = 0;
        spec.deposit_chain_id = 1337;
        spec.deposit_network_id = 1337;
        let hash = ExecutionBlockHash::repeat_byte(0x47);
        let header = ExecutionPayloadHeader::Fulu(ExecutionPayloadHeaderFulu::<E> {
            block_hash: hash,
            gas_limit: 30_000_000,
            ..Default::default()
        });
        let validators = (0..8)
            .map(|i| state_processing::genesis::PqGenesisValidator {
                pubkey: XmssPublicKey::from([0xa0 + i; 32]),
                vrf_root: Hash256::repeat_byte(0xd0 + i),
                withdrawal_credentials: Hash256::repeat_byte(2),
                balance: 32_000_000_000,
            })
            .collect();
        let state = state_processing::genesis::initialize_pq_genesis::<E>(
            hash.0,
            1_800_000_000,
            validators,
            Some(header),
            &spec,
        )
        .unwrap();
        let genesis = state.genesis_validators_root();
        let network = Eth2NetworkConfig {
            deposit_contract_deploy_block: 0,
            boot_enr: None,
            genesis_state_source: GenesisStateSource::IncludedBytes,
            genesis_state_bytes: Some(GenesisStateBytes::Vec(state.as_ssz_bytes())),
            config: Config::from_chain_spec::<E>(&spec),
            kzg_trusted_setup: vec![],
        };
        (network, genesis)
    }
    #[test]
    fn native_request_cli_loads_actual_genesis_and_never_reinitializes_or_overwrites() {
        let (network, genesis) = native_network();
        let (_directory, paths, _) =
            super::tests::setup_with_genesis(PqRole::Validator, |_| genesis);
        let output = paths.material.parent().unwrap().join("request.json");
        let args = |out: &Path, credentials: Hash256| {
            cli()
                .try_get_matches_from(vec![
                    "pq022-sign-request".into(),
                    "--kind".into(),
                    "validator-preregistration".into(),
                    "--keystore".into(),
                    paths.keystore.display().to_string(),
                    "--password-file".into(),
                    paths.password.display().to_string(),
                    "--material-dir".into(),
                    paths.material.display().to_string(),
                    "--slashing-protection-db".into(),
                    paths.history.display().to_string(),
                    "--fence-root".into(),
                    paths.fences.display().to_string(),
                    "--output".into(),
                    out.display().to_string(),
                    "--withdrawal-credentials".into(),
                    format!("{credentials:#x}"),
                    "--vrf-root".into(),
                    format!("{:#x}", Hash256::repeat_byte(3)),
                ])
                .unwrap()
        };
        let credentials = Hash256::repeat_byte(2);
        run::<MinimalEthSpec>(network.clone(), &args(&output, credentials)).unwrap();
        let original = fs::read(&output).unwrap();
        let result: serde_json::Value = serde_json::from_slice(&original).unwrap();
        assert_eq!(
            result["genesis_validators_root"],
            serde_json::json!(genesis)
        );
        assert_eq!(result["leaf_index"], 42);
        super::tests::verify(&result, super::tests::load_key(&paths).public_key());
        assert!(run::<MinimalEthSpec>(network.clone(), &args(&output, credentials)).is_err());
        assert_eq!(fs::read(&output).unwrap(), original);
        let retry = output.with_extension("retry.json");
        run::<MinimalEthSpec>(network.clone(), &args(&retry, credentials)).unwrap();
        assert_eq!(fs::read(&retry).unwrap(), original);
        let changed = output.with_extension("changed.json");
        assert!(
            run::<MinimalEthSpec>(network.clone(), &args(&changed, Hash256::repeat_byte(4)))
                .is_err()
        );
        assert!(!changed.exists());
        let mut unknown = network;
        unknown.genesis_state_source = GenesisStateSource::Unknown;
        assert!(run::<MinimalEthSpec>(unknown, &args(&changed, credentials)).is_err());
        assert!(!changed.exists());
    }
}
