use crate::ExecutionPayloadEnvelopeEip8483;
use crate::ForkVersionDecode;
use crate::XmssSignatureV022;
use crate::{
    Address, BeaconState, BeaconStateError, BlockAccessList, ChainSpec, Domain, Epoch, EthSpec,
    ExecutionBlockHash, ExecutionPayloadEnvelopeGloas, ExecutionPayloadEnvelopePq,
    ExecutionPayloadGloas, ExecutionRequestsGloas, ExecutionRequestsPq, ExecutionRequestsRef, Fork,
    ForkName, Hash256, ProgressiveTransactions, ProgressiveWithdrawals, SignedRoot, Slot, Uint256,
    XmssSignature,
};
use crate::{
    ExecutionPayloadEnvelopeEip8483Current, ExecutionPayloadEnvelopeHezeCurrent,
    ExecutionPayloadEnvelopePq022, ExecutionPayloadEnvelopePqCurrent,
};
use crate::{ExecutionRequestsHezeCurrent, ExecutionRequestsPq022, ExecutionRequestsPqCurrent};
use bls::{PublicKey, Signature};
use context_deserialize::{ContextDeserialize, context_deserialize};
use educe::Educe;
use serde::{Deserialize, Deserializer, Serialize};
use ssz::{Decode, Encode};
use ssz_derive::{Decode, Encode};
use ssz_types::{FixedVector, VariableList};
use superstruct::superstruct;
use tree_hash_derive::TreeHash;

#[superstruct(
    variants(Gloas, Eip8483, Pq, HezeCurrent, Eip8483Current, PqCurrent, Pq022),
    variant_attributes(
        derive(Debug, Clone, Serialize, Encode, Decode, Deserialize, TreeHash, Educe),
        serde(bound = "E: EthSpec"),
        educe(PartialEq, Hash(bound(E: EthSpec))),
        context_deserialize(ForkName),
        cfg_attr(
            feature = "arbitrary",
            derive(arbitrary::Arbitrary),
            arbitrary(bound = "E: EthSpec")
        ),
    ),
)]
#[cfg_attr(
    feature = "arbitrary",
    derive(arbitrary::Arbitrary),
    arbitrary(bound = "E: EthSpec")
)]
#[derive(Debug, Clone, Serialize, Encode, Deserialize, TreeHash, Educe)]
#[educe(PartialEq, Hash(bound(E: EthSpec)))]
#[serde(bound = "E: EthSpec", untagged)]
#[ssz(enum_behaviour = "transparent")]
#[tree_hash(enum_behaviour = "transparent")]
pub struct SignedExecutionPayloadEnvelope<E: EthSpec> {
    #[superstruct(only(Gloas))]
    pub message: ExecutionPayloadEnvelopeGloas<E>,
    #[superstruct(only(HezeCurrent), partial_getter(rename = "message_heze_current"))]
    pub message: ExecutionPayloadEnvelopeHezeCurrent<E>,
    #[superstruct(only(Eip8483), partial_getter(rename = "message_eip8483"))]
    pub message: crate::ExecutionPayloadEnvelopeEip8483<E>,
    #[superstruct(
        only(Eip8483Current),
        partial_getter(rename = "message_eip8483_current")
    )]
    pub message: crate::ExecutionPayloadEnvelopeEip8483Current<E>,
    #[superstruct(only(Pq), partial_getter(rename = "message_pq"))]
    pub message: ExecutionPayloadEnvelopePq<E>,
    #[superstruct(only(PqCurrent), partial_getter(rename = "message_pq_current"))]
    pub message: ExecutionPayloadEnvelopePqCurrent<E>,
    #[superstruct(only(Pq022), partial_getter(rename = "message_pq022"))]
    pub message: ExecutionPayloadEnvelopePq022<E>,
    #[superstruct(only(Gloas, Eip8483, HezeCurrent, Eip8483Current))]
    pub signature: Signature,
    #[superstruct(only(Pq, PqCurrent), partial_getter(rename = "signature_pq"))]
    pub signature: XmssSignature,
    #[superstruct(only(Pq022), partial_getter(rename = "signature_pq022"))]
    pub signature: XmssSignatureV022,
}

impl<E: EthSpec> SignedExecutionPayloadEnvelope<E> {
    pub fn current_fork_name(&self) -> Option<ForkName> {
        match self {
            Self::HezeCurrent(_) => Some(ForkName::HezeCurrent),
            Self::Eip8483Current(_) => Some(ForkName::Eip8483Current),
            Self::PqCurrent(_) => Some(ForkName::PqCurrent),
            Self::Pq022(_) => Some(ForkName::Pq022),
            _ => None,
        }
    }

    pub fn builder_index(&self) -> u64 {
        match self {
            Self::Gloas(envelope) => envelope.message.builder_index,
            Self::Eip8483(envelope) => envelope.message.builder_index,
            Self::Pq(envelope) => envelope.message.builder_index,
            Self::HezeCurrent(envelope) => envelope.message.builder_index,
            Self::Eip8483Current(envelope) => envelope.message.builder_index,
            Self::PqCurrent(envelope) => envelope.message.builder_index,
            Self::Pq022(envelope) => envelope.message.builder_index,
        }
    }

    pub fn slot(&self) -> Slot {
        self.payload().slot_number
    }

    pub fn payload(&self) -> &ExecutionPayloadGloas<E> {
        match self {
            Self::Gloas(envelope) => &envelope.message.payload,
            Self::HezeCurrent(envelope) => &envelope.message.payload,
            Self::Eip8483(envelope) => &envelope.message.payload,
            Self::Eip8483Current(envelope) => &envelope.message.payload,
            Self::Pq(envelope) => &envelope.message.payload,
            Self::PqCurrent(envelope) => &envelope.message.payload,
            Self::Pq022(envelope) => &envelope.message.payload,
        }
    }

