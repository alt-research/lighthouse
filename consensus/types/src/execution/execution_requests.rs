use alloy_primitives::Bytes;
use context_deserialize::{ContextDeserialize, context_deserialize};
use educe::Educe;
use ethereum_hashing::{DynamicContext, Sha256Context};
use serde::{Deserialize, Deserializer, Serialize};
use ssz::{Decode, Encode};
use ssz_derive::{Decode, Encode};
use ssz_types::{ProgressiveVariableList, VariableList};
use superstruct::superstruct;
use tree_hash_derive::TreeHash;

use crate::{
    builder::{BuilderDepositRequest, BuilderExitRequest},
    consolidation::ConsolidationRequest,
    consts::pq::{
        BUILDER_PREREGISTRATION_REQUEST_TYPE, VALIDATOR_PREREGISTRATION_REQUEST_TYPE,
        VOLUNTARY_EXIT_REQUEST_TYPE,
    },
    core::{EthSpec, Hash256},
    deposit::DepositRequest,
    fork::{ForkName, ForkVersionDecode},
    pq::{BuilderPreregistrationRequest, ValidatorPreregistrationRequest, VoluntaryExitRequest},
    state::BeaconStateError,
    withdrawal::WithdrawalRequest,
};

pub type DepositRequests<E> =
    VariableList<DepositRequest, <E as EthSpec>::MaxDepositRequestsPerPayload>;
pub type WithdrawalRequests<E> =
    VariableList<WithdrawalRequest, <E as EthSpec>::MaxWithdrawalRequestsPerPayload>;
pub type ConsolidationRequests<E> =
    VariableList<ConsolidationRequest, <E as EthSpec>::MaxConsolidationRequestsPerPayload>;
pub type BuilderDepositRequests<E> =
    VariableList<BuilderDepositRequest, <E as EthSpec>::MaxBuilderDepositRequestsPerPayload>;
pub type BuilderExitRequests<E> =
    VariableList<BuilderExitRequest, <E as EthSpec>::MaxBuilderExitRequestsPerPayload>;

/// EIP-7685 execution requests.
///
/// The `Electra` variant is used from Electra through Fulu. The `Gloas` variant uses progressive
/// lists (EIP-7688) with decoder limits, except for deposit requests which are unbounded. The
/// builder request lists are new in Gloas (EIP-8282).
#[superstruct(
    variants(Electra, Gloas, Eip8483, Pq, HezeCurrent, Eip8483Current, PqCurrent, Pq022),
    ref_attributes(derive(Debug, PartialEq)),
    variant_attributes(
        derive(
            Default,
            Debug,
            Clone,
            Serialize,
            Deserialize,
            Encode,
            Decode,
            TreeHash,
            Educe,
        ),
        context_deserialize(ForkName),
        educe(PartialEq, Eq, Hash(bound(E: EthSpec))),
        serde(bound = "E: EthSpec"),
        cfg_attr(
            feature = "arbitrary",
            derive(arbitrary::Arbitrary),
            arbitrary(bound = "E: EthSpec"),
        ),
    ),
    specific_variant_attributes(
        Gloas(tree_hash(struct_behaviour = "progressive_container", active_fields(1, 1, 1, 1, 1))),
        Eip8483(tree_hash(struct_behaviour = "progressive_container", active_fields(1, 1, 1, 1, 1, 1, 1))),
        Pq(tree_hash(
            struct_behaviour = "progressive_container",
            active_fields(1, 1, 1, 1, 1, 0, 0, 1, 1, 1)
        )),
        HezeCurrent(tree_hash(struct_behaviour = "progressive_container", active_fields(1, 1, 1, 1, 1))),
        Eip8483Current(tree_hash(struct_behaviour = "progressive_container", active_fields(1, 1, 1, 1, 1, 1, 1))),
        PqCurrent(tree_hash(
            struct_behaviour = "progressive_container",
            active_fields(1, 1, 1, 1, 1, 1, 1, 1, 1, 1)
        )),
        Pq022(tree_hash(
            struct_behaviour = "progressive_container",
            active_fields(1, 1, 1, 1, 1, 1, 1, 1, 1, 1)
        ))),
    cast_error(
        ty = "BeaconStateError",
        expr = "BeaconStateError::IncorrectStateVariant"
    ),
    partial_getter_error(
        ty = "BeaconStateError",
        expr = "BeaconStateError::IncorrectStateVariant"
    )
)]
#[cfg_attr(
    feature = "arbitrary",
    derive(arbitrary::Arbitrary),
    arbitrary(bound = "E: EthSpec")
)]
#[derive(Debug, Clone, Serialize, Encode, TreeHash, Educe)]
#[educe(PartialEq, Eq, Hash(bound(E: EthSpec)))]
#[serde(bound = "E: EthSpec", untagged)]
#[ssz(enum_behaviour = "transparent")]
#[tree_hash(enum_behaviour = "transparent")]
pub struct ExecutionRequests<E: EthSpec> {
    #[superstruct(only(Electra), partial_getter(rename = "deposits_electra"))]
    pub deposits: DepositRequests<E>,
    #[superstruct(
        only(Gloas, Eip8483, Pq, HezeCurrent, Eip8483Current, PqCurrent, Pq022),
        partial_getter(rename = "deposits_gloas")
    )]
    pub deposits: ProgressiveVariableList<DepositRequest>,
    #[superstruct(only(Electra), partial_getter(rename = "withdrawals_electra"))]
    pub withdrawals: WithdrawalRequests<E>,
    #[superstruct(
        only(Gloas, Eip8483, Pq, HezeCurrent, Eip8483Current, PqCurrent, Pq022),
        partial_getter(rename = "withdrawals_gloas")
    )]
    pub withdrawals: ProgressiveVariableList<WithdrawalRequest, E::MaxWithdrawalRequestsPerPayload>,
    #[superstruct(only(Electra), partial_getter(rename = "consolidations_electra"))]
    pub consolidations: ConsolidationRequests<E>,
    #[superstruct(
        only(Gloas, Eip8483, Pq, HezeCurrent, Eip8483Current, PqCurrent, Pq022),
        partial_getter(rename = "consolidations_gloas")
    )]
    pub consolidations:
        ProgressiveVariableList<ConsolidationRequest, E::MaxConsolidationRequestsPerPayload>,
    // [New in Gloas:EIP8282] Builder request lists.
    #[superstruct(only(Gloas, Eip8483, Pq, HezeCurrent, Eip8483Current, PqCurrent, Pq022))]
    pub builder_deposits:
        ProgressiveVariableList<BuilderDepositRequest, E::MaxBuilderDepositRequestsPerPayload>,
    #[superstruct(only(Gloas, Eip8483, Pq, HezeCurrent, Eip8483Current, PqCurrent, Pq022))]
    pub builder_exits:
        ProgressiveVariableList<BuilderExitRequest, E::MaxBuilderExitRequestsPerPayload>,
    #[superstruct(only(Eip8483, Eip8483Current, PqCurrent, Pq022))]
    pub validator_pq_registrations:
        ProgressiveVariableList<crate::ValidatorPqRegistrationRequest, typenum::U1024>,
    #[superstruct(only(Eip8483))]
    pub builder_pq_registrations:
        ProgressiveVariableList<crate::BuilderPqRegistrationRequest, typenum::U16>,
    #[superstruct(
        only(Eip8483Current, PqCurrent, Pq022),
        partial_getter(rename = "builder_pq_registrations_current")
    )]
    pub builder_pq_registrations:
        ProgressiveVariableList<crate::BuilderPqRegistrationRequest, typenum::U1024>,
    #[superstruct(only(Pq, PqCurrent, Pq022))]
    pub validator_preregistrations: ProgressiveVariableList<
        ValidatorPreregistrationRequest,
        E::MaxValidatorPreregistrationRequestsPerPayload,
    >,
    #[superstruct(only(Pq, PqCurrent, Pq022))]
    pub builder_preregistrations: ProgressiveVariableList<
        BuilderPreregistrationRequest,
        E::MaxBuilderPreregistrationRequestsPerPayload,
    >,
    #[superstruct(only(Pq, PqCurrent, Pq022))]
    pub voluntary_exits:
        ProgressiveVariableList<VoluntaryExitRequest, E::MaxVoluntaryExitRequestsPerPayload>,
}

