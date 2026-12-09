use crate::VerifySignatures;
use crate::per_block_processing::compute_timestamp_at_slot;
use safe_arith::ArithError;
use tree_hash::TreeHash;
use types::{
    BeaconState, BeaconStateError, BuilderIndex, ChainSpec, Domain, EthSpec, ExecutionBlockHash,
    ExecutionPayloadGloas, Hash256, SignedExecutionPayloadEnvelopeGloas,
    SignedExecutionPayloadEnvelopePq, SignedRoot, Slot, consts::gloas::BUILDER_INDEX_SELF_BUILD,
};

macro_rules! envelope_verify {
    ($condition: expr, $result: expr) => {
        if !$condition {
            return Err($result);
        }
    };
}

#[derive(Debug, Clone)]
pub enum EnvelopeProcessingError {
    /// Bad Signature
    BadSignature,
    BeaconStateError(BeaconStateError),
    ArithError(ArithError),
    /// Envelope doesn't match latest beacon block header
    LatestBlockHeaderMismatch {
        envelope_root: Hash256,
        block_header_root: Hash256,
    },
    /// Envelope's `parent_beacon_block_root` doesn't match the parent root of the latest
    /// block header.
    ParentBeaconBlockRootMismatch {
        envelope: Hash256,
        state: Hash256,
    },
    /// Envelope doesn't match latest beacon block slot
    SlotMismatch {
        envelope_slot: Slot,
        parent_state_slot: Slot,
    },
    /// The payload withdrawals don't match the state's payload withdrawals.
    WithdrawalsRootMismatch {
        state: Hash256,
        payload: Hash256,
    },
    // The builder index doesn't match the committed bid.
    BuilderIndexMismatch {
        committed_bid: BuilderIndex,
        envelope: BuilderIndex,
    },
    // The gas limit doesn't match the committed bid
    GasLimitMismatch {
        committed_bid: u64,
        envelope: u64,
    },
    // The block hash doesn't match the committed bid
    BlockHashMismatch {
        committed_bid: ExecutionBlockHash,
        envelope: ExecutionBlockHash,
    },
    // The parent hash doesn't match the previous execution payload
    ParentHashMismatch {
        state: ExecutionBlockHash,
        envelope: ExecutionBlockHash,
    },
    // The previous randao didn't match the payload
    PrevRandaoMismatch {
        committed_bid: Hash256,
        envelope: Hash256,
    },
    // The timestamp didn't match the payload
    TimestampMismatch {
        state: u64,
        envelope: u64,
    },
    // The execution requests root doesn't match the committed bid
    ExecutionRequestsRootMismatch {
        committed_bid: Hash256,
        envelope: Hash256,
    },
    /// Empty transactions are prohibited before forwarding an envelope to execution.
    EmptyTransaction {
        index: usize,
    },
    /// The envelope was deemed invalid by the execution engine.
    ExecutionInvalid,
    PrivateProofProfileMismatch,
}

impl From<BeaconStateError> for EnvelopeProcessingError {
    fn from(e: BeaconStateError) -> Self {
        EnvelopeProcessingError::BeaconStateError(e)
    }
}

impl From<ArithError> for EnvelopeProcessingError {
    fn from(e: ArithError) -> Self {
        EnvelopeProcessingError::ArithError(e)
    }
}

/// Verifies a `SignedExecutionPayloadEnvelopeGloas` against the beacon state.
///
/// This function performs pure verification with no state mutation. The execution requests
/// from the envelope are deferred to be processed in the next block via
/// `process_parent_execution_payload`.
///
/// `block_state_root` should be the post-block state root (used to fill in the block header
/// for beacon_block_root verification). If `None`, the latest_block_header must already have
/// its state_root filled in.
pub fn verify_execution_payload_envelope<E: EthSpec>(
    state: &BeaconState<E>,
    signed_envelope: &SignedExecutionPayloadEnvelopeGloas<E>,
    verify_signatures: VerifySignatures,
    block_state_root: Hash256,
    spec: &ChainSpec,
) -> Result<(), EnvelopeProcessingError> {
    if verify_signatures.is_true() && !signed_envelope.verify_signature_with_state(state, spec)? {
        return Err(EnvelopeProcessingError::BadSignature);
    }

    let envelope = &signed_envelope.message;
    verify_execution_payload_envelope_fields(
        state,
        &envelope.payload,
        envelope.builder_index,
        envelope.beacon_block_root,
        envelope.parent_beacon_block_root,
        envelope.execution_requests.tree_hash_root(),
        block_state_root,
        spec,
    )
}

