use super::*;
use beacon_chain::{
    ChainConfig,
    chain_config::PqProverConfig,
    test_utils::{BeaconChainHarness, EphemeralHarnessType, HARNESS_GENESIS_TIME},
};
use beacon_processor::{BeaconProcessorChannels, Work};
use execution_layer::test_utils::DEFAULT_ENGINE_CAPABILITIES;
use types::{ChainSpec, ConsensusProfile, Domain, Epoch, MinimalEthSpec, SignedRoot};

type E = MinimalEthSpec;

#[tokio::test]
async fn native_complete_il_cold_authentication_eof_capacity_timeout_and_serving() {
    let mut spec = ForkName::Pq022.make_genesis_spec(ChainSpec::minimal());
    spec.consensus_profile = ConsensusProfile::Dependency8288Pq022Material;
    spec.pq_fork_version = [0x82, 0x88, 0, 4];
    spec.x_committee_counts = vec![1];
    spec.min_genesis_active_validator_count = 16;
    spec.min_genesis_time = 0;
    let spec = Arc::new(spec);
    let keys: Vec<_> = (1..=16)
        .map(|i| xmss::v022::XmssSecretKey::from_pruned_seed(&[i + 0x90; 32], 501..=520).unwrap())
        .collect();
    let header = execution_layer::test_utils::generate_genesis_header::<E>(&spec).unwrap();
    let validators = keys
        .iter()
        .map(|key| state_processing::genesis::PqGenesisValidator {
            pubkey: key.public_key(),
            vrf_root: Hash256::repeat_byte(0x91),
            withdrawal_credentials: Hash256::repeat_byte(3),
            balance: 32_000_000_000,
        })
        .collect();
    let state = state_processing::genesis::initialize_pq_genesis(
        header.block_hash().0,
        HARNESS_GENESIS_TIME,
        validators,
        Some(header),
        &spec,
    )
    .unwrap();
    let harness = BeaconChainHarness::<EphemeralHarnessType<E>>::builder(E::default())
        .spec(spec.clone())
        .deterministic_keypairs(16)
        .chain_config(ChainConfig {
            pq_prover: Some(PqProverConfig::InProcess {
                threads: 2,
                allow_unbound_leaves: false,
            }),
            verify_envelope_payload_hash_on_cl: false,
            ..ChainConfig::default()
        })
        .genesis_state_ephemeral_store(state)
        .mock_execution_layer_with_profile()
        .build();
    harness.set_current_slot(types::Slot::new(1));
    let chain = &harness.chain;
    let server = &harness.mock_execution_layer.as_ref().unwrap().server;
    let mut caps = DEFAULT_ENGINE_CAPABILITIES;
    caps.new_payload_pq_il_v1 = true;
    caps.new_payload_pq_il_v2 = true;
    caps.get_payload_v8 = true;
    caps.get_inclusion_list_pq_v1 = true;
    caps.verify_inclusion_list_pq_v1 = true;
    server.set_engine_capabilities(caps);
    chain
        .execution_layer
        .as_ref()
        .unwrap()
        .get_engine_capabilities(Some(Duration::ZERO))
        .await
        .unwrap();
    // Genuine native signatures with a deliberately opaque EL material fixture:
    // controlled EL verdicts test recovery authority/error boundaries only.
    let vectors: serde_json::Value = serde_json::from_str(include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../consensus/types/tests/fixtures/native-il-material/codec.json"
    )))
    .unwrap();
    let material: types::NativeInclusionMaterial8288 =
        serde_json::from_value(vectors[1]["material"].clone()).unwrap();
    let slot = types::Slot::new(1);
    let (committee, dependent_root) = chain
        .inclusion_list_committee(harness.head_block_root(), slot)
        .unwrap();
    let index = committee[0];
    let message = types::InclusionList {
        slot,
        validator_index: index,
        dependent_root,
        transactions: material.decode().unwrap().transactions,
    };
    let domain = spec.get_domain(
        Epoch::new(0),
        Domain::InclusionListCommittee,
        &spec.fork_at_epoch(Epoch::new(0)),
        chain.genesis_validators_root,
    );
    let signature = keys[index as usize]
        .sign(&message.signing_root(domain).0, 501)
        .unwrap();
    let package = Arc::new(
        types::NativeInclusionPackage8288::new(
            types::SignedInclusionListPq022 { message, signature },
            material,
        )
        .unwrap(),
    );
    let root = package.signed_inclusion_list.message.tree_hash_root();
    let request = methods::NativeInclusionPackagesByRootRequest {
        slot,
        dependent_root,
        roots: vec![root].try_into().unwrap(),
    };
    let mut config = NetworkConfig::default();
    config.set_ipv4_listening_address(std::net::Ipv4Addr::LOCALHOST, 0, 0, 0);
    config.upnp_enabled = false;
    config.disable_discovery = true;
    config.pq_aggregate_transport = chain.config.pq_aggregate_transport;
    let directory =
        std::env::temp_dir().join(format!("eth2030-native-il-cold-{}", PeerId::random()));
    config.network_dir = directory.clone();
    let BeaconProcessorChannels {
        beacon_processor_tx,
        mut beacon_processor_rx,
    } = Default::default();
    let (mut service, _, _) = NetworkService::build(
        chain.clone(),
        Arc::new(config),
        chain.task_executor.clone(),
        None,
        beacon_processor_tx,
        lighthouse_network::identity::secp256k1::Keypair::generate().into(),
    )
    .await
    .unwrap();
    let peer = PeerId::random();

    // Real native coverage through the actual admitted beacon-processor work
    // path. It authenticates an assertion, never creates an IL or valid bid.
    {
        use state_processing::AllCaches;
        let head = chain.canonical_head.cached_head();
        let parent = head.head_block_root();
        let (_, dependency) = chain
            .inclusion_list_committee(parent, types::Slot::new(0))
            .unwrap();
        let mut state = head.snapshot.beacon_state.clone();
        state.build_all_caches(&spec).unwrap();
        state_processing::state_advance::complete_state_advance(
            &mut state, None, slot, None, &spec,
        )
        .unwrap();
        let proposer = state.get_beacon_proposer_index(slot, &spec).unwrap();
        let message = types::NativeILCoverage8288 {
            slot,
            proposer_index: proposer as u64,
            builder_index: types::consts::gloas::BUILDER_INDEX_SELF_BUILD,
            parent_block_root: parent,
            bid_root: Hash256::repeat_byte(0x88),
            inclusion_list_slot: types::Slot::new(0),
            dependent_root: dependency,
            committee_bits: Default::default(),
            inclusion_list_roots: Default::default(),
        };
        let signing_root = message.private_signing_root(
            state.fork().current_version,
            state.genesis_validators_root(),
        );
        let signed = Arc::new(types::SignedNativeILCoverage8288 {
            message,
            signature: keys[proposer].sign(&signing_root.0, 519).unwrap(),
        });
        let mut invalid = (*signed).clone();
        invalid.signature = types::XmssSignatureV022::empty();
        let cases = [
            (Arc::new(invalid), MessageAcceptance::Reject),
            (signed.clone(), MessageAcceptance::Accept),
            (signed.clone(), MessageAcceptance::Ignore),
        ];
        for (step, (packet, expected)) in cases.into_iter().enumerate() {
            let id = lighthouse_network::MessageId::from(vec![0xa0, step as u8]);
            service
                .network_beacon_processor
                .send_gossip_native_coverage(
                    id.clone(),
                    peer,
                    packet,
                    chain.slot_clock.now_duration().unwrap(),
                )
                .unwrap();
            let event = tokio::time::timeout(Duration::from_secs(10), beacon_processor_rx.recv())
                .await
                .unwrap()
                .unwrap();
            let Work::GossipNativeCoverage(work) = event.work else {
                panic!("coverage must use its bounded async work lane");
            };
            work.await;
            let verdict = tokio::time::timeout(Duration::from_secs(10), async {
                loop {
                    if let Some(NetworkMessage::ValidationResult {
                        message_id,
                        validation_result,
                        ..
                    }) = service.network_recv.recv().await
                    {
                        if message_id == id {
                            break validation_result;
                        }
                    }
                }
            })
            .await
            .unwrap();
            assert_eq!(verdict, expected);
            let mut penalized = false;
            while let Ok(message) = service.network_recv.try_recv() {
                if matches!(message,NetworkMessage::ReportPeer { peer_id,msg:"invalid_native_coverage",.. } if peer_id==peer)
                {
                    penalized = true;
                }
            }
            assert_eq!(penalized, step == 0);

            assert_eq!(
                chain
                    .native_il_coverage_cache
                    .get(slot, parent, signed.message.bid_root)
                    .is_some(),
                step != 0
            );
        }
        // HTTP-first/out-of-order coverage can be relayed later. A duplicate
        // accepted claim must trigger missing-root recovery, but cannot create
        // material authority, even if the transport reports successful EOF.
        let mut missing = signed.message.clone();
        missing.bid_root = Hash256::repeat_byte(0x89);
        let (coverage_committee, _) = chain
            .inclusion_list_committee(parent, types::Slot::new(0))
            .unwrap();
        let absent = Hash256::repeat_byte(0x8a);
        for (position, validator) in coverage_committee.iter().enumerate() {
            if *validator == coverage_committee[0] {
                missing.committee_bits.set(position, true).unwrap();
                missing.inclusion_list_roots[position] = absent;
            }
        }
        let signing_root = missing.private_signing_root(
            state.fork().current_version,
            state.genesis_validators_root(),
        );
        let missing = Arc::new(types::SignedNativeILCoverage8288 {
            message: missing,
            signature: keys[proposer].sign(&signing_root.0, 520).unwrap(),
        });
        let pending = chain
            .admit_native_coverage(
                missing.clone(),
                chain.slot_clock.now_duration().unwrap(),
                chain.reserve_native_coverage_ingress().unwrap(),
            )
            .unwrap();
        assert!(
            chain
                .verify_and_import_native_coverage(pending)
                .await
                .unwrap()
        );
        // Importing through the chain/HTTP path has no sender peer. The first
        // gossip copy is a duplicate but still supplies a recovery peer.
        let mut completion = None;
        for attempt in 0..2u8 {
            let id = lighthouse_network::MessageId::from(vec![0xb0, attempt]);
            service
                .network_beacon_processor
                .send_gossip_native_coverage(
                    id.clone(),
                    peer,
                    missing.clone(),
                    chain.slot_clock.now_duration().unwrap(),
                )
                .unwrap();
            let event = tokio::time::timeout(Duration::from_secs(10), beacon_processor_rx.recv())
                .await
                .unwrap()
                .unwrap();
            let Work::GossipNativeCoverage(work) = event.work else {
                panic!("coverage work");
            };
            work.await;
            let mut verdict = false;
            tokio::time::timeout(Duration::from_secs(10), async {
                while !verdict || completion.is_none() {
                    match service.network_recv.recv().await.unwrap() {
                        NetworkMessage::ValidationResult {
                            message_id,
                            validation_result,
                            ..
                        } if message_id == id => {
                            assert_eq!(validation_result, MessageAcceptance::Ignore);
                            verdict = true;
                        }
                        NetworkMessage::FetchNativeInclusionPackages {
                            peer_id,
                            request,
                            completion: done,
                        } => {
                            assert_eq!(
                                attempt, 0,
                                "duplicate must not start a second active request"
                            );
                            assert_eq!(peer_id, peer);
                            assert_eq!(request.slot, types::Slot::new(0));
                            assert_eq!(request.dependent_root, dependency);
                            assert_eq!(request.roots.as_ref(), &[absent]);
                            assert!(completion.replace(done).is_none());
                        }
                        _ => {}
                    }
                }
            })
            .await
            .unwrap();
        }
        completion.unwrap().send(Ok(())).unwrap();
        tokio::task::yield_now().await;
        while let Ok(message) = service.network_recv.try_recv() {
            assert!(!matches!(
                message,
                NetworkMessage::FetchNativeInclusionPackages { .. }
            ));
        }
        assert_eq!(
            chain
                .inclusion_list_store
                .read()
                .missing_native_package_roots(types::Slot::new(0), dependency, &[absent]),
            vec![absent]
        );
        assert!(
            !chain
                .native_builder_inclusion_view(parent, slot)
                .unwrap()
                .matches_claim(&missing.message)
        );

        let held = (0..16)
            .map(|_| chain.reserve_native_coverage_ingress().unwrap())
            .collect::<Vec<_>>();
        let id = lighthouse_network::MessageId::from(vec![0xa0, 4]);
        service
            .network_beacon_processor
            .send_gossip_native_coverage(
                id.clone(),
                peer,
                signed,
                chain.slot_clock.now_duration().unwrap(),
            )
            .unwrap();
        let verdict = tokio::time::timeout(Duration::from_secs(10), async {
            loop {
                if let Some(NetworkMessage::ValidationResult {
                    message_id,
                    validation_result,
                    ..
                }) = service.network_recv.recv().await
                {
                    if message_id == id {
                        break validation_result;
                    }
                }
            }
        })
        .await
        .unwrap();
        assert_eq!(verdict, MessageAcceptance::Ignore);
        assert!(beacon_processor_rx.try_recv().is_err());
        while let Ok(message) = service.network_recv.try_recv() {
            assert!(!matches!(
                message,
                NetworkMessage::ReportPeer {
                    msg: "invalid_native_coverage",
                    ..
                }
            ));
        }

        drop(held);
    }

    // An incomplete EOF is explicitly an error, not an empty successful view.
    let (done, result) = tokio::sync::oneshot::channel();
    service.pending_native_il.insert(
        1,
        PendingNativeIL {
            peer,
            request: request.clone(),
            remaining: HashSet::from([root]),
            in_flight: 0,
            eof: false,
            started: Instant::now(),
            completion: done,
        },
    );
    service.on_native_il_package_response(peer, 1, None);
    assert!(result.await.unwrap().is_err());

    // A genuine next-slot coverage claim drives the same complete cold path
    // exercised below. Advance to the previous-slot PTC boundary exactly; do
    // not weaken admission timing to manufacture a future-slot positive.
    chain.slot_clock.set_current_time(
        chain
            .slot_clock
            .start_of(slot)
            .unwrap()
            .saturating_add(spec.get_payload_attestation_due()),
    );
    let (recovery_claim, coverage_completion) = {
        use state_processing::AllCaches;
        let proposal_slot = slot.saturating_add(1u64);
        let head = chain.canonical_head.cached_head();
        let parent = head.head_block_root();
        let mut state = head.snapshot.beacon_state.clone();
        state.build_all_caches(&spec).unwrap();
        state_processing::state_advance::complete_state_advance(
            &mut state,
            None,
            proposal_slot,
            None,
            &spec,
        )
        .unwrap();
        let proposer = state
            .get_beacon_proposer_index(proposal_slot, &spec)
            .unwrap();
        let mut message = types::NativeILCoverage8288 {
            slot: proposal_slot,
            proposer_index: proposer as u64,
            builder_index: types::consts::gloas::BUILDER_INDEX_SELF_BUILD,
            parent_block_root: parent,
            bid_root: Hash256::repeat_byte(0x8b),
            inclusion_list_slot: slot,
            dependent_root,
            committee_bits: Default::default(),
            inclusion_list_roots: Default::default(),
        };
        for (position, member) in committee.iter().enumerate() {
            if *member == index {
                message.committee_bits.set(position, true).unwrap();
                message.inclusion_list_roots[position] = root;
            }
        }
        let signing_root = message.private_signing_root(
            state.fork().current_version,
            state.genesis_validators_root(),
        );
        let signed = Arc::new(types::SignedNativeILCoverage8288 {
            message,
            signature: keys[proposer].sign(&signing_root.0, 518).unwrap(),
        });
        let id = lighthouse_network::MessageId::from(vec![0xb1, 0]);
        service
            .network_beacon_processor
            .send_gossip_native_coverage(
                id.clone(),
                peer,
                signed.clone(),
                chain.slot_clock.now_duration().unwrap(),
            )
            .unwrap();
        let event = tokio::time::timeout(Duration::from_secs(10), beacon_processor_rx.recv())
            .await
            .unwrap()
            .unwrap();
        let Work::GossipNativeCoverage(work) = event.work else {
            panic!("coverage work");
        };
        work.await;
        let mut accepted = false;
        let mut recovered = None;
        tokio::time::timeout(Duration::from_secs(10), async {
            while !accepted || recovered.is_none() {
                match service.network_recv.recv().await.unwrap() {
                    NetworkMessage::ValidationResult {
                        message_id,
                        validation_result,
                        ..
                    } if message_id == id => {
                        assert_eq!(validation_result, MessageAcceptance::Accept);
                        accepted = true;
                    }
                    NetworkMessage::FetchNativeInclusionPackages {
                        peer_id,
                        request: fetch,
                        completion,
                    } => {
                        assert_eq!(peer_id, peer);
                        assert_eq!(fetch, request);
                        assert!(recovered.replace(completion).is_none());
                    }
                    _ => {}
                }
            }
        })
        .await
        .unwrap();
        assert!(
            !chain
                .native_builder_inclusion_view(parent, proposal_slot)
                .unwrap()
                .matches_claim(&signed.message)
        );
        (signed, recovered.unwrap())
    };

    let (done, mut result) = tokio::sync::oneshot::channel();
    service.pending_native_il.insert(
        2,
        PendingNativeIL {
            peer,
            request: request.clone(),
            remaining: HashSet::from([root]),
            in_flight: 0,
            eof: false,
            started: Instant::now(),
            completion: done,
        },
    );
    service.on_native_il_package_response(PeerId::random(), 2, Some(package.clone()));
    assert_eq!(service.pending_native_il[&2].in_flight, 0);
    let mut foreign = (*package).clone();
    foreign.signed_inclusion_list.message.dependent_root = Hash256::repeat_byte(0x66);
    service.on_native_il_package_response(peer, 2, Some(Arc::new(foreign)));
    assert_eq!(service.pending_native_il[&2].in_flight, 0);

    let mut invalid = (*package).clone();
    invalid.signed_inclusion_list.signature = types::XmssSignatureV022::empty();
    service.on_native_il_package_response(peer, 2, Some(Arc::new(invalid)));
    assert_eq!(service.pending_native_il[&2].remaining.len(), 1);
    server.push_method_response(
        "engine_verifyInclusionListPqV1",
        serde_json::json!({"id":1,"jsonrpc":"2.0","result":true}),
    );
    service.on_native_il_package_response(peer, 2, Some(package.clone()));
    service.on_native_il_package_response(peer, 2, None);
    assert!(matches!(
        result.try_recv(),
        Err(tokio::sync::oneshot::error::TryRecvError::Empty)
    ));
    // Execute the actual queued gateway futures and route their ACKs. The bad
    // signature cannot consume membership or finish the valid pending chunk.
    for step in 0..2 {
        let event = tokio::time::timeout(Duration::from_secs(10), beacon_processor_rx.recv())
            .await
            .unwrap()
            .unwrap();
        let Work::GossipNativeInclusionPackage(work) = event.work else {
            panic!("unexpected work")
        };
        work.await;
        let ack = tokio::time::timeout(Duration::from_secs(10), async {
            loop {
                if let Some(NetworkMessage::NativeILColdValidated { id, root, result }) =
                    service.network_recv.recv().await
                {
                    break (id, root, result);
                }
            }
        })
        .await
        .unwrap();
        if step == 0 {
            assert!(ack.2.is_err());
        } else {
            assert!(ack.2.is_ok(), "{:?}", ack.2);
        }
        service.native_il_cold_validated(ack.0, ack.1, ack.2);
        if step == 0 {
            assert!(!chain.inclusion_list_store.read().seen_two_valid_messages(
                slot,
                dependent_root,
                index
            ));
            assert_eq!(service.pending_native_il[&2].remaining.len(), 1);
            assert!(matches!(
                result.try_recv(),
                Err(tokio::sync::oneshot::error::TryRecvError::Empty)
            ));
        }
    }
    assert_eq!(result.await.unwrap(), Ok(()));
    coverage_completion.send(Ok(())).unwrap();
    assert!(
        chain
            .native_builder_inclusion_view(
                recovery_claim.message.parent_block_root,
                recovery_claim.message.slot
            )
            .unwrap()
            .matches_claim(&recovery_claim.message)
    );
    assert!(
        chain
            .inclusion_list_store
            .read()
            .missing_native_package_roots(slot, dependent_root, &[root])
            .is_empty()
    );
    assert_eq!(
        chain
            .inclusion_list_store
            .read()
            .native_packages_by_root(slot, dependent_root, &[root])
            .unwrap(),
        vec![(*package).clone()]
    );

    // Already-retained success does not need a peer connection or new leaf.
    let (done, result) = tokio::sync::oneshot::channel();
    service.fetch_native_il_packages(peer, request.clone(), done);
    assert_eq!(result.await.unwrap(), Ok(()));
    assert!(service.pending_native_il.is_empty());

    // False EL crypto and local EL outage never authenticate a second message
    // or turn an incomplete response into a successful empty IL view.
    let other_transactions = types::ProgressiveTransactions::new(vec![
        ssz_types::ProgressiveVariableList::new(vec![0x43]).unwrap(),
    ])
    .unwrap();
    let other_material = types::NativeInclusionMaterial8288::from_parts(
        &other_transactions,
        Hash256::ZERO,
        &types::DependencyProof8288::new(vec![0x19]).unwrap(),
    )
    .unwrap();
    let other_message = types::InclusionList {
        transactions: other_transactions,
        ..package.signed_inclusion_list.message.clone()
    };
    let other_package = Arc::new(
        types::NativeInclusionPackage8288::new(
            types::SignedInclusionListPq022 {
                signature: keys[index as usize]
                    .sign(&other_message.signing_root(domain).0, 502)
                    .unwrap(),
                message: other_message,
            },
            other_material,
        )
        .unwrap(),
    );
    let other_root = other_package.signed_inclusion_list.message.tree_hash_root();
    for (id, verdict) in [
        (
            5,
            serde_json::json!({"id":1,"jsonrpc":"2.0","result":false}),
        ),
        (
            6,
            serde_json::json!({"id":1,"jsonrpc":"2.0","error":{"code":-32000,"message":"native EL unavailable"}}),
        ),
    ] {
        let (done, result) = tokio::sync::oneshot::channel();
        service.pending_native_il.insert(
            id,
            PendingNativeIL {
                peer,
                request: methods::NativeInclusionPackagesByRootRequest {
                    roots: vec![other_root].try_into().unwrap(),
                    ..request.clone()
                },
                remaining: HashSet::from([other_root]),
                in_flight: 0,
                eof: false,
                started: Instant::now(),
                completion: done,
            },
        );
        server.push_method_response("engine_verifyInclusionListPqV1", verdict);
        service.on_native_il_package_response(peer, id, Some(other_package.clone()));
        service.on_native_il_package_response(peer, id, None);
        let event = tokio::time::timeout(Duration::from_secs(10), beacon_processor_rx.recv())
            .await
            .unwrap()
            .unwrap();
        let Work::GossipNativeInclusionPackage(work) = event.work else {
            panic!("unexpected work")
        };
        work.await;
        loop {
            if let Some(NetworkMessage::NativeILColdValidated {
                id: actual,
                root,
                result,
            }) = service.network_recv.recv().await
            {
                assert_eq!(actual, id);
                assert!(result.is_err());
                service.native_il_cold_validated(actual, root, result);
                break;
            }
        }
        assert!(result.await.unwrap().is_err());
        assert!(!chain.inclusion_list_store.read().seen_two_valid_messages(
            slot,
            dependent_root,
            index
        ));
        assert!(
            chain
                .inclusion_list_store
                .read()
                .native_packages_by_root(slot, dependent_root, &[other_root])
                .unwrap()
                .is_empty()
        );
    }

    // Expiry and cancellation drop pending metadata and report explicit failure.
    let (done, result) = tokio::sync::oneshot::channel();
    service.pending_native_il.insert(
        3,
        PendingNativeIL {
            peer,
            request: request.clone(),
            remaining: HashSet::from([root]),
            in_flight: 1,
            eof: true,
            started: Instant::now() - REQUEST_TIMEOUT,
            completion: done,
        },
    );
    service.expire_native_il_requests();
    assert!(result.await.unwrap().is_err());
    service.native_il_cold_validated(3, root, Ok(()));
    assert!(service.pending_native_il.is_empty());
    let (done, result) = tokio::sync::oneshot::channel();
    drop(result);
    service.pending_native_il.insert(
        4,
        PendingNativeIL {
            peer,
            request: request.clone(),
            remaining: HashSet::from([root]),
            in_flight: 0,
            eof: false,
            started: Instant::now(),
            completion: done,
        },
    );
    service.expire_native_il_requests();
    assert!(service.pending_native_il.is_empty());

    // Serving uses the full retained material, not a signature-only response.
    service
        .network_beacon_processor
        .handle_native_il_packages_request(
            peer,
            InboundRequestId::new_unchecked(42, 43),
            request.clone(),
        );
    let served = service.network_recv.recv().await.unwrap();
    assert!(
        matches!(served, NetworkMessage::SendResponse { response: Response::NativeInclusionPackagesByRoot(Some(ref p)), .. } if **p == *package)
    );
    assert!(matches!(
        service.network_recv.recv().await.unwrap(),
        NetworkMessage::SendResponse {
            response: Response::NativeInclusionPackagesByRoot(None),
            ..
        }
    ));
    let absent = methods::NativeInclusionPackagesByRootRequest {
        roots: vec![Hash256::repeat_byte(0xaa)].try_into().unwrap(),
        ..request.clone()
    };
    service
        .network_beacon_processor
        .handle_native_il_packages_request(
            peer,
            InboundRequestId::new_unchecked(44, 45),
            absent.clone(),
        );
    assert!(matches!(
        service.network_recv.recv().await.unwrap(),
        NetworkMessage::SendErrorResponse {
            error: RpcErrorResponse::ResourceUnavailable,
            ..
        }
    ));

    // Saturation remains local and cannot fabricate a successful empty view.
    let mut results = Vec::new();
    for id in 0..MAX_PENDING {
        let (done, result) = tokio::sync::oneshot::channel();
        results.push(result);
        service.pending_native_il.insert(
            id as u32,
            PendingNativeIL {
                peer,
                request: absent.clone(),
                remaining: HashSet::from([absent.roots[0]]),
                in_flight: 0,
                eof: false,
                started: Instant::now(),
                completion: done,
            },
        );
    }
    let (done, result) = tokio::sync::oneshot::channel();
    service.fetch_native_il_packages(peer, absent, done);
    assert!(result.await.unwrap().unwrap_err().contains("capacity"));
    assert_eq!(service.pending_native_il.len(), MAX_PENDING);
    service.pending_native_il.clear();
    drop(results);
    drop(service);
    std::fs::remove_dir_all(directory).unwrap();
}