impl<'de, E: EthSpec> ContextDeserialize<'de, ForkName> for ExecutionRequests<E> {
    fn context_deserialize<D>(deserializer: D, context: ForkName) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        if context == ForkName::HezeCurrent {
            return ExecutionRequestsHezeCurrent::<E>::deserialize(deserializer)
                .map(Self::HezeCurrent);
        }
        if context == ForkName::Eip8483Current {
            return ExecutionRequestsEip8483Current::<E>::deserialize(deserializer)
                .map(Self::Eip8483Current);
        }
        if context == ForkName::PqCurrent {
            return ExecutionRequestsPqCurrent::<E>::deserialize(deserializer).map(Self::PqCurrent);
        }
        if context == ForkName::Eip8483 {
            ExecutionRequestsEip8483::deserialize(deserializer).map(Self::Eip8483)
        } else if context == ForkName::Pq {
            ExecutionRequestsPq::deserialize(deserializer).map(Self::Pq)
        } else if context.gloas_enabled() {
            ExecutionRequestsGloas::<E>::deserialize(deserializer)
                .map_err(serde::de::Error::custom)
                .map(ExecutionRequests::Gloas)
        } else {
            ExecutionRequestsElectra::<E>::deserialize(deserializer)
                .map_err(serde::de::Error::custom)
                .map(ExecutionRequests::Electra)
        }
    }
}

impl<E: EthSpec> ForkVersionDecode for ExecutionRequests<E> {
    /// SSZ decode with explicit fork variant.
    fn from_ssz_bytes_by_fork(bytes: &[u8], fork_name: ForkName) -> Result<Self, ssz::DecodeError> {
        match fork_name {
            ForkName::Base
            | ForkName::Altair
            | ForkName::Bellatrix
            | ForkName::Capella
            | ForkName::Deneb => Err(ssz::DecodeError::BytesInvalid(format!(
                "unsupported fork for ExecutionRequests: {fork_name}",
            ))),
            ForkName::Electra | ForkName::Fulu => {
                ExecutionRequestsElectra::from_ssz_bytes(bytes).map(Self::Electra)
            }
            ForkName::Gloas | ForkName::Heze | ForkName::HezeCurrent => {
                ExecutionRequestsGloas::from_ssz_bytes(bytes).map(Self::Gloas)
            }
            ForkName::Eip8483 => ExecutionRequestsEip8483::from_ssz_bytes(bytes).map(Self::Eip8483),
            ForkName::Eip8483Current => {
                ExecutionRequestsEip8483Current::from_ssz_bytes(bytes).map(Self::Eip8483Current)
            }
            ForkName::Pq => ExecutionRequestsPq::from_ssz_bytes(bytes).map(Self::Pq),
            ForkName::PqCurrent => {
                ExecutionRequestsPqCurrent::from_ssz_bytes(bytes).map(Self::PqCurrent)
            }
            ForkName::Pq022 => ExecutionRequestsPq022::from_ssz_bytes(bytes).map(Self::Pq022),
        }
    }
}

