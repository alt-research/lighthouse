use super::{
    Error, IndexedAggregatedAttestation, IndexedUnaggregatedAttestation,
    VerifiedAggregatedAttestation, VerifiedUnaggregatedAttestation, verify_committee_index,
};
use crate::{
    BeaconChain, BeaconChainError, BeaconChainTypes, metrics,
    observed_aggregates::{ObserveOutcome, ObservedAttestationKey},
};
use pq_prover::Proof;
use state_processing::{per_block_processing::errors::AttestationInvalid, pq};
use tree_hash::TreeHash;
use types::{
    AttestationPq, AttestationRef, BeaconState, Domain, Epoch, EthSpec, ForkName, Hash256,
    IndexedAttestation, IndexedAttestationPq, IndexedAttestationPqCurrent, SignedAggregateAndProof,
    SignedAggregateAndProofPq, SignedAggregateHeader, SignedRoot, SingleAttestation,
    SingleAttestationPq, Slot, SubnetId, XmssSignature,
};

impl<'a, T: BeaconChainTypes> VerifiedUnaggregatedAttestation<'a, T> {
    pub(super) fn verify_pq(
        single_attestation: &'a SingleAttestation,
        attestation: &SingleAttestationPq,
        subnet_id: Option<SubnetId>,
        chain: &BeaconChain<T>,
    ) -> Result<Self, Error> {
        if !chain
            .spec
            .fork_name_at_slot::<T::EthSpec>(attestation.data.slot)
            .pq_enabled()
        {
            return Err(Error::InvalidSignature);
        }
        IndexedUnaggregatedAttestation::verify_early_checks(single_attestation, chain)?;
        let index =
            IndexedUnaggregatedAttestation::verify_middle_checks(single_attestation, chain)?;
        let head = chain.head_snapshot();
        let state = &head.beacon_state;
        let validator = state
            .validators()
            .get(index as usize)
            .ok_or(Error::ValidatorIndexTooHigh(index as usize))?;
        let domain = chain.spec.get_domain(
            attestation.data.target.epoch,
            Domain::BeaconAttester,
            &state.fork(),
            state.genesis_validators_root(),
        );
        let leaf = pq::verification_leaf_index(state, || {
            pq::attestation_leaf_index(attestation.data.target.epoch)
        })
        .map_err(BeaconChainError::from)?;
        {
            let _timer = metrics::start_timer(&metrics::PQ_XMSS_VERIFY_SECONDS);
            if !pq::verify_state_signature(
                state,
                &validator.pubkey,
                leaf,
                attestation.data.signing_root(domain),
                &attestation.signature,
            ) {
                return Err(Error::InvalidSignature);
            }
        }
        let (aggregate, subnet_id) =
            Self::verify_late_checks(single_attestation, index, subnet_id, chain)?;
        if let AttestationRef::Pq(aggregate) = aggregate.to_ref() {
            chain.insert_pq_signature(attestation, &aggregate.aggregation_bits);
        }
        Ok(Self {
            attestation: aggregate,
            single_attestation,
            // Fork choice consumes the authenticated indices only.
            indexed_attestation: indexed_for_state(
                state,
                vec![index],
                attestation.data.clone(),
                Default::default(),
            )?,
            subnet_id,
        })
    }
}

