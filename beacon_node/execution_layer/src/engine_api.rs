use crate::engines::ForkchoiceState;
use crate::http::ENGINE_GET_PAYLOAD_BODIES_BY_HASH_V3;
use crate::http::{
    ENGINE_FORKCHOICE_UPDATED_V1, ENGINE_FORKCHOICE_UPDATED_V2, ENGINE_FORKCHOICE_UPDATED_V3,
    ENGINE_FORKCHOICE_UPDATED_V4, ENGINE_FORKCHOICE_UPDATED_V5, ENGINE_GET_BLOBS_V2,
    ENGINE_GET_BLOBS_V3, ENGINE_GET_BLOBS_V4, ENGINE_GET_CLIENT_VERSION_V1,
    ENGINE_GET_INCLUSION_LIST_PQ_V1, ENGINE_GET_INCLUSION_LIST_V1,
    ENGINE_GET_PAYLOAD_BODIES_BY_HASH_V1, ENGINE_GET_PAYLOAD_BODIES_BY_HASH_V2,
    ENGINE_GET_PAYLOAD_V1, ENGINE_GET_PAYLOAD_V2, ENGINE_GET_PAYLOAD_V3, ENGINE_GET_PAYLOAD_V4,
    ENGINE_GET_PAYLOAD_V5, ENGINE_GET_PAYLOAD_V6, ENGINE_GET_PAYLOAD_V8,
    ENGINE_NEW_PAYLOAD_PQ_IL_V1, ENGINE_NEW_PAYLOAD_PQ_IL_V2, ENGINE_NEW_PAYLOAD_V1,
    ENGINE_NEW_PAYLOAD_V2, ENGINE_NEW_PAYLOAD_V3, ENGINE_NEW_PAYLOAD_V4, ENGINE_NEW_PAYLOAD_V5,
    ENGINE_NEW_PAYLOAD_V6, ENGINE_NEW_PAYLOAD_V7_PQ8288, ENGINE_VERIFY_INCLUSION_LIST_PQ_V1,
};
use eth2::types::{
    BlobsBundle, SsePayloadAttributes, SsePayloadAttributesV1, SsePayloadAttributesV2,
    SsePayloadAttributesV3,
};
use http::deposit_methods::RpcError;
pub use json_structures::{JsonWithdrawal, TransitionConfigurationV1};
use pretty_reqwest_error::PrettyReqwestError;
use reqwest::StatusCode;
use serde::{Deserialize, Serialize};
use strum::IntoStaticStr;
use superstruct::superstruct;
pub use types::{
    Address, BeaconBlockRef, BlockAccessList, ConsolidationRequest, EthSpec, ExecutionBlockHash,
    ExecutionPayload, ExecutionPayloadHeader, ExecutionPayloadRef, ForkName, Hash256, Transactions,
    Uint256, Withdrawal, Withdrawals,
};
use types::{
    ExecutionPayloadBellatrix, ExecutionPayloadCapella, ExecutionPayloadDeneb,
    ExecutionPayloadElectra, ExecutionPayloadFulu, ExecutionPayloadGloas, ExecutionPayloadHeze,
    ExecutionRequests, KzgProofs, ProgressiveTransactions, ProgressiveWithdrawals,
};
use types::{GRAFFITI_BYTES_LEN, Graffiti};

pub mod auth;
pub mod http;
pub mod json_structures;
mod new_payload_request;

pub use new_payload_request::{
    NewPayloadRequest, NewPayloadRequestBellatrix, NewPayloadRequestCapella,
    NewPayloadRequestDeneb, NewPayloadRequestElectra, NewPayloadRequestFulu,
    NewPayloadRequestGloas, NewPayloadRequestHeze,
};

pub const LATEST_TAG: &str = "latest";

pub type PayloadId = [u8; 8];