/// Build the EIP-7685 requests list from each request kind's `(request_type, is_empty, ssz_bytes)`.
fn build_execution_requests_list(encoded: Vec<(RequestType, bool, Vec<u8>)>) -> Vec<Bytes> {
    encoded
        .into_iter()
        .filter(|(_, is_empty, _)| !is_empty)
        .map(|(request_type, _, ssz_bytes)| {
            Bytes::from_iter([request_type.to_u8()].into_iter().chain(ssz_bytes))
        })
        .collect()
}

/// Generate the execution layer `requests_hash` based on EIP-7685:
/// `sha256(sha256(requests_0) ++ sha256(requests_1) ++ ...)`.
fn execution_requests_hash(requests_list: &[Bytes]) -> Hash256 {
    let mut hasher = DynamicContext::new();
    for request in requests_list {
        let mut request_hasher = DynamicContext::new();
        request_hasher.update(request);
        hasher.update(&request_hasher.finalize());
    }
    hasher.finalize().into()
}

impl<E: EthSpec> ExecutionRequests<E> {
    /// Forward-only conversion of all parent requests across current-profile forks.
    pub fn into_current_fork(self, target: ForkName) -> Result<Self, Box<Self>> {
        match (self, target) {
            (Self::Gloas(requests), ForkName::HezeCurrent) => {
                Ok(Self::HezeCurrent((&requests).into()))
            }
            (Self::Gloas(requests), ForkName::Eip8483Current) => Ok(Self::Eip8483Current(
                (&crate::ExecutionRequestsHezeCurrent::from(&requests)).into(),
            )),
            (Self::Gloas(requests), ForkName::PqCurrent) => Ok(Self::PqCurrent(
                (&crate::ExecutionRequestsHezeCurrent::from(&requests)).into(),
            )),
            (Self::Gloas(requests), ForkName::Pq022) => Ok(Self::Pq022(
                (&crate::ExecutionRequestsHezeCurrent::from(&requests)).into(),
            )),
            (Self::HezeCurrent(requests), ForkName::HezeCurrent) => Ok(Self::HezeCurrent(requests)),
            (Self::HezeCurrent(requests), ForkName::Eip8483Current) => {
                Ok(Self::Eip8483Current((&requests).into()))
            }
            (Self::HezeCurrent(requests), ForkName::PqCurrent) => {
                Ok(Self::PqCurrent((&requests).into()))
            }
            (Self::HezeCurrent(requests), ForkName::Pq022) => Ok(Self::Pq022((&requests).into())),
            (Self::Eip8483Current(requests), ForkName::Eip8483Current) => {
                Ok(Self::Eip8483Current(requests))
            }
            (Self::Eip8483Current(requests), ForkName::PqCurrent) => {
                Ok(Self::PqCurrent((&requests).into()))
            }
            (Self::Eip8483Current(requests), ForkName::Pq022) => {
                Ok(Self::Pq022((&requests).into()))
            }
            (Self::PqCurrent(requests), ForkName::PqCurrent) => Ok(Self::PqCurrent(requests)),
            (Self::Pq022(requests), ForkName::Pq022) => Ok(Self::Pq022(requests)),
            (requests, _) => Err(Box::new(requests)),
        }
    }

    /// Restore the native current-profile message from shared payload metadata.
    pub fn into_current_envelope(
        self,
        message: crate::ExecutionPayloadEnvelopeGloas<E>,
    ) -> Result<crate::ExecutionPayloadEnvelope<E>, Box<Self>> {
        macro_rules! restore {
            ($requests:expr, $variant:ident, $ty:ident) => {
                Ok(crate::ExecutionPayloadEnvelope::$variant(crate::$ty {
                    payload: message.payload,
                    execution_requests: $requests,
                    builder_index: message.builder_index,
                    beacon_block_root: message.beacon_block_root,
                    parent_beacon_block_root: message.parent_beacon_block_root,
                }))
            };
        }
        match self {
            Self::HezeCurrent(requests) => {
                restore!(requests, HezeCurrent, ExecutionPayloadEnvelopeHezeCurrent)
            }
            Self::Eip8483Current(requests) => restore!(
                requests,
                Eip8483Current,
                ExecutionPayloadEnvelopeEip8483Current
            ),
            Self::PqCurrent(requests) => {
                restore!(requests, PqCurrent, ExecutionPayloadEnvelopePqCurrent)
            }
            Self::Pq022(requests) => {
                restore!(requests, Pq022, ExecutionPayloadEnvelopePq022)
            }
            other => Err(Box::new(other)),
        }
    }
    /// Returns the encoding according to EIP-7685 to send to the execution layer over the engine
    /// api.
    pub fn get_execution_requests_list(&self) -> Vec<Bytes> {
        match self {
            Self::Electra(r) => r.get_execution_requests_list(),
            Self::Gloas(r) => r.get_execution_requests_list(),
            Self::HezeCurrent(r) => r.get_execution_requests_list(),
            Self::Eip8483(r) => r.get_execution_requests_list(),
            Self::Eip8483Current(r) => r.get_execution_requests_list(),
            Self::Pq(r) => r.get_execution_requests_list(),
            Self::PqCurrent(r) => r.get_execution_requests_list(),
            Self::Pq022(r) => r.get_execution_requests_list(),
        }
    }