impl<'a, T: BeaconChainTypes> VerifiedAggregatedAttestation<'a, T> {
    pub(super) fn verify_pq(
        signed_aggregate: &'a SignedAggregateAndProof<T::EthSpec>,
        aggregate: &SignedAggregateAndProofPq<T::EthSpec>,
        chain: &BeaconChain<T>,
    ) -> Result<Self, Error> {
        let attestation = &aggregate.message.aggregate;
        let data = &attestation.data;
        if !chain
            .spec
            .fork_name_at_slot::<T::EthSpec>(data.slot)
            .pq_enabled()
        {
            return Err(Error::InvalidSignature);
        }
        verify_committee_index(AttestationRef::Pq(attestation), ForkName::Pq)?;
        let key = IndexedAggregatedAttestation::verify_early_checks(signed_aggregate, chain)?;
        let aggregator_index = aggregate.message.aggregator_index;
        let state = pq_aggregate_state(chain, data.target.epoch)?;
        // [Modified in EIP-8529] The aggregator signs the `AggregateHeader`, which commits to the
        // chunks of the proof. Computing the header from the proof also checks that the proof is
        // the one the signed `proof_chunks_root` commits to.
        let header_root = chain
            .config
            .pq_aggregate_transport
            .aggregate_root(&aggregate.message);
        let indices = verify_pq_aggregator(
            chain,
            &state,
            attestation,
            aggregator_index,
            header_root,
            &aggregate.signature,
        )?;
        let statement = pq::attestation_statement(&state, data, &indices, &chain.spec)
            .map_err(BeaconChainError::from)?;
        let backend = &chain
            .pq_provers
            .as_ref()
            .ok_or(BeaconChainError::MissingPqProver)?
            .aggregate;
        {
            let _timer = metrics::start_timer(&metrics::PQ_AGGREGATE_VERIFY_SECONDS);
            if !backend
                .verify(
                    std::slice::from_ref(&statement),
                    &Proof::from_bytes(aggregate.message.proof.to_vec()),
                )
                .map_err(BeaconChainError::PqProverError)?
            {
                return Err(Error::InvalidSignature);
            }
        }
        // Register the aggregator before touching the aggregate cache. In
        // particular a concurrent duplicate must not add an otherwise unseen
        // aggregate to the cache and prevent another validator publishing it.
        if chain
            .observed_aggregators
            .write()
            .observe_validator(data.target.epoch, aggregator_index as usize)
            .map_err(BeaconChainError::from)?
        {
            return Err(Error::AggregatorAlreadyKnown(aggregator_index));
        }
        if let ObserveOutcome::Subset = chain
            .observed_attestations
            .write()
            .observe_item(AttestationRef::Pq(attestation), Some(key))
            .map_err(BeaconChainError::from)?
        {
            return Err(Error::AttestationSupersetKnown(key));
        }
        let mut indices = indices;
        indices.sort_unstable();
        Ok(Self {
            pq_statement: Some(statement),
            signed_aggregate,
            indexed_attestation: indexed_for_state(
                &state,
                indices,
                data.clone(),
                aggregate.message.proof.clone(),
            )?,
        })
    }
}

/// Returns the state that the aggregates of `target_epoch` are validated against: the state of
/// the head block, advanced to the start of `target_epoch` if that epoch is beyond its lookahead.
/// Its committee caches are built.
fn pq_aggregate_state<T: BeaconChainTypes>(
    chain: &BeaconChain<T>,
    target_epoch: Epoch,
) -> Result<BeaconState<T::EthSpec>, Error> {
    let mut state = chain.head_beacon_state_cloned();
    if target_epoch
        > state
            .current_epoch()
            .saturating_add(chain.spec.min_seed_lookahead.as_u64())
    {
        state = chain.state_at_slot(
            target_epoch.start_slot(T::EthSpec::slots_per_epoch()),
            crate::StateSkipConfig::WithoutStateRoots,
        )?;
    }
    state
        .build_all_committee_caches(&chain.spec)
        .map_err(BeaconChainError::from)?;
    Ok(state)
}

