#![cfg(all(feature = "spec-minimal", not(debug_assertions)))]

use beacon_chain::chain_config::PqProverConfig;
use beacon_chain::graffiti_calculator::GraffitiSettings;
use beacon_chain::test_utils::{BeaconChainHarness, DiskHarnessType};
use beacon_chain::{AvailabilityProcessingStatus, ChainConfig, ProduceBlockVerification};
use pq_prover::{InProcessBackend, ProverBackend};
use ssz::Encode;
use state_processing::state_advance::complete_state_advance;
use std::sync::Arc;
use store::database::interface::BeaconNodeBackend;
use store::{HotColdDB, KeyValueStore, StoreConfig};
use tree_hash::TreeHash;
use types::*;

mod current_activation_support;

type E = MinimalEthSpec;
type Harness = BeaconChainHarness<DiskHarnessType<E>>;
type Store = Arc<HotColdDB<E, BeaconNodeBackend, BeaconNodeBackend>>;

fn config(native: bool) -> ChainConfig {
    ChainConfig {
        verify_envelope_payload_hash_on_cl: native, // Only the mock EL uses synthetic hashes.
        pq_prover: Some(PqProverConfig::InProcess {
            threads: 0,
            allow_unbound_leaves: false,
        }),
        pq_aggregate_transport: PqAggregateTransport::AnnouncePull,
        ..ChainConfig::default()
    }
}

fn open_store(path: &std::path::Path, spec: Arc<ChainSpec>) -> Store {
    HotColdDB::open(
        &path.join("hot"),
        &path.join("cold"),
        &path.join("blobs"),
        |_, _, _| Ok(()),
        StoreConfig {
            prune_payloads: false,
            ..StoreConfig::default()
        },
        spec,
    )
    .unwrap()
}

// Disposable BLS keys intentionally model a double proposal. No XMSS duty leaf
// is reused, and the following proposal must use the normative reorg path.
async fn make_reorg_sibling(
    harness: &Harness,
    state: &BeaconState<E>,
    slot: Slot,
    proposer: usize,
) -> (SignedBeaconBlock<E>, SignedExecutionPayloadEnvelope<E>) {
    let randao = harness.sign_randao_reveal(state, proposer, slot);
    let (block, _, _, _, _, _) = Box::pin(harness.chain.produce_block_with_verification_gloas(
        randao,
        slot,
        GraffitiSettings::new(Some(Graffiti::from([0x91; 32])), None),
        ProduceBlockVerification::VerifyRandao,
        eth2::types::BuilderConfig::empty(),
    ))
    .await
    .unwrap();
    let root = block.canonical_root();
    let message = harness
        .chain
        .pending_payload_envelopes
        .read()
        .get_native_by_block_root(root)
        .unwrap();
    let domain = harness.spec.get_domain(
        state.current_epoch(),
        Domain::BeaconBuilder,
        &state.fork(),
        state.genesis_validators_root(),
    );
    let key = &harness.validator_keypairs[proposer].sk;
    let envelope = match message {
        ExecutionPayloadEnvelope::Gloas(message) => {
            SignedExecutionPayloadEnvelope::Gloas(SignedExecutionPayloadEnvelopeGloas {
                signature: key.sign(message.signing_root(domain)),
                message,
            })
        }
        ExecutionPayloadEnvelope::HezeCurrent(message) => {
            SignedExecutionPayloadEnvelope::HezeCurrent(SignedExecutionPayloadEnvelopeHezeCurrent {
                signature: key.sign(message.signing_root(domain)),
                message,
            })
        }
        _ => panic!("unexpected pre-registration sibling"),
    };
    let block = block
        .sign(
            &harness.validator_keypairs[proposer].sk,
            &state.fork(),
            state.genesis_validators_root(),
            &harness.spec,
        )
        .unwrap();
    (block, envelope)
}