    /// Generate the execution layer `requests_hash` based on EIP-7685.
    pub fn requests_hash(&self) -> Hash256 {
        execution_requests_hash(&self.get_execution_requests_list())
    }
}

impl<'a, E: EthSpec> ExecutionRequestsRef<'a, E> {
    pub fn tree_hash_root(&self) -> Hash256 {
        use tree_hash::TreeHash;
        match self {
            Self::Electra(r) => r.tree_hash_root(),
            Self::Gloas(r) => r.tree_hash_root(),
            Self::HezeCurrent(r) => r.tree_hash_root(),
            Self::Eip8483(r) => r.tree_hash_root(),
            Self::Eip8483Current(r) => r.tree_hash_root(),
            Self::Pq(r) => r.tree_hash_root(),
            Self::PqCurrent(r) => r.tree_hash_root(),
            Self::Pq022(r) => r.tree_hash_root(),
        }
    }

    /// Returns the encoding according to EIP-7685 to send to the execution layer over the engine
    /// api.
    pub fn get_execution_requests_list(&self) -> Vec<Bytes> {
        match self {
            Self::Electra(r) => r.get_execution_requests_list(),
            Self::Gloas(r) => r.get_execution_requests_list(),
            Self::HezeCurrent(r) => r.get_execution_requests_list(),
            Self::Eip8483(r) => r.get_execution_requests_list(),
            Self::Eip8483Current(r) => r.get_execution_requests_list(),
            Self::Pq(r) => r.get_execution_requests_list(),
            Self::PqCurrent(r) => r.get_execution_requests_list(),
            Self::Pq022(r) => r.get_execution_requests_list(),
        }
    }

    /// Generate the execution layer `requests_hash` based on EIP-7685.
    pub fn requests_hash(&self) -> Hash256 {
        execution_requests_hash(&self.get_execution_requests_list())
    }
}

impl<E: EthSpec> ExecutionRequestsElectra<E> {
    /// EIP-7685 requests list to send to the EL over the engine API.
    pub fn get_execution_requests_list(&self) -> Vec<Bytes> {
        build_execution_requests_list(vec![
            (
                RequestType::Deposit,
                self.deposits.is_empty(),
                self.deposits.as_ssz_bytes(),
            ),
            (
                RequestType::Withdrawal,
                self.withdrawals.is_empty(),
                self.withdrawals.as_ssz_bytes(),
            ),
            (
                RequestType::Consolidation,
                self.consolidations.is_empty(),
                self.consolidations.as_ssz_bytes(),
            ),
        ])
    }
}

impl<E: EthSpec> ExecutionRequestsGloas<E> {
    /// EIP-7685 requests list to send to the EL over the engine API.
    pub fn get_execution_requests_list(&self) -> Vec<Bytes> {
        build_execution_requests_list(vec![
            (
                RequestType::Deposit,
                self.deposits.is_empty(),
                self.deposits.as_ssz_bytes(),
            ),
            (
                RequestType::Withdrawal,
                self.withdrawals.is_empty(),
                self.withdrawals.as_ssz_bytes(),
            ),
            (
                RequestType::Consolidation,
                self.consolidations.is_empty(),
                self.consolidations.as_ssz_bytes(),
            ),
            // [New in Gloas:EIP8282]
            (
                RequestType::BuilderDeposit,
                self.builder_deposits.is_empty(),
                self.builder_deposits.as_ssz_bytes(),
            ),
            // [New in Gloas:EIP8282]
            (
                RequestType::BuilderExit,
                self.builder_exits.is_empty(),
                self.builder_exits.as_ssz_bytes(),
            ),
        ])
    }
}

impl<E: EthSpec> ExecutionRequestsHezeCurrent<E> {
    pub fn common_requests(&self) -> ExecutionRequestsGloas<E> {
        ExecutionRequestsGloas {
            deposits: self.deposits.clone(),
            withdrawals: self.withdrawals.clone(),
            consolidations: self.consolidations.clone(),
            builder_deposits: self.builder_deposits.clone(),
            builder_exits: self.builder_exits.clone(),
        }
    }

    /// EIP-7685 requests list to send to the EL over the engine API.
    pub fn get_execution_requests_list(&self) -> Vec<Bytes> {
        build_execution_requests_list(vec![
            (
                RequestType::Deposit,
                self.deposits.is_empty(),
                self.deposits.as_ssz_bytes(),
            ),
            (
                RequestType::Withdrawal,
                self.withdrawals.is_empty(),
                self.withdrawals.as_ssz_bytes(),
            ),
            (
                RequestType::Consolidation,
                self.consolidations.is_empty(),
                self.consolidations.as_ssz_bytes(),
            ),
            // [New in Gloas:EIP8282]
            (
                RequestType::BuilderDeposit,
                self.builder_deposits.is_empty(),
                self.builder_deposits.as_ssz_bytes(),
            ),
            // [New in Gloas:EIP8282]
            (
                RequestType::BuilderExit,
                self.builder_exits.is_empty(),
                self.builder_exits.as_ssz_bytes(),
            ),
        ])
    }
}