pub fn verify_eip8483_execution_payload_envelope<E: EthSpec>(
    state: &BeaconState<E>,
    signed_envelope: &types::SignedExecutionPayloadEnvelopeEip8483<E>,
    verify_signatures: VerifySignatures,
    block_state_root: Hash256,
    spec: &ChainSpec,
) -> Result<(), EnvelopeProcessingError> {
    state.as_eip8483()?;
    if verify_signatures.is_true() && !signed_envelope.verify_signature_with_state(state, spec)? {
        return Err(EnvelopeProcessingError::BadSignature);
    }
    let envelope = &signed_envelope.message;
    verify_execution_payload_envelope_fields(
        state,
        &envelope.payload,
        envelope.builder_index,
        envelope.beacon_block_root,
        envelope.parent_beacon_block_root,
        envelope.execution_requests.tree_hash_root(),
        block_state_root,
        spec,
    )
}

pub fn verify_pq_execution_payload_envelope<E: EthSpec>(
    state: &BeaconState<E>,
    signed_envelope: &SignedExecutionPayloadEnvelopePq<E>,
    block_state_root: Hash256,
    spec: &ChainSpec,
) -> Result<(), EnvelopeProcessingError> {
    let envelope = &signed_envelope.message;
    let slot = envelope.payload.slot_number;
    let epoch = slot.epoch(E::slots_per_epoch());
    let pubkey = if envelope.builder_index == BUILDER_INDEX_SELF_BUILD {
        state
            .get_validator(state.latest_block_header().proposer_index as usize)?
            .pubkey
    } else {
        state.get_builder(envelope.builder_index)?.pubkey
    };
    let domain = spec.get_domain(
        epoch,
        Domain::BeaconBuilder,
        &state.fork(),
        state.genesis_validators_root(),
    );
    let leaf = crate::pq::slot_leaf_index(slot, crate::pq::LEAF_OFFSET_PAYLOAD_ENVELOPE)?;
    if !crate::pq::verify_signature(
        &pubkey,
        leaf,
        envelope.signing_root(domain),
        &signed_envelope.signature,
    ) {
        return Err(EnvelopeProcessingError::BadSignature);
    }
    verify_execution_payload_envelope_fields(
        state,
        &envelope.payload,
        envelope.builder_index,
        envelope.beacon_block_root,
        envelope.parent_beacon_block_root,
        envelope.execution_requests.tree_hash_root(),
        block_state_root,
        spec,
    )
}