/// The checks of an aggregate that need its committee, and that its header is enough for: the
/// committee index is in range, the number of aggregation bits matches the committee size, the
/// validator is one of the committee's aggregators, and its signature is valid, with the
/// `AggregateHeader` whose root is `header_root` as the signed message (EIP-8529).
///
/// `attestation` must have exactly one committee bit set, and `state` must be the one from
/// `pq_aggregate_state`. Returns the attesters, in committee order.
fn verify_pq_aggregator<T: BeaconChainTypes>(
    chain: &BeaconChain<T>,
    state: &BeaconState<T::EthSpec>,
    attestation: &AttestationPq<T::EthSpec>,
    aggregator_index: u64,
    header_root: Hash256,
    signature: &XmssSignature,
) -> Result<Vec<u64>, Error> {
    let data = &attestation.data;
    let index = attestation
        .committee_index()
        .ok_or(Error::NotExactlyOneCommitteeBitSet(0))?;
    let committee = state.get_beacon_committee(data.slot, index).map_err(|_| {
        Error::NoCommitteeForSlotAndIndex {
            slot: data.slot,
            index,
        }
    })?;
    // Use the committee this verifier actually consulted, before length/crypto checks
    // can reject it. Its exact state root is not exposed by the cloned/skipped state.
    pq_measurement::gossip::committee_members(committee.committee.len());
    if committee.committee.len() != attestation.aggregation_bits.len() {
        return Err(Error::Invalid(
            state_processing::per_block_processing::errors::BlockOperationError::Invalid(
                AttestationInvalid::BadAggregationBitfieldLength {
                    committee_len: committee.committee.len(),
                    bitfield_len: attestation.aggregation_bits.len(),
                },
            ),
        ));
    }
    if !pq::is_aggregator(state, data.slot, index, aggregator_index)
        .map_err(BeaconChainError::from)?
    {
        return Err(Error::AggregatorNotInCommittee { aggregator_index });
    }
    let validator = state
        .validators()
        .get(aggregator_index as usize)
        .ok_or(Error::AggregatorPubkeyUnknown(aggregator_index))?;
    let domain = chain.spec.get_domain(
        data.target.epoch,
        Domain::AggregateAndProof,
        &state.fork(),
        state.genesis_validators_root(),
    );
    let leaf = pq::verification_leaf_index(state, || {
        pq::slot_leaf_index(data.slot, pq::LEAF_OFFSET_AGGREGATE_AND_PROOF)
    })
    .map_err(BeaconChainError::from)?;
    {
        let _timer = metrics::start_timer(&metrics::PQ_XMSS_VERIFY_SECONDS);
        if !pq::verify_state_signature(
            state,
            &validator.pubkey,
            leaf,
            header_root.signing_root(domain),
            signature,
        ) {
            return Err(Error::InvalidSignature);
        }
    }
    Ok(committee
        .committee
        .iter()
        .zip(attestation.aggregation_bits.iter())
        .filter_map(|(index, bit)| bit.then_some(*index as u64))
        .collect())
}

impl<T: BeaconChainTypes> BeaconChain<T> {
    /// Whether `aggregator_index` is in the aggregation committee of one of the committees of
    /// `slot`, which is what a node checks of an aggregate before it holds its header
    /// (EIP-8529).
    ///
    /// Returns `None` if the state of the head block doesn't tell: `slot` is beyond its
    /// lookahead, or before its previous epoch.
    pub fn is_pq_aggregator_at_slot(&self, slot: Slot, aggregator_index: u64) -> Option<bool> {
        let head = self.head_snapshot();
        pq::is_aggregator_at_slot(&head.beacon_state, slot, aggregator_index).ok()
    }

    /// Whether a valid aggregate with the attestation data and committee of `attestation` is known
    /// whose attesters include all attesters of `attestation`.
    ///
    /// The gossip validation ignores an aggregate with such an attestation, so a node may stop
    /// requesting the chunks of its proof (EIP-8529).
    pub fn is_pq_aggregate_superset_known(&self, attestation: &AttestationPq<T::EthSpec>) -> bool {
        let Some(committee_index) = attestation.committee_index() else {
            return false;
        };
        let key = ObservedAttestationKey {
            committee_index,
            attestation_data: attestation.data.clone(),
        }
        .tree_hash_root();
        // Errors for the slots that are no longer or not yet observed, of which nothing is known.
        self.observed_attestations
            .write()
            .is_known_subset(AttestationRef::Pq(attestation), key)
            .unwrap_or(false)
    }

    /// Verifies the header of an aggregate, as received with a chunk of its proof (EIP-8529).
    ///
    /// These are the checks of the PQ `beacon_aggregate_and_proof` gossip validation that the
    /// header is enough for: the data index is 0 or 1, exactly one committee is specified, the
    /// epoch matches the target, the committee index is in range, the number of aggregation bits
    /// matches the committee size, the aggregate has participants, the validator is one of the
    /// committee's aggregators, and the aggregator signature is valid. The rest of that
    /// validation, the proof in particular, is checked once the proof is complete, by
    /// `Self::verify_aggregated_attestation_for_gossip`.
    ///
    /// Nothing is observed: a valid header says nothing about its proof.
    pub fn verify_aggregate_header_for_gossip(
        &self,
        signed_header: &SignedAggregateHeader<T::EthSpec>,
    ) -> Result<(), Error> {
        let header = &signed_header.message;
        let attestation = &header.aggregate;
        let data = &attestation.data;
        if !self
            .spec
            .fork_name_at_slot::<T::EthSpec>(data.slot)
            .pq_enabled()
        {
            return Err(Error::InvalidSignature);
        }
        verify_committee_index(AttestationRef::Pq(attestation), ForkName::Pq)?;
        if data.slot.epoch(T::EthSpec::slots_per_epoch()) != data.target.epoch {
            return Err(Error::InvalidTargetEpoch {
                slot: data.slot,
                epoch: data.target.epoch,
            });
        }
        if AttestationRef::Pq(attestation).is_aggregation_bits_zero() {
            return Err(Error::EmptyAggregationBitfield);
        }
        let state = pq_aggregate_state(self, data.target.epoch)?;
        verify_pq_aggregator(
            self,
            &state,
            attestation,
            header.aggregator_index,
            header.tree_hash_root(),
            &signed_header.signature,
        )?;
        Ok(())
    }
}

