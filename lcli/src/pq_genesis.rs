//! Fresh latest-PQ genesis from public validator material. No BLS migration or
//! private keys are required. ERC-8517/8519 key generation remains with the signer.
use clap::{Arg, ArgAction, ArgMatches, Command};
use eth2_network_config::Eth2NetworkConfig;
use serde::Deserialize;
use ssz::Encode;
use state_processing::genesis::{
    PqGenesisValidator, initialize_pq_genesis, validate_pq_rotation_genesis,
};
use std::{
    collections::HashSet,
    fs::OpenOptions,
    io::{Read, Write},
    path::Path,
};
use types::{
    BeaconState, ChainSpec, ConsensusProfile, EthSpec, ExecutionPayloadHeader,
    ExecutionPayloadHeaderFulu, ForkName, Hash256, XmssPublicKey,
};

const MAX_INPUT_BYTES: u64 = 64 << 20;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Validator {
    pubkey: XmssPublicKey,
    vrf_root: Hash256,
    withdrawal_credentials: Hash256,
    balance: u64,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields, bound = "E: EthSpec")]
struct Input<E: EthSpec> {
    genesis_time: u64,
    eth1_block_hash: Hash256,
    execution_payload_header: ExecutionPayloadHeaderFulu<E>,
    validators: Vec<Validator>,
}

pub fn cli() -> Command {
    let mut command = Command::new("pq-genesis")
        .about("Build a fresh latest-PQ genesis from public keys, VRF roots and the actual EL genesis header.");
    for name in ["input", "output"] {
        command = command.arg(
            Arg::new(name)
                .long(name)
                .required(true)
                .action(ArgAction::Set),
        );
    }
    command
}

fn build<E: EthSpec>(input: Input<E>, spec: &ChainSpec) -> Result<BeaconState<E>, String> {
    spec.validate_consensus_profile()?;
    if !matches!(
        spec.consensus_profile,
        ConsensusProfile::HezeFe2a31bd
            | ConsensusProfile::Pq8288Genesis
            | ConsensusProfile::Dependency8288Genesis
            | ConsensusProfile::Dependency8288Pq022
            | ConsensusProfile::Dependency8288Pq022Material
    ) || !matches!(
        spec.fork_name_at_slot::<E>(spec.genesis_slot),
        ForkName::PqCurrent | ForkName::Pq022
    ) {
        return Err("pq-genesis requires explicit latest integrated Heze/PQ at genesis".into());
    }
    if input.execution_payload_header.block_hash.0 == Hash256::ZERO
        || input.execution_payload_header.block_hash.0 != input.eth1_block_hash
    {
        return Err(
            "EL genesis header and eth1_block_hash must match a nonzero actual block hash".into(),
        );
    }
    if input.validators.is_empty() {
        return Err("PQ genesis requires funded validators".into());
    }
    let mut seen = HashSet::new();
    for validator in &input.validators {
        if validator.pubkey.as_bytes() == &[0; 32] || validator.vrf_root == Hash256::ZERO {
            return Err("PQ genesis requires nonzero XMSS keys and VRF roots".into());
        }
        if !seen.insert(*validator.pubkey.as_bytes()) {
            return Err("duplicate PQ genesis validator key".into());
        }
    }
    let validators = input
        .validators
        .into_iter()
        .map(|validator| PqGenesisValidator {
            pubkey: validator.pubkey,
            vrf_root: validator.vrf_root,
            withdrawal_credentials: validator.withdrawal_credentials,
            balance: validator.balance,
        })
        .collect();
    let state = initialize_pq_genesis(
        input.eth1_block_hash,
        input.genesis_time,
        validators,
        Some(ExecutionPayloadHeader::Fulu(input.execution_payload_header)),
        spec,
    )
    .map_err(|error| format!("PQ genesis initialization: {error:?}"))?;
    validate_pq_rotation_genesis(&state, spec)?;
    if !state_processing::genesis::is_valid_genesis_state(&state, spec) {
        return Err(
            "PQ genesis does not meet configured time or active-validator requirements".into(),
        );
    }
    Ok(state)
}

fn write_new(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
        .map_err(|error| format!("Cannot create fresh genesis {}: {error}", path.display()))?;
    file.write_all(bytes)
        .and_then(|()| file.sync_all())
        .map_err(|error| format!("Cannot persist genesis {}: {error}", path.display()))
}

