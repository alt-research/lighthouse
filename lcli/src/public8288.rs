//! Disposable BLS devnets only. Never reuse a validator directory.
use clap::{Arg, ArgMatches, Command};
use eth2_network_config::Eth2NetworkConfig;
use rayon::prelude::*;
use ssz::Encode;
use std::{fs, path::PathBuf};
use types::{ConsensusProfile, EthSpec, ExecutionPayloadHeader, ExecutionPayloadHeaderFulu};

pub fn cli() -> Command {
    let mut cmd = Command::new("public8288-devnet")
        .about("Generate fresh local BLS validators and P0 genesis from a Fulu JSON header");
    for key in ["header", "time", "datadir"] {
        cmd = cmd.arg(Arg::new(key).long(key).required(true));
    }
    cmd
}

pub fn run<E: EthSpec>(network: Eth2NetworkConfig, args: &ArgMatches) -> Result<(), String> {
    let spec = network.chain_spec::<E>()?;
    spec.validate_consensus_profile()?;
    if spec.consensus_profile != ConsensusProfile::Public8288
        || spec.min_genesis_active_validator_count > 128
    {
        return Err("requires small public8288 test genesis".into());
    }
    let value = |k: &str| {
        args.get_one::<String>(k)
            .ok_or_else(|| format!("missing {k}"))
    };
    let dir = PathBuf::from(value("datadir")?);
    let header: ExecutionPayloadHeaderFulu<E> =
        serde_json::from_reader(fs::File::open(value("header")?).map_err(|e| e.to_string())?)
            .map_err(|e| e.to_string())?;
    if header.block_number != 0 || header.block_hash.0 == types::Hash256::ZERO {
        return Err("expected EL genesis".into());
    }
    let keys: Vec<_> = (0..spec.min_genesis_active_validator_count)
        .map(|_| bls::Keypair::random())
        .collect();
    let state = genesis::interop_genesis_state::<E>(
        &keys,
        value("time")?.parse().map_err(|_| "invalid time")?,
        header.block_hash.0,
        Some(ExecutionPayloadHeader::Fulu(header)),
        &spec,
    )?;
    if !state_processing::genesis::is_valid_genesis_state(&state, &spec) {
        return Err("invalid P0 genesis".into());
    }
    fs::create_dir(&dir).map_err(|e| e.to_string())?;
    let validators = dir.join("validators");
    let secrets = dir.join("secrets");
    for path in [&validators, &secrets] {
        fs::create_dir(path).map_err(|e| e.to_string())?;
    }
    keys.par_iter().try_for_each(|key| -> Result<(), String> {
        let password = account_utils::random_password();
        let ks = eth2_keystore::KeystoreBuilder::new(key, password.as_bytes(), String::new())
            .map_err(|e| format!("{e:?}"))?
            .build()
            .map_err(|e| format!("{e:?}"))?;
        validator_dir::Builder::new(validators.clone())
            .password_dir(secrets.clone())
            .store_withdrawal_keystore(false)
            .voting_keystore(ks, password.as_bytes())
            .build()
            .map_err(|e| format!("{e:?}"))?;
        Ok(())
    })?;
    fs::write(dir.join("genesis.ssz"), state.as_ssz_bytes()).map_err(|e| e.to_string())
}
