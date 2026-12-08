use crate::multiaddr::Protocol;
use crate::rpc::{MetaData, MetaDataV2, MetaDataV3, MetaDataV4};
use crate::types::{EnrAttestationBitfield, EnrSyncCommitteeBitfield, GossipEncoding, GossipKind};
use crate::{GossipTopic, NetworkConfig};
use futures::future::Either;
use libp2p::core::{multiaddr::Multiaddr, muxing::StreamMuxerBox, transport::Boxed};
use libp2p::identity::{Keypair, secp256k1};
use libp2p::metrics::{BandwidthTransport, Registry, StreamByteCounters};
use libp2p::{PeerId, Transport, core, gossipsub, noise, yamux};
use ssz::Decode;
use std::collections::HashSet;
use std::fs::File;
use std::io::prelude::*;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;
use tracing::{debug, warn};
use types::{
    ChainSpec, DataColumnSubnetId, EnrForkId, EthSpec, ForkContext, SubnetId, SyncSubnetId,
};

pub const NETWORK_KEY_FILENAME: &str = "key";
/// The filename to store our local metadata.
pub const METADATA_FILENAME: &str = "metadata";

pub struct Context<'a> {
    pub config: Arc<NetworkConfig>,
    pub enr_fork_id: EnrForkId,
    pub fork_context: Arc<ForkContext>,
    pub chain_spec: Arc<ChainSpec>,
    pub libp2p_registry: Option<&'a mut Registry>,
}

type BoxedTransport = Boxed<(PeerId, StreamMuxerBox)>;

/// The implementation supports TCP/IP, QUIC (experimental) over UDP, noise as the encryption layer, and
/// yamux as the multiplexing layer (when using TCP). Mplex can be optionally enabled.
pub fn build_transport(
    local_private_key: Keypair,
    quic_support: bool,
    enable_mplex: bool,
) -> std::io::Result<BoxedTransport> {
    // yamux config
    let yamux_config = yamux::Config::default();

    // Creates the TCP transport layer
    let tcp: BoxedTransport = if enable_mplex {
        // Enable both yamux and mplex.
        let mut mplex_config = libp2p_mplex::Config::new();
        mplex_config.set_max_num_streams(32);
        mplex_config.set_max_buffer_behaviour(libp2p_mplex::MaxBufferBehaviour::ResetStream);
        libp2p::tcp::tokio::Transport::new(libp2p::tcp::Config::default().nodelay(true))
            .upgrade(core::upgrade::Version::V1)
            .authenticate(generate_noise_config(&local_private_key))
            .multiplex(core::upgrade::SelectUpgrade::new(
                yamux_config,
                mplex_config,
            ))
            .timeout(Duration::from_secs(10))
            .boxed()
    } else {
        // Yamux only
        libp2p::tcp::tokio::Transport::new(libp2p::tcp::Config::default().nodelay(true))
            .upgrade(core::upgrade::Version::V1)
            .authenticate(generate_noise_config(&local_private_key))
            .multiplex(yamux_config)
            .timeout(Duration::from_secs(10))
            .boxed()
    };
    let transport = if quic_support {
        // Enables Quic
        // The default quic configuration suits us for now.
        let quic_config = libp2p::quic::Config::new(&local_private_key);
        let quic = libp2p::quic::tokio::Transport::new(quic_config);
        let transport = tcp
            .or_transport(quic)
            .map(|either_output, _| match either_output {
                Either::Left((peer_id, muxer)) => (peer_id, StreamMuxerBox::new(muxer)),
                Either::Right((peer_id, muxer)) => (peer_id, StreamMuxerBox::new(muxer)),
            });
        transport.boxed()
    } else {
        tcp.boxed()
    };

    // Enables DNS over the transport.
    let transport = libp2p::dns::tokio::Transport::system(transport)?.boxed();

    Ok(transport)
}

pub(crate) fn instrument_stream_transport(
    transport: BoxedTransport,
    registry: Option<&mut Registry>,
    counters: Option<StreamByteCounters>,
) -> BoxedTransport {
    let instrumented = match (counters, registry) {
        (Some(counters), registry) => {
            BandwidthTransport::with_stream_byte_counters(transport, counters, registry)
        }
        (None, Some(registry)) => BandwidthTransport::new(transport, registry),
        (None, None) => return transport,
    };
    instrumented
        .map(|(peer_id, muxer), _| (peer_id, StreamMuxerBox::new(muxer)))
        .boxed()
}