/// Verify the original current-profile signed message, including every request list.
pub fn verify_current_execution_payload_envelope<E: EthSpec>(
    state: &BeaconState<E>,
    signed_envelope: &types::SignedExecutionPayloadEnvelope<E>,
    verify_signatures: VerifySignatures,
    block_state_root: Hash256,
    spec: &ChainSpec,
) -> Result<(), EnvelopeProcessingError> {
    if signed_envelope.payload().dependency_proof.is_some()
        != spec.consensus_profile.has_dependency_proof_transport()
    {
        return Err(EnvelopeProcessingError::PrivateProofProfileMismatch);
    }
    macro_rules! verify_bls {
        ($envelope:expr, $fork:ident) => {{
            if state.fork_name_unchecked() != types::ForkName::$fork {
                return Err(BeaconStateError::IncorrectStateVariant.into());
            }
            if verify_signatures.is_true() && !$envelope.verify_signature_with_state(state, spec)? {
                return Err(EnvelopeProcessingError::BadSignature);
            }
        }};
    }
    match signed_envelope {
        types::SignedExecutionPayloadEnvelope::HezeCurrent(envelope) => {
            verify_bls!(envelope, HezeCurrent)
        }
        types::SignedExecutionPayloadEnvelope::Eip8483Current(envelope) => {
            verify_bls!(envelope, Eip8483Current)
        }
        types::SignedExecutionPayloadEnvelope::PqCurrent(envelope) => {
            state.as_pqcurrent()?;
            if verify_signatures.is_true() {
                let message = &envelope.message;
                let pubkey = if message.builder_index == BUILDER_INDEX_SELF_BUILD {
                    state
                        .get_validator(state.latest_block_header().proposer_index as usize)?
                        .pubkey
                } else {
                    state.get_builder(message.builder_index)?.pubkey
                };
                let domain = spec.get_domain(
                    message.payload.slot_number.epoch(E::slots_per_epoch()),
                    Domain::BeaconBuilder,
                    &state.fork(),
                    state.genesis_validators_root(),
                );
                if !crate::pq::verify_current_signature(
                    &pubkey,
                    message.signing_root(domain),
                    &envelope.signature,
                ) {
                    return Err(EnvelopeProcessingError::BadSignature);
                }
            }
        }
        types::SignedExecutionPayloadEnvelope::Pq022(envelope) => {
            state.as_pq022()?;
            if verify_signatures.is_true() {
                let message = &envelope.message;
                let pubkey = if message.builder_index == BUILDER_INDEX_SELF_BUILD {
                    state
                        .get_validator(state.latest_block_header().proposer_index as usize)?
                        .pubkey
                } else {
                    state.get_builder(message.builder_index)?.pubkey
                };
                let domain = spec.get_domain(
                    message.payload.slot_number.epoch(E::slots_per_epoch()),
                    Domain::BeaconBuilder,
                    &state.fork(),
                    state.genesis_validators_root(),
                );
                if !crate::pq::verify_signature_v022(
                    &pubkey,
                    message.signing_root(domain),
                    &envelope.signature,
                ) {
                    return Err(EnvelopeProcessingError::BadSignature);
                }
            }
        }
        _ => return Err(BeaconStateError::IncorrectStateVariant.into()),
    }
    verify_execution_payload_envelope_fields(
        state,
        signed_envelope.payload(),
        match signed_envelope {
            types::SignedExecutionPayloadEnvelope::HezeCurrent(envelope) => {
                envelope.message.builder_index
            }
            types::SignedExecutionPayloadEnvelope::Eip8483Current(envelope) => {
                envelope.message.builder_index
            }
            types::SignedExecutionPayloadEnvelope::PqCurrent(envelope) => {
                envelope.message.builder_index
            }
            types::SignedExecutionPayloadEnvelope::Pq022(envelope) => {
                envelope.message.builder_index
            }
            _ => return Err(BeaconStateError::IncorrectStateVariant.into()),
        },
        signed_envelope.beacon_block_root(),
        signed_envelope.parent_beacon_block_root(),
        signed_envelope.execution_requests().tree_hash_root(),
        block_state_root,
        spec,
    )
}