impl<E: EthSpec> From<&ExecutionRequestsGloas<E>> for ExecutionRequestsEip8483<E> {
    fn from(requests: &ExecutionRequestsGloas<E>) -> Self {
        Self {
            deposits: requests.deposits.clone(),
            withdrawals: requests.withdrawals.clone(),
            consolidations: requests.consolidations.clone(),
            builder_deposits: requests.builder_deposits.clone(),
            builder_exits: requests.builder_exits.clone(),
            validator_pq_registrations: Default::default(),
            builder_pq_registrations: Default::default(),
        }
    }
}

impl<E: EthSpec> ExecutionRequestsEip8483<E> {
    pub fn common_requests(&self) -> ExecutionRequestsGloas<E> {
        ExecutionRequestsGloas {
            deposits: self.deposits.clone(),
            withdrawals: self.withdrawals.clone(),
            consolidations: self.consolidations.clone(),
            builder_deposits: self.builder_deposits.clone(),
            builder_exits: self.builder_exits.clone(),
        }
    }

    /// EIP-7685 requests list to send to the EL over the engine API.
    pub fn get_execution_requests_list(&self) -> Vec<Bytes> {
        build_execution_requests_list(vec![
            (
                RequestType::Deposit,
                self.deposits.is_empty(),
                self.deposits.as_ssz_bytes(),
            ),
            (
                RequestType::Withdrawal,
                self.withdrawals.is_empty(),
                self.withdrawals.as_ssz_bytes(),
            ),
            (
                RequestType::Consolidation,
                self.consolidations.is_empty(),
                self.consolidations.as_ssz_bytes(),
            ),
            // [New in Gloas:EIP8282]
            (
                RequestType::BuilderDeposit,
                self.builder_deposits.is_empty(),
                self.builder_deposits.as_ssz_bytes(),
            ),
            // [New in Gloas:EIP8282]
            (
                RequestType::BuilderExit,
                self.builder_exits.is_empty(),
                self.builder_exits.as_ssz_bytes(),
            ),
            (
                RequestType::ValidatorPqRegistration,
                self.validator_pq_registrations.is_empty(),
                self.validator_pq_registrations.as_ssz_bytes(),
            ),
            (
                RequestType::BuilderPqRegistration,
                self.builder_pq_registrations.is_empty(),
                self.builder_pq_registrations.as_ssz_bytes(),
            ),
        ])
    }
}

impl<E: EthSpec> ExecutionRequestsEip8483Current<E> {
    pub fn common_requests(&self) -> ExecutionRequestsGloas<E> {
        ExecutionRequestsGloas {
            deposits: self.deposits.clone(),
            withdrawals: self.withdrawals.clone(),
            consolidations: self.consolidations.clone(),
            builder_deposits: self.builder_deposits.clone(),
            builder_exits: self.builder_exits.clone(),
        }
    }

    /// EIP-7685 requests list to send to the EL over the engine API.
    pub fn get_execution_requests_list(&self) -> Vec<Bytes> {
        build_execution_requests_list(vec![
            (
                RequestType::Deposit,
                self.deposits.is_empty(),
                self.deposits.as_ssz_bytes(),
            ),
            (
                RequestType::Withdrawal,
                self.withdrawals.is_empty(),
                self.withdrawals.as_ssz_bytes(),
            ),
            (
                RequestType::Consolidation,
                self.consolidations.is_empty(),
                self.consolidations.as_ssz_bytes(),
            ),
            // [New in Gloas:EIP8282]
            (
                RequestType::BuilderDeposit,
                self.builder_deposits.is_empty(),
                self.builder_deposits.as_ssz_bytes(),
            ),
            // [New in Gloas:EIP8282]
            (
                RequestType::BuilderExit,
                self.builder_exits.is_empty(),
                self.builder_exits.as_ssz_bytes(),
            ),
            (
                RequestType::ValidatorPqRegistration,
                self.validator_pq_registrations.is_empty(),
                self.validator_pq_registrations.as_ssz_bytes(),
            ),
            (
                RequestType::BuilderPqRegistration,
                self.builder_pq_registrations.is_empty(),
                self.builder_pq_registrations.as_ssz_bytes(),
            ),
        ])
    }
}

impl<E: EthSpec> ExecutionRequestsPq<E> {
    /// Project the common requests for shared execution-payload metadata. The
    /// three PQ-only request lists must be carried separately on the wire.
    pub fn common_requests(&self) -> ExecutionRequestsGloas<E> {
        ExecutionRequestsGloas {
            deposits: self.deposits.clone(),
            withdrawals: self.withdrawals.clone(),
            consolidations: self.consolidations.clone(),
            builder_deposits: self.builder_deposits.clone(),
            builder_exits: self.builder_exits.clone(),
        }
    }