/// The native current indexed attestation commits to the removed signature position.
fn indexed_for_state<E: EthSpec>(
    state: &BeaconState<E>,
    indices: Vec<u64>,
    data: types::AttestationData,
    proof: types::AttestationProof<E>,
) -> Result<IndexedAttestation<E>, Error> {
    Ok(if state.fork_name_unchecked() == ForkName::Pq022 {
        IndexedAttestation::Pq022(types::IndexedAttestationPq022 {
            attesting_indices: indices.try_into()?,
            data,
            proof,
        })
    } else if state.fork_name_unchecked() == ForkName::PqCurrent {
        IndexedAttestation::PqCurrent(IndexedAttestationPqCurrent {
            attesting_indices: indices.try_into()?,
            data,
            proof,
        })
    } else {
        IndexedAttestation::Pq(IndexedAttestationPq {
            attesting_indices: indices.try_into()?,
            data,
            proof,
        })
    })
}

impl<'a, T: BeaconChainTypes> VerifiedUnaggregatedAttestation<'a, T> {
    pub(super) fn verify_pq022(
        single_attestation: &'a SingleAttestation,
        attestation: &types::SingleAttestationPq022,
        subnet_id: Option<SubnetId>,
        chain: &BeaconChain<T>,
    ) -> Result<Self, Error> {
        if chain
            .spec
            .fork_name_at_slot::<T::EthSpec>(attestation.data.slot)
            != ForkName::Pq022
        {
            return Err(Error::InvalidSignature);
        }
        IndexedUnaggregatedAttestation::verify_early_checks(single_attestation, chain)?;
        let index =
            IndexedUnaggregatedAttestation::verify_middle_checks(single_attestation, chain)?;
        let head = chain.head_snapshot();
        let state = &head.beacon_state;
        let validator = state
            .validators()
            .get(index as usize)
            .ok_or(Error::ValidatorIndexTooHigh(index as usize))?;
        let domain = chain.spec.get_domain(
            attestation.data.target.epoch,
            Domain::BeaconAttester,
            &state.fork(),
            state.genesis_validators_root(),
        );
        {
            let _timer = metrics::start_timer(&metrics::PQ_XMSS_VERIFY_SECONDS);
            if state.fork_name_unchecked() != ForkName::Pq022
                || !pq::verify_signature_v022(
                    &validator.pubkey,
                    attestation.data.signing_root(domain),
                    &attestation.signature,
                )
            {
                return Err(Error::InvalidSignature);
            }
        }
        let (aggregate, subnet_id) =
            Self::verify_late_checks(single_attestation, index, subnet_id, chain)?;
        if let AttestationRef::Pq022(aggregate) = aggregate.to_ref() {
            chain.insert_pq022_signature(
                attestation,
                &aggregate.aggregation_bits.clone().into_progressive(),
            );
        }
        Ok(Self {
            attestation: aggregate,
            single_attestation,
            // Fork choice consumes the authenticated indices only.
            indexed_attestation: indexed_for_state(
                state,
                vec![index],
                attestation.data.clone(),
                Default::default(),
            )?,
            subnet_id,
        })
    }
}