    pub fn beacon_block_root(&self) -> Hash256 {
        match self {
            Self::Gloas(envelope) => envelope.message.beacon_block_root,
            Self::HezeCurrent(envelope) => envelope.message.beacon_block_root,
            Self::Eip8483(envelope) => envelope.message.beacon_block_root,
            Self::Eip8483Current(envelope) => envelope.message.beacon_block_root,
            Self::Pq(envelope) => envelope.message.beacon_block_root,
            Self::PqCurrent(envelope) => envelope.message.beacon_block_root,
            Self::Pq022(envelope) => envelope.message.beacon_block_root,
        }
    }

    pub fn parent_beacon_block_root(&self) -> Hash256 {
        match self {
            Self::Gloas(envelope) => envelope.message.parent_beacon_block_root,
            Self::HezeCurrent(envelope) => envelope.message.parent_beacon_block_root,
            Self::Eip8483(envelope) => envelope.message.parent_beacon_block_root,
            Self::Eip8483Current(envelope) => envelope.message.parent_beacon_block_root,
            Self::Pq(envelope) => envelope.message.parent_beacon_block_root,
            Self::PqCurrent(envelope) => envelope.message.parent_beacon_block_root,
            Self::Pq022(envelope) => envelope.message.parent_beacon_block_root,
        }
    }

    pub fn execution_requests(&self) -> ExecutionRequestsRef<'_, E> {
        match self {
            Self::Gloas(envelope) => {
                ExecutionRequestsRef::Gloas(&envelope.message.execution_requests)
            }
            Self::HezeCurrent(envelope) => {
                ExecutionRequestsRef::HezeCurrent(&envelope.message.execution_requests)
            }
            Self::Eip8483(envelope) => {
                ExecutionRequestsRef::Eip8483(&envelope.message.execution_requests)
            }
            Self::Eip8483Current(envelope) => {
                ExecutionRequestsRef::Eip8483Current(&envelope.message.execution_requests)
            }
            Self::Pq(envelope) => ExecutionRequestsRef::Pq(&envelope.message.execution_requests),
            Self::PqCurrent(envelope) => {
                ExecutionRequestsRef::PqCurrent(&envelope.message.execution_requests)
            }
            Self::Pq022(envelope) => {
                ExecutionRequestsRef::Pq022(&envelope.message.execution_requests)
            }
        }
    }
}

impl<E: EthSpec> SignedExecutionPayloadEnvelopePq<E> {
    pub fn from_projection(
        projected: SignedExecutionPayloadEnvelopeGloas<E>,
        (execution_requests, signature): (ExecutionRequestsPq<E>, XmssSignature),
    ) -> Self {
        let message = projected.message;
        Self {
            message: ExecutionPayloadEnvelopePq {
                payload: message.payload,
                execution_requests,
                builder_index: message.builder_index,
                beacon_block_root: message.beacon_block_root,
                parent_beacon_block_root: message.parent_beacon_block_root,
            },
            signature,
        }
    }

    /// Shared payload storage separates the exact PQ authentication from its Gloas metadata.
    pub fn into_projection(
        self,
    ) -> (
        SignedExecutionPayloadEnvelopeGloas<E>,
        (ExecutionRequestsPq<E>, XmssSignature),
    ) {
        let message = self.message;
        let projected = SignedExecutionPayloadEnvelopeGloas {
            message: ExecutionPayloadEnvelopeGloas {
                payload: message.payload,
                execution_requests: message.execution_requests.common_requests(),
                builder_index: message.builder_index,
                beacon_block_root: message.beacon_block_root,
                parent_beacon_block_root: message.parent_beacon_block_root,
            },
            signature: Signature::empty(),
        };
        (projected, (message.execution_requests, self.signature))
    }

    pub fn min_size() -> usize {
        Self {
            message: ExecutionPayloadEnvelopePq {
                payload: ExecutionPayloadGloas::default(),
                execution_requests: Default::default(),
                builder_index: 0,
                beacon_block_root: Hash256::ZERO,
                parent_beacon_block_root: Hash256::ZERO,
            },
            signature: XmssSignature::empty(),
        }
        .ssz_bytes_len()
    }
}

impl<E: EthSpec> SignedExecutionPayloadEnvelopePqCurrent<E> {
    pub fn from_projection(
        projected: SignedExecutionPayloadEnvelopeGloas<E>,
        (execution_requests, signature): (ExecutionRequestsPqCurrent<E>, XmssSignature),
    ) -> Self {
        let message = projected.message;
        Self {
            message: ExecutionPayloadEnvelopePqCurrent {
                payload: message.payload,
                execution_requests,
                builder_index: message.builder_index,
                beacon_block_root: message.beacon_block_root,
                parent_beacon_block_root: message.parent_beacon_block_root,
            },
            signature,
        }
    }

    /// Shared payload storage separates the exact PQ authentication from its Gloas metadata.
    pub fn into_projection(
        self,
    ) -> (
        SignedExecutionPayloadEnvelopeGloas<E>,
        (ExecutionRequestsPqCurrent<E>, XmssSignature),
    ) {
        let message = self.message;
        let projected = SignedExecutionPayloadEnvelopeGloas {
            message: ExecutionPayloadEnvelopeGloas {
                payload: message.payload,
                execution_requests: message.execution_requests.common_requests(),
                builder_index: message.builder_index,
                beacon_block_root: message.beacon_block_root,
                parent_beacon_block_root: message.parent_beacon_block_root,
            },
            signature: Signature::empty(),
        };
        (projected, (message.execution_requests, self.signature))
    }