    /// EIP-7685 requests list to send to the EL over the engine API.
    pub fn get_execution_requests_list(&self) -> Vec<Bytes> {
        build_execution_requests_list(vec![
            (
                RequestType::Deposit,
                self.deposits.is_empty(),
                self.deposits.as_ssz_bytes(),
            ),
            (
                RequestType::Withdrawal,
                self.withdrawals.is_empty(),
                self.withdrawals.as_ssz_bytes(),
            ),
            (
                RequestType::Consolidation,
                self.consolidations.is_empty(),
                self.consolidations.as_ssz_bytes(),
            ),
            // [New in Gloas:EIP8282]
            (
                RequestType::BuilderDeposit,
                self.builder_deposits.is_empty(),
                self.builder_deposits.as_ssz_bytes(),
            ),
            // [New in Gloas:EIP8282]
            (
                RequestType::BuilderExit,
                self.builder_exits.is_empty(),
                self.builder_exits.as_ssz_bytes(),
            ),
            (
                RequestType::ValidatorPreregistration,
                self.validator_preregistrations.is_empty(),
                self.validator_preregistrations.as_ssz_bytes(),
            ),
            (
                RequestType::BuilderPreregistration,
                self.builder_preregistrations.is_empty(),
                self.builder_preregistrations.as_ssz_bytes(),
            ),
            (
                RequestType::VoluntaryExit,
                self.voluntary_exits.is_empty(),
                self.voluntary_exits.as_ssz_bytes(),
            ),
        ])
    }
}

impl<E: EthSpec> ExecutionRequestsPqCurrent<E> {
    /// Project the common requests for shared execution-payload metadata. The
    /// three PQ-only request lists must be carried separately on the wire.
    pub fn common_requests(&self) -> ExecutionRequestsGloas<E> {
        ExecutionRequestsGloas {
            deposits: self.deposits.clone(),
            withdrawals: self.withdrawals.clone(),
            consolidations: self.consolidations.clone(),
            builder_deposits: self.builder_deposits.clone(),
            builder_exits: self.builder_exits.clone(),
        }
    }

    /// EIP-7685 requests list to send to the EL over the engine API.
    pub fn get_execution_requests_list(&self) -> Vec<Bytes> {
        build_execution_requests_list(vec![
            (
                RequestType::Deposit,
                self.deposits.is_empty(),
                self.deposits.as_ssz_bytes(),
            ),
            (
                RequestType::Withdrawal,
                self.withdrawals.is_empty(),
                self.withdrawals.as_ssz_bytes(),
            ),
            (
                RequestType::Consolidation,
                self.consolidations.is_empty(),
                self.consolidations.as_ssz_bytes(),
            ),
            // [New in Gloas:EIP8282]
            (
                RequestType::BuilderDeposit,
                self.builder_deposits.is_empty(),
                self.builder_deposits.as_ssz_bytes(),
            ),
            // [New in Gloas:EIP8282]
            (
                RequestType::BuilderExit,
                self.builder_exits.is_empty(),
                self.builder_exits.as_ssz_bytes(),
            ),
            (
                RequestType::ValidatorPqRegistration,
                self.validator_pq_registrations.is_empty(),
                self.validator_pq_registrations.as_ssz_bytes(),
            ),
            (
                RequestType::BuilderPqRegistration,
                self.builder_pq_registrations.is_empty(),
                self.builder_pq_registrations.as_ssz_bytes(),
            ),
            (
                RequestType::ValidatorPreregistration,
                self.validator_preregistrations.is_empty(),
                self.validator_preregistrations.as_ssz_bytes(),
            ),
            (
                RequestType::BuilderPreregistration,
                self.builder_preregistrations.is_empty(),
                self.builder_preregistrations.as_ssz_bytes(),
            ),
            (
                RequestType::VoluntaryExit,
                self.voluntary_exits.is_empty(),
                self.voluntary_exits.as_ssz_bytes(),
            ),
        ])
    }
}

impl<E: EthSpec> ExecutionRequestsPq022<E> {
    /// Project the common requests for shared execution-payload metadata. The
    /// three PQ-only request lists must be carried separately on the wire.
    pub fn common_requests(&self) -> ExecutionRequestsGloas<E> {
        ExecutionRequestsGloas {
            deposits: self.deposits.clone(),
            withdrawals: self.withdrawals.clone(),
            consolidations: self.consolidations.clone(),
            builder_deposits: self.builder_deposits.clone(),
            builder_exits: self.builder_exits.clone(),
        }
    }

    /// EIP-7685 requests list to send to the EL over the engine API.
    pub fn get_execution_requests_list(&self) -> Vec<Bytes> {
        build_execution_requests_list(vec![
            (
                RequestType::Deposit,
                self.deposits.is_empty(),
                self.deposits.as_ssz_bytes(),
            ),
            (
                RequestType::Withdrawal,
                self.withdrawals.is_empty(),
                self.withdrawals.as_ssz_bytes(),
            ),
            (
                RequestType::Consolidation,
                self.consolidations.is_empty(),
                self.consolidations.as_ssz_bytes(),
            ),
            // [New in Gloas:EIP8282]
            (
                RequestType::BuilderDeposit,
                self.builder_deposits.is_empty(),
                self.builder_deposits.as_ssz_bytes(),
            ),
            // [New in Gloas:EIP8282]
            (
                RequestType::BuilderExit,
                self.builder_exits.is_empty(),
                self.builder_exits.as_ssz_bytes(),
            ),
            (
                RequestType::ValidatorPqRegistration,
                self.validator_pq_registrations.is_empty(),
                self.validator_pq_registrations.as_ssz_bytes(),
            ),
            (
                RequestType::BuilderPqRegistration,
                self.builder_pq_registrations.is_empty(),
                self.builder_pq_registrations.as_ssz_bytes(),
            ),
            (
                RequestType::ValidatorPreregistration,
                self.validator_preregistrations.is_empty(),
                self.validator_preregistrations.as_ssz_bytes(),
            ),
            (
                RequestType::BuilderPreregistration,
                self.builder_preregistrations.is_empty(),
                self.builder_preregistrations.as_ssz_bytes(),
            ),
            (
                RequestType::VoluntaryExit,
                self.voluntary_exits.is_empty(),
                self.voluntary_exits.as_ssz_bytes(),
            ),
        ])
    }
}

