use crate::common::{fork_context, spec_with_all_forks_enabled};
use lighthouse_network::discovery::load_enr_from_disk;
use lighthouse_network::rpc::methods::MetaDataV2;
use lighthouse_network::service::{Network, utils::METADATA_FILENAME};
use lighthouse_network::{Context, Eth2Enr, GossipTopic, NetworkConfig, NetworkGlobals, Subnet};
use ssz::{Decode, Encode};
use std::net::Ipv4Addr;
use std::path::Path;
use std::sync::Arc;
use task_executor::test_utils::TestRuntime;
use types::{ChainSpec, EnrForkId, ForkContext, ForkName, Spec};

type E = Spec;

async fn build_network(
    runtime: &TestRuntime,
    path: &Path,
    fork: ForkName,
    spec: Arc<ChainSpec>,
    subscribe_all_subnets: bool,
) -> (Network<E>, Arc<NetworkGlobals<E>>, Arc<ForkContext>) {
    let mut config = NetworkConfig::default();
    config.network_dir = path.to_path_buf();
    config.disable_discovery = true;
    config.subscribe_all_subnets = subscribe_all_subnets;
    config.set_ipv4_listening_address(Ipv4Addr::LOCALHOST, 0, 0, 0);
    let context = Arc::new(fork_context(fork, &spec));
    let (network, globals) = Network::<E>::new(
        runtime.task_executor.clone(),
        Context {
            config: Arc::new(config),
            enr_fork_id: EnrForkId {
                fork_digest: context.current_fork_digest(),
                ..Default::default()
            },
            fork_context: context.clone(),
            chain_spec: spec.clone(),
            libp2p_registry: None,
        },
        spec.custody_requirement,
        lighthouse_network::identity::Keypair::generate_secp256k1(),
    )
    .await
    .unwrap();
    (network, globals, context)
}

fn check_advertisement(globals: &NetworkGlobals<E>, attnets: [u8; 8], syncnets: [u8; 1]) {
    for enr in [
        globals.local_enr(),
        load_enr_from_disk(&globals.config.network_dir).unwrap(),
    ] {
        assert_eq!(
            enr.attestation_bitfield::<E>().unwrap().as_ssz_bytes(),
            attnets
        );
        assert_eq!(
            enr.sync_committee_bitfield::<E>().unwrap().as_ssz_bytes(),
            syncnets
        );
    }
    let stored = std::fs::read(globals.config.network_dir.join(METADATA_FILENAME)).unwrap();
    let persisted = MetaDataV2::<E>::from_ssz_bytes(&stored).unwrap();
    let metadata = globals.local_metadata.read();
    assert_eq!(metadata.attnets().as_ssz_bytes(), attnets);
    assert_eq!(metadata.syncnets().unwrap().as_ssz_bytes(), syncnets);
    assert_eq!(persisted.attnets, *metadata.attnets());
    assert_eq!(persisted.syncnets, *metadata.syncnets().unwrap());
    assert_eq!(persisted.seq_number, *metadata.seq_number());
}

fn check_pq_topics(network: &Network<E>, digest: [u8; 4]) {
    let mut attestation_subnets = vec![];
    for subnet in network
        .gossipsub()
        .topics()
        .map(|hash| GossipTopic::decode(hash.as_str()).unwrap())
        .filter(|topic| topic.fork_digest == digest)
        .filter_map(|topic| topic.subnet_id())
    {
        match subnet {
            Subnet::Attestation(id) => attestation_subnets.push(*id),
            Subnet::SyncCommittee(id) => panic!("Unexpected PQ sync committee subnet {id:?}"),
            Subnet::DataColumn(_) => continue,
        }
    }
    attestation_subnets.sort_unstable();
    assert_eq!(attestation_subnets, (0..16).collect::<Vec<_>>());
}

#[tokio::test]
async fn pq_at_genesis_advertises_only_the_active_subnets() {
    assert_pq_genesis_subnets(ForkName::Pq).await;
}

#[tokio::test]
async fn current_pq_at_genesis_advertises_only_the_active_subnets() {
    assert_pq_genesis_subnets(ForkName::PqCurrent).await;
}

async fn assert_pq_genesis_subnets(fork: ForkName) {
    let runtime = TestRuntime::default();
    let path = tempfile::tempdir().unwrap();
    let spec = Arc::new(fork.make_genesis_spec(spec_with_all_forks_enabled()));
    let (mut network, globals, context) =
        build_network(&runtime, path.path(), fork, spec, true).await;
    check_advertisement(&globals, [0; 8], [0]);

    let digest = context.current_fork_digest();
    network.subscribe_new_fork_topics(fork, digest);
    network.update_core_subnet_advertisement();
    check_advertisement(&globals, [255, 255, 0, 0, 0, 0, 0, 0], [0]);
    check_pq_topics(&network, digest);

    let seq = *globals.local_metadata.read().seq_number();
    network.update_core_subnet_advertisement();
    assert_eq!(*globals.local_metadata.read().seq_number(), seq);
}

