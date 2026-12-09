//! Disposable genuine SDK0.22 empty-branch chain for storage/API regressions.
//! No reference proof or synthetic checkpoint is accepted by the importer.
use beacon_chain::{
    ChainConfig, chain_config::PqProverConfig, custody_context::NodeCustodyType,
    test_utils::HARNESS_GENESIS_TIME,
};
use fixed_bytes::FixedBytesExtended;
use http_api::test_utils::InteractiveTester;
use pq_prover::{ProverBackend, Sdk022Backend};
use state_processing::{
    AllCaches, BlockSignatureStrategy, ConsensusContext, VerifyBlockRoot, per_block_processing, pq,
    state_advance::complete_state_advance,
};
use std::sync::Arc;
use tree_hash::TreeHash;
use types::*;
type E = Spec;

pub struct NativeFinalityFixture {
    pub tester: InteractiveTester<E>,
    keys: Arc<Vec<xmss::v022::XmssSecretKey>>,
    vrf: Arc<genesis::pq::VrfTree>,
    prover: Arc<Sdk022Backend>,
    leaves: Vec<u32>,
}

impl NativeFinalityFixture {
    pub async fn new(mut spec: ChainSpec, count: usize) -> Self {
        spec.min_genesis_active_validator_count = count as u64;
        spec.min_genesis_time = 0;
        let setup_spec = spec.clone();
        let (keys, vrf, state, prover) = tokio::task::spawn_blocking(move || {
            let spec = setup_spec;
            let keys = Arc::new(
                (0..count)
                    .map(|i| {
                        xmss::v022::XmssSecretKey::from_pruned_seed(&[i as u8 + 0x30; 32], 1..=512)
                            .unwrap()
                    })
                    .collect::<Vec<_>>(),
            );
            let vrf = Arc::new(genesis::pq::VrfTree::from_seed(&[0xe3; 32]));
            let validators = keys
                .iter()
                .map(|key| state_processing::genesis::PqGenesisValidator {
                    pubkey: key.public_key(),
                    vrf_root: vrf.root(),
                    withdrawal_credentials: Hash256::repeat_byte(2),
                    balance: 32_000_000_000,
                })
                .collect();
            let header = execution_layer::test_utils::generate_genesis_header::<E>(&spec).unwrap();
            let state = state_processing::genesis::initialize_pq_genesis(
                header.block_hash().0,
                HARNESS_GENESIS_TIME,
                validators,
                Some(header),
                &spec,
            )
            .unwrap();
            (
                keys,
                vrf,
                state,
                Arc::new(Sdk022Backend::new(2, 2).unwrap()),
            )
        })
        .await
        .unwrap();
        let mut tester = InteractiveTester::<E>::new_with_initializer_and_mutator(
            Some(spec.clone()),
            count,
            Some(Box::new(move |builder| {
                builder
                    .deterministic_keypairs(count)
                    .chain_config(ChainConfig {
                        epochs_per_migration: 1024,
                        pq_prover: Some(PqProverConfig::InProcess {
                            threads: 2,
                            allow_unbound_leaves: false,
                        }),
                        ..Default::default()
                    })
                    .genesis_state_ephemeral_store(state)
                    .mock_execution_layer()
            })),
            None,
            Default::default(),
            false,
            NodeCustodyType::Fullnode,
        )
        .await;
        tester.client = tester.client.with_consensus_profile(spec.consensus_profile);
        Self {
            tester,
            keys,
            vrf,
            prover,
            leaves: vec![1; count],
        }
    }