/// Exercise actual current-profile node entry points across every activation, with
/// honest scheduled signing, real leanVM aggregates and durable native envelopes.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn current_heze_registration_and_pq_activation_with_real_sdk_and_restart() {
    run_current_activation(ConsensusProfile::Heze2f2bf712).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn integrated_heze_and_pq_activation_with_real_sdk_and_restart() {
    run_current_activation(ConsensusProfile::HezeFe2a31bd).await;
}

async fn run_current_activation(profile: ConsensusProfile) {
    let native_binary = std::env::var_os("CURRENT_NATIVE_EL_BINARY").map(std::path::PathBuf::from);
    let native_mode = native_binary.is_some();
    let mut spec = ForkName::Gloas.make_genesis_spec(E::default_spec());
    spec.consensus_profile = profile;
    spec.heze_fork_epoch = Some(Epoch::new(if profile.is_integrated_heze() { 2 } else { 1 }));
    spec.eip8483_fork_epoch = (!profile.is_integrated_heze()).then_some(Epoch::new(2));
    spec.pq_fork_epoch = Some(Epoch::new(4));
    spec.min_genesis_active_validator_count = 8;
    if native_mode {
        spec.deposit_chain_id = 1337;
        spec.deposit_network_id = 1337;
    }
    let spec = Arc::new(spec);
    let keys = tokio::task::spawn_blocking(|| {
        (0..9)
            .map(|index| {
                genesis::pq::PqGenesisKeys::from_seeds(&[index + 111; 32], &[index + 121; 32])
            })
            .collect::<Vec<_>>()
    })
    .await
    .unwrap();
    let backend = Arc::new(InProcessBackend::new_current(0, 2).unwrap());
    let keypairs = beacon_chain::test_utils::generate_deterministic_keypairs(8);
    let mut calldata = vec![];
    let mut registrations = ExecutionRequestsEip8483Current::<E>::default();
    for (index, key) in keys.iter().take(8).enumerate() {
        let bls = keypairs[index].pk.compress();
        let mut chain = [0; 32];
        chain[24..].copy_from_slice(&spec.deposit_chain_id.to_be_bytes());
        let message = xmss::registration::message(&chain, &bls.serialize(), &key.xmss.public_key());
        let pop = key.xmss.sign(&message, 0).unwrap();
        assert!(xmss::registration::verify_pop(
            &chain,
            &bls.serialize(),
            &key.xmss.public_key(),
            &pop
        ));
        let mut material = key.xmss.public_key().as_bytes().to_vec();
        material.extend_from_slice(key.vrf.root().as_slice());
        let mut call = bls.serialize().to_vec();
        call.extend_from_slice(&material);
        call.extend_from_slice(pop.as_bytes());
        calldata.push(hex::encode(call));
        registrations
            .validator_pq_registrations
            .push(ValidatorPqRegistrationRequest {
                source_address: Address::repeat_byte(51),
                validator_pubkey: bls,
                pq_data: material.as_slice().try_into().unwrap(),
            })
            .unwrap();
    }
    if native_mode {
        let bls = keypairs[0].pk.compress();
        let mut chain = [0; 32];
        chain[24..].copy_from_slice(&spec.deposit_chain_id.to_be_bytes());
        let key = &keys[8].xmss;
        let pop = key
            .sign(
                &xmss::registration::message(&chain, &bls.serialize(), &key.public_key()),
                0,
            )
            .unwrap();
        let mut call = bls.serialize().to_vec();
        call.extend_from_slice(key.public_key().as_bytes());
        call.extend_from_slice(pop.as_bytes());
        calldata.push(hex::encode(call));
    }
    let mut native = match native_binary {
        Some(binary) => {
            Some(current_activation_support::NativeExecution::start(binary, &spec, calldata).await)
        }
        None => None,
    };
    let owner = native
        .as_ref()
        .map(|node| node.owner)
        .unwrap_or(Address::repeat_byte(51));
    let header = match &native {
        Some(node) => Some(node.genesis_header().await),
        None => None,
    };
    let initial_genesis = if native_mode {
        let mut state = genesis::InteropGenesisBuilder::new()
            .set_execution_payload_header(header.clone().unwrap())
            .set_withdrawal_credentials_fn(Box::new(move |_, _, spec| {
                let mut credentials = [0; 32];
                credentials[0] = spec.compounding_withdrawal_prefix_byte;
                credentials[12..].copy_from_slice(owner.as_slice());
                Hash256::from(credentials)
            }))
            .build_genesis_state(
                &keypairs,
                beacon_chain::test_utils::HARNESS_GENESIS_TIME,
                Hash256::repeat_byte(0x42),
                &spec,
            )
            .unwrap();
        let mut credentials = [0; 32];
        credentials[0] = spec.builder_withdrawal_prefix_byte;
        credentials[12..].copy_from_slice(owner.as_slice());
        state
            .add_builder_from_deposit(
                keypairs[0].pk.compress(),
                types::consts::gloas::PAYLOAD_BUILDER_VERSION,
                Hash256::from(credentials),
                2_000_000_000,
                Slot::new(0),
                &spec,
            )
            .unwrap();
        Some(state)
    } else {
        None
    };
    let directory = tempfile::tempdir().unwrap();
    let store = open_store(directory.path(), spec.clone());
    let builder = Harness::builder(E::default())
        .spec(spec.clone())
        .keypairs(keypairs)
        .with_genesis_state_builder(|builder| {
            builder
                .set_opt_execution_payload_header(header)
                .set_withdrawal_credentials_fn(Box::new(move |_, _, spec| {
                    let mut credentials = [0; 32];
                    credentials[0] = spec.compounding_withdrawal_prefix_byte;
                    credentials[12..].copy_from_slice(owner.as_slice());
                    Hash256::from(credentials)
                }))
        })
        .fresh_disk_store(store.clone())
        .chain_config(config(native_mode));
    let builder = match initial_genesis {
        Some(state) => builder.override_store_mutator(Box::new(move |builder| {
            builder.genesis_state(state).expect("owned builder genesis")
        })),
        None => builder,
    };
    let harness = match &native {
        Some(node) => builder.execution_layer(Some(node.layer())).build(),
        None => builder
            .mock_execution_layer()
            .mock_execution_layer_all_payloads_valid()
            .build(),
    };
    if let Some(mock) = &harness.mock_execution_layer {
        mock.server
            .execution_block_generator()
            .set_generate_blobs(false);
    }
    let capture = std::env::var_os("CURRENT_ACTIVATION_CAPTURE_DIR").map(|directory| {
        let path = std::path::PathBuf::from(directory);
        if profile.is_integrated_heze() {
            path.join("integrated-heze")
        } else {
            path
        }
    });
    if let Some(path) = &capture {
        std::fs::create_dir_all(path).unwrap();
        assert!(
            std::fs::read_dir(path).unwrap().next().is_none(),
            "capture directory must be new"
        );
        std::fs::write(
            path.join("genesis.ssz"),
            harness.get_current_state().as_ssz_bytes(),
        )
        .unwrap();
    }
    let mut roots = vec![];
    let mut sibling_roots = vec![];
    let mut reorg_parent_execution = None;
    let mut included = 0;
    for number in 1..=E::slots_per_epoch() * 10 {
        let slot = Slot::new(number);
        harness.set_current_slot(slot);
        if native_mode {
            harness.chain.recompute_head_at_current_slot().await;
        }
        let mut state = harness.get_current_state();
        complete_state_advance(&mut state, None, slot, None, &spec).unwrap();
        state.build_caches(&spec).unwrap();
        let fork = state.fork_name_unchecked();
        let proposer = state.get_beacon_proposer_index(slot, &spec).unwrap();
        let requests = match fork {
            ForkName::Gloas => ExecutionRequests::Gloas(Default::default()),
            ForkName::HezeCurrent => ExecutionRequests::HezeCurrent(Default::default()),
            ForkName::Eip8483Current => ExecutionRequests::Eip8483Current(if number == 16 {
                registrations.clone()
            } else {
                Default::default()
            }),
            ForkName::PqCurrent => ExecutionRequests::PqCurrent(Default::default()),
            ForkName::Pq022 => ExecutionRequests::Pq022(Default::default()),
            _ => panic!("unexpected scheduled fork {fork}"),
        };
        if let Some(mock) = &harness.mock_execution_layer {
            mock.server
                .execution_block_generator()
                .set_next_execution_requests(requests);
        }
        let (block, envelope) = if fork == ForkName::PqCurrent {
            let contents = Box::pin(harness.chain.produce_block_pq(
                slot,
                keys[proposer].vrf.proof(slot).unwrap(),
                GraffitiSettings::Unspecified,
            ))
            .await
            .unwrap();
            included += contents.block.body().attestations_pq().unwrap().len();
            (contents.block, contents.envelope)
        } else {
            let randao = harness.sign_randao_reveal(&state, proposer, slot);
            let (block, _, _, _, _, _) =
                Box::pin(harness.chain.produce_block_with_verification_gloas(
                    randao,
                    slot,
                    GraffitiSettings::Unspecified,
                    ProduceBlockVerification::VerifyRandao,
                    eth2::types::BuilderConfig::empty(),
                ))
                .await
                .unwrap();
            let envelope = harness
                .chain
                .pending_payload_envelopes
                .read()
                .get_native_by_block_root(block.canonical_root())
                .unwrap();
            (block, envelope)
        };
        if native_mode && number == 16 {
            assert_eq!(
                block.parent_root(),
                roots[13],
                "the honest proposer must reorg the equivocating head at the registration boundary"
            );
            assert_ne!(block.parent_root(), roots[14]);
        }
        let sibling = if native_mode && number == 15 {
            Some(make_reorg_sibling(&harness, &state, slot, proposer).await)
        } else {
            None
        };
        let root = block.canonical_root();
        let signed = if fork == ForkName::PqCurrent {
            let domain = spec.get_domain(
                state.current_epoch(),
                Domain::BeaconProposer,
                &state.fork(),
                state.genesis_validators_root(),
            );
            let leaf = state_processing::pq::slot_leaf_index(
                slot,
                state_processing::pq::LEAF_OFFSET_BEACON_PROPOSER,
            )
            .unwrap();
            let signature = keys[proposer]
                .xmss
                .sign(&block.signing_root(domain).0, leaf.try_into().unwrap())
                .unwrap();
            SignedBeaconBlock::from_block(block, signature).unwrap()
        } else {
            block
                .sign(
                    &harness.validator_keypairs[proposer].sk,
                    &state.fork(),
                    state.genesis_validators_root(),
                    &spec,
                )
                .unwrap()
        };
        if let Some(path) = &capture {
            std::fs::write(
                path.join(format!("block-{number:03}.ssz")),
                signed.as_ssz_bytes(),
            )
            .unwrap();
        }
        harness
            .process_block(slot, root, (Arc::new(signed), None))
            .await
            .unwrap();
        let domain = spec.get_domain(
            state.current_epoch(),
            Domain::BeaconBuilder,
            &state.fork(),
            state.genesis_validators_root(),
        );
        let signed = match envelope {
            ExecutionPayloadEnvelope::Gloas(message) => {
                SignedExecutionPayloadEnvelope::Gloas(SignedExecutionPayloadEnvelopeGloas {
                    signature: harness.validator_keypairs[proposer]
                        .sk
                        .sign(message.signing_root(domain)),
                    message,
                })
            }
            ExecutionPayloadEnvelope::HezeCurrent(message) => {
                SignedExecutionPayloadEnvelope::HezeCurrent(
                    SignedExecutionPayloadEnvelopeHezeCurrent {
                        signature: harness.validator_keypairs[proposer]
                            .sk
                            .sign(message.signing_root(domain)),
                        message,
                    },
                )
            }
            ExecutionPayloadEnvelope::Eip8483Current(message) => {
                SignedExecutionPayloadEnvelope::Eip8483Current(
                    SignedExecutionPayloadEnvelopeEip8483Current {
                        signature: harness.validator_keypairs[proposer]
                            .sk
                            .sign(message.signing_root(domain)),
                        message,
                    },
                )
            }
            ExecutionPayloadEnvelope::PqCurrent(message) => {
                let leaf = state_processing::pq::slot_leaf_index(
                    slot,
                    state_processing::pq::LEAF_OFFSET_PAYLOAD_ENVELOPE,
                )
                .unwrap();
                SignedExecutionPayloadEnvelope::PqCurrent(SignedExecutionPayloadEnvelopePqCurrent {
                    signature: keys[proposer]
                        .xmss
                        .sign(&message.signing_root(domain).0, leaf.try_into().unwrap())
                        .unwrap(),
                    message,
                })
            }
            ExecutionPayloadEnvelope::Pq022(message) => {
                let leaf = state_processing::pq::slot_leaf_index(
                    slot,
                    state_processing::pq::LEAF_OFFSET_PAYLOAD_ENVELOPE,
                )
                .unwrap();
                SignedExecutionPayloadEnvelope::Pq022(SignedExecutionPayloadEnvelopePq022 {
                    signature: keys[proposer]
                        .xmss
                        .sign(&message.signing_root(domain).0, leaf.try_into().unwrap())
                        .unwrap(),
                    message,
                })
            }
            _ => panic!("unexpected native envelope"),
        };
        if let Some(path) = &capture {
            std::fs::write(
                path.join(format!("envelope-{number:03}.ssz")),
                signed.as_ssz_bytes(),
            )
            .unwrap();
        }
        if native_mode && number == 16 {
            let SignedExecutionPayloadEnvelope::Eip8483Current(mut wrong) = signed.clone() else {
                unreachable!();
            };
            wrong
                .message
                .execution_requests
                .validator_pq_registrations
                .get_mut(0)
                .unwrap()
                .source_address = Address::ZERO;
            wrong.signature = harness.validator_keypairs[proposer]
                .sk
                .sign(wrong.message.signing_root(domain));
            let rejected = harness
                .chain
                .verify_current_envelope_for_rpc(Arc::new(
                    SignedExecutionPayloadEnvelope::Eip8483Current(wrong),
                ))
                .await;
            assert!(
                matches!(rejected, Err(beacon_chain::payload_envelope_verification::EnvelopeError::EnvelopeProcessingError(state_processing::envelope_processing::EnvelopeProcessingError::ExecutionRequestsRootMismatch { .. }))),
                "a re-signed envelope cannot change its bid's committed registration root"
            );
            assert_eq!(
                signed.payload().parent_hash,
                reorg_parent_execution.unwrap()
            );
        }
        if number == 14 {
            reorg_parent_execution = Some(signed.payload().block_hash);
        }
        if fork == ForkName::Gloas {
            let SignedExecutionPayloadEnvelope::Gloas(envelope) = signed.clone() else {
                unreachable!()
            };
            let verified = harness
                .chain
                .verify_envelope_for_gossip(
                    Arc::new(envelope),
                    beacon_chain::payload_envelope_verification::EnvelopeSource::Rpc,
                )
                .await
                .unwrap();
            harness
                .chain
                .process_execution_payload_envelope(
                    root,
                    verified,
                    beacon_chain::NotifyExecutionLayer::Yes,
                    BlockImportSource::Lookup,
                    || Ok(()),
                )
                .await
                .unwrap();
        } else {
            let verified = harness
                .chain
                .verify_current_envelope_for_rpc(Arc::new(signed.clone()))
                .await
                .unwrap();
            assert!(
                matches!(harness.chain.process_verified_current_envelope(verified).await.unwrap(), AvailabilityProcessingStatus::Imported(_, imported) if imported == root)
            );
        }
        if let Some(node) = &native {
            if number == 2 {
                node.check_registration_receipts().await;
            }
            if number == 16 {
                let ExecutionRequestsRef::Eip8483Current(requests) = signed.execution_requests()
                else {
                    panic!("native EIP-8483 requests");
                };
                assert_eq!(requests.validator_pq_registrations.len(), 8);
                assert_eq!(requests.builder_pq_registrations.len(), 1);
                assert_eq!(requests.builder_pq_registrations[0].source_address, owner);
                for request in &requests.validator_pq_registrations {
                    assert_eq!(request.source_address, owner);
                }
            }
        }
        harness.chain.recompute_head_at_current_slot().await;
        assert_eq!(harness.chain.head_beacon_block_root(), root);
        assert_eq!(
            harness
                .chain
                .get_rpc_payload_envelope(&root)
                .unwrap()
                .unwrap(),
            signed
        );
        if let Some((sibling, envelope)) = sibling {
            let sibling_root = sibling.canonical_root();
            assert_ne!(sibling_root, root);
            if let Some(path) = &capture {
                std::fs::write(path.join("reorg-sibling-015.ssz"), sibling.as_ssz_bytes()).unwrap();
            }
            harness
                .process_block(slot, sibling_root, (Arc::new(sibling), None))
                .await
                .unwrap();
            if let Some(path) = &capture {
                std::fs::write(
                    path.join("envelope-sibling-015.ssz"),
                    envelope.as_ssz_bytes(),
                )
                .unwrap();
            }
            if let SignedExecutionPayloadEnvelope::Gloas(envelope) = envelope {
                let verified = harness
                    .chain
                    .verify_envelope_for_gossip(
                        Arc::new(envelope),
                        beacon_chain::payload_envelope_verification::EnvelopeSource::Rpc,
                    )
                    .await
                    .unwrap();
                harness
                    .chain
                    .process_execution_payload_envelope(
                        root,
                        verified,
                        beacon_chain::NotifyExecutionLayer::Yes,
                        BlockImportSource::Lookup,
                        || Ok(()),
                    )
                    .await
                    .unwrap();
            } else {
                let verified = harness
                    .chain
                    .verify_current_envelope_for_rpc(Arc::new(envelope))
                    .await
                    .unwrap();
                assert!(
                    matches!(harness.chain.process_verified_current_envelope(verified).await.unwrap(), AvailabilityProcessingStatus::Imported(_, imported) if imported == sibling_root)
                );
            }
            harness.chain.recompute_head_at_current_slot().await;
            sibling_roots.push(sibling_root);
        }
        roots.push(root);
        let state = harness.get_current_state();
        if number == 17 {
            assert_eq!(state.validator_pq_registrations().unwrap().len(), 8);
            if native_mode {
                assert_eq!(state.builder_pq_registrations().unwrap().len(), 1);
            }
        }
        if fork == ForkName::PqCurrent {
            for (index, key) in keys.iter().take(8).enumerate() {
                assert_eq!(
                    state.get_validator(index).unwrap().pubkey,
                    key.xmss.public_key()
                );
            }
            if native_mode {
                assert_eq!(
                    state.builders().unwrap().get(0).unwrap().pubkey,
                    keys[8].xmss.public_key()
                );
            }
            // Exercise gossip -> native indexed context -> op pool -> real SDK block aggregation.
            let Attestation::Pq(mut attestation) = harness
                .chain
                .produce_unaggregated_attestation(slot, 0)
                .unwrap()
            else {
                panic!("PQ attestation")
            };
            let committee = state
                .get_beacon_committee(slot, 0)
                .unwrap()
                .committee
                .to_vec();
            for index in 0..committee.len() {
                attestation.aggregation_bits.set(index, true).unwrap();
            }
            let indices = committee
                .iter()
                .map(|index| *index as u64)
                .collect::<Vec<_>>();
            let statement = state_processing::pq::attestation_statement(
                &state,
                &attestation.data,
                &indices,
                &spec,
            )
            .unwrap();
            let leaf = state_processing::pq::attestation_leaf_index(state.current_epoch()).unwrap();
            let signatures = committee
                .iter()
                .map(|index| {
                    keys[*index]
                        .xmss
                        .sign(&statement.message, leaf.try_into().unwrap())
                        .unwrap()
                })
                .collect();
            let proving_backend = Arc::clone(&backend);
            let proof = tokio::task::spawn_blocking(move || {
                proving_backend.prove(&[statement], &[signatures])
            })
            .await
            .unwrap()
            .unwrap();
            let aggregator = state_processing::pq::aggregation_committees_at_slot(&state, slot)
                .unwrap()[0][0] as usize;
            let message = AggregateAndProofPq {
                aggregator_index: aggregator as u64,
                aggregate: attestation,
                proof: proof.into_bytes().try_into().unwrap(),
            };
            let domain = spec.get_domain(
                state.current_epoch(),
                Domain::AggregateAndProof,
                &state.fork(),
                state.genesis_validators_root(),
            );
            let root = AggregateHeader::<E>::from_aggregate_and_proof(&message)
                .tree_hash_root()
                .signing_root(domain);
            let leaf = state_processing::pq::slot_leaf_index(
                slot,
                state_processing::pq::LEAF_OFFSET_AGGREGATE_AND_PROOF,
            )
            .unwrap();
            let aggregate = SignedAggregateAndProof::Pq(SignedAggregateAndProofPq {
                signature: keys[aggregator]
                    .xmss
                    .sign(&root.0, leaf.try_into().unwrap())
                    .unwrap(),
                message,
            });
            let verified = harness
                .chain
                .verify_aggregated_attestation_for_gossip(&aggregate)
                .unwrap();
            harness
                .chain
                .apply_attestation_to_fork_choice(&verified)
                .unwrap();
            harness.chain.add_to_block_inclusion_pool(verified).unwrap();
        }
        if native_mode && number != 15 {
            // Deliver the actual PTC wire votes before the next fork-choice tick.
            // Slot 15 intentionally withholds votes for the equivocating proposer.
            let data = harness
                .chain
                .produce_payload_attestation_data(slot)
                .unwrap();
            assert_eq!(data.beacon_block_root, root);
            assert!(data.payload_present);
            assert!(data.blob_data_available);
            let ptc = state.get_ptc(slot, &spec).unwrap();
            let indices = ptc
                .0
                .iter()
                .copied()
                .collect::<std::collections::BTreeSet<_>>();
            for index in indices {
                if fork.pq_enabled() {
                    let domain = spec.get_domain(
                        state.current_epoch(),
                        Domain::PTCAttester,
                        &state.fork(),
                        state.genesis_validators_root(),
                    );
                    let leaf = state_processing::pq::slot_leaf_index(
                        slot,
                        state_processing::pq::LEAF_OFFSET_PTC_ATTESTER,
                    )
                    .unwrap();
                    let message = PayloadAttestationMessagePq {
                        validator_index: index as u64,
                        data: data.clone(),
                        signature: keys[index]
                            .xmss
                            .sign(&data.signing_root(domain).0, leaf.try_into().unwrap())
                            .unwrap(),
                    };
                    let (indexed, ptc) = harness
                        .chain
                        .verify_pq_payload_attestation(&message)
                        .unwrap();
                    harness
                        .chain
                        .apply_payload_attestation_to_fork_choice(&indexed, &ptc)
                        .unwrap();
                } else {
                    let message = harness.make_payload_attestation_message(
                        index,
                        data.clone(),
                        &state.fork(),
                    );
                    harness.import_payload_attestation_message(message).unwrap();
                }
            }
            if !fork.pq_enabled() {
                let attestations = harness.make_attestations(
                    &(0..8).collect::<Vec<_>>(),
                    &state,
                    harness.chain.head_beacon_block().state_root(),
                    root.into(),
                    slot,
                );
                harness.process_attestations(attestations, &state);
            }
        }
        if let Some(path) = &capture {
            std::fs::write(
                path.join(format!("post-{number:03}.ssz")),
                state.as_ssz_bytes(),
            )
            .unwrap();
        }
    }
    assert!(included > 0, "real SDK attestations must be included");
    assert!(harness.get_current_state().finalized_checkpoint().epoch >= Epoch::new(6));
    let final_root = harness.chain.head_beacon_block_root();
    let final_state = harness.get_current_state().as_ssz_bytes();
    harness.chain.persist_fork_choice().unwrap();
    harness.chain.persist_op_pool().unwrap();
    store.hot_db.sync().unwrap();
    let weak = Arc::downgrade(&store);
    let clock = harness.chain.slot_clock.clone();
    drop(harness);
    drop(store);
    tokio::time::timeout(std::time::Duration::from_secs(10), async {
        while weak.upgrade().is_some() {
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
    })
    .await
    .expect("old node must release the database before reopen");
    let reopened = open_store(directory.path(), spec.clone());
    let execution_head = match &native {
        Some(node) => Some(
            node.rpc("eth_getBlockByNumber", serde_json::json!(["latest", false]))
                .await["hash"]
                .clone(),
        ),
        None => None,
    };
    if let Some(node) = &mut native {
        node.restart().await;
    }
    let builder = Harness::builder(E::default())
        .spec(spec)
        .deterministic_keypairs(8)
        .resumed_disk_store(reopened)
        .testing_slot_clock(clock)
        .chain_config(config(native_mode));
    let resumed = match &native {
        Some(node) => builder.execution_layer(Some(node.layer())).build(),
        None => builder
            .mock_execution_layer()
            .mock_execution_layer_all_payloads_valid()
            .build(),
    };
    if let Some(node) = &native {
        assert_eq!(
            Some(
                node.rpc("eth_getBlockByNumber", serde_json::json!(["latest", false]))
                    .await["hash"]
                    .clone()
            ),
            execution_head
        );
    }
    if let (Some(node), Some(path)) = (&native, &capture) {
        node.capture(path);
    }
    assert_eq!(resumed.chain.head_beacon_block_root(), final_root);
    assert_eq!(resumed.get_current_state().as_ssz_bytes(), final_state);
    for root in roots.iter().skip(7).chain(sibling_roots.iter()) {
        let orphan = native_mode && (*root == roots[14] || sibling_roots.contains(root));
        let envelope = resumed.chain.get_rpc_payload_envelope(root).unwrap();
        if orphan {
            // Once finalized, both equivocations are pruned with their native
            // sidecars. Canonical envelope history must remain reconstructible.
            assert!(envelope.is_none(), "finalized orphan retained: {root:?}");
            assert!(
                resumed
                    .chain
                    .store
                    .get_current_payload_envelope_auth(root)
                    .unwrap()
                    .is_none()
            );
        } else {
            assert!(envelope.is_some(), "canonical envelope lost: {root:?}");
        }
    }
    if let Some(path) = &capture {
        let source = std::process::Command::new("git")
            .args(["rev-parse", "HEAD"])
            .output()
            .unwrap();
        let state = resumed.get_current_state();
        let manifest = serde_json::json!({
            "result": "passed",
            "source": String::from_utf8(source.stdout).unwrap().trim(),
            "source_tracked_dirty": !std::process::Command::new("git").args(["diff", "--quiet", "HEAD"]).status().unwrap().success(),
            "canonical_reorgs": sibling_roots.len(),
            "registered_validators": 8, "registered_builders": if native_mode { 1 } else { 0 },
            "consensus_source": profile.reference_revision().unwrap(),
            "leanvm_source": pq_prover::LEANVM_REV,
            "profile": profile, "execution_layer": if native_mode { "native eth2030" } else { "mock" },
            "execution_source": native.as_ref().map(|node| node.source.as_str()),
            "blocks": roots.len(), "included_pq_attestations": included,
            "finalized_epoch": state.finalized_checkpoint().epoch.as_u64(),
            "head": format!("{:#x}", resumed.chain.head_beacon_block_root()),
            "scope": if native_mode { "native CL/EL PoP activation/SDK/PTC/finality/request-root rejection/canonical reorg/both disk restarts" } else { "native CL activation/SDK/finality/disk restart; not native CL/EL pairing" },
        });
        std::fs::write(
            path.join("manifest.json"),
            serde_json::to_vec_pretty(&manifest).unwrap(),
        )
        .unwrap();
    }
}