fn keypair_from_hex(hex_bytes: &str) -> Result<Keypair, String> {
    let hex_bytes = if let Some(stripped) = hex_bytes.strip_prefix("0x") {
        stripped.to_string()
    } else {
        hex_bytes.to_string()
    };

    hex::decode(hex_bytes)
        .map_err(|e| format!("Failed to parse p2p secret key bytes: {:?}", e))
        .and_then(keypair_from_bytes)
}

fn keypair_from_bytes(mut bytes: Vec<u8>) -> Result<Keypair, String> {
    secp256k1::SecretKey::try_from_bytes(&mut bytes)
        .map(|secret| {
            let keypair: secp256k1::Keypair = secret.into();
            keypair.into()
        })
        .map_err(|e| format!("Unable to parse p2p secret key: {:?}", e))
}

/// Loads a private key from disk. If this fails, a new key is
/// generated and is then saved to disk.
///
/// Currently only secp256k1 keys are allowed, as these are the only keys supported by discv5.
/// Supports both hex format (with or without 0x prefix) and raw bytes format.
pub fn load_private_key(config: &NetworkConfig) -> Keypair {
    // check for key from disk
    let network_key_f = config.network_dir.join(NETWORK_KEY_FILENAME);
    if let Ok(mut network_key_file) = File::open(network_key_f.clone()) {
        // Limit read to reasonable hex key size: 32 bytes = 64 hex chars + "0x" prefix + whitespace
        let mut buffer = vec![0u8; 70];
        match network_key_file.read(&mut buffer) {
            Ok(bytes_read) => {
                if let Ok(hex_string) = String::from_utf8(buffer[..bytes_read].to_vec()) {
                    // First try to parse as hex string
                    let hex_content = hex_string.trim();
                    if let Ok(keypair) = keypair_from_hex(hex_content) {
                        debug!("Loaded network key from disk (hex format).");
                        return keypair;
                    }
                }
            }
            Err(_) => debug!("Could not read network key file as string, trying binary format"),
        }

        // If hex parsing failed or file couldn't be read as string, try binary format
        if let Ok(mut network_key_file) = File::open(network_key_f.clone()) {
            let mut key_bytes: Vec<u8> = Vec::with_capacity(36);
            match network_key_file.read_to_end(&mut key_bytes) {
                Err(_) => debug!("Could not read network key file"),
                Ok(_) => {
                    // only accept secp256k1 keys for now
                    if let Ok(secret_key) = secp256k1::SecretKey::try_from_bytes(&mut key_bytes) {
                        let kp: secp256k1::Keypair = secret_key.clone().into();
                        debug!(
                            "Loaded network key from disk (binary format), migrating to hex format."
                        );

                        // Migrate binary key to hex format
                        let hex_key = hex::encode(secret_key.to_bytes());
                        if let Err(e) = File::create(network_key_f.clone())
                            .and_then(|mut f| f.write_all(hex_key.as_bytes()))
                        {
                            debug!("Failed to migrate key to hex format: {}", e);
                        } else {
                            debug!("Successfully migrated key to hex format.");
                        }

                        return kp.into();
                    } else {
                        debug!("Network key file is not a valid secp256k1 key");
                    }
                }
            }
        }
    }

    // if a key could not be loaded from disk, generate a new one and save it
    let local_private_key = secp256k1::Keypair::generate();
    let _ = std::fs::create_dir_all(&config.network_dir);
    let hex_key = hex::encode(local_private_key.secret().to_bytes());
    match File::create(network_key_f.clone()).and_then(|mut f| f.write_all(hex_key.as_bytes())) {
        Ok(_) => {
            debug!("New network key generated and written to disk");
        }
        Err(e) => {
            warn!(
                "Could not write node key to file: {:?}. error: {}",
                network_key_f, e
            );
        }
    }
    local_private_key.into()
}

/// Generate authenticated XX Noise config from identity keys
fn generate_noise_config(identity_keypair: &Keypair) -> noise::Config {
    noise::Config::new(identity_keypair).expect("signing can fail only once during starting a node")
}

/// For a multiaddr that ends with a peer id, this strips this suffix. Rust-libp2p
/// only supports dialing to an address without providing the peer id.
pub fn strip_peer_id(addr: &mut Multiaddr) {
    let last = addr.pop();
    match last {
        Some(Protocol::P2p(_)) => {}
        Some(other) => addr.push(other),
        _ => {}
    }
}