    pub async fn extend(&mut self, slots: u64) {
        for number in 1..=slots {
            let slot = Slot::new(number);
            self.tester.harness.set_current_slot(slot);
            let state = self.tester.harness.get_current_state();
            let spec = self.tester.harness.chain.spec.clone();
            let keys = self.keys.clone();
            let vrf = self.vrf.clone();
            let prover = self.prover.clone();
            let mut leaves = self.leaves.clone();
            let (signed, next_leaves) = tokio::task::spawn_blocking(move || {
                let mut state = state;
                complete_state_advance(&mut state, None, slot, None, &spec).unwrap();
                state.build_all_caches(&spec).unwrap();
                let parent = *state.get_block_root(slot - 1).unwrap();
                let proposer = state.get_beacon_proposer_index(slot, &spec).unwrap();
                let mut message = BeaconBlockPq022::<E>::empty(&spec);
                message.slot = slot;
                message.parent_root = parent;
                message.proposer_index = proposer as u64;
                message.body.randao_reveal = vrf.proof(slot).unwrap();
                message.body.signed_execution_payload_bid = SignedExecutionPayloadBidPq022 {
                    message: ExecutionPayloadBidGloas {
                        parent_block_hash: *state.latest_block_hash().unwrap(),
                        parent_block_root: parent,
                        // Unavailable execution candidate on the EMPTY branch.
                        block_hash: ExecutionBlockHash::from_root(Hash256::from_low_u64_be(
                            number + 1,
                        )),
                        prev_randao: *state.get_randao_mix(state.current_epoch()).unwrap(),
                        slot,
                        builder_index: types::consts::gloas::BUILDER_INDEX_SELF_BUILD,
                        gas_limit: execution_layer::test_utils::DEFAULT_GAS_LIMIT,
                        execution_requests_root: ExecutionRequestsPq022::<E>::default()
                            .tree_hash_root(),
                        ..Default::default()
                    },
                    signature: XmssSignatureV022::empty(),
                };
                if number >= pq::MIN_ATTESTATION_INCLUSION_DELAY_PQ {
                    let vote = slot - pq::MIN_ATTESTATION_INCLUSION_DELAY_PQ;
                    let epoch = vote.epoch(E::slots_per_epoch());
                    let source = if epoch == state.current_epoch() {
                        state.current_justified_checkpoint()
                    } else {
                        state.previous_justified_checkpoint()
                    };
                    let data = AttestationData {
                        slot: vote,
                        index: 0,
                        beacon_block_root: *state.get_block_root(vote).unwrap(),
                        source,
                        target: Checkpoint {
                            epoch,
                            root: *state.get_block_root_at_epoch(epoch).unwrap(),
                        },
                    };
                    let mut attestation = AttestationPq022::<E> {
                        data,
                        aggregation_bits: types::PqAggregationBits::default(),
                        committee_bits: Default::default(),
                    };
                    let committees = state.get_beacon_committees_at_slot(vote).unwrap();
                    let total = committees.iter().map(|c| c.committee.len()).sum();
                    attestation.aggregation_bits =
                        types::PqAggregationBits::with_capacity(total).unwrap();
                    let mut offset = 0;
                    for committee in committees {
                        attestation
                            .committee_bits
                            .set(committee.index as usize, true)
                            .unwrap();
                        for _ in committee.committee {
                            attestation.aggregation_bits.set(offset, true).unwrap();
                            offset += 1;
                        }
                    }
                    let statements =
                        pq::attestation_statements_pq022(&state, &attestation, &spec).unwrap();
                    let signatures = statements
                        .iter()
                        .map(|statement| {
                            statement
                                .pubkeys
                                .iter()
                                .map(|pubkey| {
                                    let index = keys
                                        .iter()
                                        .position(|key| key.public_key() == *pubkey)
                                        .unwrap();
                                    let leaf = leaves[index];
                                    leaves[index] += 1;
                                    keys[index].sign(&statement.message, leaf).unwrap()
                                })
                                .collect::<Vec<_>>()
                        })
                        .collect::<Vec<_>>();
                    let proof = prover.prove_v022(&statements, &signatures).unwrap();
                    assert!(prover.verify(&statements, &proof).unwrap());
                    message.body.attestations.push(attestation).unwrap();
                    message.body.proof = AttestationProof::<E>::new(proof.into_bytes()).unwrap();
                }
                // Standard unsigned block construction computes the state root
                // before the final signature. The actual importer below performs
                // full signature/proof checking with the production SDK backend.
                let unsigned = SignedBeaconBlock::from_block(
                    BeaconBlock::Pq022(message),
                    XmssSignatureV022::empty(),
                )
                .unwrap();
                per_block_processing(
                    &mut state,
                    &unsigned,
                    BlockSignatureStrategy::VerifyRandao,
                    VerifyBlockRoot::True,
                    &mut ConsensusContext::new(slot),
                    &spec,
                )
                .unwrap();
                let (mut block, _) = unsigned.deconstruct();
                *block.state_root_mut() = state.canonical_root().unwrap();
                let domain = spec.get_domain(
                    state.current_epoch(),
                    Domain::BeaconProposer,
                    &state.fork(),
                    state.genesis_validators_root(),
                );
                let leaf = leaves[proposer];
                leaves[proposer] += 1;
                let signature = keys[proposer]
                    .sign(&block.signing_root(domain).0, leaf)
                    .unwrap();
                (
                    SignedBeaconBlock::from_block(block, signature).unwrap(),
                    leaves,
                )
            })
            .await
            .unwrap();
            self.leaves = next_leaves;
            let root = signed.canonical_root();
            self.tester
                .harness
                .process_block(slot, root, (Arc::new(signed), None))
                .await
                .unwrap();
            assert_eq!(self.tester.harness.chain.head_beacon_block_root(), root);
        }
    }
}