#[derive(Debug)]
pub enum Error {
    HttpClient(PrettyReqwestError),
    Auth(auth::Error),
    BadResponse(String),
    RequestFailed(String),
    InvalidExecutePayloadResponse(&'static str),
    JsonRpc(RpcError),
    Json(serde_json::Error),
    ServerMessage { code: i64, message: String },
    Eip155Failure,
    IsSyncing,
    ExecutionBlockNotFound(ExecutionBlockHash),
    ExecutionHeadBlockNotFound,
    ParentHashEqualsBlockHash(ExecutionBlockHash),
    PayloadIdUnavailable,
    Ssz(ssz_types::Error),
    DeserializeWithdrawals(ssz_types::Error),
    DeserializeDepositRequests(ssz_types::Error),
    DeserializeWithdrawalRequests(ssz_types::Error),
    IncorrectStateVariant,
    RequiredMethodUnsupported(&'static str),
    UnsupportedForkVariant(String),
    InvalidClientVersion(String),
    TooManyConsolidationRequests(usize),
}

impl From<reqwest::Error> for Error {
    fn from(e: reqwest::Error) -> Self {
        if matches!(
            e.status(),
            Some(StatusCode::UNAUTHORIZED) | Some(StatusCode::FORBIDDEN)
        ) {
            Error::Auth(auth::Error::InvalidToken(e.to_string()))
        } else {
            Error::HttpClient(e.into())
        }
    }
}

impl From<serde_json::Error> for Error {
    fn from(e: serde_json::Error) -> Self {
        Error::Json(e)
    }
}

impl From<auth::Error> for Error {
    fn from(e: auth::Error) -> Self {
        Error::Auth(e)
    }
}

impl From<ssz_types::Error> for Error {
    fn from(e: ssz_types::Error) -> Self {
        Error::Ssz(e)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, IntoStaticStr)]
#[strum(serialize_all = "snake_case")]
pub enum PayloadStatusV1Status {
    Valid,
    Invalid,
    Syncing,
    Accepted,
    InvalidBlockHash,
}

#[derive(Clone, Debug, PartialEq)]
pub struct PayloadStatusV1 {
    pub status: PayloadStatusV1Status,
    pub latest_valid_hash: Option<ExecutionBlockHash>,
    pub validation_error: Option<String>,
    /// [New in Heze:EIP-7805] Populated by `engine_forkchoiceUpdatedV5` and `engine_newPayloadV6`.
    pub inclusion_list_satisfied: Option<bool>,
}

/// A `PayloadStatusV2` is a `PayloadStatusV1` that may carry a value
/// for the `inclusion_list_satisfied` field
pub type PayloadStatusV2 = PayloadStatusV1;

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
#[serde(untagged)]
pub enum BlockByNumberQuery<'a> {
    Tag(&'a str),
}

/// Representation of an exection block with enough detail to determine the terminal PoW block.
///
/// See `get_pow_block_hash_at_total_difficulty`.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExecutionBlock {
    #[serde(rename = "hash")]
    pub block_hash: ExecutionBlockHash,
    #[serde(rename = "number", with = "serde_utils::u64_hex_be")]
    pub block_number: u64,

    pub parent_hash: ExecutionBlockHash,
    pub total_difficulty: Option<Uint256>,
    #[serde(with = "serde_utils::u64_hex_be")]
    pub timestamp: u64,
}

impl ExecutionBlock {
    pub fn terminal_total_difficulty_reached(&self, terminal_total_difficulty: Uint256) -> bool {
        self.total_difficulty
            .is_none_or(|td| td >= terminal_total_difficulty)
    }
}

#[superstruct(
    variants(V1, V2, V3, V4, V5),
    variant_attributes(derive(Clone, Debug, Eq, Hash, PartialEq),),
    cast_error(ty = "Error", expr = "Error::IncorrectStateVariant"),
    partial_getter_error(ty = "Error", expr = "Error::IncorrectStateVariant")
)]
#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub struct PayloadAttributes {
    #[superstruct(getter(copy))]
    pub timestamp: u64,
    #[superstruct(getter(copy))]
    pub prev_randao: Hash256,
    #[superstruct(getter(copy))]
    pub suggested_fee_recipient: Address,
    #[superstruct(only(V2, V3, V4, V5))]
    pub withdrawals: Vec<Withdrawal>,
    #[superstruct(only(V3, V4, V5), partial_getter(copy))]
    pub parent_beacon_block_root: Hash256,
    #[superstruct(only(V4, V5), partial_getter(copy))]
    pub slot_number: u64,
    #[superstruct(only(V4, V5), partial_getter(copy))]
    pub target_gas_limit: u64,
    #[superstruct(only(V5))]
    pub inclusion_list_transactions: ProgressiveTransactions,
    #[superstruct(only(V5))]
    pub dependency_inclusion_materials: Option<Vec<types::NativeInclusionMaterial8288>>,
}

impl PayloadAttributes {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        timestamp: u64,
        prev_randao: Hash256,
        suggested_fee_recipient: Address,
        withdrawals: Option<Vec<Withdrawal>>,
        parent_beacon_block_root: Option<Hash256>,
        slot_number: Option<u64>,
        target_gas_limit: Option<u64>,
        inclusion_list_transactions: Option<ProgressiveTransactions>,
    ) -> Self {
        match (
            withdrawals,
            parent_beacon_block_root,
            slot_number,
            target_gas_limit,
            inclusion_list_transactions,
        ) {
            (
                Some(withdrawals),
                Some(parent_beacon_block_root),
                Some(slot_number),
                Some(target_gas_limit),
                Some(inclusion_list_transactions),
            ) => PayloadAttributes::V5(PayloadAttributesV5 {
                timestamp,
                prev_randao,
                suggested_fee_recipient,
                withdrawals,
                parent_beacon_block_root,
                slot_number,
                target_gas_limit,
                inclusion_list_transactions,
                dependency_inclusion_materials: None,
            }),
            (
                Some(withdrawals),
                Some(parent_beacon_block_root),
                Some(slot_number),
                Some(target_gas_limit),
                _,
            ) => PayloadAttributes::V4(PayloadAttributesV4 {
                timestamp,
                prev_randao,
                suggested_fee_recipient,
                withdrawals,
                parent_beacon_block_root,
                slot_number,
                target_gas_limit,
            }),
            (Some(withdrawals), Some(parent_beacon_block_root), _, _, _) => {
                PayloadAttributes::V3(PayloadAttributesV3 {
                    timestamp,
                    prev_randao,
                    suggested_fee_recipient,
                    withdrawals,
                    parent_beacon_block_root,
                })
            }
            (Some(withdrawals), None, _, _, _) => PayloadAttributes::V2(PayloadAttributesV2 {
                timestamp,
                prev_randao,
                suggested_fee_recipient,
                withdrawals,
            }),
            (None, _, _, _, _) => PayloadAttributes::V1(PayloadAttributesV1 {
                timestamp,
                prev_randao,
                suggested_fee_recipient,
            }),
        }
    }
}