    pub fn min_size() -> usize {
        Self {
            message: ExecutionPayloadEnvelopePqCurrent {
                payload: ExecutionPayloadGloas::default(),
                execution_requests: Default::default(),
                builder_index: 0,
                beacon_block_root: Hash256::ZERO,
                parent_beacon_block_root: Hash256::ZERO,
            },
            signature: XmssSignature::empty(),
        }
        .ssz_bytes_len()
    }
}

impl<E: EthSpec> SignedExecutionPayloadEnvelopePq022<E> {
    pub fn from_projection(
        projected: SignedExecutionPayloadEnvelopeGloas<E>,
        (execution_requests, signature): (ExecutionRequestsPq022<E>, XmssSignatureV022),
    ) -> Self {
        let message = projected.message;
        Self {
            message: ExecutionPayloadEnvelopePq022 {
                payload: message.payload,
                execution_requests,
                builder_index: message.builder_index,
                beacon_block_root: message.beacon_block_root,
                parent_beacon_block_root: message.parent_beacon_block_root,
            },
            signature,
        }
    }

    /// Shared payload storage separates the exact PQ authentication from its Gloas metadata.
    pub fn into_projection(
        self,
    ) -> (
        SignedExecutionPayloadEnvelopeGloas<E>,
        (ExecutionRequestsPq022<E>, XmssSignatureV022),
    ) {
        let message = self.message;
        let projected = SignedExecutionPayloadEnvelopeGloas {
            message: ExecutionPayloadEnvelopeGloas {
                payload: message.payload,
                execution_requests: message.execution_requests.common_requests(),
                builder_index: message.builder_index,
                beacon_block_root: message.beacon_block_root,
                parent_beacon_block_root: message.parent_beacon_block_root,
            },
            signature: Signature::empty(),
        };
        (projected, (message.execution_requests, self.signature))
    }

    pub fn min_size() -> usize {
        Self {
            message: ExecutionPayloadEnvelopePq022 {
                payload: ExecutionPayloadGloas::default(),
                execution_requests: Default::default(),
                builder_index: 0,
                beacon_block_root: Hash256::ZERO,
                parent_beacon_block_root: Hash256::ZERO,
            },
            signature: XmssSignatureV022::empty(),
        }
        .ssz_bytes_len()
    }
}

impl<E: EthSpec> SignedExecutionPayloadEnvelopeGloas<E> {
    /// Returns the minimum SSZ-encoded size (all variable-length fields empty).
    pub fn min_size() -> usize {
        Self {
            message: ExecutionPayloadEnvelopeGloas::empty(),
            signature: Signature::empty(),
        }
        .as_ssz_bytes()
        .len()
    }

    /// Returns the maximum SSZ-encoded size.
    #[allow(clippy::arithmetic_side_effects)]
    pub fn max_size() -> usize {
        // Signature is fixed-size, so the variable-length delta is entirely from the envelope.
        Self::min_size() + ExecutionPayloadEnvelopeGloas::<E>::max_size()
            - ExecutionPayloadEnvelopeGloas::<E>::min_size()
    }

    pub fn slot(&self) -> Slot {
        self.message.slot()
    }

    pub fn epoch(&self) -> Epoch {
        self.slot().epoch(E::slots_per_epoch())
    }

    pub fn beacon_block_root(&self) -> Hash256 {
        self.message.beacon_block_root
    }

    pub fn block_hash(&self) -> ExecutionBlockHash {
        self.message.payload.block_hash
    }

    /// Verify `self.signature`.
    pub fn verify_signature(
        &self,
        pubkey: &PublicKey,
        fork: &Fork,
        genesis_validators_root: Hash256,
        spec: &ChainSpec,
    ) -> bool {
        // Signed envelopes using the new BeaconBuilder domain per the spec:
        // https://github.com/ethereum/consensus-specs/blob/v1.7.0-alpha.1/specs/gloas/beacon-chain.md#new-verify_execution_payload_envelope_signature
        let domain = spec.get_domain(
            self.epoch(),
            Domain::BeaconBuilder,
            fork,
            genesis_validators_root,
        );

        let message = self.message.signing_root(domain);

        self.signature.verify(pubkey, message)
    }

    /// Verify `self.signature` using keys drawn from the beacon state.
    pub fn verify_signature_with_state(
        &self,
        state: &BeaconState<E>,
        spec: &ChainSpec,
    ) -> Result<bool, BeaconStateError> {
        // Ensure the state's epoch matches the message's epoch before determining the Fork.
        if self.epoch() != state.current_epoch() {
            return Err(BeaconStateError::SignedEnvelopeIncorrectEpoch {
                state_epoch: state.current_epoch(),
                envelope_epoch: self.epoch(),
            });
        }

        let pubkey_bytes =
            if self.message.builder_index == crate::consts::gloas::BUILDER_INDEX_SELF_BUILD {
                state.get_bls_validator_pubkey_bytes(
                    state.latest_block_header().proposer_index as usize,
                )?
            } else {
                state.get_bls_builder_pubkey_bytes(self.message.builder_index)?
            };
        let pubkey = pubkey_bytes.decompress()?;
        Ok(self.verify_signature(
            &pubkey,
            &state.fork(),
            state.genesis_validators_root(),
            spec,
        ))
    }
}

impl<E: EthSpec> SignedExecutionPayloadEnvelopeHezeCurrent<E> {
    /// Returns the minimum SSZ-encoded size (all variable-length fields empty).
    pub fn min_size() -> usize {
        Self {
            message: ExecutionPayloadEnvelopeHezeCurrent::empty(),
            signature: Signature::empty(),
        }
        .as_ssz_bytes()
        .len()
    }