#[tokio::test]
async fn pq_transition_clears_legacy_subnet_advertisements() {
    assert_pq_transition_subnets(ForkName::Pq, spec_with_all_forks_enabled()).await;
}

#[tokio::test]
async fn current_pq_transition_clears_legacy_subnet_advertisements() {
    assert_pq_transition_subnets(
        ForkName::PqCurrent,
        crate::common::current_profile_spec(&spec_with_all_forks_enabled()),
    )
    .await;
}

async fn assert_pq_transition_subnets(fork: ForkName, spec: ChainSpec) {
    let runtime = TestRuntime::default();
    let spec = Arc::new(spec);
    for subscribe_all in [true, false] {
        let path = tempfile::tempdir().unwrap();
        let (mut network, globals, context) = build_network(
            &runtime,
            path.path(),
            ForkName::Gloas,
            spec.clone(),
            subscribe_all,
        )
        .await;
        network.subscribe_new_fork_topics(ForkName::Gloas, context.current_fork_digest());
        if subscribe_all {
            network.update_core_subnet_advertisement();
            check_advertisement(&globals, [255; 8], [15]);
        } else {
            network.update_enr_subnet(Subnet::Attestation(1.into()), true);
            network.update_enr_subnet(Subnet::Attestation(17.into()), true);
            network.update_enr_subnet(Subnet::SyncCommittee(0.into()), true);
            check_advertisement(&globals, [2, 0, 2, 0, 0, 0, 0, 0], [1]);
        }

        let pq_context = fork_context(fork, &spec);
        let digest = pq_context.current_fork_digest();
        network.subscribe_new_fork_topics(fork, digest);
        context.update_current_fork(fork, digest, pq_context.current_fork_epoch());
        network.update_fork_version(EnrForkId {
            fork_digest: digest,
            ..Default::default()
        });

        let expected = if subscribe_all {
            [255, 255, 0, 0, 0, 0, 0, 0]
        } else {
            [2, 0, 0, 0, 0, 0, 0, 0]
        };
        check_advertisement(&globals, expected, [0]);
        let seq = *globals.local_metadata.read().seq_number();
        network.update_enr_subnet(Subnet::Attestation(17.into()), true);
        network.update_enr_subnet(Subnet::SyncCommittee(0.into()), true);
        network.update_core_subnet_advertisement();
        check_advertisement(&globals, expected, [0]);
        assert_eq!(*globals.local_metadata.read().seq_number(), seq);
        if subscribe_all {
            check_pq_topics(&network, digest);
        }
    }
}

fn check_native_advertisement(globals: &NetworkGlobals<E>, attnets: [u8; 8]) {
    use lighthouse_network::rpc::methods::{MetaData, MetaDataV4};
    for enr in [
        globals.local_enr(),
        load_enr_from_disk(&globals.config.network_dir).unwrap(),
    ] {
        assert_eq!(
            enr.attestation_bitfield::<E>().unwrap().as_ssz_bytes(),
            attnets
        );
        assert!(
            enr.get_decodable::<alloy_rlp::bytes::Bytes>("syncnets")
                .is_none()
        );
        assert!(enr.sync_committee_bitfield::<E>().is_err());
    }
    let bytes = std::fs::read(globals.config.network_dir.join(METADATA_FILENAME)).unwrap();
    assert_eq!(bytes.len(), 24);
    let persisted = MetaDataV4::<E>::from_ssz_bytes(&bytes).unwrap();
    let metadata = globals.local_metadata.read();
    assert!(matches!(&*metadata, MetaData::V4(_)));
    assert!(metadata.syncnets().is_err());
    assert_eq!(persisted.attnets.as_ssz_bytes(), attnets);
    assert_eq!(persisted.seq_number, *metadata.seq_number());
    assert_eq!(
        persisted.custody_group_count,
        globals.spec.custody_requirement
    );
    assert_eq!(persisted.attnets, *metadata.attnets());
}

fn native_spec() -> ChainSpec {
    let mut spec = crate::common::current_profile_spec(&spec_with_all_forks_enabled());
    spec.consensus_profile = types::ConsensusProfile::Dependency8288Pq022Material;
    spec.pq_fork_version = [0x82, 0x88, 0, 4];
    spec
}

#[tokio::test]
async fn native_pq_metadata_genesis_restart_and_removed_fields() {
    let runtime = TestRuntime::default();
    let path = tempfile::tempdir().unwrap();
    let spec = Arc::new(ForkName::Pq022.make_genesis_spec(native_spec()));
    let (mut network, globals, context) =
        build_network(&runtime, path.path(), ForkName::Pq022, spec.clone(), true).await;
    check_native_advertisement(&globals, [0; 8]);
    network.subscribe_new_fork_topics(ForkName::Pq022, context.current_fork_digest());
    network.update_core_subnet_advertisement();
    check_native_advertisement(&globals, [255, 255, 0, 0, 0, 0, 0, 0]);
    check_pq_topics(&network, context.current_fork_digest());
    let seq = *globals.local_metadata.read().seq_number();
    network.update_enr_subnet(Subnet::SyncCommittee(0.into()), false);
    network.update_enr_subnet(Subnet::SyncCommittee(0.into()), true);
    network.update_enr_subnet(Subnet::Attestation(17.into()), true);
    network.update_core_subnet_advertisement();
    assert_eq!(*globals.local_metadata.read().seq_number(), seq);
    drop(network);
    drop(globals);
    let (mut network, globals, _) =
        build_network(&runtime, path.path(), ForkName::Pq022, spec, true).await;
    check_native_advertisement(&globals, [0; 8]);
    assert_eq!(*globals.local_metadata.read().seq_number(), seq + 1);
    network.update_core_subnet_advertisement();
    check_native_advertisement(&globals, [255, 255, 0, 0, 0, 0, 0, 0]);
}