pub fn run<E: EthSpec>(network: Eth2NetworkConfig, matches: &ArgMatches) -> Result<(), String> {
    let value = |name: &str| {
        matches
            .get_one::<String>(name)
            .ok_or_else(|| format!("missing {name}"))
    };
    let mut bytes = Vec::new();
    std::fs::File::open(value("input")?)
        .map_err(|error| error.to_string())?
        .take(MAX_INPUT_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|error| error.to_string())?;
    if bytes.len() as u64 > MAX_INPUT_BYTES {
        return Err("PQ genesis public input exceeds 64 MiB".into());
    }
    let input = serde_json::from_slice(&bytes)
        .map_err(|error| format!("Invalid public genesis input: {error}"))?;
    let state = build::<E>(input, &network.chain_spec::<E>()?)?;
    write_new(Path::new(value("output")?), &state.as_ssz_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;
    use types::{Epoch, MinimalEthSpec};
    type E = MinimalEthSpec;

    fn spec() -> ChainSpec {
        let mut spec = ForkName::PqCurrent.make_genesis_spec(E::default_spec());
        spec.consensus_profile = ConsensusProfile::HezeFe2a31bd;
        spec.eip8483_fork_epoch = None;
        spec.heze_fork_epoch = Some(Epoch::new(0));
        spec.x_committee_counts = vec![1];
        spec.min_genesis_active_validator_count = 8;
        spec.min_genesis_time = 0;
        spec
    }

    fn input() -> Input<E> {
        let header = ExecutionPayloadHeaderFulu {
            block_hash: Hash256::repeat_byte(42).into(),
            ..Default::default()
        };
        Input {
            genesis_time: 1_800_000_000,
            eth1_block_hash: header.block_hash.0,
            execution_payload_header: header,
            validators: (1..=8)
                .map(|index| Validator {
                    pubkey: [index; 32].into(),
                    vrf_root: Hash256::repeat_byte(index + 8),
                    withdrawal_credentials: Hash256::repeat_byte(2),
                    balance: 32_000_000_000,
                })
                .collect(),
        }
    }

    #[test]
    fn latest_pq_genesis_keeps_public_keys_and_roundtrips_without_bls_migration() {
        let spec = spec();
        let state = build(input(), &spec).unwrap();
        assert_eq!(state.fork_name_unchecked(), ForkName::PqCurrent);
        // Official fe2a31bd genesis helper retains the immediate predecessor.
        assert_eq!(state.fork().previous_version, spec.heze_fork_version);
        assert_eq!(state.fork().current_version, spec.pq_fork_version);
        assert_eq!(state.get_validator(0).unwrap().pubkey, [1; 32].into());
        assert_eq!(state.get_validator(7).unwrap().pubkey, [8; 32].into());
        let bytes = state.as_ssz_bytes();
        let restored = BeaconState::<E>::from_ssz_bytes(&bytes, &spec).unwrap();
        assert_eq!(restored.as_ssz_bytes(), bytes);
        validate_pq_rotation_genesis(&restored, &spec).unwrap();
    }

    #[test]
    fn private_pq8288_genesis_binds_distinct_profile_and_real_el_hash() {
        let mut spec = spec();
        spec.consensus_profile = ConsensusProfile::Pq8288Genesis;
        spec.pq_fork_version = [0x82, 0x88, 0, 1];
        let state = build(input(), &spec).unwrap();
        assert_eq!(state.fork().current_version, [0x82, 0x88, 0, 1]);
        // fe2a31bd genesis has an empty bid. Its parent and latest_block_hash
        // retain the actual EL genesis hash.
        assert_eq!(
            *state.latest_block_hash().unwrap(),
            input().execution_payload_header.block_hash
        );
        let bid = state.latest_execution_payload_bid_gloas().unwrap();
        assert_eq!(
            bid.parent_block_hash,
            input().execution_payload_header.block_hash
        );
        assert_eq!(bid.block_hash, types::ExecutionBlockHash::default());
        assert_eq!(
            BeaconState::<E>::from_ssz_bytes(&state.as_ssz_bytes(), &spec)
                .unwrap()
                .as_ssz_bytes(),
            state.as_ssz_bytes()
        );
    }

    #[test]
    fn dependency8288_genesis_binds_new_profile_and_refuses_private_fork_version() {
        let mut spec = spec();
        spec.consensus_profile = ConsensusProfile::Dependency8288Genesis;
        spec.pq_fork_version = [0x82, 0x88, 0, 2];
        let state = build(input(), &spec).unwrap();
        assert_eq!(state.fork().current_version, [0x82, 0x88, 0, 2]);
        assert_eq!(
            *state.latest_block_hash().unwrap(),
            input().execution_payload_header.block_hash
        );
        assert_eq!(
            BeaconState::<E>::from_ssz_bytes(&state.as_ssz_bytes(), &spec)
                .unwrap()
                .as_ssz_bytes(),
            state.as_ssz_bytes()
        );
        spec.pq_fork_version = [0x82, 0x88, 0, 1];
        assert!(build(input(), &spec).is_err());
    }

    #[test]
    fn sdk022_genesis_uses_native_schema_and_correct_ptc_window() {
        let mut spec = ForkName::Pq022.make_genesis_spec(E::default_spec());
        spec.x_committee_counts = vec![1];
        spec.min_genesis_active_validator_count = 8;
        spec.min_genesis_time = 0;
        let state = build(input(), &spec).unwrap();
        assert_eq!(state.fork_name_unchecked(), ForkName::Pq022);
        assert_eq!(state.fork().current_version, [0x82, 0x88, 0, 3]);
        let window = &state.as_pq022().unwrap().ptc_window;
        assert_eq!(window.len(), E::ptc_window_length());
        for committee in window.iter() {
            assert_eq!(committee.len(), 8);
        }
        assert_eq!(state.get_ptc(state.slot(), &spec).unwrap().0.len(), 8);
        let bytes = state.as_ssz_bytes();
        let restored = BeaconState::<E>::from_ssz_bytes(&bytes, &spec).unwrap();
        assert_eq!(restored.as_ssz_bytes(), bytes);
        assert_eq!(restored.fork_name_unchecked(), ForkName::Pq022);
        validate_pq_rotation_genesis(&restored, &spec).unwrap();
        spec.pq_fork_version = [0x82, 0x88, 0, 2];
        assert!(build(input(), &spec).is_err());
    }

    #[test]
    fn native_material_genesis_preserves_schema_ptc_and_distinct_network_identity() {
        let mut spec = ForkName::Pq022.make_genesis_spec(E::default_spec());
        spec.x_committee_counts = vec![1];
        spec.min_genesis_active_validator_count = 8;
        spec.min_genesis_time = 0;
        let legacy = build(input(), &spec).unwrap();
        spec.consensus_profile = ConsensusProfile::Dependency8288Pq022Material;
        spec.pq_fork_version = [0x82, 0x88, 0, 4];
        let state = build(input(), &spec).unwrap();
        assert_eq!(state.fork_name_unchecked(), ForkName::Pq022);
        assert_eq!(state.fork().current_version, [0x82, 0x88, 0, 4]);
        assert_eq!(state.get_ptc(state.slot(), &spec).unwrap().0.len(), 8);
        assert_eq!(
            state.as_pq022().unwrap().ptc_window,
            legacy.as_pq022().unwrap().ptc_window
        );
        let bytes = state.as_ssz_bytes();
        let restored = BeaconState::<E>::from_ssz_bytes(&bytes, &spec).unwrap();
        assert_eq!(restored.as_ssz_bytes(), bytes);
        validate_pq_rotation_genesis(&restored, &spec).unwrap();
        spec.pq_fork_version = [0x82, 0x88, 0, 3];
        assert!(build(input(), &spec).is_err());
    }

    #[test]
    fn latest_pq_genesis_rejects_wrong_profile_duplicate_keys_and_detached_el_header() {
        let mut wrong = spec();
        wrong.consensus_profile = ConsensusProfile::Historical;
        assert!(build(input(), &wrong).is_err());
        let mut duplicate = input();
        duplicate.validators[1].pubkey = duplicate.validators[0].pubkey;
        assert!(build(duplicate, &spec()).unwrap_err().contains("duplicate"));
        let mut detached = input();
        detached.eth1_block_hash = Hash256::repeat_byte(43);
        assert!(build(detached, &spec()).unwrap_err().contains("must match"));
        let mut zero = input();
        zero.validators[0].vrf_root = Hash256::ZERO;
        assert!(build(zero, &spec()).unwrap_err().contains("nonzero"));
    }

    #[test]
    fn fresh_genesis_output_never_overwrites_an_existing_genesis() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("genesis.ssz");
        write_new(&path, b"first genesis").unwrap();
        assert!(write_new(&path, b"different genesis").is_err());
        assert_eq!(std::fs::read(path).unwrap(), b"first genesis");
    }
}