    /// Returns the maximum SSZ-encoded size.
    #[allow(clippy::arithmetic_side_effects)]
    pub fn max_size() -> usize {
        // Signature is fixed-size, so the variable-length delta is entirely from the envelope.
        Self::min_size() + ExecutionPayloadEnvelopeHezeCurrent::<E>::max_size()
            - ExecutionPayloadEnvelopeHezeCurrent::<E>::min_size()
    }

    pub fn slot(&self) -> Slot {
        self.message.slot()
    }

    pub fn epoch(&self) -> Epoch {
        self.slot().epoch(E::slots_per_epoch())
    }

    pub fn beacon_block_root(&self) -> Hash256 {
        self.message.beacon_block_root
    }

    pub fn block_hash(&self) -> ExecutionBlockHash {
        self.message.payload.block_hash
    }

    /// Verify `self.signature`.
    pub fn verify_signature(
        &self,
        pubkey: &PublicKey,
        fork: &Fork,
        genesis_validators_root: Hash256,
        spec: &ChainSpec,
    ) -> bool {
        // Signed envelopes using the new BeaconBuilder domain per the spec:
        // https://github.com/ethereum/consensus-specs/blob/v1.7.0-alpha.1/specs/gloas/beacon-chain.md#new-verify_execution_payload_envelope_signature
        let domain = spec.get_domain(
            self.epoch(),
            Domain::BeaconBuilder,
            fork,
            genesis_validators_root,
        );

        let message = self.message.signing_root(domain);

        self.signature.verify(pubkey, message)
    }

    /// Verify `self.signature` using keys drawn from the beacon state.
    pub fn verify_signature_with_state(
        &self,
        state: &BeaconState<E>,
        spec: &ChainSpec,
    ) -> Result<bool, BeaconStateError> {
        // Ensure the state's epoch matches the message's epoch before determining the Fork.
        if self.epoch() != state.current_epoch() {
            return Err(BeaconStateError::SignedEnvelopeIncorrectEpoch {
                state_epoch: state.current_epoch(),
                envelope_epoch: self.epoch(),
            });
        }

        let pubkey_bytes =
            if self.message.builder_index == crate::consts::gloas::BUILDER_INDEX_SELF_BUILD {
                state.get_bls_validator_pubkey_bytes(
                    state.latest_block_header().proposer_index as usize,
                )?
            } else {
                state.get_bls_builder_pubkey_bytes(self.message.builder_index)?
            };
        let pubkey = pubkey_bytes.decompress()?;
        Ok(self.verify_signature(
            &pubkey,
            &state.fork(),
            state.genesis_validators_root(),
            spec,
        ))
    }
}

impl<E: EthSpec> crate::SignedExecutionPayloadEnvelopeEip8483<E> {
    pub fn from_projection(
        projected: SignedExecutionPayloadEnvelopeGloas<E>,
        requests: crate::ExecutionRequestsEip8483<E>,
    ) -> Self {
        let message = projected.message;
        Self {
            message: ExecutionPayloadEnvelopeEip8483 {
                payload: message.payload,
                execution_requests: requests,
                builder_index: message.builder_index,
                beacon_block_root: message.beacon_block_root,
                parent_beacon_block_root: message.parent_beacon_block_root,
            },
            signature: projected.signature,
        }
    }

    /// Separate common execution metadata from the exact seven-list signed message.
    /// The projection's signature must only be checked after restoring these requests.
    pub fn into_projection(
        self,
    ) -> (
        SignedExecutionPayloadEnvelopeGloas<E>,
        crate::ExecutionRequestsEip8483<E>,
    ) {
        let message = self.message;
        let projected = SignedExecutionPayloadEnvelopeGloas {
            message: ExecutionPayloadEnvelopeGloas {
                payload: message.payload,
                execution_requests: message.execution_requests.common_requests(),
                builder_index: message.builder_index,
                beacon_block_root: message.beacon_block_root,
                parent_beacon_block_root: message.parent_beacon_block_root,
            },
            signature: self.signature,
        };
        (projected, message.execution_requests)
    }

    /// Returns the minimum SSZ-encoded size (all variable-length fields empty).
    pub fn min_size() -> usize {
        Self {
            message: ExecutionPayloadEnvelopeEip8483::empty(),
            signature: Signature::empty(),
        }
        .as_ssz_bytes()
        .len()
    }

    /// Returns the maximum SSZ-encoded size.
    #[allow(clippy::arithmetic_side_effects)]
    pub fn max_size() -> usize {
        // Signature is fixed-size, so the variable-length delta is entirely from the envelope.
        Self::min_size() + ExecutionPayloadEnvelopeEip8483::<E>::max_size()
            - ExecutionPayloadEnvelopeEip8483::<E>::min_size()
    }

    pub fn slot(&self) -> Slot {
        self.message.slot()
    }

    pub fn epoch(&self) -> Epoch {
        self.slot().epoch(E::slots_per_epoch())
    }

    pub fn beacon_block_root(&self) -> Hash256 {
        self.message.beacon_block_root
    }

    pub fn block_hash(&self) -> ExecutionBlockHash {
        self.message.payload.block_hash
    }

    /// Verify `self.signature`.
    pub fn verify_signature(
        &self,
        pubkey: &PublicKey,
        fork: &Fork,
        genesis_validators_root: Hash256,
        spec: &ChainSpec,
    ) -> bool {
        // Signed envelopes using the new BeaconBuilder domain per the spec:
        // https://github.com/ethereum/consensus-specs/blob/v1.7.0-alpha.1/specs/gloas/beacon-chain.md#new-verify_execution_payload_envelope_signature
        let domain = spec.get_domain(
            self.epoch(),
            Domain::BeaconBuilder,
            fork,
            genesis_validators_root,
        );

        let message = self.message.signing_root(domain);

        self.signature.verify(pubkey, message)
    }