impl From<PayloadAttributes> for SsePayloadAttributes {
    fn from(pa: PayloadAttributes) -> Self {
        match pa {
            PayloadAttributes::V1(PayloadAttributesV1 {
                timestamp,
                prev_randao,
                suggested_fee_recipient,
            }) => Self::V1(SsePayloadAttributesV1 {
                timestamp,
                prev_randao,
                suggested_fee_recipient,
            }),
            PayloadAttributes::V2(PayloadAttributesV2 {
                timestamp,
                prev_randao,
                suggested_fee_recipient,
                withdrawals,
            }) => Self::V2(SsePayloadAttributesV2 {
                timestamp,
                prev_randao,
                suggested_fee_recipient,
                withdrawals,
            }),
            PayloadAttributes::V3(PayloadAttributesV3 {
                timestamp,
                prev_randao,
                suggested_fee_recipient,
                withdrawals,
                parent_beacon_block_root,
            }) => Self::V3(SsePayloadAttributesV3 {
                timestamp,
                prev_randao,
                suggested_fee_recipient,
                withdrawals,
                parent_beacon_block_root,
            }),
            // V4 maps to V3 for SSE (slot_number/target_gas_limit are not part of the SSE spec)
            PayloadAttributes::V4(PayloadAttributesV4 {
                timestamp,
                prev_randao,
                suggested_fee_recipient,
                withdrawals,
                parent_beacon_block_root,
                slot_number: _,
                target_gas_limit: _,
            }) => Self::V3(SsePayloadAttributesV3 {
                timestamp,
                prev_randao,
                suggested_fee_recipient,
                withdrawals,
                parent_beacon_block_root,
            }),
            PayloadAttributes::V5(PayloadAttributesV5 {
                timestamp,
                prev_randao,
                suggested_fee_recipient,
                withdrawals,
                parent_beacon_block_root,
                slot_number: _,
                target_gas_limit: _,
                inclusion_list_transactions: _,
                dependency_inclusion_materials: _,
            }) => Self::V3(SsePayloadAttributesV3 {
                timestamp,
                prev_randao,
                suggested_fee_recipient,
                withdrawals,
                parent_beacon_block_root,
            }),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct ForkchoiceUpdatedResponse {
    pub payload_status: PayloadStatusV1,
    pub payload_id: Option<PayloadId>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ProposeBlindedBlockResponseStatus {
    Valid,
    Invalid,
    Syncing,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ProposeBlindedBlockResponse {
    pub status: ProposeBlindedBlockResponseStatus,
    pub latest_valid_hash: Option<Hash256>,
    pub validation_error: Option<String>,
}

#[superstruct(
    variants(
        Bellatrix,
        Capella,
        Deneb,
        Electra,
        Fulu,
        Gloas,
        Eip8483,
        Heze,
        HezeCurrent,
        Eip8483Current,
        PqCurrent,
        Pq022
    ),
    variant_attributes(derive(Clone, Debug, PartialEq),),
    cast_error(ty = "Error", expr = "Error::IncorrectStateVariant"),
    partial_getter_error(ty = "Error", expr = "Error::IncorrectStateVariant")
)]
#[derive(Clone, Debug, PartialEq)]
pub struct GetPayloadResponse<E: EthSpec> {
    #[superstruct(
        only(Bellatrix),
        partial_getter(rename = "execution_payload_bellatrix")
    )]
    pub execution_payload: ExecutionPayloadBellatrix<E>,
    #[superstruct(only(Capella), partial_getter(rename = "execution_payload_capella"))]
    pub execution_payload: ExecutionPayloadCapella<E>,
    #[superstruct(only(Deneb), partial_getter(rename = "execution_payload_deneb"))]
    pub execution_payload: ExecutionPayloadDeneb<E>,
    #[superstruct(only(Electra), partial_getter(rename = "execution_payload_electra"))]
    pub execution_payload: ExecutionPayloadElectra<E>,
    #[superstruct(only(Fulu), partial_getter(rename = "execution_payload_fulu"))]
    pub execution_payload: ExecutionPayloadFulu<E>,
    #[superstruct(
        only(Gloas, Eip8483, HezeCurrent, Eip8483Current, PqCurrent, Pq022),
        partial_getter(rename = "execution_payload_gloas")
    )]
    pub execution_payload: ExecutionPayloadGloas<E>,
    #[superstruct(only(Heze), partial_getter(rename = "execution_payload_heze"))]
    pub execution_payload: ExecutionPayloadHeze<E>,
    pub block_value: Uint256,
    #[superstruct(only(
        Deneb,
        Electra,
        Fulu,
        Gloas,
        Eip8483,
        Heze,
        HezeCurrent,
        Eip8483Current,
        PqCurrent,
        Pq022
    ))]
    pub blobs_bundle: BlobsBundle<E>,
    #[superstruct(
        only(
            Deneb,
            Electra,
            Fulu,
            Gloas,
            Eip8483,
            Heze,
            HezeCurrent,
            Eip8483Current,
            PqCurrent,
            Pq022
        ),
        partial_getter(copy)
    )]
    pub should_override_builder: bool,
    #[superstruct(
        only(Electra, Fulu),
        partial_getter(rename = "execution_requests_electra")
    )]
    pub requests: types::ExecutionRequestsElectra<E>,
    #[superstruct(only(Gloas, Heze), partial_getter(rename = "execution_requests_gloas"))]
    pub requests: types::ExecutionRequestsGloas<E>,
    #[superstruct(only(Eip8483), partial_getter(rename = "execution_requests_eip8483"))]
    pub requests: types::ExecutionRequestsEip8483<E>,
    #[superstruct(
        only(HezeCurrent),
        partial_getter(rename = "execution_requests_heze_current")
    )]
    pub requests: types::ExecutionRequestsHezeCurrent<E>,
    #[superstruct(
        only(Eip8483Current),
        partial_getter(rename = "execution_requests_eip8483_current")
    )]
    pub requests: types::ExecutionRequestsEip8483Current<E>,
    #[superstruct(
        only(PqCurrent),
        partial_getter(rename = "execution_requests_pq_current")
    )]
    pub requests: types::ExecutionRequestsPqCurrent<E>,
    #[superstruct(only(Pq022), partial_getter(rename = "execution_requests_pq022"))]
    pub requests: types::ExecutionRequestsPq022<E>,
}