#[allow(clippy::too_many_arguments)]
fn verify_execution_payload_envelope_fields<E: EthSpec>(
    state: &BeaconState<E>,
    payload: &ExecutionPayloadGloas<E>,
    builder_index: BuilderIndex,
    beacon_block_root: Hash256,
    parent_beacon_block_root: Hash256,
    execution_requests_root: Hash256,
    block_state_root: Hash256,
    spec: &ChainSpec,
) -> Result<(), EnvelopeProcessingError> {
    if payload.dependency_proof.is_some() != spec.consensus_profile.has_dependency_proof_transport()
    {
        return Err(EnvelopeProcessingError::PrivateProofProfileMismatch);
    }
    if let Some(index) = payload
        .transactions
        .iter()
        .position(|transaction| transaction.is_empty())
    {
        return Err(EnvelopeProcessingError::EmptyTransaction { index });
    }

    // Verify consistency with the beacon block.
    // Use a copy of the header with state_root filled in, matching the spec's approach.
    let mut header = state.latest_block_header().clone();
    if header.state_root == Hash256::default() {
        // The caller must provide the post-block state root so we can compute
        // the block header root without mutating state.
        header.state_root = block_state_root;
    }
    let latest_block_header_root = header.tree_hash_root();
    envelope_verify!(
        beacon_block_root == latest_block_header_root,
        EnvelopeProcessingError::LatestBlockHeaderMismatch {
            envelope_root: beacon_block_root,
            block_header_root: latest_block_header_root,
        }
    );
    envelope_verify!(
        parent_beacon_block_root == state.latest_block_header().parent_root,
        EnvelopeProcessingError::ParentBeaconBlockRootMismatch {
            envelope: parent_beacon_block_root,
            state: state.latest_block_header().parent_root,
        }
    );
    envelope_verify!(
        payload.slot_number == state.slot(),
        EnvelopeProcessingError::SlotMismatch {
            envelope_slot: payload.slot_number,
            parent_state_slot: state.slot(),
        }
    );

    // Verify consistency with the committed bid
    let committed_bid = state.latest_execution_payload_bid()?;
    envelope_verify!(
        builder_index == committed_bid.builder_index(),
        EnvelopeProcessingError::BuilderIndexMismatch {
            committed_bid: committed_bid.builder_index(),
            envelope: builder_index,
        }
    );
    envelope_verify!(
        committed_bid.prev_randao() == payload.prev_randao,
        EnvelopeProcessingError::PrevRandaoMismatch {
            committed_bid: committed_bid.prev_randao(),
            envelope: payload.prev_randao,
        }
    );

    // Verify consistency with expected withdrawals
    // NOTE: we don't bother hashing here except in case of error, because we can just compare for
    // equality directly. This equality check could be more straight-forward if the types were
    // changed to match (currently we are comparing VariableList to List). This could happen
    // coincidentally when we adopt ProgressiveList.
    envelope_verify!(
        payload.withdrawals.len() == state.payload_expected_withdrawals()?.len()
            && payload
                .withdrawals
                .iter()
                .eq(state.payload_expected_withdrawals()?.iter()),
        EnvelopeProcessingError::WithdrawalsRootMismatch {
            state: state.payload_expected_withdrawals()?.tree_hash_root(),
            payload: payload.withdrawals.tree_hash_root(),
        }
    );

    // Verify the gas limit
    envelope_verify!(
        committed_bid.gas_limit() == payload.gas_limit,
        EnvelopeProcessingError::GasLimitMismatch {
            committed_bid: committed_bid.gas_limit(),
            envelope: payload.gas_limit,
        }
    );

    // Verify the block hash
    envelope_verify!(
        committed_bid.block_hash() == payload.block_hash,
        EnvelopeProcessingError::BlockHashMismatch {
            committed_bid: committed_bid.block_hash(),
            envelope: payload.block_hash,
        }
    );

    // Verify consistency of the parent hash with respect to the previous execution payload
    envelope_verify!(
        payload.parent_hash == *state.latest_block_hash()?,
        EnvelopeProcessingError::ParentHashMismatch {
            state: *state.latest_block_hash()?,
            envelope: payload.parent_hash,
        }
    );

    // Verify timestamp
    let state_timestamp = compute_timestamp_at_slot(state, state.slot(), spec)?;
    envelope_verify!(
        payload.timestamp == state_timestamp,
        EnvelopeProcessingError::TimestampMismatch {
            state: state_timestamp,
            envelope: payload.timestamp,
        }
    );

    // Verify execution requests root matches committed bid
    envelope_verify!(
        execution_requests_root == committed_bid.execution_requests_root(),
        EnvelopeProcessingError::ExecutionRequestsRootMismatch {
            committed_bid: committed_bid.execution_requests_root(),
            envelope: execution_requests_root,
        }
    );

    // TODO(gloas): newPayload happens here in the spec, ensure we wire that up correctly

    Ok(())
}

#[cfg(not(debug_assertions))]
#[cfg(test)]
mod tests {
    use super::*;
    use beacon_chain::test_utils::{BeaconChainHarness, EphemeralHarnessType};
    use fixed_bytes::FixedBytesExtended;
    use std::sync::LazyLock;
    use types::test_utils::generate_deterministic_keypairs;
    use types::{ForkName, Spec};

    type E = Spec;

    const VALIDATOR_COUNT: usize = 32;

    static KEYPAIRS: LazyLock<Vec<bls::Keypair>> =
        LazyLock::new(|| generate_deterministic_keypairs(VALIDATOR_COUNT));

    fn get_harness() -> BeaconChainHarness<EphemeralHarnessType<E>> {
        let spec = ForkName::Gloas.make_genesis_spec(E::default_spec());
        BeaconChainHarness::builder(E::default())
            .spec(spec.into())
            .keypairs(KEYPAIRS.to_vec())
            .fresh_ephemeral_store()
            .mock_execution_layer()
            .build()
    }

    #[tokio::test]
    async fn reject_envelope_with_mismatched_beacon_block_root() {
        let harness = get_harness();
        harness.advance_slot();

        let state = harness.get_current_state();
        let slot = harness.get_current_slot();
        let ((block, _blob), envelope, post_state) =
            harness.make_block_with_envelope(state, slot).await;
        let mut envelope = envelope.unwrap();

        // Manually modify the beacon_block_root to make it invalid.
        envelope.message.beacon_block_root = Hash256::zero();

        let block_state_root = block.state_root();

        // Skip the signature verification
        let result = verify_execution_payload_envelope(
            &post_state,
            &envelope,
            VerifySignatures::False,
            block_state_root,
            &harness.spec,
        );

        assert!(
            matches!(
                result,
                Err(EnvelopeProcessingError::LatestBlockHeaderMismatch { .. })
            ),
            "expected LatestBlockHeaderMismatch, got: {result:?}"
        );
    }