    /// Verify `self.signature` using keys drawn from the beacon state.
    pub fn verify_signature_with_state(
        &self,
        state: &BeaconState<E>,
        spec: &ChainSpec,
    ) -> Result<bool, BeaconStateError> {
        // Ensure the state's epoch matches the message's epoch before determining the Fork.
        if self.epoch() != state.current_epoch() {
            return Err(BeaconStateError::SignedEnvelopeIncorrectEpoch {
                state_epoch: state.current_epoch(),
                envelope_epoch: self.epoch(),
            });
        }

        let pubkey_bytes =
            if self.message.builder_index == crate::consts::gloas::BUILDER_INDEX_SELF_BUILD {
                state.get_bls_validator_pubkey_bytes(
                    state.latest_block_header().proposer_index as usize,
                )?
            } else {
                state.get_bls_builder_pubkey_bytes(self.message.builder_index)?
            };
        let pubkey = pubkey_bytes.decompress()?;
        Ok(self.verify_signature(
            &pubkey,
            &state.fork(),
            state.genesis_validators_root(),
            spec,
        ))
    }
}

impl<E: EthSpec> crate::SignedExecutionPayloadEnvelopeEip8483Current<E> {
    pub fn from_projection(
        projected: SignedExecutionPayloadEnvelopeGloas<E>,
        requests: crate::ExecutionRequestsEip8483Current<E>,
    ) -> Self {
        let message = projected.message;
        Self {
            message: ExecutionPayloadEnvelopeEip8483Current {
                payload: message.payload,
                execution_requests: requests,
                builder_index: message.builder_index,
                beacon_block_root: message.beacon_block_root,
                parent_beacon_block_root: message.parent_beacon_block_root,
            },
            signature: projected.signature,
        }
    }

    /// Separate common execution metadata from the exact seven-list signed message.
    /// The projection's signature must only be checked after restoring these requests.
    pub fn into_projection(
        self,
    ) -> (
        SignedExecutionPayloadEnvelopeGloas<E>,
        crate::ExecutionRequestsEip8483Current<E>,
    ) {
        let message = self.message;
        let projected = SignedExecutionPayloadEnvelopeGloas {
            message: ExecutionPayloadEnvelopeGloas {
                payload: message.payload,
                execution_requests: message.execution_requests.common_requests(),
                builder_index: message.builder_index,
                beacon_block_root: message.beacon_block_root,
                parent_beacon_block_root: message.parent_beacon_block_root,
            },
            signature: self.signature,
        };
        (projected, message.execution_requests)
    }

    /// Returns the minimum SSZ-encoded size (all variable-length fields empty).
    pub fn min_size() -> usize {
        Self {
            message: ExecutionPayloadEnvelopeEip8483Current::empty(),
            signature: Signature::empty(),
        }
        .as_ssz_bytes()
        .len()
    }

    /// Returns the maximum SSZ-encoded size.
    #[allow(clippy::arithmetic_side_effects)]
    pub fn max_size() -> usize {
        // Signature is fixed-size, so the variable-length delta is entirely from the envelope.
        Self::min_size() + ExecutionPayloadEnvelopeEip8483Current::<E>::max_size()
            - ExecutionPayloadEnvelopeEip8483Current::<E>::min_size()
    }

    pub fn slot(&self) -> Slot {
        self.message.slot()
    }

    pub fn epoch(&self) -> Epoch {
        self.slot().epoch(E::slots_per_epoch())
    }

    pub fn beacon_block_root(&self) -> Hash256 {
        self.message.beacon_block_root
    }

    pub fn block_hash(&self) -> ExecutionBlockHash {
        self.message.payload.block_hash
    }

    /// Verify `self.signature`.
    pub fn verify_signature(
        &self,
        pubkey: &PublicKey,
        fork: &Fork,
        genesis_validators_root: Hash256,
        spec: &ChainSpec,
    ) -> bool {
        // Signed envelopes using the new BeaconBuilder domain per the spec:
        // https://github.com/ethereum/consensus-specs/blob/v1.7.0-alpha.1/specs/gloas/beacon-chain.md#new-verify_execution_payload_envelope_signature
        let domain = spec.get_domain(
            self.epoch(),
            Domain::BeaconBuilder,
            fork,
            genesis_validators_root,
        );

        let message = self.message.signing_root(domain);

        self.signature.verify(pubkey, message)
    }

    /// Verify `self.signature` using keys drawn from the beacon state.
    pub fn verify_signature_with_state(
        &self,
        state: &BeaconState<E>,
        spec: &ChainSpec,
    ) -> Result<bool, BeaconStateError> {
        // Ensure the state's epoch matches the message's epoch before determining the Fork.
        if self.epoch() != state.current_epoch() {
            return Err(BeaconStateError::SignedEnvelopeIncorrectEpoch {
                state_epoch: state.current_epoch(),
                envelope_epoch: self.epoch(),
            });
        }

        let pubkey_bytes =
            if self.message.builder_index == crate::consts::gloas::BUILDER_INDEX_SELF_BUILD {
                state.get_bls_validator_pubkey_bytes(
                    state.latest_block_header().proposer_index as usize,
                )?
            } else {
                state.get_bls_builder_pubkey_bytes(self.message.builder_index)?
            };
        let pubkey = pubkey_bytes.decompress()?;
        Ok(self.verify_signature(
            &pubkey,
            &state.fork(),
            state.genesis_validators_root(),
            spec,
        ))
    }
}