impl<'a, T: BeaconChainTypes> VerifiedAggregatedAttestation<'a, T> {
    pub(super) fn verify_pq022(
        signed_aggregate: &'a SignedAggregateAndProof<T::EthSpec>,
        aggregate: &types::SignedAggregateAndProofPq022<T::EthSpec>,
        chain: &BeaconChain<T>,
    ) -> Result<Self, Error> {
        let attestation = &aggregate.message.aggregate;
        let data = &attestation.data;
        if chain.spec.fork_name_at_slot::<T::EthSpec>(data.slot) != ForkName::Pq022 {
            return Err(Error::InvalidSignature);
        }
        verify_committee_index(AttestationRef::Pq022(attestation), ForkName::Pq022)?;
        let key = IndexedAggregatedAttestation::verify_early_checks(signed_aggregate, chain)?;
        let aggregator_index = aggregate.message.aggregator_index;
        let state = pq022_aggregate_state(chain, data)?;
        // PQ780d3d1f signs the full AggregateAndProof. The historical chunk-header
        // transport has a different signing statement and is not valid for this fork.
        let unsigned = types::AttestationPq {
            aggregation_bits: attestation.aggregation_bits.clone().into_progressive(),
            data: attestation.data.clone(),
            committee_bits: attestation.committee_bits.clone(),
        };
        let indices = verify_pq022_aggregator(
            chain,
            &state,
            &unsigned,
            aggregator_index,
            aggregate.message.tree_hash_root(),
            &aggregate.signature,
        )?;
        let statement = pq::attestation_statement(&state, data, &indices, &chain.spec)
            .map_err(BeaconChainError::from)?;
        let backend = &chain
            .pq_provers
            .as_ref()
            .ok_or(BeaconChainError::MissingPqProver)?
            .aggregate;
        if !backend.uses_sdk022() || state.fork_name_unchecked() != ForkName::Pq022 {
            return Err(Error::InvalidSignature);
        }
        {
            let _timer = metrics::start_timer(&metrics::PQ_AGGREGATE_VERIFY_SECONDS);
            if !backend
                .verify(
                    std::slice::from_ref(&statement),
                    &Proof::from_bytes(aggregate.message.proof.to_vec()),
                )
                .map_err(BeaconChainError::PqProverError)?
            {
                return Err(Error::InvalidSignature);
            }
        }
        // Register the aggregator before touching the aggregate cache. In
        // particular a concurrent duplicate must not add an otherwise unseen
        // aggregate to the cache and prevent another validator publishing it.
        if chain
            .observed_aggregators
            .write()
            .observe_validator(data.target.epoch, aggregator_index as usize)
            .map_err(BeaconChainError::from)?
        {
            return Err(Error::AggregatorAlreadyKnown(aggregator_index));
        }
        if let ObserveOutcome::Subset = chain
            .observed_attestations
            .write()
            .observe_item(AttestationRef::Pq022(attestation), Some(key))
            .map_err(BeaconChainError::from)?
        {
            return Err(Error::AttestationSupersetKnown(key));
        }
        let mut indices = indices;
        indices.sort_unstable();
        Ok(Self {
            pq_statement: Some(statement),
            signed_aggregate,
            indexed_attestation: indexed_for_state(
                &state,
                indices,
                data.clone(),
                aggregate.message.proof.clone(),
            )?,
        })
    }
}