impl<E: EthSpec> From<&ExecutionRequestsGloas<E>> for ExecutionRequestsPq<E> {
    fn from(requests: &ExecutionRequestsGloas<E>) -> Self {
        Self {
            deposits: requests.deposits.clone(),
            withdrawals: requests.withdrawals.clone(),
            consolidations: requests.consolidations.clone(),
            builder_deposits: requests.builder_deposits.clone(),
            builder_exits: requests.builder_exits.clone(),
            ..Self::default()
        }
    }
}

impl<E: EthSpec> From<&ExecutionRequestsEip8483<E>> for ExecutionRequestsPq<E> {
    fn from(requests: &ExecutionRequestsEip8483<E>) -> Self {
        Self {
            deposits: requests.deposits.clone(),
            withdrawals: requests.withdrawals.clone(),
            consolidations: requests.consolidations.clone(),
            builder_deposits: requests.builder_deposits.clone(),
            builder_exits: requests.builder_exits.clone(),
            ..Self::default()
        }
    }
}

impl<E: EthSpec> TryFrom<&ExecutionRequestsElectra<E>> for ExecutionRequestsGloas<E> {
    type Error = ssz_types::Error;

    /// Re-type the bounded (Electra) requests as the progressive Gloas variant.
    /// The Gloas-only builder request lists start empty.
    fn try_from(requests: &ExecutionRequestsElectra<E>) -> Result<Self, Self::Error> {
        Ok(Self {
            deposits: ProgressiveVariableList::new(requests.deposits.to_vec())?,
            withdrawals: ProgressiveVariableList::new(requests.withdrawals.to_vec())?,
            consolidations: ProgressiveVariableList::new(requests.consolidations.to_vec())?,
            builder_deposits: ProgressiveVariableList::default(),
            builder_exits: ProgressiveVariableList::default(),
        })
    }
}

impl<E: EthSpec> TryFrom<&ExecutionRequestsElectra<E>> for ExecutionRequestsHezeCurrent<E> {
    type Error = ssz_types::Error;

    /// Re-type the bounded (Electra) requests as the progressive Gloas variant.
    /// The Gloas-only builder request lists start empty.
    fn try_from(requests: &ExecutionRequestsElectra<E>) -> Result<Self, Self::Error> {
        Ok(Self {
            deposits: ProgressiveVariableList::new(requests.deposits.to_vec())?,
            withdrawals: ProgressiveVariableList::new(requests.withdrawals.to_vec())?,
            consolidations: ProgressiveVariableList::new(requests.consolidations.to_vec())?,
            builder_deposits: ProgressiveVariableList::default(),
            builder_exits: ProgressiveVariableList::default(),
        })
    }
}

impl<E: EthSpec> TryFrom<&ExecutionRequestsElectra<E>> for ExecutionRequestsEip8483<E> {
    type Error = ssz_types::Error;

    /// Re-type the bounded (Electra) requests as the progressive Gloas variant.
    /// The Gloas-only builder request lists start empty.
    fn try_from(requests: &ExecutionRequestsElectra<E>) -> Result<Self, Self::Error> {
        Ok(Self {
            deposits: ProgressiveVariableList::new(requests.deposits.to_vec())?,
            withdrawals: ProgressiveVariableList::new(requests.withdrawals.to_vec())?,
            consolidations: ProgressiveVariableList::new(requests.consolidations.to_vec())?,
            builder_deposits: ProgressiveVariableList::default(),
            builder_exits: ProgressiveVariableList::default(),
            validator_pq_registrations: ProgressiveVariableList::default(),
            builder_pq_registrations: ProgressiveVariableList::default(),
        })
    }
}

impl<E: EthSpec> TryFrom<&ExecutionRequestsElectra<E>> for ExecutionRequestsEip8483Current<E> {
    type Error = ssz_types::Error;

    /// Re-type the bounded (Electra) requests as the progressive Gloas variant.
    /// The Gloas-only builder request lists start empty.
    fn try_from(requests: &ExecutionRequestsElectra<E>) -> Result<Self, Self::Error> {
        Ok(Self {
            deposits: ProgressiveVariableList::new(requests.deposits.to_vec())?,
            withdrawals: ProgressiveVariableList::new(requests.withdrawals.to_vec())?,
            consolidations: ProgressiveVariableList::new(requests.consolidations.to_vec())?,
            builder_deposits: ProgressiveVariableList::default(),
            builder_exits: ProgressiveVariableList::default(),
            validator_pq_registrations: ProgressiveVariableList::default(),
            builder_pq_registrations: ProgressiveVariableList::default(),
        })
    }
}

/// The prefix types for `ExecutionRequest` objects.
#[derive(Debug, Copy, Clone)]
pub enum RequestType {
    Deposit,
    Withdrawal,
    Consolidation,
    BuilderDeposit,
    BuilderExit,
    ValidatorPqRegistration,
    BuilderPqRegistration,
    ValidatorPreregistration,
    BuilderPreregistration,
    VoluntaryExit,
}