/// The fixed fields of a Gloas execution payload.
///
/// Together with the body returned by `engine_getPayloadBodiesByHashV2`, these fields can be used
/// to reconstruct an `ExecutionPayloadGloas` without an additional execution-layer request.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Encode, Decode)]
#[serde(bound = "E: EthSpec")]
pub struct ExecutionPayloadHeaderGloas<E: EthSpec> {
    pub parent_hash: ExecutionBlockHash,
    #[serde(with = "serde_utils::address_hex")]
    pub fee_recipient: Address,
    pub state_root: Hash256,
    pub receipts_root: Hash256,
    #[serde(with = "ssz_types::serde_utils::hex_fixed_vec")]
    pub logs_bloom: FixedVector<u8, E::BytesPerLogsBloom>,
    pub prev_randao: Hash256,
    #[serde(with = "serde_utils::quoted_u64")]
    pub block_number: u64,
    #[serde(with = "serde_utils::quoted_u64")]
    pub gas_limit: u64,
    #[serde(with = "serde_utils::quoted_u64")]
    pub gas_used: u64,
    #[serde(with = "serde_utils::quoted_u64")]
    pub timestamp: u64,
    #[serde(with = "ssz_types::serde_utils::hex_var_list")]
    pub extra_data: VariableList<u8, E::MaxExtraDataBytes>,
    #[serde(with = "serde_utils::quoted_u256")]
    pub base_fee_per_gas: Uint256,
    pub block_hash: ExecutionBlockHash,
    #[serde(with = "serde_utils::quoted_u64")]
    pub blob_gas_used: u64,
    #[serde(with = "serde_utils::quoted_u64")]
    pub excess_blob_gas: u64,
    pub slot_number: Slot,
}

/// The prunable fields of a Gloas execution payload.
///
/// The remaining payload fields are retained in [`ExecutionPayloadHeaderGloas`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Encode, Decode)]
pub struct ExecutionPayloadBody<E: EthSpec> {
    pub transactions: ProgressiveTransactions,
    pub withdrawals: ProgressiveWithdrawals<E>,
    pub block_access_list: BlockAccessList,
}

impl<E: EthSpec> From<&ExecutionPayloadGloas<E>> for ExecutionPayloadBody<E> {
    fn from(payload: &ExecutionPayloadGloas<E>) -> Self {
        Self {
            transactions: payload.transactions.clone(),
            withdrawals: payload.withdrawals.clone(),
            block_access_list: payload.block_access_list.clone(),
        }
    }
}

impl<E: EthSpec> From<&ExecutionPayloadGloas<E>> for ExecutionPayloadHeaderGloas<E> {
    fn from(payload: &ExecutionPayloadGloas<E>) -> Self {
        Self {
            parent_hash: payload.parent_hash,
            fee_recipient: payload.fee_recipient,
            state_root: payload.state_root,
            receipts_root: payload.receipts_root,
            logs_bloom: payload.logs_bloom.clone(),
            prev_randao: payload.prev_randao,
            block_number: payload.block_number,
            gas_limit: payload.gas_limit,
            gas_used: payload.gas_used,
            timestamp: payload.timestamp,
            extra_data: payload.extra_data.clone(),
            base_fee_per_gas: payload.base_fee_per_gas,
            block_hash: payload.block_hash,
            blob_gas_used: payload.blob_gas_used,
            excess_blob_gas: payload.excess_blob_gas,
            slot_number: payload.slot_number,
        }
    }
}

impl<E: EthSpec> ExecutionPayloadHeaderGloas<E> {
    pub fn into_payload(
        self,
        transactions: ProgressiveTransactions,
        withdrawals: ProgressiveWithdrawals<E>,
        block_access_list: BlockAccessList,
    ) -> ExecutionPayloadGloas<E> {
        ExecutionPayloadGloas {
            parent_hash: self.parent_hash,
            fee_recipient: self.fee_recipient,
            state_root: self.state_root,
            receipts_root: self.receipts_root,
            logs_bloom: self.logs_bloom,
            prev_randao: self.prev_randao,
            block_number: self.block_number,
            gas_limit: self.gas_limit,
            gas_used: self.gas_used,
            timestamp: self.timestamp,
            extra_data: self.extra_data,
            base_fee_per_gas: self.base_fee_per_gas,
            block_hash: self.block_hash,
            transactions,
            withdrawals,
            blob_gas_used: self.blob_gas_used,
            excess_blob_gas: self.excess_blob_gas,
            block_access_list,
            slot_number: self.slot_number,
            dependency_proof: None,
        }
    }
}

/// The persistent fields of a signed execution payload envelope.
///
/// The execution payload body is stored separately and can be pruned after finalization. The
/// summary retains enough information to reconstruct the envelope from a body returned by the EL.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Encode, Decode)]
pub struct SignedExecutionPayloadEnvelopeSummary<E: EthSpec> {
    pub payload_header: ExecutionPayloadHeaderGloas<E>,
    pub execution_requests: ExecutionRequestsGloas<E>,
    pub builder_index: u64,
    pub beacon_block_root: Hash256,
    pub parent_beacon_block_root: Hash256,
    pub signature: Signature,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Encode, Decode)]
pub struct SignedExecutionPayloadEnvelopeSummaryHezeCurrent<E: EthSpec> {
    pub payload_header: ExecutionPayloadHeaderGloas<E>,
    pub execution_requests: ExecutionRequestsHezeCurrent<E>,
    pub builder_index: u64,
    pub beacon_block_root: Hash256,
    pub parent_beacon_block_root: Hash256,
    pub signature: Signature,
}

impl<E: EthSpec> From<&SignedExecutionPayloadEnvelopeGloas<E>>
    for SignedExecutionPayloadEnvelopeSummary<E>
{
    fn from(envelope: &SignedExecutionPayloadEnvelopeGloas<E>) -> Self {
        Self {
            payload_header: (&envelope.message.payload).into(),
            execution_requests: envelope.message.execution_requests.clone(),
            builder_index: envelope.message.builder_index,
            beacon_block_root: envelope.message.beacon_block_root,
            parent_beacon_block_root: envelope.message.parent_beacon_block_root,
            signature: envelope.signature.clone(),
        }
    }
}