fn verify_pq022_aggregator<T: BeaconChainTypes>(
    chain: &BeaconChain<T>,
    state: &BeaconState<T::EthSpec>,
    attestation: &AttestationPq<T::EthSpec>,
    aggregator_index: u64,
    header_root: Hash256,
    signature: &types::XmssSignatureV022,
) -> Result<Vec<u64>, Error> {
    let data = &attestation.data;
    let index = attestation
        .committee_index()
        .ok_or(Error::NotExactlyOneCommitteeBitSet(0))?;
    let committee = state.get_beacon_committee(data.slot, index).map_err(|_| {
        Error::NoCommitteeForSlotAndIndex {
            slot: data.slot,
            index,
        }
    })?;
    // Use the committee this verifier actually consulted, before length/crypto checks
    // can reject it. Its exact state root is not exposed by the cloned/skipped state.
    pq_measurement::gossip::committee_members(committee.committee.len());
    if committee.committee.len() != attestation.aggregation_bits.len() {
        return Err(Error::Invalid(
            state_processing::per_block_processing::errors::BlockOperationError::Invalid(
                AttestationInvalid::BadAggregationBitfieldLength {
                    committee_len: committee.committee.len(),
                    bitfield_len: attestation.aggregation_bits.len(),
                },
            ),
        ));
    }
    if !pq::is_aggregator(state, data.slot, index, aggregator_index)
        .map_err(BeaconChainError::from)?
    {
        return Err(Error::AggregatorNotInCommittee { aggregator_index });
    }
    let validator = state
        .validators()
        .get(aggregator_index as usize)
        .ok_or(Error::AggregatorPubkeyUnknown(aggregator_index))?;
    let domain = chain.spec.get_domain(
        data.target.epoch,
        Domain::AggregateAndProof,
        &state.fork(),
        state.genesis_validators_root(),
    );
    {
        let _timer = metrics::start_timer(&metrics::PQ_XMSS_VERIFY_SECONDS);
        if state.fork_name_unchecked() != ForkName::Pq022
            || !pq::verify_signature_v022(
                &validator.pubkey,
                header_root.signing_root(domain),
                signature,
            )
        {
            return Err(Error::InvalidSignature);
        }
    }
    Ok(committee
        .committee
        .iter()
        .zip(attestation.aggregation_bits.iter())
        .filter_map(|(index, bit)| bit.then_some(*index as u64))
        .collect())
}

/// PQ780d3d1f p2p-interface: use the voted block's branch before applying lookahead.
fn pq022_aggregate_state<T: BeaconChainTypes>(
    chain: &BeaconChain<T>,
    data: &types::AttestationData,
) -> Result<BeaconState<T::EthSpec>, Error> {
    let block = chain
        .canonical_head
        .fork_choice_read_lock()
        .get_block(&data.beacon_block_root)
        .ok_or(Error::UnknownHeadBlock {
            beacon_block_root: data.beacon_block_root,
        })?;
    let mut state = chain
        .get_state(&block.state_root, Some(block.slot), true)?
        .ok_or(BeaconChainError::MissingBeaconState(block.state_root))?;
    if data.target.epoch
        > state
            .current_epoch()
            .saturating_add(chain.spec.min_seed_lookahead.as_u64())
    {
        state_processing::state_advance::complete_state_advance(
            &mut state,
            Some(block.state_root),
            data.target.epoch.start_slot(T::EthSpec::slots_per_epoch()),
            chain.builder_onboarding_cache.as_deref(),
            &chain.spec,
        )
        .map_err(BeaconChainError::from)?;
    }
    state
        .build_all_committee_caches(&chain.spec)
        .map_err(BeaconChainError::from)?;
    Ok(state)
}

#[cfg(all(test, feature = "spec-minimal"))]
mod native_gossip_tests {
    use super::*;
    use crate::{
        ChainConfig,
        chain_config::PqProverConfig,
        test_utils::{BeaconChainHarness, EphemeralHarnessType, HARNESS_GENESIS_TIME},
    };
    use pq_prover::ProverBackend;
    use types::{Attestation, ChainSpec, MinimalEthSpec};