impl<E: EthSpec> GetPayloadResponse<E> {
    pub fn fee_recipient(&self) -> Address {
        ExecutionPayloadRef::from(self.to_ref()).fee_recipient()
    }

    pub fn block_hash(&self) -> ExecutionBlockHash {
        ExecutionPayloadRef::from(self.to_ref()).block_hash()
    }

    pub fn block_number(&self) -> u64 {
        ExecutionPayloadRef::from(self.to_ref()).block_number()
    }
}

impl<'a, E: EthSpec> From<GetPayloadResponseRef<'a, E>> for ExecutionPayloadRef<'a, E> {
    fn from(response: GetPayloadResponseRef<'a, E>) -> Self {
        match response {
            GetPayloadResponseRef::Bellatrix(inner) => Self::Bellatrix(&inner.execution_payload),
            GetPayloadResponseRef::Capella(inner) => Self::Capella(&inner.execution_payload),
            GetPayloadResponseRef::Deneb(inner) => Self::Deneb(&inner.execution_payload),
            GetPayloadResponseRef::Electra(inner) => Self::Electra(&inner.execution_payload),
            GetPayloadResponseRef::Fulu(inner) => Self::Fulu(&inner.execution_payload),
            GetPayloadResponseRef::Gloas(inner) => Self::Gloas(&inner.execution_payload),
            GetPayloadResponseRef::Eip8483Current(inner) => Self::Gloas(&inner.execution_payload),
            GetPayloadResponseRef::HezeCurrent(inner) => Self::Gloas(&inner.execution_payload),
            GetPayloadResponseRef::PqCurrent(inner) => Self::Gloas(&inner.execution_payload),
            GetPayloadResponseRef::Pq022(inner) => Self::Gloas(&inner.execution_payload),
            GetPayloadResponseRef::Eip8483(inner) => Self::Gloas(&inner.execution_payload),
            GetPayloadResponseRef::Heze(inner) => Self::Heze(&inner.execution_payload),
        }
    }
}

impl<E: EthSpec> From<GetPayloadResponse<E>> for ExecutionPayload<E> {
    fn from(response: GetPayloadResponse<E>) -> Self {
        match response {
            GetPayloadResponse::Bellatrix(inner) => Self::Bellatrix(inner.execution_payload),
            GetPayloadResponse::Capella(inner) => Self::Capella(inner.execution_payload),
            GetPayloadResponse::Deneb(inner) => Self::Deneb(inner.execution_payload),
            GetPayloadResponse::Electra(inner) => Self::Electra(inner.execution_payload),
            GetPayloadResponse::Fulu(inner) => Self::Fulu(inner.execution_payload),
            GetPayloadResponse::Gloas(inner) => Self::Gloas(inner.execution_payload),
            GetPayloadResponse::Eip8483Current(inner) => Self::Gloas(inner.execution_payload),
            GetPayloadResponse::HezeCurrent(inner) => Self::Gloas(inner.execution_payload),
            GetPayloadResponse::PqCurrent(inner) => Self::Gloas(inner.execution_payload),
            GetPayloadResponse::Pq022(inner) => Self::Gloas(inner.execution_payload),
            GetPayloadResponse::Eip8483(inner) => Self::Gloas(inner.execution_payload),
            GetPayloadResponse::Heze(inner) => Self::Heze(inner.execution_payload),
        }
    }
}

impl<E: EthSpec> From<GetPayloadResponse<E>>
    for (
        ExecutionPayload<E>,
        Uint256,
        Option<BlobsBundle<E>>,
        Option<ExecutionRequests<E>>,
    )
{
    fn from(response: GetPayloadResponse<E>) -> Self {
        match response {
            GetPayloadResponse::Bellatrix(inner) => (
                ExecutionPayload::Bellatrix(inner.execution_payload),
                inner.block_value,
                None,
                None,
            ),
            GetPayloadResponse::Capella(inner) => (
                ExecutionPayload::Capella(inner.execution_payload),
                inner.block_value,
                None,
                None,
            ),
            GetPayloadResponse::Deneb(inner) => (
                ExecutionPayload::Deneb(inner.execution_payload),
                inner.block_value,
                Some(inner.blobs_bundle),
                None,
            ),
            GetPayloadResponse::Electra(inner) => (
                ExecutionPayload::Electra(inner.execution_payload),
                inner.block_value,
                Some(inner.blobs_bundle),
                Some(ExecutionRequests::Electra(inner.requests)),
            ),
            GetPayloadResponse::Fulu(inner) => (
                ExecutionPayload::Fulu(inner.execution_payload),
                inner.block_value,
                Some(inner.blobs_bundle),
                Some(ExecutionRequests::Electra(inner.requests)),
            ),
            GetPayloadResponse::Gloas(inner) => (
                ExecutionPayload::Gloas(inner.execution_payload),
                inner.block_value,
                Some(inner.blobs_bundle),
                Some(ExecutionRequests::Gloas(inner.requests)),
            ),
            GetPayloadResponse::Eip8483Current(inner) => (
                ExecutionPayload::Gloas(inner.execution_payload),
                inner.block_value,
                Some(inner.blobs_bundle),
                Some(ExecutionRequests::Eip8483Current(inner.requests)),
            ),
            GetPayloadResponse::HezeCurrent(inner) => (
                ExecutionPayload::Gloas(inner.execution_payload),
                inner.block_value,
                Some(inner.blobs_bundle),
                Some(ExecutionRequests::HezeCurrent(inner.requests)),
            ),
            GetPayloadResponse::PqCurrent(inner) => (
                ExecutionPayload::Gloas(inner.execution_payload),
                inner.block_value,
                Some(inner.blobs_bundle),
                Some(ExecutionRequests::PqCurrent(inner.requests)),
            ),
            GetPayloadResponse::Pq022(inner) => (
                ExecutionPayload::Gloas(inner.execution_payload),
                inner.block_value,
                Some(inner.blobs_bundle),
                Some(ExecutionRequests::Pq022(inner.requests)),
            ),
            GetPayloadResponse::Eip8483(inner) => (
                ExecutionPayload::Gloas(inner.execution_payload),
                inner.block_value,
                Some(inner.blobs_bundle),
                Some(ExecutionRequests::Eip8483(inner.requests)),
            ),
            GetPayloadResponse::Heze(inner) => (
                ExecutionPayload::Heze(inner.execution_payload),
                inner.block_value,
                Some(inner.blobs_bundle),
                Some(ExecutionRequests::Gloas(inner.requests)),
            ),
        }
    }
}