impl<E: EthSpec> From<&SignedExecutionPayloadEnvelopeHezeCurrent<E>>
    for SignedExecutionPayloadEnvelopeSummaryHezeCurrent<E>
{
    fn from(envelope: &SignedExecutionPayloadEnvelopeHezeCurrent<E>) -> Self {
        Self {
            payload_header: (&envelope.message.payload).into(),
            execution_requests: envelope.message.execution_requests.clone(),
            builder_index: envelope.message.builder_index,
            beacon_block_root: envelope.message.beacon_block_root,
            parent_beacon_block_root: envelope.message.parent_beacon_block_root,
            signature: envelope.signature.clone(),
        }
    }
}

impl<E: EthSpec> SignedExecutionPayloadEnvelopeSummary<E> {
    pub fn block_hash(&self) -> ExecutionBlockHash {
        self.payload_header.block_hash
    }

    pub fn slot(&self) -> Slot {
        self.payload_header.slot_number
    }

    pub fn into_envelope(
        self,
        payload_body: ExecutionPayloadBody<E>,
    ) -> SignedExecutionPayloadEnvelopeGloas<E> {
        let payload = self.payload_header.into_payload(
            payload_body.transactions,
            payload_body.withdrawals,
            payload_body.block_access_list,
        );
        SignedExecutionPayloadEnvelopeGloas {
            message: ExecutionPayloadEnvelopeGloas {
                payload,
                execution_requests: self.execution_requests,
                builder_index: self.builder_index,
                beacon_block_root: self.beacon_block_root,
                parent_beacon_block_root: self.parent_beacon_block_root,
            },
            signature: self.signature,
        }
    }

    pub fn into_envelope_from_payload_body(
        self,
        transactions: ProgressiveTransactions,
        withdrawals: ProgressiveWithdrawals<E>,
        block_access_list: BlockAccessList,
    ) -> SignedExecutionPayloadEnvelopeGloas<E> {
        self.into_envelope(ExecutionPayloadBody {
            transactions,
            withdrawals,
            block_access_list,
        })
    }
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Encode, Decode)]
pub struct SignedExecutionPayloadEnvelopeSummaryEip8483<E: EthSpec> {
    pub payload_header: ExecutionPayloadHeaderGloas<E>,
    pub execution_requests: crate::ExecutionRequestsEip8483<E>,
    pub builder_index: u64,
    pub beacon_block_root: Hash256,
    pub parent_beacon_block_root: Hash256,
    pub signature: Signature,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Encode, Decode)]
pub struct SignedExecutionPayloadEnvelopeSummaryEip8483Current<E: EthSpec> {
    pub payload_header: ExecutionPayloadHeaderGloas<E>,
    pub execution_requests: crate::ExecutionRequestsEip8483Current<E>,
    pub builder_index: u64,
    pub beacon_block_root: Hash256,
    pub parent_beacon_block_root: Hash256,
    pub signature: Signature,
}

impl<E: EthSpec> From<&crate::SignedExecutionPayloadEnvelopeEip8483<E>>
    for SignedExecutionPayloadEnvelopeSummaryEip8483<E>
{
    fn from(envelope: &crate::SignedExecutionPayloadEnvelopeEip8483<E>) -> Self {
        Self {
            payload_header: (&envelope.message.payload).into(),
            execution_requests: envelope.message.execution_requests.clone(),
            builder_index: envelope.message.builder_index,
            beacon_block_root: envelope.message.beacon_block_root,
            parent_beacon_block_root: envelope.message.parent_beacon_block_root,
            signature: envelope.signature.clone(),
        }
    }
}

impl<E: EthSpec> From<&crate::SignedExecutionPayloadEnvelopeEip8483Current<E>>
    for SignedExecutionPayloadEnvelopeSummaryEip8483Current<E>
{
    fn from(envelope: &crate::SignedExecutionPayloadEnvelopeEip8483Current<E>) -> Self {
        Self {
            payload_header: (&envelope.message.payload).into(),
            execution_requests: envelope.message.execution_requests.clone(),
            builder_index: envelope.message.builder_index,
            beacon_block_root: envelope.message.beacon_block_root,
            parent_beacon_block_root: envelope.message.parent_beacon_block_root,
            signature: envelope.signature.clone(),
        }
    }
}

impl<E: EthSpec> SignedExecutionPayloadEnvelopeSummaryEip8483<E> {
    pub fn common_summary(&self) -> SignedExecutionPayloadEnvelopeSummary<E> {
        SignedExecutionPayloadEnvelopeSummary {
            payload_header: self.payload_header.clone(),
            execution_requests: self.execution_requests.common_requests(),
            builder_index: self.builder_index,
            beacon_block_root: self.beacon_block_root,
            parent_beacon_block_root: self.parent_beacon_block_root,
            signature: self.signature.clone(),
        }
    }

    pub fn block_hash(&self) -> ExecutionBlockHash {
        self.payload_header.block_hash
    }

    pub fn slot(&self) -> Slot {
        self.payload_header.slot_number
    }

    pub fn into_envelope(
        self,
        payload_body: ExecutionPayloadBody<E>,
    ) -> crate::SignedExecutionPayloadEnvelopeEip8483<E> {
        let payload = self.payload_header.into_payload(
            payload_body.transactions,
            payload_body.withdrawals,
            payload_body.block_access_list,
        );
        crate::SignedExecutionPayloadEnvelopeEip8483 {
            message: ExecutionPayloadEnvelopeEip8483 {
                payload,
                execution_requests: self.execution_requests,
                builder_index: self.builder_index,
                beacon_block_root: self.beacon_block_root,
                parent_beacon_block_root: self.parent_beacon_block_root,
            },
            signature: self.signature,
        }
    }