    #[tokio::test]
    async fn native_batch_gossip_proof_and_packing_use_the_sdk022_family() {
        type E = MinimalEthSpec;
        let mut spec = ForkName::Pq022.make_genesis_spec(ChainSpec::minimal());
        spec.x_committee_counts = vec![1];
        spec.min_genesis_active_validator_count = 8;
        spec.min_genesis_time = 0;
        let spec = std::sync::Arc::new(spec);
        let keys: Vec<_> = (1..=8)
            .map(|index| {
                xmss::v022::XmssSecretKey::from_pruned_seed(&[index + 0xa0; 32], 1234..=1240)
                    .unwrap()
            })
            .collect();
        // A private disposable VRF tree is sufficient for these early slots.
        let vrf = genesis::pq::VrfTree::from_seed(&[0xe8; 32]);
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
        let harness = BeaconChainHarness::<EphemeralHarnessType<E>>::builder(E::default())
            .spec(spec.clone())
            .deterministic_keypairs(8)
            .chain_config(ChainConfig {
                pq_prover: Some(PqProverConfig::InProcess {
                    threads: 2,
                    allow_unbound_leaves: false,
                }),
                verify_envelope_payload_hash_on_cl: false,
                ..ChainConfig::default()
            })
            .genesis_state_ephemeral_store(state)
            .mock_execution_layer()
            .build();
        let slot = Slot::new(1);
        harness.set_current_slot(slot);
        let mut state = harness.get_current_state();
        state.build_all_committee_caches(&spec).unwrap();
        let committee = state.get_beacon_committee(slot, 0).unwrap();
        let index = committee.committee[0];
        let Attestation::Pq022(mut attestation) = harness
            .chain
            .produce_unaggregated_attestation(slot, 0)
            .unwrap()
        else {
            panic!("latest producer must return native unsigned schema");
        };
        attestation.aggregation_bits.set(0, true).unwrap();
        let domain = spec.get_domain(
            Epoch::new(0),
            Domain::BeaconAttester,
            &state.fork(),
            state.genesis_validators_root(),
        );
        let signature = keys[index]
            .sign(&attestation.data.signing_root(domain).0, 1234)
            .unwrap();
        let single = SingleAttestation::Pq022(types::SingleAttestationPq022 {
            committee_index: 0,
            attester_index: index as u64,
            data: attestation.data.clone(),
            signature: signature.clone(),
        });
        let results = harness
            .chain
            .batch_verify_unaggregated_attestations_for_gossip(std::iter::once((&single, None)))
            .unwrap();
        let verified = results.into_iter().next().unwrap().unwrap();
        assert!(matches!(
            verified.indexed_attestation,
            IndexedAttestation::Pq022(_)
        ));
        harness
            .chain
            .add_to_naive_aggregation_pool(&verified)
            .unwrap();
        harness
            .chain
            .apply_attestation_to_fork_choice(&verified)
            .unwrap();
        let statement =
            pq::attestation_statement(&state, &attestation.data, &[index as u64], &spec).unwrap();
        assert_eq!(statement.leaf_index, 0); // The actual authenticated leaf is 1234.
        let backend = pq_prover::Sdk022Backend::new(2, 2).unwrap();
        let proof = backend
            .prove_v022(std::slice::from_ref(&statement), &[vec![signature]])
            .unwrap();
        let aggregator = pq::aggregation_committees_at_slot(&state, slot).unwrap()[0][0] as usize;
        let message = types::AggregateAndProofPq022 {
            aggregator_index: aggregator as u64,
            aggregate: attestation,
            proof: proof.into_bytes().try_into().unwrap(),
        };
        let domain = spec.get_domain(
            Epoch::new(0),
            Domain::AggregateAndProof,
            &state.fork(),
            state.genesis_validators_root(),
        );
        let signature = keys[aggregator]
            .sign(&message.tree_hash_root().signing_root(domain).0, 1235)
            .unwrap();
        let aggregate = SignedAggregateAndProof::Pq022(types::SignedAggregateAndProofPq022 {
            message,
            signature,
        });
        let mut bad = aggregate.clone();
        if let SignedAggregateAndProof::Pq022(bad) = &mut bad {
            bad.message.proof[0] ^= 1;
        }
        let rejected = harness
            .chain
            .batch_verify_aggregated_attestations_for_gossip(std::iter::once(&bad))
            .unwrap();
        assert!(rejected[0].is_err());
        let results = harness
            .chain
            .batch_verify_aggregated_attestations_for_gossip(std::iter::once(&aggregate))
            .unwrap();
        let verified = results.into_iter().next().unwrap().unwrap();
        assert!(matches!(
            verified.indexed_attestation,
            IndexedAttestation::Pq022(_)
        ));
        harness.chain.add_to_block_inclusion_pool(verified).unwrap();
        let candidates = harness.chain.op_pool.pq_attestation_candidates(slot);
        assert_eq!(candidates.len(), 1);
        assert_eq!(candidates[0].statement, statement);
        assert!(
            backend
                .verify(
                    &[statement],
                    &pq_prover::Proof::from_bytes(candidates[0].proof.to_vec())
                )
                .unwrap()
        );
        assert!(
            harness
                .chain
                .batch_verify_aggregated_attestations_for_gossip(std::iter::once(&aggregate))
                .unwrap()[0]
                .is_err()
        );

        // Use the real native block constructor and reprocess the returned block,
        // including the collected non-empty proof, under full signature checking.
        let proposal_slot = Slot::new(3);
        harness.set_current_slot(proposal_slot);
        let produced = harness
            .chain
            .produce_block_pq(
                proposal_slot,
                vrf.proof(proposal_slot).unwrap(),
                crate::graffiti_calculator::GraffitiSettings::Unspecified,
            )
            .await
            .unwrap();
        let types::BeaconBlock::Pq022(native) = &produced.block else {
            panic!("native block required");
        };
        assert!(!native.body.attestations.is_empty());
        assert!(!native.body.proof.is_empty());
        assert_eq!(
            native.body.signed_execution_payload_bid.signature,
            types::XmssSignatureV022::empty()
        );
        let Some(types::ExecutionPayloadEnvelope::Pq022(envelope)) = &produced.envelope else {
            panic!("native envelope required");
        };
        assert_eq!(envelope.beacon_block_root, produced.block.canonical_root());
        assert_eq!(
            envelope.execution_requests.tree_hash_root(),
            native
                .body
                .signed_execution_payload_bid
                .message
                .execution_requests_root
        );
        let mut post = harness.get_current_state();
        state_processing::state_advance::complete_state_advance(
            &mut post,
            None,
            proposal_slot,
            None,
            &spec,
        )
        .unwrap();
        let mut empty = native.body.attestations[0].clone();
        for position in 0..empty.aggregation_bits.len() {
            empty.aggregation_bits.set(position, false).unwrap();
        }
        assert!(
            state_processing::per_block_processing::verify_attestation_for_block_inclusion(
                &post,
                types::AttestationRef::Pq022(&empty),
                &mut state_processing::ConsensusContext::new(proposal_slot),
                state_processing::VerifySignatures::True,
                &spec
            )
            .is_err()
        );
        let mut too_early = harness.get_current_state();
        state_processing::state_advance::complete_state_advance(
            &mut too_early,
            None,
            Slot::new(2),
            None,
            &spec,
        )
        .unwrap();
        assert!(
            state_processing::per_block_processing::verify_attestation_for_block_inclusion(
                &too_early,
                types::AttestationRef::Pq022(&native.body.attestations[0]),
                &mut state_processing::ConsensusContext::new(Slot::new(2)),
                state_processing::VerifySignatures::True,
                &spec
            )
            .is_err()
        );
        let mut max_body = native.body.clone();
        max_body.attestations =
            ssz_types::ProgressiveVariableList::new(vec![native.body.attestations[0].clone(); 16])
                .unwrap();
        state_processing::per_block_processing::process_operations::verify_operation_list_lengths(
            types::BeaconBlockBodyRef::Pq022(&max_body),
        )
        .unwrap();
        let proposer = produced.block.proposer_index() as usize;
        let domain = spec.get_domain(
            Epoch::new(0),
            Domain::BeaconProposer,
            &post.fork(),
            post.genesis_validators_root(),
        );
        let signature = keys[proposer]
            .sign(&produced.block.signing_root(domain).0, 1236)
            .unwrap();
        let signed = types::SignedBeaconBlock::from_block(produced.block, signature).unwrap();
        state_processing::per_block_processing(
            &mut post,
            &signed,
            state_processing::BlockSignatureStrategy::VerifyIndividual,
            state_processing::VerifyBlockRoot::True,
            &mut state_processing::ConsensusContext::new(proposal_slot),
            &spec,
        )
        .unwrap();
        assert_eq!(post.update_tree_hash_cache().unwrap(), signed.state_root());
        let mut corrupt = signed.clone();
        if let types::SignedBeaconBlock::Pq022(block) = &mut corrupt {
            block.message.body.proof[0] ^= 1;
            block.signature = keys[proposer]
                .sign(&block.message.tree_hash_root().signing_root(domain).0, 1237)
                .unwrap();
        }
        let mut replay = harness.get_current_state();
        state_processing::state_advance::complete_state_advance(
            &mut replay,
            None,
            proposal_slot,
            None,
            &spec,
        )
        .unwrap();
        assert!(
            state_processing::per_block_processing(
                &mut replay,
                &corrupt,
                state_processing::BlockSignatureStrategy::VerifyIndividual,
                state_processing::VerifyBlockRoot::True,
                &mut state_processing::ConsensusContext::new(proposal_slot),
                &spec
            )
            .is_err()
        );
    }
}