/// Restore the sequence across every retained format, resetting transient subnet
/// advertisements. Native PQ upgrades only at activation, not when scheduled.
pub fn load_or_build_metadata<E: EthSpec>(
    network_dir: &Path,
    custody_group_count: u64,
    fork_context: &ForkContext,
) -> Result<MetaData<E>, String> {
    let native = fork_context.current_fork_name() == types::ForkName::Pq022;
    let mut current = MetaData::V3(MetaDataV3 {
        seq_number: 0,
        attnets: EnrAttestationBitfield::<E>::default(),
        syncnets: EnrSyncCommitteeBitfield::<E>::default(),
        custody_group_count,
    });
    if native {
        current = current.metadata_v4(&fork_context.spec);
    }
    if let Ok(metadata_file) = File::open(network_dir.join(METADATA_FILENAME)) {
        // The largest historical format is 25 bytes; avoid unbounded disk input.
        let mut bytes = Vec::new();
        if metadata_file.take(26).read_to_end(&mut bytes).is_ok() {
            let persisted = MetaDataV4::<E>::from_ssz_bytes(&bytes)
                .map(MetaData::V4)
                .or_else(|_| MetaDataV3::<E>::from_ssz_bytes(&bytes).map(MetaData::V3))
                .or_else(|_| MetaDataV2::<E>::from_ssz_bytes(&bytes).map(MetaData::V2))
                .or_else(|_| {
                    crate::rpc::methods::MetaDataV1::<E>::from_ssz_bytes(&bytes).map(MetaData::V1)
                });
            match persisted {
                Ok(persisted) => {
                    *current.seq_number_mut() = *persisted.seq_number();
                    if current != persisted {
                        *current.seq_number_mut() = current
                            .seq_number()
                            .checked_add(1)
                            .ok_or("Persisted metadata sequence exhausted")?;
                    }
                }
                Err(error) => warn!(?error, "Persisted metadata could not be decoded"),
            }
        }
    }
    save_metadata_to_disk(network_dir, current.clone());
    Ok(current)
}

/// Creates a whitelist topic filter that covers all possible topics using the given set of
/// possible fork digests.
pub(crate) fn create_whitelist_filter(
    fork_context: &ForkContext,
    spec: &ChainSpec,
    sync_committee_subnet_count: u64,
) -> gossipsub::WhitelistSubscriptionFilter {
    let mut possible_hashes = HashSet::new();
    for fork_digest in fork_context.all_fork_digests() {
        let pq = fork_context
            .get_fork_from_context_bytes(fork_digest)
            .is_some_and(|fork| fork.pq_enabled());
        let mut add = |kind| {
            let topic: gossipsub::IdentTopic =
                GossipTopic::new(kind, GossipEncoding::SSZSnappy, fork_digest).into();
            possible_hashes.insert(topic.hash());
        };

        use GossipKind::*;
        add(BeaconBlock);
        add(BeaconAggregateAndProof);
        add(ProposerSlashing);
        add(AttesterSlashing);
        add(ExecutionPayload);
        add(ExecutionPayloadBid);
        add(PayloadAttestation);
        add(ProposerPreferences);
        add(ExecutionProof);
        if spec.consensus_profile.requires_native_il_materials() && pq {
            add(NativeInclusionPackage);
            if fork_context.get_fork_from_context_bytes(fork_digest)
                == Some(&types::ForkName::Pq022)
            {
                add(NativeCoverage);
            }
        } else {
            add(InclusionList);
        }
        if !pq {
            add(VoluntaryExit);
            add(SignedContributionAndProof);
            add(BlsToExecutionChange);
            add(LightClientFinalityUpdate);
            add(LightClientOptimisticUpdate);
        }
        let subnet_count = if pq {
            spec.attestation_subnet_count_pq
        } else {
            spec.attestation_subnet_count
        };
        for id in 0..subnet_count {
            add(Attestation(SubnetId::new(id)));
        }
        if !pq {
            for id in 0..sync_committee_subnet_count {
                add(SyncCommitteeMessage(SyncSubnetId::new(id)));
            }
        }
        for id in 0..spec.data_column_sidecar_subnet_count {
            add(DataColumnSidecar(DataColumnSubnetId::new(id)));
        }
    }
    gossipsub::WhitelistSubscriptionFilter(possible_hashes)
}