    #[tokio::test]
    async fn reject_envelope_with_mismatched_parent_beacon_block_root() {
        let harness = get_harness();
        harness.advance_slot();

        let state = harness.get_current_state();
        let slot = harness.get_current_slot();
        let ((block, _blob), envelope, post_state) =
            harness.make_block_with_envelope(state, slot).await;
        let mut envelope = envelope.unwrap();

        // Manually modify the parent beacon_block_root to make it invalid.
        envelope.message.parent_beacon_block_root = Hash256::zero();

        let block_state_root = block.state_root();

        let result = verify_execution_payload_envelope(
            &post_state,
            &envelope,
            VerifySignatures::False,
            block_state_root,
            &harness.spec,
        );

        assert!(
            matches!(
                result,
                Err(EnvelopeProcessingError::ParentBeaconBlockRootMismatch { .. })
            ),
            "expected ParentBeaconBlockRootMismatch, got: {result:?}"
        );
    }
}

#[cfg(test)]
mod private_8288_profile_tests {
    use super::*;
    use types::{ConsensusProfile, Eth1Data, ForkName, MinimalEthSpec};

    #[test]
    fn dependency_transport_presence_is_strict_for_every_profile() {
        type E = MinimalEthSpec;
        let mut spec = ForkName::Gloas.make_genesis_spec(E::default_spec());
        let state = BeaconState::<E>::new(0, Eth1Data::default(), &spec);
        for (profile, requires_proof) in [
            (ConsensusProfile::Historical, false),
            (ConsensusProfile::Heze2f2bf712, false),
            (ConsensusProfile::HezeFe2a31bd, false),
            (ConsensusProfile::Pq8288Genesis, true),
            (ConsensusProfile::Dependency8288Genesis, true),
            (ConsensusProfile::Dependency8288Pq022, true),
            (ConsensusProfile::Dependency8288Pq022Material, true),
        ] {
            spec.consensus_profile = profile;
            for present in [false, true] {
                let payload = ExecutionPayloadGloas::<E> {
                    dependency_proof: present.then(types::DependencyProof8288::empty),
                    ..Default::default()
                };
                let result = verify_execution_payload_envelope_fields(
                    &state,
                    &payload,
                    0,
                    Hash256::default(),
                    Hash256::default(),
                    Hash256::default(),
                    Hash256::default(),
                    &spec,
                );
                if present != requires_proof {
                    assert!(
                        matches!(
                            result,
                            Err(EnvelopeProcessingError::PrivateProofProfileMismatch)
                        ),
                        "{profile:?}, {present}: {result:?}"
                    );
                } else {
                    // Transport presence grants no payload authority: even the
                    // empty statement must continue to full envelope checks.
                    assert!(
                        matches!(
                            result,
                            Err(EnvelopeProcessingError::LatestBlockHeaderMismatch { .. })
                        ),
                        "{profile:?}, {present}: {result:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn private_8288_proof_presence_is_checked_before_any_envelope_state_fields() {
        type E = MinimalEthSpec;
        let mut spec = ForkName::Gloas.make_genesis_spec(E::default_spec());
        let state = BeaconState::<E>::new(0, Eth1Data::default(), &spec);
        let mut payload = ExecutionPayloadGloas::<E> {
            dependency_proof: Some(types::DependencyProof8288::empty()),
            ..Default::default()
        };
        let verify = |payload: &ExecutionPayloadGloas<E>, spec: &ChainSpec| {
            verify_execution_payload_envelope_fields(
                &state,
                payload,
                0,
                Hash256::default(),
                Hash256::default(),
                Hash256::default(),
                Hash256::default(),
                spec,
            )
        };
        assert!(matches!(
            verify(&payload, &spec),
            Err(EnvelopeProcessingError::PrivateProofProfileMismatch)
        ));
        spec.consensus_profile = ConsensusProfile::Pq8288Genesis;
        payload.dependency_proof = None;
        assert!(matches!(
            verify(&payload, &spec),
            Err(EnvelopeProcessingError::PrivateProofProfileMismatch)
        ));
    }
}