pub enum GetPayloadResponseType<E: EthSpec> {
    Full(GetPayloadResponse<E>),
    Blinded(GetPayloadResponse<E>),
}

impl<E: EthSpec> GetPayloadResponse<E> {
    pub fn execution_payload_ref(&self) -> ExecutionPayloadRef<'_, E> {
        self.to_ref().into()
    }
}

#[derive(Clone, Debug)]
pub struct ExecutionPayloadBodyV1<E: EthSpec> {
    pub transactions: Transactions<E>,
    pub withdrawals: Option<Withdrawals<E>>,
}

/// The execution payload body returned by `engine_getPayloadBodiesByHashV2`.
#[derive(Clone, Debug, PartialEq)]
pub struct ExecutionPayloadBodyV2<E: EthSpec> {
    pub transactions: ProgressiveTransactions,
    pub withdrawals: Option<ProgressiveWithdrawals<E>>,
    pub block_access_list: Option<BlockAccessList>,
    pub dependency_proof: Option<types::DependencyProof8288>,
}

impl<E: EthSpec> ExecutionPayloadBodyV1<E> {
    pub fn to_payload(
        self,
        header: ExecutionPayloadHeader<E>,
    ) -> Result<ExecutionPayload<E>, String> {
        match header {
            ExecutionPayloadHeader::Bellatrix(header) => {
                if self.withdrawals.is_some() {
                    return Err(format!(
                        "block {} is bellatrix but payload body has withdrawals",
                        header.block_hash
                    ));
                }
                Ok(ExecutionPayload::Bellatrix(ExecutionPayloadBellatrix {
                    parent_hash: header.parent_hash,
                    fee_recipient: header.fee_recipient,
                    state_root: header.state_root,
                    receipts_root: header.receipts_root,
                    logs_bloom: header.logs_bloom,
                    prev_randao: header.prev_randao,
                    block_number: header.block_number,
                    gas_limit: header.gas_limit,
                    gas_used: header.gas_used,
                    timestamp: header.timestamp,
                    extra_data: header.extra_data,
                    base_fee_per_gas: header.base_fee_per_gas,
                    block_hash: header.block_hash,
                    transactions: self.transactions,
                }))
            }
            ExecutionPayloadHeader::Capella(header) => {
                if let Some(withdrawals) = self.withdrawals {
                    Ok(ExecutionPayload::Capella(ExecutionPayloadCapella {
                        parent_hash: header.parent_hash,
                        fee_recipient: header.fee_recipient,
                        state_root: header.state_root,
                        receipts_root: header.receipts_root,
                        logs_bloom: header.logs_bloom,
                        prev_randao: header.prev_randao,
                        block_number: header.block_number,
                        gas_limit: header.gas_limit,
                        gas_used: header.gas_used,
                        timestamp: header.timestamp,
                        extra_data: header.extra_data,
                        base_fee_per_gas: header.base_fee_per_gas,
                        block_hash: header.block_hash,
                        transactions: self.transactions,
                        withdrawals,
                    }))
                } else {
                    Err(format!(
                        "block {} is capella but payload body doesn't have withdrawals",
                        header.block_hash
                    ))
                }
            }
            ExecutionPayloadHeader::Deneb(header) => {
                if let Some(withdrawals) = self.withdrawals {
                    Ok(ExecutionPayload::Deneb(ExecutionPayloadDeneb {
                        parent_hash: header.parent_hash,
                        fee_recipient: header.fee_recipient,
                        state_root: header.state_root,
                        receipts_root: header.receipts_root,
                        logs_bloom: header.logs_bloom,
                        prev_randao: header.prev_randao,
                        block_number: header.block_number,
                        gas_limit: header.gas_limit,
                        gas_used: header.gas_used,
                        timestamp: header.timestamp,
                        extra_data: header.extra_data,
                        base_fee_per_gas: header.base_fee_per_gas,
                        block_hash: header.block_hash,
                        transactions: self.transactions,
                        withdrawals,
                        blob_gas_used: header.blob_gas_used,
                        excess_blob_gas: header.excess_blob_gas,
                    }))
                } else {
                    Err(format!(
                        "block {} is post capella but payload body doesn't have withdrawals",
                        header.block_hash
                    ))
                }
            }
            ExecutionPayloadHeader::Electra(header) => {
                if let Some(withdrawals) = self.withdrawals {
                    Ok(ExecutionPayload::Electra(ExecutionPayloadElectra {
                        parent_hash: header.parent_hash,
                        fee_recipient: header.fee_recipient,
                        state_root: header.state_root,
                        receipts_root: header.receipts_root,
                        logs_bloom: header.logs_bloom,
                        prev_randao: header.prev_randao,
                        block_number: header.block_number,
                        gas_limit: header.gas_limit,
                        gas_used: header.gas_used,
                        timestamp: header.timestamp,
                        extra_data: header.extra_data,
                        base_fee_per_gas: header.base_fee_per_gas,
                        block_hash: header.block_hash,
                        transactions: self.transactions,
                        withdrawals,
                        blob_gas_used: header.blob_gas_used,
                        excess_blob_gas: header.excess_blob_gas,
                    }))
                } else {
                    Err(format!(
                        "block {} is post capella but payload body doesn't have withdrawals",
                        header.block_hash
                    ))
                }
            }
            ExecutionPayloadHeader::Fulu(header) => {
                if let Some(withdrawals) = self.withdrawals {
                    Ok(ExecutionPayload::Fulu(ExecutionPayloadFulu {
                        parent_hash: header.parent_hash,
                        fee_recipient: header.fee_recipient,
                        state_root: header.state_root,
                        receipts_root: header.receipts_root,
                        logs_bloom: header.logs_bloom,
                        prev_randao: header.prev_randao,
                        block_number: header.block_number,
                        gas_limit: header.gas_limit,
                        gas_used: header.gas_used,
                        timestamp: header.timestamp,
                        extra_data: header.extra_data,
                        base_fee_per_gas: header.base_fee_per_gas,
                        block_hash: header.block_hash,
                        transactions: self.transactions,
                        withdrawals,
                        blob_gas_used: header.blob_gas_used,
                        excess_blob_gas: header.excess_blob_gas,
                    }))
                } else {
                    Err(format!(
                        "block {} is post capella but payload body doesn't have withdrawals",
                        header.block_hash
                    ))
                }
            }
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct EngineCapabilities {
    pub new_payload_v1: bool,
    pub new_payload_v2: bool,
    pub new_payload_v3: bool,
    pub new_payload_v4: bool,
    pub new_payload_v5: bool,
    pub new_payload_v6: bool,
    pub new_payload_v7_pq8288: bool,
    pub new_payload_pq_il_v1: bool,
    pub new_payload_pq_il_v2: bool,
    pub get_inclusion_list_pq_v1: bool,
    pub verify_inclusion_list_pq_v1: bool,
    pub forkchoice_updated_v1: bool,
    pub forkchoice_updated_v2: bool,
    pub forkchoice_updated_v3: bool,
    pub forkchoice_updated_v4: bool,
    pub forkchoice_updated_v5: bool,
    pub get_payload_bodies_by_hash_v1: bool,
    pub get_payload_bodies_by_hash_v2: bool,
    pub get_payload_bodies_by_hash_v3: bool,
    pub get_payload_v1: bool,
    pub get_payload_v2: bool,
    pub get_payload_v3: bool,
    pub get_payload_v4: bool,
    pub get_payload_v5: bool,
    pub get_payload_v6: bool,
    pub get_payload_v8: bool,
    pub get_client_version_v1: bool,
    pub get_blobs_v2: bool,
    pub get_blobs_v3: bool,
    pub get_blobs_v4: bool,
    pub get_inclusion_list_v1: bool,
}

impl EngineCapabilities {
    pub fn to_response(&self) -> Vec<&str> {
        let mut response = Vec::new();
        if self.new_payload_v1 {
            response.push(ENGINE_NEW_PAYLOAD_V1);
        }
        if self.new_payload_v2 {
            response.push(ENGINE_NEW_PAYLOAD_V2);
        }
        if self.new_payload_v3 {
            response.push(ENGINE_NEW_PAYLOAD_V3);
        }
        if self.new_payload_v4 {
            response.push(ENGINE_NEW_PAYLOAD_V4);
        }
        if self.new_payload_pq_il_v2 {
            response.push(ENGINE_NEW_PAYLOAD_PQ_IL_V2);
        }
        if self.get_inclusion_list_pq_v1 {
            response.push(ENGINE_GET_INCLUSION_LIST_PQ_V1);
        }
        if self.verify_inclusion_list_pq_v1 {
            response.push(ENGINE_VERIFY_INCLUSION_LIST_PQ_V1);
        }
        if self.new_payload_pq_il_v1 {
            response.push(ENGINE_NEW_PAYLOAD_PQ_IL_V1);
        }
        if self.new_payload_v7_pq8288 {
            response.push(ENGINE_NEW_PAYLOAD_V7_PQ8288);
        }
        if self.get_payload_bodies_by_hash_v3 {
            response.push(ENGINE_GET_PAYLOAD_BODIES_BY_HASH_V3);
        }
        if self.get_payload_v8 {
            response.push(ENGINE_GET_PAYLOAD_V8);
        }
        if self.new_payload_v5 {
            response.push(ENGINE_NEW_PAYLOAD_V5);
        }
        if self.new_payload_v6 {
            response.push(ENGINE_NEW_PAYLOAD_V6);
        }
        if self.forkchoice_updated_v1 {
            response.push(ENGINE_FORKCHOICE_UPDATED_V1);
        }
        if self.forkchoice_updated_v2 {
            response.push(ENGINE_FORKCHOICE_UPDATED_V2);
        }
        if self.forkchoice_updated_v3 {
            response.push(ENGINE_FORKCHOICE_UPDATED_V3);
        }
        if self.forkchoice_updated_v4 {
            response.push(ENGINE_FORKCHOICE_UPDATED_V4);
        }
        if self.forkchoice_updated_v5 {
            response.push(ENGINE_FORKCHOICE_UPDATED_V5);
        }
        if self.get_payload_bodies_by_hash_v1 {
            response.push(ENGINE_GET_PAYLOAD_BODIES_BY_HASH_V1);
        }
        if self.get_payload_bodies_by_hash_v2 {
            response.push(ENGINE_GET_PAYLOAD_BODIES_BY_HASH_V2);
        }
        if self.get_payload_v1 {
            response.push(ENGINE_GET_PAYLOAD_V1);
        }
        if self.get_payload_v2 {
            response.push(ENGINE_GET_PAYLOAD_V2);
        }
        if self.get_payload_v3 {
            response.push(ENGINE_GET_PAYLOAD_V3);
        }
        if self.get_payload_v4 {
            response.push(ENGINE_GET_PAYLOAD_V4);
        }
        if self.get_payload_v5 {
            response.push(ENGINE_GET_PAYLOAD_V5);
        }
        if self.get_payload_v6 {
            response.push(ENGINE_GET_PAYLOAD_V6);
        }
        if self.get_client_version_v1 {
            response.push(ENGINE_GET_CLIENT_VERSION_V1);
        }
        if self.get_blobs_v2 {
            response.push(ENGINE_GET_BLOBS_V2);
        }
        if self.get_blobs_v3 {
            response.push(ENGINE_GET_BLOBS_V3);
        }
        if self.get_blobs_v4 {
            response.push(ENGINE_GET_BLOBS_V4);
        }
        if self.get_inclusion_list_v1 {
            response.push(ENGINE_GET_INCLUSION_LIST_V1);
        }

        response
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum ClientCode {
    Besu,
    EtherumJS,
    Erigon,
    GoEthereum,
    Grandine,
    Lighthouse,
    Lodestar,
    Nethermind,
    Nimbus,
    TrinExecution,
    Teku,
    Prysm,
    Reth,
    Unknown(String),
}

impl std::fmt::Display for ClientCode {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let s = match self {
            ClientCode::Besu => "BU",
            ClientCode::EtherumJS => "EJ",
            ClientCode::Erigon => "EG",
            ClientCode::GoEthereum => "GE",
            ClientCode::Grandine => "GR",
            ClientCode::Lighthouse => "LH",
            ClientCode::Lodestar => "LS",
            ClientCode::Nethermind => "NM",
            ClientCode::Nimbus => "NB",
            ClientCode::TrinExecution => "TE",
            ClientCode::Teku => "TK",
            ClientCode::Prysm => "PM",
            ClientCode::Reth => "RH",
            ClientCode::Unknown(code) => code,
        };
        write!(f, "{}", s)
    }
}

impl TryFrom<String> for ClientCode {
    type Error = String;

    fn try_from(code: String) -> Result<Self, Self::Error> {
        match code.as_str() {
            "BU" => Ok(Self::Besu),
            "EJ" => Ok(Self::EtherumJS),
            "EG" => Ok(Self::Erigon),
            "GE" => Ok(Self::GoEthereum),
            "GR" => Ok(Self::Grandine),
            "LH" => Ok(Self::Lighthouse),
            "LS" => Ok(Self::Lodestar),
            "NM" => Ok(Self::Nethermind),
            "NB" => Ok(Self::Nimbus),
            "TE" => Ok(Self::TrinExecution),
            "TK" => Ok(Self::Teku),
            "PM" => Ok(Self::Prysm),
            "RH" => Ok(Self::Reth),
            string => {
                if string.len() == 2 {
                    Ok(Self::Unknown(code))
                } else {
                    Err(format!("Invalid client code: {}", code))
                }
            }
        }
    }
}

#[derive(Clone, Debug)]
pub struct CommitPrefix(pub String);

impl TryFrom<String> for CommitPrefix {
    type Error = String;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        // Check if the input starts with '0x' and strip it if it does
        let commit_prefix = value.strip_prefix("0x").unwrap_or(&value);

        // Ensure length is exactly 8 characters after '0x' removal
        if commit_prefix.len() != 8 {
            return Err(
                "Input must be exactly 8 characters long (excluding any '0x' prefix)".to_string(),
            );
        }

        // Ensure all characters are valid hex digits
        if commit_prefix.chars().all(|c| c.is_ascii_hexdigit()) {
            Ok(CommitPrefix(commit_prefix.to_lowercase()))
        } else {
            Err("Input must contain only hexadecimal characters".to_string())
        }
    }
}

impl std::fmt::Display for CommitPrefix {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.0)
    }
}

#[derive(Clone, Debug)]
pub struct ClientVersionV1 {
    pub code: ClientCode,
    pub name: String,
    pub version: String,
    pub commit: CommitPrefix,
}

impl ClientVersionV1 {
    pub fn calculate_graffiti(
        &self,
        lighthouse_commit_prefix: CommitPrefix,
        validator_graffiti: Option<Graffiti>,
    ) -> Graffiti {
        let append_graffiti_full = format!(
            "{}{}LH{}",
            self.code,
            self.commit
                .0
                .get(..4)
                .unwrap_or(self.commit.0.as_str())
                .to_lowercase(),
            lighthouse_commit_prefix
                .0
                .get(..4)
                .unwrap_or("0000")
                .to_lowercase(),
        );

        // Implement the special case here:
        // https://hackmd.io/@wmoBhF17RAOH2NZ5bNXJVg/BJX2c9gja#SPECIAL-CASE-the-flexible-standard
        let append_graffiti_one_byte = format!(
            "{}{}LH{}",
            self.code,
            self.commit
                .0
                .get(..2)
                .unwrap_or(self.commit.0.as_str())
                .to_lowercase(),
            lighthouse_commit_prefix
                .0
                .get(..2)
                .unwrap_or("00")
                .to_lowercase(),
        );

        let append_graffiti_no_commit = format!("{}LH", self.code);
        let append_graffiti_only_el = format!("{}", self.code);

        let graffiti_string = if let Some(graffiti) = validator_graffiti {
            let graffiti_length = graffiti.as_utf8_lossy().len();
            let graffiti_str = graffiti.as_utf8_lossy();

            // 12 characters for append_graffiti_full, plus one character for spacing
            // that leaves user specified graffiti to be 32-12-1 = 19 characters max, i.e., <20
            if graffiti_length < 20 {
                format!("{} {}", graffiti_str, append_graffiti_full)
            // user-specified graffiti is between 20-23 characters
            } else if (20..24).contains(&graffiti_length) {
                format!("{} {}", graffiti_str, append_graffiti_one_byte)
            // user-specified graffiti is between 24-27 characters
            } else if (24..28).contains(&graffiti_length) {
                format!("{} {}", graffiti_str, append_graffiti_no_commit)
            // user-specified graffiti is between 28-29 characters
            } else if (28..30).contains(&graffiti_length) {
                format!("{} {}", graffiti_str, append_graffiti_only_el)
            // if user-specified graffiti is between 30-32 characters, append nothing
            } else {
                return graffiti;
            }
        } else {
            // if no validator_graffiti (user doesn't specify), use the full client version info graffiti
            append_graffiti_full
        };

        let mut graffiti_bytes = [0u8; GRAFFITI_BYTES_LEN];
        let bytes_to_copy = std::cmp::min(graffiti_string.len(), GRAFFITI_BYTES_LEN);
        graffiti_bytes[..bytes_to_copy]
            .copy_from_slice(&graffiti_string.as_bytes()[..bytes_to_copy]);

        Graffiti::from(graffiti_bytes)
    }
}

#[cfg(test)]
mod eip8483_getpayload_tests {
    use super::*;
    use ssz::Encode;
    use types::{BuilderPqRegistrationRequest, ExecutionRequestsEip8483, Spec};