/// Persist metadata to disk
pub(crate) fn save_metadata_to_disk<E: EthSpec>(dir: &Path, metadata: MetaData<E>) {
    let _ = std::fs::create_dir_all(dir);
    // Preserve the historical on-disk encoding. Native v4 is persisted directly
    // so a clean restart does not fabricate another schema upgrade.
    let metadata_bytes = if matches!(&metadata, MetaData::V4(_)) {
        metadata.as_ssz_bytes()
    } else {
        metadata.metadata_v2().as_ssz_bytes()
    };
    match File::create(dir.join(METADATA_FILENAME)).and_then(|mut f| f.write_all(&metadata_bytes)) {
        Ok(_) => {
            debug!("Metadata written to disk");
        }
        Err(e) => {
            warn!(
                file = format!("{:?}{:?}", dir, METADATA_FILENAME),
                error = %e,
                "Could not write metadata to disk"
            );
        }
    }
}

#[cfg(test)]
mod native_metadata_tests {
    use super::*;
    use ssz::Encode;
    use types::{ForkName, Hash256, Slot, Spec};

    fn context(native: bool) -> ForkContext {
        let spec = if native {
            ForkName::Pq022.make_genesis_spec(Spec::default_spec())
        } else {
            ForkName::Fulu.make_genesis_spec(Spec::default_spec())
        };
        ForkContext::new::<Spec>(Slot::new(0), Hash256::ZERO, &spec)
    }

    #[test]
    fn native_pq_metadata_restores_all_retained_sequences_without_resetting() {
        let ctx = context(true);
        for version in 1..=4 {
            let dir = tempfile::tempdir().unwrap();
            let v3 = MetaData::V3(MetaDataV3::<Spec> {
                seq_number: 45,
                attnets: Default::default(),
                syncnets: Default::default(),
                custody_group_count: ctx.spec.custody_requirement,
            });
            let retained = match version {
                1 => v3.metadata_v1(),
                2 => v3.metadata_v2(),
                3 => v3.clone(),
                4 => v3.metadata_v4(&ctx.spec),
                _ => unreachable!(),
            };
            std::fs::write(dir.path().join(METADATA_FILENAME), retained.as_ssz_bytes()).unwrap();
            let restored =
                load_or_build_metadata::<Spec>(dir.path(), ctx.spec.custody_requirement, &ctx)
                    .unwrap();
            assert!(matches!(restored, MetaData::V4(_)));
            assert_eq!(*restored.seq_number(), if version == 4 { 45 } else { 46 });
            let repeated =
                load_or_build_metadata::<Spec>(dir.path(), ctx.spec.custody_requirement, &ctx)
                    .unwrap();
            assert_eq!(repeated, restored);
            let changed =
                load_or_build_metadata::<Spec>(dir.path(), ctx.spec.custody_requirement + 1, &ctx)
                    .unwrap();
            assert_eq!(*changed.seq_number(), *restored.seq_number() + 1);
            assert_eq!(
                changed.custody_group_count().copied().unwrap(),
                ctx.spec.custody_requirement + 1
            );
        }
    }

    #[test]
    fn native_pq_metadata_refuses_sequence_exhaustion_and_preserves_legacy_disk_bytes() {
        let ctx = context(false);
        let dir = tempfile::tempdir().unwrap();
        let restored =
            load_or_build_metadata::<Spec>(dir.path(), ctx.spec.custody_requirement, &ctx).unwrap();
        assert!(matches!(&restored, MetaData::V3(_)));
        assert_eq!(
            std::fs::read(dir.path().join(METADATA_FILENAME)).unwrap(),
            restored.metadata_v2().as_ssz_bytes()
        );
        let exhausted = MetaDataV3::<Spec> {
            seq_number: u64::MAX,
            attnets: Default::default(),
            syncnets: Default::default(),
            custody_group_count: ctx.spec.custody_requirement,
        };
        let bytes = exhausted.as_ssz_bytes();
        std::fs::write(dir.path().join(METADATA_FILENAME), &bytes).unwrap();
        assert!(
            load_or_build_metadata::<Spec>(
                dir.path(),
                ctx.spec.custody_requirement,
                &context(true)
            )
            .is_err()
        );
        assert_eq!(
            std::fs::read(dir.path().join(METADATA_FILENAME)).unwrap(),
            bytes
        );
    }
}