    pub fn into_envelope_from_payload_body(
        self,
        transactions: ProgressiveTransactions,
        withdrawals: ProgressiveWithdrawals<E>,
        block_access_list: BlockAccessList,
    ) -> crate::SignedExecutionPayloadEnvelopeEip8483<E> {
        self.into_envelope(ExecutionPayloadBody {
            transactions,
            withdrawals,
            block_access_list,
        })
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::Spec;

    ssz_and_tree_hash_tests!(SignedExecutionPayloadEnvelopeGloas<Spec>);

    #[test]
    fn eip8483_projection_restores_the_exact_bls_signed_message() {
        let keypair = crate::test_utils::generate_deterministic_keypair(0);
        let spec = ForkName::Eip8483.make_genesis_spec(Spec::default_spec());
        let fork = spec.fork_for_name(ForkName::Eip8483).unwrap();
        let genesis_root = Hash256::repeat_byte(7);
        let mut message = ExecutionPayloadEnvelopeEip8483::<Spec>::empty();
        message.execution_requests.builder_pq_registrations =
            ssz_types::ProgressiveVariableList::new(vec![crate::BuilderPqRegistrationRequest {
                source_address: Address::repeat_byte(1),
                builder_pubkey: keypair.pk.compress(),
                pq_data: Default::default(),
            }])
            .unwrap();
        let domain = spec.get_domain(Epoch::new(0), Domain::BeaconBuilder, &fork, genesis_root);
        let signature = keypair.sk.sign(message.signing_root(domain));
        let envelope = crate::SignedExecutionPayloadEnvelopeEip8483 { message, signature };
        assert!(envelope.verify_signature(&keypair.pk, &fork, genesis_root, &spec));
        let bytes = envelope.as_ssz_bytes();
        let (projected, requests) = envelope.into_projection();
        assert!(!projected.verify_signature(&keypair.pk, &fork, genesis_root, &spec));
        let restored =
            crate::SignedExecutionPayloadEnvelopeEip8483::from_projection(projected, requests);
        assert_eq!(restored.as_ssz_bytes(), bytes);
        assert!(restored.verify_signature(&keypair.pk, &fork, genesis_root, &spec));
    }
}

impl<E: EthSpec> ForkVersionDecode for SignedExecutionPayloadEnvelope<E> {
    fn from_ssz_bytes_by_fork(bytes: &[u8], fork: ForkName) -> Result<Self, ssz::DecodeError> {
        match fork {
            ForkName::Pq => SignedExecutionPayloadEnvelopePq::from_ssz_bytes(bytes).map(Self::Pq),
            ForkName::HezeCurrent => {
                SignedExecutionPayloadEnvelopeHezeCurrent::from_ssz_bytes(bytes)
                    .map(Self::HezeCurrent)
            }
            ForkName::Pq022 => {
                SignedExecutionPayloadEnvelopePq022::from_ssz_bytes(bytes).map(Self::Pq022)
            }
            ForkName::PqCurrent => {
                SignedExecutionPayloadEnvelopePqCurrent::from_ssz_bytes(bytes).map(Self::PqCurrent)
            }
            ForkName::Gloas | ForkName::Heze => {
                SignedExecutionPayloadEnvelopeGloas::from_ssz_bytes(bytes).map(Self::Gloas)
            }
            ForkName::Eip8483 => {
                SignedExecutionPayloadEnvelopeEip8483::from_ssz_bytes(bytes).map(Self::Eip8483)
            }
            ForkName::Eip8483Current => {
                SignedExecutionPayloadEnvelopeEip8483Current::from_ssz_bytes(bytes)
                    .map(Self::Eip8483Current)
            }
            _ => Err(ssz::DecodeError::BytesInvalid(format!(
                "unsupported fork for SignedExecutionPayloadEnvelope: {fork}"
            ))),
        }
    }
}

impl<'de, E: EthSpec> ContextDeserialize<'de, ForkName> for SignedExecutionPayloadEnvelope<E> {
    fn context_deserialize<D: Deserializer<'de>>(
        deserializer: D,
        fork: ForkName,
    ) -> Result<Self, D::Error> {
        match fork {
            ForkName::Pq => {
                SignedExecutionPayloadEnvelopePq::deserialize(deserializer).map(Self::Pq)
            }
            ForkName::HezeCurrent => {
                SignedExecutionPayloadEnvelopeHezeCurrent::deserialize(deserializer)
                    .map(Self::HezeCurrent)
            }
            ForkName::Pq022 => {
                SignedExecutionPayloadEnvelopePq022::deserialize(deserializer).map(Self::Pq022)
            }
            ForkName::PqCurrent => {
                SignedExecutionPayloadEnvelopePqCurrent::deserialize(deserializer)
                    .map(Self::PqCurrent)
            }
            ForkName::Gloas | ForkName::Heze => {
                SignedExecutionPayloadEnvelopeGloas::deserialize(deserializer).map(Self::Gloas)
            }
            ForkName::Eip8483 => {
                SignedExecutionPayloadEnvelopeEip8483::deserialize(deserializer).map(Self::Eip8483)
            }
            ForkName::Eip8483Current => {
                SignedExecutionPayloadEnvelopeEip8483Current::deserialize(deserializer)
                    .map(Self::Eip8483Current)
            }
            _ => Err(serde::de::Error::custom(format!(
                "unsupported fork for SignedExecutionPayloadEnvelope: {fork}"
            ))),
        }
    }
}

#[cfg(test)]
mod pq_tests {
    use super::*;
    use crate::Spec;

    ssz_and_tree_hash_tests!(SignedExecutionPayloadEnvelopePq<Spec>);
}