    #[test]
    fn typed_response_keeps_registration_records_through_payload_normalization() {
        let requests = ExecutionRequestsEip8483::<Spec> {
            builder_pq_registrations: ssz_types::ProgressiveVariableList::new(vec![
                BuilderPqRegistrationRequest {
                    source_address: Address::repeat_byte(1),
                    builder_pubkey: bls::PublicKeyBytes::deserialize(&[2; 48]).unwrap(),
                    pq_data: alloy_primitives::FixedBytes::from([3; 32]),
                },
            ])
            .unwrap(),
            ..Default::default()
        };
        let typed = GetPayloadResponseEip8483 {
            execution_payload: ExecutionPayloadGloas::default(),
            block_value: Uint256::ZERO,
            blobs_bundle: BlobsBundle::default(),
            should_override_builder: false,
            requests: requests.clone(),
        };
        let (_, _, _, wire_requests): (ExecutionPayload<Spec>, _, _, _) =
            GetPayloadResponse::Eip8483(typed.clone()).into();
        assert_eq!(
            wire_requests.unwrap(),
            ExecutionRequests::Eip8483(requests.clone())
        );
        let proposal = crate::BlockProposalContentsGloas::try_from(typed).unwrap();
        assert_eq!(proposal.execution_requests, requests.common_requests());
        assert_eq!(
            proposal.eip8483_requests.unwrap().as_ssz_bytes(),
            requests.as_ssz_bytes()
        );
    }
    #[test]
    fn current_typed_responses_keep_legacy_registration_lists_above_the_historical_cap() {
        use ssz::Decode;
        let requests = types::ExecutionRequestsEip8483Current::<Spec>::from_ssz_bytes(
            &std::fs::read(std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(
                "../../consensus/types/tests/fixtures/eip8483-caps-2f2bf7128c/builders-17.ssz",
            ))
            .unwrap(),
        )
        .unwrap();
        let typed = GetPayloadResponseEip8483Current {
            execution_payload: ExecutionPayloadGloas::default(),
            block_value: Uint256::ZERO,
            blobs_bundle: BlobsBundle::default(),
            should_override_builder: false,
            requests: requests.clone(),
        };
        let (_, _, _, normalized): (ExecutionPayload<Spec>, _, _, _) =
            GetPayloadResponse::Eip8483Current(typed.clone()).into();
        assert_eq!(
            normalized,
            Some(ExecutionRequests::Eip8483Current(requests.clone()))
        );
        let proposal = crate::BlockProposalContentsGloas::try_from(typed).unwrap();
        assert_eq!(proposal.current_requests, normalized);
        let pq = types::ExecutionRequestsPqCurrent::from(&requests);
        assert_eq!(pq.builder_pq_registrations.len(), 17);
        let typed = GetPayloadResponsePqCurrent {
            execution_payload: ExecutionPayloadGloas::default(),
            block_value: Uint256::ZERO,
            blobs_bundle: BlobsBundle::default(),
            should_override_builder: false,
            requests: pq.clone(),
        };
        let (_, _, _, normalized): (ExecutionPayload<Spec>, _, _, _) =
            GetPayloadResponse::PqCurrent(typed.clone()).into();
        assert_eq!(normalized, Some(ExecutionRequests::PqCurrent(pq)));
        let proposal = crate::BlockProposalContentsGloas::try_from(typed).unwrap();
        assert_eq!(proposal.current_requests, normalized);
        assert_eq!(
            proposal
                .current_requests
                .unwrap()
                .to_ref()
                .get_execution_requests_list()[0][0],
            6
        );
    }
}