#[tokio::test]
async fn native_pq_metadata_activation_preserves_legacy_then_removes_syncnets() {
    let runtime = TestRuntime::default();
    let spec = Arc::new(native_spec());
    for all in [false, true] {
        let path = tempfile::tempdir().unwrap();
        let (mut network, globals, context) =
            build_network(&runtime, path.path(), ForkName::Gloas, spec.clone(), all).await;
        network.update_core_subnet_advertisement();
        network.update_enr_subnet(Subnet::Attestation(1.into()), true);
        network.update_enr_subnet(Subnet::Attestation(17.into()), true);
        network.update_enr_subnet(Subnet::SyncCommittee(0.into()), true);
        assert!(globals.local_metadata.read().syncnets().is_ok());
        let previous_sequence = *globals.local_metadata.read().seq_number();
        let pq_context = fork_context(ForkName::Pq022, &spec);
        let digest = pq_context.current_fork_digest();
        context.update_current_fork(ForkName::Pq022, digest, pq_context.current_fork_epoch());
        network.update_fork_version(EnrForkId {
            fork_digest: digest,
            ..Default::default()
        });
        let expected = if all {
            [255, 255, 0, 0, 0, 0, 0, 0]
        } else {
            [2, 0, 0, 0, 0, 0, 0, 0]
        };
        check_native_advertisement(&globals, expected);
        assert!(*globals.local_metadata.read().seq_number() > previous_sequence);
        let seq = *globals.local_metadata.read().seq_number();
        network.update_core_subnet_advertisement();
        assert_eq!(*globals.local_metadata.read().seq_number(), seq);
    }
}

#[tokio::test]
async fn native_pq_metadata_v4_is_negotiated_over_tcp_and_quic() {
    use lighthouse_network::rpc::methods::{MetaData, MetadataRequest};
    use lighthouse_network::{NetworkEvent, rpc::RequestType};
    use std::time::Duration;
    let runtime = TestRuntime::default();
    for quic in [false, true] {
        let path_a = tempfile::tempdir().unwrap();
        let path_b = tempfile::tempdir().unwrap();
        let spec = Arc::new(ForkName::Pq022.make_genesis_spec(native_spec()));
        let (mut a, globals_a, _) = build_network(
            &runtime,
            path_a.path(),
            ForkName::Pq022,
            spec.clone(),
            false,
        )
        .await;
        let (mut b, globals_b, _) =
            build_network(&runtime, path_b.path(), ForkName::Pq022, spec, false).await;
        async fn listen(network: &mut Network<E>, quic: bool) -> lighthouse_network::Multiaddr {
            loop {
                if let NetworkEvent::NewListenAddr(addr) = network.next_event().await {
                    let matches_transport = addr.iter().any(|protocol| {
                        if quic {
                            matches!(protocol, lighthouse_network::multiaddr::Protocol::QuicV1)
                        } else {
                            matches!(protocol, lighthouse_network::multiaddr::Protocol::Tcp(_))
                        }
                    });
                    if matches_transport {
                        return addr;
                    }
                }
            }
        }
        let (_, target) = tokio::join!(listen(&mut a, quic), listen(&mut b, quic));
        a.testing_dial(target).unwrap();
        tokio::time::timeout(Duration::from_secs(30), async {
            loop {
                let native_peer = |globals: &NetworkGlobals<E>| globals.peers.read().peers()
                    .any(|(_, info)| matches!(info.meta_data(), Some(MetaData::V4(_))));
                if native_peer(&globals_a) && native_peer(&globals_b) { break; }
                tokio::select! {
                    event = a.next_event() => if let NetworkEvent::PeerConnectedOutgoing(peer) = event {
                        a.send_request(peer, None, RequestType::MetaData(MetadataRequest::new_v4())).unwrap();
                    },
                    event = b.next_event() => if let NetworkEvent::PeerConnectedIncoming(peer) = event {
                        b.send_request(peer, None, RequestType::MetaData(MetadataRequest::new_v4())).unwrap();
                    },
                    () = tokio::time::sleep(Duration::from_millis(20)) => {},
                }
            }
        }).await.expect("both real peers must retain negotiated metadata v4");
        check_native_advertisement(&globals_a, [0; 8]);
        check_native_advertisement(&globals_b, [0; 8]);
    }
}