impl RequestType {
    pub fn from_u8(prefix: u8) -> Option<Self> {
        match prefix {
            0 => Some(Self::Deposit),
            1 => Some(Self::Withdrawal),
            2 => Some(Self::Consolidation),
            3 => Some(Self::BuilderDeposit),
            4 => Some(Self::BuilderExit),
            5 => Some(Self::ValidatorPqRegistration),
            6 => Some(Self::BuilderPqRegistration),
            VALIDATOR_PREREGISTRATION_REQUEST_TYPE => Some(Self::ValidatorPreregistration),
            BUILDER_PREREGISTRATION_REQUEST_TYPE => Some(Self::BuilderPreregistration),
            VOLUNTARY_EXIT_REQUEST_TYPE => Some(Self::VoluntaryExit),
            _ => None,
        }
    }
    pub fn to_u8(&self) -> u8 {
        match self {
            Self::Deposit => 0,
            Self::Withdrawal => 1,
            Self::Consolidation => 2,
            Self::BuilderDeposit => 3,
            Self::BuilderExit => 4,
            Self::ValidatorPqRegistration => 5,
            Self::BuilderPqRegistration => 6,
            Self::ValidatorPreregistration => VALIDATOR_PREREGISTRATION_REQUEST_TYPE,
            Self::BuilderPreregistration => BUILDER_PREREGISTRATION_REQUEST_TYPE,
            Self::VoluntaryExit => VOLUNTARY_EXIT_REQUEST_TYPE,
        }
    }
}

#[cfg(test)]
mod electra_tests {
    use super::*;
    use crate::Spec;

    ssz_and_tree_hash_tests!(ExecutionRequestsElectra<Spec>);
}

#[cfg(test)]
mod gloas_tests {
    use super::*;
    use crate::Spec;

    ssz_and_tree_hash_tests!(ExecutionRequestsGloas<Spec>);
}

#[cfg(test)]
mod pq_tests {
    use super::*;
    use crate::Spec;

    ssz_and_tree_hash_tests!(ExecutionRequestsPq<Spec>);
}

impl<E: EthSpec> From<&ExecutionRequestsGloas<E>> for ExecutionRequestsHezeCurrent<E> {
    fn from(requests: &ExecutionRequestsGloas<E>) -> Self {
        Self {
            deposits: requests.deposits.clone(),
            withdrawals: requests.withdrawals.clone(),
            consolidations: requests.consolidations.clone(),
            builder_deposits: requests.builder_deposits.clone(),
            builder_exits: requests.builder_exits.clone(),
        }
    }
}

impl<E: EthSpec> From<&ExecutionRequestsHezeCurrent<E>> for ExecutionRequestsEip8483Current<E> {
    fn from(requests: &ExecutionRequestsHezeCurrent<E>) -> Self {
        Self {
            deposits: requests.deposits.clone(),
            withdrawals: requests.withdrawals.clone(),
            consolidations: requests.consolidations.clone(),
            builder_deposits: requests.builder_deposits.clone(),
            builder_exits: requests.builder_exits.clone(),
            ..Self::default()
        }
    }
}

impl<E: EthSpec> From<&ExecutionRequestsHezeCurrent<E>> for ExecutionRequestsPqCurrent<E> {
    fn from(requests: &ExecutionRequestsHezeCurrent<E>) -> Self {
        Self {
            deposits: requests.deposits.clone(),
            withdrawals: requests.withdrawals.clone(),
            consolidations: requests.consolidations.clone(),
            builder_deposits: requests.builder_deposits.clone(),
            builder_exits: requests.builder_exits.clone(),
            ..Self::default()
        }
    }
}

impl<E: EthSpec> From<&ExecutionRequestsHezeCurrent<E>> for ExecutionRequestsPq022<E> {
    fn from(requests: &ExecutionRequestsHezeCurrent<E>) -> Self {
        Self {
            deposits: requests.deposits.clone(),
            withdrawals: requests.withdrawals.clone(),
            consolidations: requests.consolidations.clone(),
            builder_deposits: requests.builder_deposits.clone(),
            builder_exits: requests.builder_exits.clone(),
            ..Self::default()
        }
    }
}

impl<E: EthSpec> From<&ExecutionRequestsEip8483Current<E>> for ExecutionRequestsPqCurrent<E> {
    fn from(requests: &ExecutionRequestsEip8483Current<E>) -> Self {
        Self {
            deposits: requests.deposits.clone(),
            withdrawals: requests.withdrawals.clone(),
            consolidations: requests.consolidations.clone(),
            builder_deposits: requests.builder_deposits.clone(),
            builder_exits: requests.builder_exits.clone(),
            validator_pq_registrations: requests.validator_pq_registrations.clone(),
            builder_pq_registrations: requests.builder_pq_registrations.clone(),
            ..Self::default()
        }
    }
}

impl<E: EthSpec> From<&ExecutionRequestsEip8483Current<E>> for ExecutionRequestsPq022<E> {
    fn from(requests: &ExecutionRequestsEip8483Current<E>) -> Self {
        Self {
            deposits: requests.deposits.clone(),
            withdrawals: requests.withdrawals.clone(),
            consolidations: requests.consolidations.clone(),
            builder_deposits: requests.builder_deposits.clone(),
            builder_exits: requests.builder_exits.clone(),
            validator_pq_registrations: requests.validator_pq_registrations.clone(),
            builder_pq_registrations: requests.builder_pq_registrations.clone(),
            ..Self::default()
        }
    }
}
