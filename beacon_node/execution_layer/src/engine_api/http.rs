//! Contains an implementation of `EngineAPI` using the JSON-RPC API via HTTP.

use super::*;
use crate::auth::Auth;
use crate::json_structures::*;
use lighthouse_version::{COMMIT_PREFIX, VERSION};
use opentelemetry::global;
use opentelemetry_http::HeaderInjector;
use reqwest::header::{CONTENT_TYPE, HeaderMap};
use sensitive_url::SensitiveUrl;
use serde::de::DeserializeOwned;
use serde_json::json;
use std::collections::HashSet;
use std::sync::LazyLock;
use tokio::sync::Mutex;
use tracing::Span;
use tracing_opentelemetry::OpenTelemetrySpanExt;
use types::ProgressiveTransactions;

use std::time::{Duration, Instant};

pub use deposit_log::{DepositLog, Log};
pub use reqwest::Client;
use tracing::error;
use types::ColumnIndex;

const STATIC_ID: u32 = 1;
pub const JSONRPC_VERSION: &str = "2.0";

pub const RETURN_FULL_TRANSACTION_OBJECTS: bool = false;

pub const ETH_GET_BLOCK_BY_NUMBER: &str = "eth_getBlockByNumber";
pub const ETH_GET_BLOCK_BY_NUMBER_TIMEOUT: Duration = Duration::from_secs(1);

pub const ETH_SYNCING: &str = "eth_syncing";
pub const ETH_SYNCING_TIMEOUT: Duration = Duration::from_secs(1);

pub const ENGINE_NEW_PAYLOAD_V1: &str = "engine_newPayloadV1";
pub const ENGINE_NEW_PAYLOAD_V2: &str = "engine_newPayloadV2";
pub const ENGINE_NEW_PAYLOAD_V3: &str = "engine_newPayloadV3";
pub const ENGINE_NEW_PAYLOAD_V4: &str = "engine_newPayloadV4";
pub const ENGINE_NEW_PAYLOAD_V5: &str = "engine_newPayloadV5";
pub const ENGINE_NEW_PAYLOAD_PQ_IL_V1: &str = "engine_newPayloadPqIlV1";
pub const ENGINE_NEW_PAYLOAD_PQ_IL_V2: &str = "engine_newPayloadPqIlV2";
pub const ENGINE_GET_INCLUSION_LIST_PQ_V1: &str = "engine_getInclusionListPqV1";
pub const ENGINE_VERIFY_INCLUSION_LIST_PQ_V1: &str = "engine_verifyInclusionListPqV1";

pub const ENGINE_NEW_PAYLOAD_V7_PQ8288: &str = "engine_newPayloadV7";
pub const ENGINE_NEW_PAYLOAD_V6: &str = "engine_newPayloadV6";
pub const ENGINE_NEW_PAYLOAD_TIMEOUT: Duration = Duration::from_secs(8);

pub const ENGINE_GET_PAYLOAD_V1: &str = "engine_getPayloadV1";
pub const ENGINE_GET_PAYLOAD_V2: &str = "engine_getPayloadV2";
pub const ENGINE_GET_PAYLOAD_V3: &str = "engine_getPayloadV3";
pub const ENGINE_GET_PAYLOAD_V4: &str = "engine_getPayloadV4";
pub const ENGINE_GET_PAYLOAD_V5: &str = "engine_getPayloadV5";
pub const ENGINE_GET_PAYLOAD_V6: &str = "engine_getPayloadV6";
pub const ENGINE_GET_PAYLOAD_V8: &str = "engine_getPayloadV8";
pub const ENGINE_GET_PAYLOAD_TIMEOUT: Duration = Duration::from_secs(2);

pub const ENGINE_FORKCHOICE_UPDATED_V1: &str = "engine_forkchoiceUpdatedV1";
pub const ENGINE_FORKCHOICE_UPDATED_V2: &str = "engine_forkchoiceUpdatedV2";
pub const ENGINE_FORKCHOICE_UPDATED_V3: &str = "engine_forkchoiceUpdatedV3";
pub const ENGINE_FORKCHOICE_UPDATED_V4: &str = "engine_forkchoiceUpdatedV4";
pub const ENGINE_FORKCHOICE_UPDATED_V5: &str = "engine_forkchoiceUpdatedV5";
pub const ENGINE_FORKCHOICE_UPDATED_TIMEOUT: Duration = Duration::from_secs(8);

pub const ENGINE_GET_PAYLOAD_BODIES_BY_HASH_V1: &str = "engine_getPayloadBodiesByHashV1";
pub const ENGINE_GET_PAYLOAD_BODIES_BY_HASH_V2: &str = "engine_getPayloadBodiesByHashV2";
pub const ENGINE_GET_PAYLOAD_BODIES_BY_HASH_V3: &str = "engine_getPayloadBodiesByHashV3";
pub const ENGINE_GET_PAYLOAD_BODIES_TIMEOUT: Duration = Duration::from_secs(10);

pub const ENGINE_EXCHANGE_CAPABILITIES: &str = "engine_exchangeCapabilities";
pub const ENGINE_EXCHANGE_CAPABILITIES_TIMEOUT: Duration = Duration::from_secs(1);

pub const ENGINE_GET_CLIENT_VERSION_V1: &str = "engine_getClientVersionV1";
pub const ENGINE_GET_CLIENT_VERSION_TIMEOUT: Duration = Duration::from_secs(1);

pub const ENGINE_GET_BLOBS_V2: &str = "engine_getBlobsV2";
pub const ENGINE_GET_BLOBS_V3: &str = "engine_getBlobsV3";
pub const ENGINE_GET_BLOBS_V4: &str = "engine_getBlobsV4";
pub const ENGINE_GET_BLOBS_TIMEOUT: Duration = Duration::from_secs(1);

pub const ENGINE_GET_INCLUSION_LIST_V1: &str = "engine_getInclusionListV1";
pub const ENGINE_GET_INCLUSION_LIST_TIMEOUT: Duration = Duration::from_secs(1);
// Private native material may run the verifier/prover. Duty deadlines remain
// independently enforced by the caller; this is not aggregation SLA evidence.
pub const ENGINE_NATIVE_IL_MATERIAL_TIMEOUT: Duration = Duration::from_secs(8);

// Local transport budget for our material-profile builder, not a consensus
// validity rule. It covers the complete response before serde builds a Value.
const NATIVE_BUILDER_MAX_RESPONSE_BYTES: usize = 64 * 1024 * 1024;

#[cfg(test)]
mod native_response_tests;

/// This error is returned during a `chainId` call by Geth.
pub const EIP155_ERROR_STR: &str = "chain not synced beyond EIP-155 replay-protection fork block";
/// This code is returned by all clients when a method is not supported
/// (verified geth, nethermind, erigon, besu)
pub const METHOD_NOT_FOUND_CODE: i64 = -32601;

pub static LIGHTHOUSE_CAPABILITIES: &[&str] = &[
    ENGINE_NEW_PAYLOAD_V1,
    ENGINE_NEW_PAYLOAD_V2,
    ENGINE_NEW_PAYLOAD_V3,
    ENGINE_NEW_PAYLOAD_V4,
    ENGINE_NEW_PAYLOAD_V5,
    ENGINE_NEW_PAYLOAD_V7_PQ8288,
    ENGINE_NEW_PAYLOAD_PQ_IL_V1,
    ENGINE_NEW_PAYLOAD_PQ_IL_V2,
    ENGINE_GET_INCLUSION_LIST_PQ_V1,
    ENGINE_VERIFY_INCLUSION_LIST_PQ_V1,
    ENGINE_NEW_PAYLOAD_V6,
    ENGINE_GET_PAYLOAD_V1,
    ENGINE_GET_PAYLOAD_V2,
    ENGINE_GET_PAYLOAD_V3,
    ENGINE_GET_PAYLOAD_V4,
    ENGINE_GET_PAYLOAD_V5,
    ENGINE_GET_PAYLOAD_V6,
    ENGINE_GET_PAYLOAD_V8,
    ENGINE_FORKCHOICE_UPDATED_V1,
    ENGINE_FORKCHOICE_UPDATED_V2,
    ENGINE_FORKCHOICE_UPDATED_V3,
    ENGINE_FORKCHOICE_UPDATED_V4,
    ENGINE_FORKCHOICE_UPDATED_V5,
    ENGINE_GET_PAYLOAD_BODIES_BY_HASH_V1,
    ENGINE_GET_PAYLOAD_BODIES_BY_HASH_V2,
    ENGINE_GET_PAYLOAD_BODIES_BY_HASH_V3,
    ENGINE_GET_CLIENT_VERSION_V1,
    ENGINE_GET_BLOBS_V2,
    ENGINE_GET_BLOBS_V3,
    ENGINE_GET_BLOBS_V4,
    ENGINE_GET_INCLUSION_LIST_V1,
];

/// We opt to initialize the JsonClientVersionV1 rather than the ClientVersionV1
/// for two reasons:
/// 1. This saves the overhead of converting into Json for every engine call
/// 2. The Json version lacks error checking so we can avoid calling `unwrap()`
pub static LIGHTHOUSE_JSON_CLIENT_VERSION: LazyLock<JsonClientVersionV1> =
    LazyLock::new(|| JsonClientVersionV1 {
        code: ClientCode::Lighthouse.to_string(),
        name: "Lighthouse".to_string(),
        version: VERSION.replace("Lighthouse/", ""),
        commit: COMMIT_PREFIX.to_string(),
    });

/// Contains methods to convert arbitrary bytes to an ETH2 deposit contract object.
pub mod deposit_log {
    use bls::{PublicKeyBytes, SignatureBytes};
    use ssz::Decode;
    use state_processing::per_block_processing::signature_sets::deposit_pubkey_signature_message;
    use types::{ChainSpec, DepositData, Hash256};

    pub use eth2::lighthouse::DepositLog;

    /// The following constants define the layout of bytes in the deposit contract `DepositEvent`. The
    /// event bytes are formatted according to the  Ethereum ABI.
    const PUBKEY_START: usize = 192;
    const PUBKEY_LEN: usize = 48;
    const CREDS_START: usize = PUBKEY_START + 64 + 32;
    const CREDS_LEN: usize = 32;
    const AMOUNT_START: usize = CREDS_START + 32 + 32;
    const AMOUNT_LEN: usize = 8;
    const SIG_START: usize = AMOUNT_START + 32 + 32;
    const SIG_LEN: usize = 96;
    const INDEX_START: usize = SIG_START + 96 + 32;
    const INDEX_LEN: usize = 8;

    /// A reduced set of fields from an Eth1 contract log.
    #[derive(Debug, PartialEq, Clone)]
    pub struct Log {
        pub block_number: u64,
        pub data: Vec<u8>,
    }

    impl Log {
        /// Attempts to parse a raw `Log` from the deposit contract into a `DepositLog`.
        pub fn to_deposit_log(&self, spec: &ChainSpec) -> Result<DepositLog, String> {
            let bytes = &self.data;

            let pubkey = bytes
                .get(PUBKEY_START..PUBKEY_START + PUBKEY_LEN)
                .ok_or("Insufficient bytes for pubkey")?;
            let withdrawal_credentials = bytes
                .get(CREDS_START..CREDS_START + CREDS_LEN)
                .ok_or("Insufficient bytes for withdrawal credential")?;
            let amount = bytes
                .get(AMOUNT_START..AMOUNT_START + AMOUNT_LEN)
                .ok_or("Insufficient bytes for amount")?;
            let signature = bytes
                .get(SIG_START..SIG_START + SIG_LEN)
                .ok_or("Insufficient bytes for signature")?;
            let index = bytes
                .get(INDEX_START..INDEX_START + INDEX_LEN)
                .ok_or("Insufficient bytes for index")?;

            let deposit_data = DepositData {
                pubkey: PublicKeyBytes::from_ssz_bytes(pubkey)
                    .map_err(|e| format!("Invalid pubkey ssz: {:?}", e))?,
                withdrawal_credentials: Hash256::from_ssz_bytes(withdrawal_credentials)
                    .map_err(|e| format!("Invalid withdrawal_credentials ssz: {:?}", e))?,
                amount: u64::from_ssz_bytes(amount)
                    .map_err(|e| format!("Invalid amount ssz: {:?}", e))?,
                signature: SignatureBytes::from_ssz_bytes(signature)
                    .map_err(|e| format!("Invalid signature ssz: {:?}", e))?,
            };

            let signature_is_valid = deposit_pubkey_signature_message(&deposit_data, spec)
                .is_some_and(|(public_key, signature, msg)| signature.verify(&public_key, msg));

            Ok(DepositLog {
                deposit_data,
                block_number: self.block_number,
                index: u64::from_ssz_bytes(index)
                    .map_err(|e| format!("Invalid index ssz: {:?}", e))?,
                signature_is_valid,
            })
        }
    }

    #[cfg(test)]
    pub mod tests {
        use super::*;
        use types::{EthSpec, Spec};

        /// The data from a deposit event, using the v0.8.3 version of the deposit contract.
        pub const EXAMPLE_LOG: &[u8] = &[
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 160, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 1, 64, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 128, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 48, 167, 108, 6, 69, 88, 17,
            3, 51, 6, 4, 158, 232, 82, 248, 218, 2, 71, 219, 55, 102, 86, 125, 136, 203, 36, 77,
            64, 213, 43, 52, 175, 154, 239, 50, 142, 52, 201, 77, 54, 239, 0, 229, 22, 46, 139,
            120, 62, 240, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 32, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            8, 0, 64, 89, 115, 7, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 96, 140, 74, 175, 158, 209, 20, 206, 30, 63, 215, 238, 113, 60,
            132, 216, 211, 100, 186, 202, 71, 34, 200, 160, 225, 212, 213, 119, 88, 51, 80, 101,
            74, 2, 45, 78, 153, 12, 192, 44, 51, 77, 40, 10, 72, 246, 34, 193, 187, 22, 95, 4, 211,
            245, 224, 13, 162, 21, 163, 54, 225, 22, 124, 3, 56, 14, 81, 122, 189, 149, 250, 251,
            159, 22, 77, 94, 157, 197, 196, 253, 110, 201, 88, 193, 246, 136, 226, 221, 18, 113,
            232, 105, 100, 114, 103, 237, 189, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 8, 7, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        ];

        #[test]
        fn can_parse_example_log() {
            let log = Log {
                block_number: 42,
                data: EXAMPLE_LOG.to_vec(),
            };
            log.to_deposit_log(&Spec::default_spec())
                .expect("should decode log");
        }
    }
}

/// Contains subset of the HTTP JSON-RPC methods used to query an execution node for
/// state of the deposit contract.
pub mod deposit_methods {
    use super::Log;
    use crate::HttpJsonRpc;
    use serde::{Deserialize, Serialize};
    use serde_json::{Value, json};
    use std::fmt;
    use std::ops::Range;
    use std::str::FromStr;
    use std::time::Duration;
    use types::Hash256;

    /// `keccak("DepositEvent(bytes,bytes,bytes,bytes,bytes)")`
    pub const DEPOSIT_EVENT_TOPIC: &str =
        "0x649bbc62d0e31342afea4e5cd82d4049e7e1ee912fc0889aa790803be39038c5";
    /// `keccak("get_deposit_root()")[0..4]`
    pub const DEPOSIT_ROOT_FN_SIGNATURE: &str = "0xc5f2892f";
    /// `keccak("get_deposit_count()")[0..4]`
    pub const DEPOSIT_COUNT_FN_SIGNATURE: &str = "0x621fd130";

    /// Number of bytes in deposit contract deposit root response.
    pub const DEPOSIT_COUNT_RESPONSE_BYTES: usize = 96;
    /// Number of bytes in deposit contract deposit root (value only).
    pub const DEPOSIT_ROOT_BYTES: usize = 32;

    /// Represents an eth1 chain/network id.
    #[derive(Debug, PartialEq, Clone, Serialize, Deserialize)]
    pub enum Eth1Id {
        Mainnet,
        Custom(u64),
    }

    #[derive(Debug, PartialEq, Clone)]
    pub struct Block {
        pub hash: Hash256,
        pub timestamp: u64,
        pub number: u64,
    }

    /// Used to identify a block when querying the Eth1 node.
    #[derive(Clone, Copy)]
    pub enum BlockQuery {
        Number(u64),
        Hash(Hash256),
        Latest,
    }

    impl From<Eth1Id> for u64 {
        fn from(from: Eth1Id) -> u64 {
            match from {
                Eth1Id::Mainnet => 1,
                Eth1Id::Custom(id) => id,
            }
        }
    }

    impl From<u64> for Eth1Id {
        fn from(id: u64) -> Self {
            let into = |x: Eth1Id| -> u64 { x.into() };
            match id {
                id if id == into(Eth1Id::Mainnet) => Eth1Id::Mainnet,
                id => Eth1Id::Custom(id),
            }
        }
    }

    impl FromStr for Eth1Id {
        type Err = String;

        fn from_str(s: &str) -> Result<Self, Self::Err> {
            s.parse::<u64>()
                .map(Into::into)
                .map_err(|e| format!("Failed to parse eth1 network id {}", e))
        }
    }

    /// Represents an error received from a remote procecdure call.
    #[derive(Debug, Serialize, Deserialize)]
    pub enum RpcError {
        NoResultField,
        Eip155Error,
        InvalidJson(String),
        Error(String),
    }

    impl fmt::Display for RpcError {
        fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            match self {
                RpcError::NoResultField => write!(f, "No result field in response"),
                RpcError::Eip155Error => write!(f, "Not synced past EIP-155"),
                RpcError::InvalidJson(e) => write!(f, "Malformed JSON received: {}", e),
                RpcError::Error(s) => write!(f, "{}", s),
            }
        }
    }

    impl From<RpcError> for String {
        fn from(e: RpcError) -> String {
            e.to_string()
        }
    }

    /// Parses a `0x`-prefixed, **big-endian** hex string as a u64.
    ///
    /// Note: the JSON-RPC encodes integers as big-endian. The deposit contract uses little-endian.
    /// Therefore, this function is only useful for numbers encoded by the JSON RPC.
    ///
    /// E.g., `0x01 == 1`
    fn hex_to_u64_be(hex: &str) -> Result<u64, String> {
        u64::from_str_radix(strip_prefix(hex)?, 16)
            .map_err(|e| format!("Failed to parse hex as u64: {:?}", e))
    }

    /// Parses a `0x`-prefixed, big-endian hex string as bytes.
    ///
    /// E.g., `0x0102 == vec![1, 2]`
    fn hex_to_bytes(hex: &str) -> Result<Vec<u8>, String> {
        hex::decode(strip_prefix(hex)?)
            .map_err(|e| format!("Failed to parse hex as bytes: {:?}", e))
    }

    /// Removes the `0x` prefix from some bytes. Returns an error if the prefix is not present.
    fn strip_prefix(hex: &str) -> Result<&str, String> {
        if let Some(stripped) = hex.strip_prefix("0x") {
            Ok(stripped)
        } else {
            Err("Hex string did not start with `0x`".to_string())
        }
    }

    impl HttpJsonRpc {
        /// Get the eth1 chain id of the given endpoint.
        pub async fn get_chain_id(&self, timeout: Duration) -> Result<Eth1Id, String> {
            let chain_id: String = self
                .rpc_request("eth_chainId", json!([]), timeout)
                .await
                .map_err(|e| format!("eth_chainId call failed {:?}", e))?;
            hex_to_u64_be(chain_id.as_str()).map(|id| id.into())
        }

        /// Returns the current block number.
        pub async fn get_block_number(&self, timeout: Duration) -> Result<u64, String> {
            let response: String = self
                .rpc_request("eth_blockNumber", json!([]), timeout)
                .await
                .map_err(|e| format!("eth_blockNumber call failed {:?}", e))?;
            hex_to_u64_be(response.as_str())
                .map_err(|e| format!("Failed to get block number: {}", e))
        }

        /// Gets a block hash by block number.
        pub async fn get_block(
            &self,
            query: BlockQuery,
            timeout: Duration,
        ) -> Result<Block, String> {
            let (method, query_param) = match query {
                BlockQuery::Number(block_number) => {
                    ("eth_getBlockByNumber", format!("0x{:x}", block_number))
                }
                BlockQuery::Hash(block_hash) => ("eth_getBlockByHash", format!("{:?}", block_hash)),
                BlockQuery::Latest => ("eth_getBlockByNumber", "latest".to_string()),
            };
            let params = json!([
                query_param,
                false // do not return full tx objects.
            ]);

            let response: Value = self
                .rpc_request(method, params, timeout)
                .await
                .map_err(|e| format!("{} call failed {:?}", method, e))?;

            let hash: Vec<u8> = hex_to_bytes(
                response
                    .get("hash")
                    .ok_or("No hash for block")?
                    .as_str()
                    .ok_or("Block hash was not string")?,
            )?;
            let hash: Hash256 = if hash.len() == 32 {
                Hash256::from_slice(&hash)
            } else {
                return Err(format!("Block hash was not 32 bytes: {:?}", hash));
            };

            let timestamp = hex_to_u64_be(
                response
                    .get("timestamp")
                    .ok_or("No timestamp for block")?
                    .as_str()
                    .ok_or("Block timestamp was not string")?,
            )?;

            let number = hex_to_u64_be(
                response
                    .get("number")
                    .ok_or("No number for block")?
                    .as_str()
                    .ok_or("Block number was not string")?,
            )?;

            if number <= usize::MAX as u64 {
                Ok(Block {
                    hash,
                    timestamp,
                    number,
                })
            } else {
                Err(format!("Block number {} is larger than a usize", number))
            }
            .map_err(|e| format!("Failed to get block number: {}", e))
        }

        /// Returns the value of the `get_deposit_count()` call at the given `address` for the given
        /// `block_number`.
        ///
        /// Assumes that the `address` has the same ABI as the eth2 deposit contract.
        pub async fn get_deposit_count(
            &self,
            address: &str,
            block_number: u64,
            timeout: Duration,
        ) -> Result<Option<u64>, String> {
            let result = self
                .call(address, DEPOSIT_COUNT_FN_SIGNATURE, block_number, timeout)
                .await?;
            match result {
                None => Err("Deposit root response was none".to_string()),
                Some(bytes) => {
                    if bytes.is_empty() {
                        Ok(None)
                    } else if bytes.len() == DEPOSIT_COUNT_RESPONSE_BYTES {
                        let mut array = [0; 8];
                        array.copy_from_slice(&bytes[32 + 32..32 + 32 + 8]);
                        Ok(Some(u64::from_le_bytes(array)))
                    } else {
                        Err(format!(
                            "Deposit count response was not {} bytes: {:?}",
                            DEPOSIT_COUNT_RESPONSE_BYTES, bytes
                        ))
                    }
                }
            }
        }

        /// Returns the value of the `get_hash_tree_root()` call at the given `block_number`.
        ///
        /// Assumes that the `address` has the same ABI as the eth2 deposit contract.
        pub async fn get_deposit_root(
            &self,
            address: &str,
            block_number: u64,
            timeout: Duration,
        ) -> Result<Option<Hash256>, String> {
            let result = self
                .call(address, DEPOSIT_ROOT_FN_SIGNATURE, block_number, timeout)
                .await?;
            match result {
                None => Err("Deposit root response was none".to_string()),
                Some(bytes) => {
                    if bytes.is_empty() {
                        Ok(None)
                    } else if bytes.len() == DEPOSIT_ROOT_BYTES {
                        Ok(Some(Hash256::from_slice(&bytes)))
                    } else {
                        Err(format!(
                            "Deposit root response was not {} bytes: {:?}",
                            DEPOSIT_ROOT_BYTES, bytes
                        ))
                    }
                }
            }
        }

        /// Performs a instant, no-transaction call to the contract `address` with the given `0x`-prefixed
        /// `hex_data`.
        ///
        /// Returns bytes, if any.
        async fn call(
            &self,
            address: &str,
            hex_data: &str,
            block_number: u64,
            timeout: Duration,
        ) -> Result<Option<Vec<u8>>, String> {
            let params = json! ([
                {
                    "to": address,
                    "data": hex_data,
                },
                format!("0x{:x}", block_number)
            ]);

            let response: Option<String> = self
                .rpc_request("eth_call", params, timeout)
                .await
                .map_err(|e| format!("eth_call call failed {:?}", e))?;

            response.map(|s| hex_to_bytes(&s)).transpose()
        }

        /// Returns logs for the `DEPOSIT_EVENT_TOPIC`, for the given `address` in the given
        /// `block_height_range`.
        ///
        /// It's not clear from the Ethereum JSON-RPC docs if this range is inclusive or not.
        pub async fn get_deposit_logs_in_range(
            &self,
            address: &str,
            block_height_range: Range<u64>,
            timeout: Duration,
        ) -> Result<Vec<Log>, String> {
            let params = json! ([{
                "address": address,
                "topics": [DEPOSIT_EVENT_TOPIC],
                "fromBlock": format!("0x{:x}", block_height_range.start),
                "toBlock": format!("0x{:x}", block_height_range.end),
            }]);

            let response: Value = self
                .rpc_request("eth_getLogs", params, timeout)
                .await
                .map_err(|e| format!("eth_getLogs call failed {:?}", e))?;
            response
                .as_array()
                .cloned()
                .ok_or("'result' value was not an array")?
                .into_iter()
                .map(|value| {
                    let block_number = value
                        .get("blockNumber")
                        .ok_or("No block number field in log")?
                        .as_str()
                        .ok_or("Block number was not string")?;

                    let data = value
                        .get("data")
                        .ok_or("No block number field in log")?
                        .as_str()
                        .ok_or("Data was not string")?;

                    Ok(Log {
                        block_number: hex_to_u64_be(block_number)?,
                        data: hex_to_bytes(data)?,
                    })
                })
                .collect::<Result<Vec<Log>, String>>()
                .map_err(|e| format!("Failed to get logs in range: {}", e))
        }
    }
}

pub struct CachedResponse<T: Clone> {
    pub data: T,
    pub fetch_time: Instant,
}

impl<T: Clone> CachedResponse<T> {
    pub fn new(data: T) -> Self {
        Self {
            data,
            fetch_time: Instant::now(),
        }
    }

    pub fn data(&self) -> T {
        self.data.clone()
    }

    pub fn age(&self) -> Duration {
        Instant::now().duration_since(self.fetch_time)
    }

    /// returns `true` if the entry's age is >= age_limit
    pub fn older_than(&self, age_limit: Option<Duration>) -> bool {
        age_limit.is_some_and(|limit| self.age() >= limit)
    }
}

pub struct HttpJsonRpc {
    private_pq8288: bool,
    dependency8288: bool,
    public8288: bool,
    native_pq_il: bool,
    native_pq_material: bool,
    pub client: Client,
    pub url: SensitiveUrl,
    pub execution_timeout_multiplier: u32,
    pub engine_capabilities_cache: Mutex<Option<CachedResponse<EngineCapabilities>>>,
    pub engine_version_cache: Mutex<Option<CachedResponse<Vec<ClientVersionV1>>>>,
    auth: Option<Auth>,
}

impl HttpJsonRpc {
    pub fn new(
        url: SensitiveUrl,
        execution_timeout_multiplier: Option<u32>,
    ) -> Result<Self, Error> {
        Ok(Self {
            client: Client::builder().build()?,
            url,
            execution_timeout_multiplier: execution_timeout_multiplier.unwrap_or(1),
            engine_capabilities_cache: Mutex::new(None),
            engine_version_cache: Mutex::new(None),
            auth: None,
            private_pq8288: false,
            public8288: false,
            dependency8288: false,
            native_pq_il: false,
            native_pq_material: false,
        })
    }

    pub fn new_with_auth(
        url: SensitiveUrl,
        auth: Auth,
        execution_timeout_multiplier: Option<u32>,
    ) -> Result<Self, Error> {
        Ok(Self {
            client: Client::builder().build()?,
            url,
            execution_timeout_multiplier: execution_timeout_multiplier.unwrap_or(1),
            engine_capabilities_cache: Mutex::new(None),
            engine_version_cache: Mutex::new(None),
            auth: Some(auth),
            private_pq8288: false,
            public8288: false,
            dependency8288: false,
            native_pq_il: false,
            native_pq_material: false,
        })
    }

    /// Set the immutable private genesis protocol before sharing the client.
    pub fn is_private_pq8288(&self) -> bool {
        self.private_pq8288
    }

    pub fn has_dependency_proof_transport(&self) -> bool {
        self.private_pq8288 || self.dependency8288
    }

    pub fn with_consensus_profile(mut self, profile: types::ConsensusProfile) -> Self {
        self.private_pq8288 = profile.is_private_pq8288();
        self.dependency8288 = profile.is_dependency8288();
        self.public8288 = profile == types::ConsensusProfile::Public8288;
        self.native_pq_il = profile.is_pq022();
        self.native_pq_material = profile.requires_native_il_materials();
        self
    }

    fn native_builder_response_limit(&self, method: &str) -> Option<usize> {
        (self.native_pq_material
            && matches!(
                method,
                ENGINE_GET_PAYLOAD_V8
                    | ENGINE_NEW_PAYLOAD_PQ_IL_V2
                    | ENGINE_FORKCHOICE_UPDATED_V5
                    | ENGINE_GET_INCLUSION_LIST_PQ_V1
                    | ENGINE_VERIFY_INCLUSION_LIST_PQ_V1
                    | ENGINE_EXCHANGE_CAPABILITIES
            ))
        .then_some(NATIVE_BUILDER_MAX_RESPONSE_BYTES)
    }

    pub async fn rpc_request<D: DeserializeOwned>(
        &self,
        method: &str,
        params: serde_json::Value,
        timeout: Duration,
    ) -> Result<D, Error> {
        let body = JsonRequestBody {
            jsonrpc: JSONRPC_VERSION,
            method,
            params,
            id: json!(STATIC_ID),
        };

        let mut request = self
            .client
            .post(self.url.expose_full().clone())
            .timeout(timeout)
            .header(CONTENT_TYPE, "application/json")
            .json(&body);

        // Generate and add a jwt token to the header if auth is defined.
        if let Some(auth) = &self.auth {
            request = request.bearer_auth(auth.generate_token()?);
        };

        // Inject the current span's trace context as a `traceparent` header.
        let context = Span::current().context();
        let mut headers = HeaderMap::new();
        global::get_text_map_propagator(|propagator| {
            propagator.inject_context(&context, &mut HeaderInjector(&mut headers))
        });
        request = request.headers(headers);

        let response = request.send().await?.error_for_status()?;
        let body: JsonResponseBody = if let Some(limit) = self.native_builder_response_limit(method)
        {
            read_bounded_json_response(response, limit).await?
        } else {
            response.json().await?
        };

        match (body.result, body.error) {
            (result, None) => serde_json::from_value(result).map_err(Into::into),
            (_, Some(error)) => {
                if error.message.contains(EIP155_ERROR_STR) {
                    Err(Error::Eip155Failure)
                } else {
                    Err(Error::ServerMessage {
                        code: error.code,
                        message: error.message,
                    })
                }
            }
        }
    }
}

// Read errors, truncation and local budget exhaustion remain transport errors.
// In particular they cannot manufacture an execution INVALID or IL verdict.
async fn read_bounded_json_response(
    mut response: reqwest::Response,
    limit: usize,
) -> Result<JsonResponseBody, Error> {
    let too_large =
        || Error::BadResponse("native builder Engine response exceeds local byte budget".into());
    if response
        .content_length()
        .is_some_and(|length| length > limit as u64)
    {
        return Err(too_large());
    }
    let mut bytes = Vec::new();
    while let Some(chunk) = response.chunk().await? {
        if chunk.len() > limit.saturating_sub(bytes.len()) {
            return Err(too_large());
        }
        bytes.extend_from_slice(&chunk);
    }
    serde_json::from_slice(&bytes).map_err(Into::into)
}

impl std::fmt::Display for HttpJsonRpc {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}, auth={}", self.url, self.auth.is_some())
    }
}

impl HttpJsonRpc {
    pub async fn upcheck(&self) -> Result<(), Error> {
        let result: serde_json::Value = self
            .rpc_request(
                ETH_SYNCING,
                json!([]),
                ETH_SYNCING_TIMEOUT * self.execution_timeout_multiplier,
            )
            .await?;

        /*
         * TODO
         *
         * Check the network and chain ids. We omit this to save time for the merge f2f and since it
         * also seems like it might get annoying during development.
         */
        match result.as_bool() {
            Some(false) => Ok(()),
            _ => Err(Error::IsSyncing),
        }
    }

    pub async fn get_blobs_v2<E: EthSpec>(
        &self,
        versioned_hashes: Vec<Hash256>,
    ) -> Result<Option<Vec<BlobAndProofV2<E>>>, Error> {
        let params = json!([versioned_hashes]);

        self.rpc_request(
            ENGINE_GET_BLOBS_V2,
            params,
            ENGINE_GET_BLOBS_TIMEOUT * self.execution_timeout_multiplier,
        )
        .await
    }

    pub async fn get_blobs_v3<E: EthSpec>(
        &self,
        versioned_hashes: Vec<Hash256>,
    ) -> Result<Option<Vec<BlobAndProofV3<E>>>, Error> {
        let params = json!([versioned_hashes]);

        self.rpc_request(
            ENGINE_GET_BLOBS_V3,
            params,
            ENGINE_GET_BLOBS_TIMEOUT * self.execution_timeout_multiplier,
        )
        .await
    }

    pub async fn get_blobs_v4<E: EthSpec>(
        &self,
        versioned_hashes: Vec<Hash256>,
        indices_bitarray: CustodyColumnsBitArray,
    ) -> Result<Option<GetBlobsV4List<E>>, Error> {
        let params = json!([versioned_hashes, indices_bitarray]);

        self.rpc_request(
            ENGINE_GET_BLOBS_V4,
            params,
            ENGINE_GET_BLOBS_TIMEOUT * self.execution_timeout_multiplier,
        )
        .await
    }

    pub async fn get_inclusion_list_pq_v1(
        &self,
        parent: ExecutionBlockHash,
        timestamp: u64,
    ) -> Result<types::NativeInclusionMaterial8288, Error> {
        if !self.native_pq_il {
            return Err(Error::RequiredMethodUnsupported(
                ENGINE_GET_INCLUSION_LIST_PQ_V1,
            ));
        }
        self.rpc_request(
            ENGINE_GET_INCLUSION_LIST_PQ_V1,
            json!([parent, format!("0x{timestamp:x}")]),
            ENGINE_NATIVE_IL_MATERIAL_TIMEOUT * self.execution_timeout_multiplier,
        )
        .await
    }
    pub async fn verify_inclusion_list_pq_v1(
        &self,
        material: &types::NativeInclusionMaterial8288,
        timestamp: u64,
    ) -> Result<bool, Error> {
        if !self.native_pq_il {
            return Err(Error::RequiredMethodUnsupported(
                ENGINE_VERIFY_INCLUSION_LIST_PQ_V1,
            ));
        }
        self.rpc_request(
            ENGINE_VERIFY_INCLUSION_LIST_PQ_V1,
            json!([material, format!("0x{timestamp:x}")]),
            ENGINE_NEW_PAYLOAD_TIMEOUT * self.execution_timeout_multiplier,
        )
        .await
    }

    pub async fn get_inclusion_list_v1(&self) -> Result<ProgressiveTransactions, Error> {
        self.rpc_request::<JsonInclusionListV1>(
            ENGINE_GET_INCLUSION_LIST_V1,
            json!([]),
            ENGINE_GET_INCLUSION_LIST_TIMEOUT * self.execution_timeout_multiplier,
        )
        .await
        .map(|response| response.0)
    }

    pub async fn get_block_by_number(
        &self,
        query: BlockByNumberQuery<'_>,
    ) -> Result<Option<ExecutionBlock>, Error> {
        let params = json!([query, RETURN_FULL_TRANSACTION_OBJECTS]);

        self.rpc_request(
            ETH_GET_BLOCK_BY_NUMBER,
            params,
            ETH_GET_BLOCK_BY_NUMBER_TIMEOUT * self.execution_timeout_multiplier,
        )
        .await
    }

    pub async fn new_payload_v1<E: EthSpec>(
        &self,
        execution_payload: ExecutionPayload<E>,
    ) -> Result<PayloadStatusV1, Error> {
        let params = json!([JsonExecutionPayload::try_from(execution_payload)?]);

        let response: JsonPayloadStatusV1 = self
            .rpc_request(
                ENGINE_NEW_PAYLOAD_V1,
                params,
                ENGINE_NEW_PAYLOAD_TIMEOUT * self.execution_timeout_multiplier,
            )
            .await?;

        Ok(response.into())
    }

    pub async fn new_payload_v2<E: EthSpec>(
        &self,
        execution_payload: ExecutionPayload<E>,
    ) -> Result<PayloadStatusV1, Error> {
        let params = json!([JsonExecutionPayload::try_from(execution_payload)?]);

        let response: JsonPayloadStatusV1 = self
            .rpc_request(
                ENGINE_NEW_PAYLOAD_V2,
                params,
                ENGINE_NEW_PAYLOAD_TIMEOUT * self.execution_timeout_multiplier,
            )
            .await?;

        Ok(response.into())
    }

    pub async fn new_payload_v3_deneb<E: EthSpec>(
        &self,
        new_payload_request_deneb: NewPayloadRequestDeneb<'_, E>,
    ) -> Result<PayloadStatusV1, Error> {
        let params = json!([
            JsonExecutionPayload::Deneb(
                new_payload_request_deneb
                    .execution_payload
                    .clone()
                    .try_into()?
            ),
            new_payload_request_deneb.versioned_hashes,
            new_payload_request_deneb.parent_beacon_block_root,
        ]);

        let response: JsonPayloadStatusV1 = self
            .rpc_request(
                ENGINE_NEW_PAYLOAD_V3,
                params,
                ENGINE_NEW_PAYLOAD_TIMEOUT * self.execution_timeout_multiplier,
            )
            .await?;

        Ok(response.into())
    }

    pub async fn new_payload_v4_electra<E: EthSpec>(
        &self,
        new_payload_request_electra: NewPayloadRequestElectra<'_, E>,
    ) -> Result<PayloadStatusV1, Error> {
        let params = json!([
            JsonExecutionPayload::Electra(
                new_payload_request_electra
                    .execution_payload
                    .clone()
                    .try_into()?
            ),
            new_payload_request_electra.versioned_hashes,
            new_payload_request_electra.parent_beacon_block_root,
            types::ExecutionRequestsRef::Electra(new_payload_request_electra.execution_requests)
                .get_execution_requests_list(),
        ]);

        let response: JsonPayloadStatusV1 = self
            .rpc_request(
                ENGINE_NEW_PAYLOAD_V4,
                params,
                ENGINE_NEW_PAYLOAD_TIMEOUT * self.execution_timeout_multiplier,
            )
            .await?;

        Ok(response.into())
    }

    pub async fn new_payload_v4_fulu<E: EthSpec>(
        &self,
        new_payload_request_fulu: NewPayloadRequestFulu<'_, E>,
    ) -> Result<PayloadStatusV1, Error> {
        let params = json!([
            JsonExecutionPayload::Fulu(
                new_payload_request_fulu
                    .execution_payload
                    .clone()
                    .try_into()?
            ),
            new_payload_request_fulu.versioned_hashes,
            new_payload_request_fulu.parent_beacon_block_root,
            types::ExecutionRequestsRef::Electra(new_payload_request_fulu.execution_requests)
                .get_execution_requests_list(),
        ]);

        let response: JsonPayloadStatusV1 = self
            .rpc_request(
                ENGINE_NEW_PAYLOAD_V4,
                params,
                ENGINE_NEW_PAYLOAD_TIMEOUT * self.execution_timeout_multiplier,
            )
            .await?;

        Ok(response.into())
    }

    pub async fn new_payload_v5_gloas<E: EthSpec>(
        &self,
        new_payload_request_gloas: NewPayloadRequestGloas<'_, E>,
    ) -> Result<PayloadStatusV1, Error> {
        if new_payload_request_gloas
            .execution_payload
            .dependency_proof
            .is_some()
            != self.has_dependency_proof_transport()
        {
            return Err(Error::BadResponse(
                "PQ8288 payload/profile proof mismatch".into(),
            ));
        }
        if self.native_pq_il
            != matches!(
                &new_payload_request_gloas.execution_requests,
                types::ExecutionRequestsRef::Pq022(_)
            )
        {
            return Err(Error::BadResponse(
                "native PQ execution-request schema/profile mismatch".into(),
            ));
        }
        if self.native_pq_il
            != new_payload_request_gloas
                .native_inclusion_list_transactions
                .is_some()
        {
            return Err(Error::BadResponse(
                "native PQ IL sidecar/profile mismatch".into(),
            ));
        }
        if self.native_pq_material
            && new_payload_request_gloas
                .native_inclusion_list_materials
                .is_none()
        {
            return Err(Error::BadResponse(
                "complete native IL profile requires explicit material snapshot".into(),
            ));
        }
        if let Some(materials) = new_payload_request_gloas
            .native_inclusion_list_materials
            .as_ref()
            && (!self.native_pq_il || materials.len() > types::MAX_NATIVE_IL_MATERIALS)
        {
            return Err(Error::BadResponse(
                "native IL material profile/count mismatch".into(),
            ));
        }
        let method = if self.native_pq_il
            && new_payload_request_gloas
                .native_inclusion_list_materials
                .is_some()
        {
            ENGINE_NEW_PAYLOAD_PQ_IL_V2
        } else if self.native_pq_il {
            ENGINE_NEW_PAYLOAD_PQ_IL_V1
        } else if self.has_dependency_proof_transport() {
            ENGINE_NEW_PAYLOAD_V7_PQ8288
        } else {
            ENGINE_NEW_PAYLOAD_V5
        };
        let mut params = json!([
            JsonExecutionPayload::Gloas(
                new_payload_request_gloas
                    .execution_payload
                    .clone()
                    .try_into()?
            ),
            new_payload_request_gloas.versioned_hashes,
            new_payload_request_gloas.parent_beacon_block_root,
            new_payload_request_gloas
                .execution_requests
                .get_execution_requests_list(),
        ]);

        if let Some(transactions) = new_payload_request_gloas.native_inclusion_list_transactions {
            params
                .as_array_mut()
                .ok_or_else(|| Error::BadResponse("native IL parameter array".into()))?
                .push(serde_json::to_value(JsonInclusionListV1(transactions))?);
            if let Some(materials) = new_payload_request_gloas.native_inclusion_list_materials {
                params
                    .as_array_mut()
                    .ok_or_else(|| Error::BadResponse("native IL parameters".into()))?
                    .push(serde_json::to_value(materials)?);
            }
            let response: JsonPayloadStatusV2 = self
                .rpc_request(
                    method,
                    params,
                    ENGINE_NEW_PAYLOAD_TIMEOUT * self.execution_timeout_multiplier,
                )
                .await?;
            let status: PayloadStatusV1 = response.into();
            if (status.status == PayloadStatusV1Status::Valid)
                != status.inclusion_list_satisfied.is_some()
            {
                return Err(Error::BadResponse(
                    "native PQ IL satisfaction must be present exactly when VALID".into(),
                ));
            }
            return Ok(status);
        }
        let response: JsonPayloadStatusV1 = self
            .rpc_request(
                method,
                params,
                ENGINE_NEW_PAYLOAD_TIMEOUT * self.execution_timeout_multiplier,
            )
            .await?;

        Ok(response.into())
    }

    pub async fn new_payload_v6_heze<E: EthSpec>(
        &self,
        new_payload_request_heze: NewPayloadRequestHeze<'_, E>,
    ) -> Result<PayloadStatusV1, Error> {
        let params = json!([
            JsonExecutionPayload::Gloas(
                new_payload_request_heze
                    .execution_payload
                    .clone()
                    .try_into()?
            ),
            new_payload_request_heze.versioned_hashes,
            new_payload_request_heze.parent_beacon_block_root,
            types::ExecutionRequestsRef::Gloas(new_payload_request_heze.execution_requests)
                .get_execution_requests_list(),
            JsonInclusionListV1(new_payload_request_heze.inclusion_list_transactions),
        ]);
        let response: JsonPayloadStatusV2 = self
            .rpc_request(
                ENGINE_NEW_PAYLOAD_V6,
                params,
                ENGINE_NEW_PAYLOAD_TIMEOUT * self.execution_timeout_multiplier,
            )
            .await?;
        let status: PayloadStatusV1 = response.into();
        if (status.status == PayloadStatusV1Status::Valid)
            != status.inclusion_list_satisfied.is_some()
        {
            return Err(Error::BadResponse(
                "Bogotá payload status satisfaction must be present exactly when VALID".into(),
            ));
        }
        Ok(status)
    }

    pub async fn get_payload_v1<E: EthSpec>(
        &self,
        payload_id: PayloadId,
    ) -> Result<GetPayloadResponse<E>, Error> {
        let params = json!([JsonPayloadIdRequest::from(payload_id)]);

        let payload_v1: JsonExecutionPayloadBellatrix<E> = self
            .rpc_request(
                ENGINE_GET_PAYLOAD_V1,
                params,
                ENGINE_GET_PAYLOAD_TIMEOUT * self.execution_timeout_multiplier,
            )
            .await?;

        Ok(GetPayloadResponse::Bellatrix(GetPayloadResponseBellatrix {
            execution_payload: payload_v1.into(),
            // Set the V1 payload values from the EE to be zero. This simulates
            // the pre-block-value functionality of always choosing the builder
            // block.
            block_value: Uint256::ZERO,
        }))
    }

    pub async fn get_payload_v2<E: EthSpec>(
        &self,
        fork_name: ForkName,
        payload_id: PayloadId,
    ) -> Result<GetPayloadResponse<E>, Error> {
        let params = json!([JsonPayloadIdRequest::from(payload_id)]);

        match fork_name {
            ForkName::Bellatrix => {
                let response: JsonGetPayloadResponseBellatrix<E> = self
                    .rpc_request(
                        ENGINE_GET_PAYLOAD_V2,
                        params,
                        ENGINE_GET_PAYLOAD_TIMEOUT * self.execution_timeout_multiplier,
                    )
                    .await?;
                JsonGetPayloadResponse::Bellatrix(response)
                    .try_into()
                    .map_err(Error::BadResponse)
            }
            ForkName::Capella => {
                let response: JsonGetPayloadResponseCapella<E> = self
                    .rpc_request(
                        ENGINE_GET_PAYLOAD_V2,
                        params,
                        ENGINE_GET_PAYLOAD_TIMEOUT * self.execution_timeout_multiplier,
                    )
                    .await?;
                JsonGetPayloadResponse::Capella(response)
                    .try_into()
                    .map_err(Error::BadResponse)
            }
            _ => Err(Error::UnsupportedForkVariant(format!(
                "called get_payload_v2 with {}",
                fork_name
            ))),
        }
    }

    pub async fn get_payload_v3<E: EthSpec>(
        &self,
        fork_name: ForkName,
        payload_id: PayloadId,
    ) -> Result<GetPayloadResponse<E>, Error> {
        let params = json!([JsonPayloadIdRequest::from(payload_id)]);

        match fork_name {
            ForkName::Deneb => {
                let response: JsonGetPayloadResponseDeneb<E> = self
                    .rpc_request(
                        ENGINE_GET_PAYLOAD_V3,
                        params,
                        ENGINE_GET_PAYLOAD_TIMEOUT * self.execution_timeout_multiplier,
                    )
                    .await?;
                JsonGetPayloadResponse::Deneb(response)
                    .try_into()
                    .map_err(Error::BadResponse)
            }
            _ => Err(Error::UnsupportedForkVariant(format!(
                "called get_payload_v3 with {}",
                fork_name
            ))),
        }
    }

    pub async fn get_payload_v4<E: EthSpec>(
        &self,
        fork_name: ForkName,
        payload_id: PayloadId,
    ) -> Result<GetPayloadResponse<E>, Error> {
        let params = json!([JsonPayloadIdRequest::from(payload_id)]);

        match fork_name {
            ForkName::Electra => {
                let response: JsonGetPayloadResponseElectra<E> = self
                    .rpc_request(
                        ENGINE_GET_PAYLOAD_V4,
                        params,
                        ENGINE_GET_PAYLOAD_TIMEOUT * self.execution_timeout_multiplier,
                    )
                    .await?;
                JsonGetPayloadResponse::Electra(response)
                    .try_into()
                    .map_err(Error::BadResponse)
            }
            _ => Err(Error::UnsupportedForkVariant(format!(
                "called get_payload_v4 with {}",
                fork_name
            ))),
        }
    }

    pub async fn get_payload_v5<E: EthSpec>(
        &self,
        fork_name: ForkName,
        payload_id: PayloadId,
    ) -> Result<GetPayloadResponse<E>, Error> {
        let params = json!([JsonPayloadIdRequest::from(payload_id)]);

        match fork_name {
            ForkName::Fulu => {
                let response: JsonGetPayloadResponseFulu<E> = self
                    .rpc_request(
                        ENGINE_GET_PAYLOAD_V5,
                        params,
                        ENGINE_GET_PAYLOAD_TIMEOUT * self.execution_timeout_multiplier,
                    )
                    .await?;
                JsonGetPayloadResponse::Fulu(response)
                    .try_into()
                    .map_err(Error::BadResponse)
            }
            _ => Err(Error::UnsupportedForkVariant(format!(
                "called get_payload_v5 with {}",
                fork_name
            ))),
        }
    }

    pub async fn get_payload_v6<E: EthSpec>(
        &self,
        fork_name: ForkName,
        payload_id: PayloadId,
    ) -> Result<GetPayloadResponse<E>, Error> {
        if self.has_dependency_proof_transport()
            && if self.public8288 {
                fork_name != ForkName::Gloas
            } else {
                !matches!(fork_name, ForkName::PqCurrent | ForkName::Pq022)
            }
        {
            return Err(Error::UnsupportedForkVariant(
                "8288 payload requested for incompatible genesis fork".into(),
            ));
        }
        let method = if self.has_dependency_proof_transport() {
            ENGINE_GET_PAYLOAD_V8
        } else {
            ENGINE_GET_PAYLOAD_V6
        };
        let params = json!([JsonPayloadIdRequest::from(payload_id)]);

        match fork_name {
            // TODO(heze): deliberately reusing the Gloas response containers while the Heze
            // payload is identical to the Gloas one. Switch to the Heze types if it diverges
            ForkName::Gloas
            | ForkName::Eip8483
            | ForkName::Pq
            | ForkName::Heze
            | ForkName::HezeCurrent
            | ForkName::Eip8483Current
            | ForkName::PqCurrent => {
                let response: JsonGetPayloadResponseGloas<E> = self
                    .rpc_request(
                        method,
                        params,
                        ENGINE_GET_PAYLOAD_TIMEOUT * self.execution_timeout_multiplier,
                    )
                    .await?;
                if response.execution_payload.dependency_proof.is_some()
                    != self.has_dependency_proof_transport()
                {
                    return Err(Error::BadResponse(
                        "built payload has wrong PQ8288 proof presence".into(),
                    ));
                }
                if fork_name == ForkName::HezeCurrent {
                    return response
                        .into_heze_current()
                        .map(GetPayloadResponse::HezeCurrent)
                        .map_err(Error::BadResponse);
                }
                if fork_name == ForkName::Eip8483Current {
                    return response
                        .into_eip8483_current()
                        .map(GetPayloadResponse::Eip8483Current)
                        .map_err(Error::BadResponse);
                }
                if fork_name == ForkName::PqCurrent {
                    return response
                        .into_pq_current()
                        .map(GetPayloadResponse::PqCurrent)
                        .map_err(Error::BadResponse);
                }
                if fork_name == ForkName::Eip8483 {
                    response
                        .into_eip8483()
                        .map(GetPayloadResponse::Eip8483)
                        .map_err(Error::BadResponse)
                } else {
                    JsonGetPayloadResponse::Gloas(response)
                        .try_into()
                        .map_err(Error::BadResponse)
                }
            }
            ForkName::Pq022 => {
                let response: JsonGetPayloadResponseGloas<E> = self
                    .rpc_request(
                        method,
                        params,
                        ENGINE_GET_PAYLOAD_TIMEOUT * self.execution_timeout_multiplier,
                    )
                    .await?;
                if response.execution_payload.dependency_proof.is_some()
                    != self.has_dependency_proof_transport()
                {
                    return Err(Error::BadResponse(
                        "built payload has wrong PQ8288 proof presence".into(),
                    ));
                }
                response
                    .into_pq022()
                    .map(GetPayloadResponse::Pq022)
                    .map_err(Error::BadResponse)
            }
            _ => Err(Error::UnsupportedForkVariant(format!(
                "called get_payload_v6 with {}",
                fork_name
            ))),
        }
    }

    pub async fn forkchoice_updated_v1(
        &self,
        forkchoice_state: ForkchoiceState,
        payload_attributes: Option<PayloadAttributes>,
    ) -> Result<ForkchoiceUpdatedResponse, Error> {
        let params = json!([
            JsonForkchoiceStateV1::from(forkchoice_state),
            payload_attributes.map(JsonPayloadAttributes::from)
        ]);

        let response: JsonForkchoiceUpdatedV1Response = self
            .rpc_request(
                ENGINE_FORKCHOICE_UPDATED_V1,
                params,
                ENGINE_FORKCHOICE_UPDATED_TIMEOUT * self.execution_timeout_multiplier,
            )
            .await?;

        Ok(response.into())
    }

    pub async fn forkchoice_updated_v2(
        &self,
        forkchoice_state: ForkchoiceState,
        payload_attributes: Option<PayloadAttributes>,
    ) -> Result<ForkchoiceUpdatedResponse, Error> {
        let params = json!([
            JsonForkchoiceStateV1::from(forkchoice_state),
            payload_attributes.map(JsonPayloadAttributes::from)
        ]);

        let response: JsonForkchoiceUpdatedV1Response = self
            .rpc_request(
                ENGINE_FORKCHOICE_UPDATED_V2,
                params,
                ENGINE_FORKCHOICE_UPDATED_TIMEOUT * self.execution_timeout_multiplier,
            )
            .await?;

        Ok(response.into())
    }

    pub async fn forkchoice_updated_v3(
        &self,
        forkchoice_state: ForkchoiceState,
        payload_attributes: Option<PayloadAttributes>,
    ) -> Result<ForkchoiceUpdatedResponse, Error> {
        let params = json!([
            JsonForkchoiceStateV1::from(forkchoice_state),
            payload_attributes.map(JsonPayloadAttributes::from)
        ]);

        let response: JsonForkchoiceUpdatedV1Response = self
            .rpc_request(
                ENGINE_FORKCHOICE_UPDATED_V3,
                params,
                ENGINE_FORKCHOICE_UPDATED_TIMEOUT * self.execution_timeout_multiplier,
            )
            .await?;

        Ok(response.into())
    }

    /// Encode the custody column indices as the `custodyColumns` bitarray parameter of
    /// `engine_forkchoiceUpdatedV4` and later (EIP-8070).
    ///
    /// Returns `None` when no custody columns were supplied or when the conversion failed.
    /// The EL treats `null` as a no-op for its custody set.
    fn custody_columns_param(
        custody_columns: Option<&[ColumnIndex]>,
        method: &'static str,
    ) -> Option<CustodyColumnsBitArray> {
        custody_columns
            .map(CustodyColumnsBitArray::try_from)
            .transpose()
            .unwrap_or_else(|err| {
                error!(
                    ?err,
                    method, "Failed to convert custody columns for forkchoice update"
                );
                None
            })
    }

    pub async fn forkchoice_updated_v4(
        &self,
        forkchoice_state: ForkchoiceState,
        payload_attributes: Option<PayloadAttributes>,
        custody_columns: Option<&[ColumnIndex]>,
    ) -> Result<ForkchoiceUpdatedResponse, Error> {
        let custody_columns =
            Self::custody_columns_param(custody_columns, ENGINE_FORKCHOICE_UPDATED_V4);

        let params = json!([
            JsonForkchoiceStateV1::from(forkchoice_state),
            payload_attributes.map(JsonPayloadAttributes::from),
            custody_columns
        ]);

        let response: JsonForkchoiceUpdatedV1Response = self
            .rpc_request(
                ENGINE_FORKCHOICE_UPDATED_V4,
                params,
                ENGINE_FORKCHOICE_UPDATED_TIMEOUT * self.execution_timeout_multiplier,
            )
            .await?;

        Ok(response.into())
    }

    pub async fn forkchoice_updated_v5(
        &self,
        forkchoice_state: ForkchoiceState,
        payload_attributes: Option<PayloadAttributes>,
        custody_columns: Option<&[ColumnIndex]>,
    ) -> Result<ForkchoiceUpdatedResponse, Error> {
        let custody_columns =
            Self::custody_columns_param(custody_columns, ENGINE_FORKCHOICE_UPDATED_V5);

        let params = json!([
            JsonForkchoiceStateV1::from(forkchoice_state),
            payload_attributes.map(JsonPayloadAttributes::from),
            custody_columns
        ]);

        let response: JsonForkchoiceUpdatedV2Response = self
            .rpc_request(
                ENGINE_FORKCHOICE_UPDATED_V5,
                params,
                ENGINE_FORKCHOICE_UPDATED_TIMEOUT * self.execution_timeout_multiplier,
            )
            .await?;

        let response: ForkchoiceUpdatedResponse = response.into();
        let status = &response.payload_status;
        if (status.status == PayloadStatusV1Status::Valid)
            != status.inclusion_list_satisfied.is_some()
        {
            return Err(Error::BadResponse(
                "Bogotá forkchoice status satisfaction must be present exactly when VALID".into(),
            ));
        }
        Ok(response)
    }

    pub async fn get_payload_bodies_by_hash_v1<E: EthSpec>(
        &self,
        block_hashes: Vec<ExecutionBlockHash>,
    ) -> Result<Vec<Option<ExecutionPayloadBodyV1<E>>>, Error> {
        let params = json!([block_hashes]);

        let response: Vec<Option<JsonExecutionPayloadBodyV1<E>>> = self
            .rpc_request(
                ENGINE_GET_PAYLOAD_BODIES_BY_HASH_V1,
                params,
                ENGINE_GET_PAYLOAD_BODIES_TIMEOUT * self.execution_timeout_multiplier,
            )
            .await?;

        response
            .into_iter()
            .map(|opt_json| {
                opt_json
                    .map(|json| json.try_into().map_err(Error::from))
                    .transpose()
            })
            .collect::<Result<Vec<_>, _>>()
    }

    pub async fn get_payload_bodies_by_hash_v2<E: EthSpec>(
        &self,
        block_hashes: Vec<ExecutionBlockHash>,
    ) -> Result<Vec<Option<ExecutionPayloadBodyV2<E>>>, Error> {
        let params = json!([block_hashes]);
        if self.has_dependency_proof_transport() {
            let response: Vec<Option<crate::json_structures::JsonExecutionPayloadBodyV3<E>>> = self
                .rpc_request(
                    ENGINE_GET_PAYLOAD_BODIES_BY_HASH_V3,
                    params,
                    ENGINE_GET_PAYLOAD_BODIES_TIMEOUT * self.execution_timeout_multiplier,
                )
                .await?;
            return Ok(response
                .into_iter()
                .map(|body| body.map(TryInto::try_into).transpose())
                .collect::<Result<_, _>>()?);
        }

        let response: Vec<Option<JsonExecutionPayloadBodyV2<E>>> = self
            .rpc_request(
                ENGINE_GET_PAYLOAD_BODIES_BY_HASH_V2,
                params,
                ENGINE_GET_PAYLOAD_BODIES_TIMEOUT * self.execution_timeout_multiplier,
            )
            .await?;

        Ok(response
            .into_iter()
            .map(|body| body.map(TryInto::try_into).transpose())
            .collect::<Result<_, _>>()?)
    }

    pub async fn exchange_capabilities(&self) -> Result<EngineCapabilities, Error> {
        let params = json!([LIGHTHOUSE_CAPABILITIES]);

        let capabilities: HashSet<String> = self
            .rpc_request(
                ENGINE_EXCHANGE_CAPABILITIES,
                params,
                ENGINE_EXCHANGE_CAPABILITIES_TIMEOUT * self.execution_timeout_multiplier,
            )
            .await?;

        Ok(EngineCapabilities {
            new_payload_v1: capabilities.contains(ENGINE_NEW_PAYLOAD_V1),
            new_payload_v2: capabilities.contains(ENGINE_NEW_PAYLOAD_V2),
            new_payload_v3: capabilities.contains(ENGINE_NEW_PAYLOAD_V3),
            new_payload_v4: capabilities.contains(ENGINE_NEW_PAYLOAD_V4),
            new_payload_v5: capabilities.contains(ENGINE_NEW_PAYLOAD_V5),
            new_payload_v7_pq8288: capabilities.contains(ENGINE_NEW_PAYLOAD_V7_PQ8288),
            new_payload_pq_il_v1: capabilities.contains(ENGINE_NEW_PAYLOAD_PQ_IL_V1),
            new_payload_pq_il_v2: capabilities.contains(ENGINE_NEW_PAYLOAD_PQ_IL_V2),
            get_inclusion_list_pq_v1: capabilities.contains(ENGINE_GET_INCLUSION_LIST_PQ_V1),
            verify_inclusion_list_pq_v1: capabilities.contains(ENGINE_VERIFY_INCLUSION_LIST_PQ_V1),
            new_payload_v6: capabilities.contains(ENGINE_NEW_PAYLOAD_V6),
            forkchoice_updated_v1: capabilities.contains(ENGINE_FORKCHOICE_UPDATED_V1),
            forkchoice_updated_v2: capabilities.contains(ENGINE_FORKCHOICE_UPDATED_V2),
            forkchoice_updated_v3: capabilities.contains(ENGINE_FORKCHOICE_UPDATED_V3),
            forkchoice_updated_v4: capabilities.contains(ENGINE_FORKCHOICE_UPDATED_V4),
            forkchoice_updated_v5: capabilities.contains(ENGINE_FORKCHOICE_UPDATED_V5),
            get_payload_bodies_by_hash_v1: capabilities
                .contains(ENGINE_GET_PAYLOAD_BODIES_BY_HASH_V1),
            get_payload_bodies_by_hash_v3: capabilities
                .contains(ENGINE_GET_PAYLOAD_BODIES_BY_HASH_V3),
            get_payload_bodies_by_hash_v2: capabilities
                .contains(ENGINE_GET_PAYLOAD_BODIES_BY_HASH_V2),
            get_payload_v1: capabilities.contains(ENGINE_GET_PAYLOAD_V1),
            get_payload_v2: capabilities.contains(ENGINE_GET_PAYLOAD_V2),
            get_payload_v3: capabilities.contains(ENGINE_GET_PAYLOAD_V3),
            get_payload_v4: capabilities.contains(ENGINE_GET_PAYLOAD_V4),
            get_payload_v5: capabilities.contains(ENGINE_GET_PAYLOAD_V5),
            get_payload_v6: capabilities.contains(ENGINE_GET_PAYLOAD_V6),
            get_payload_v8: capabilities.contains(ENGINE_GET_PAYLOAD_V8),
            get_client_version_v1: capabilities.contains(ENGINE_GET_CLIENT_VERSION_V1),
            get_blobs_v2: capabilities.contains(ENGINE_GET_BLOBS_V2),
            get_blobs_v3: capabilities.contains(ENGINE_GET_BLOBS_V3),
            get_blobs_v4: capabilities.contains(ENGINE_GET_BLOBS_V4),
            get_inclusion_list_v1: capabilities.contains(ENGINE_GET_INCLUSION_LIST_V1),
        })
    }

    pub async fn clear_exchange_capabilties_cache(&self) {
        *self.engine_capabilities_cache.lock().await = None;
    }

    /// Returns the execution engine capabilities resulting from a call to
    /// engine_exchangeCapabilities. If the capabilities cache is not populated,
    /// or if it is populated with a cached result of age >= `age_limit`, this
    /// method will fetch the result from the execution engine and populate the
    /// cache before returning it. Otherwise it will return a cached result from
    /// a previous call.
    ///
    /// Set `age_limit` to `None` to always return the cached result
    /// Set `age_limit` to `Some(Duration::ZERO)` to force fetching from EE
    pub async fn get_engine_capabilities(
        &self,
        age_limit: Option<Duration>,
    ) -> Result<EngineCapabilities, Error> {
        let mut lock = self.engine_capabilities_cache.lock().await;

        if let Some(lock) = lock
            .as_ref()
            .filter(|cached_response| !cached_response.older_than(age_limit))
        {
            Ok(lock.data())
        } else {
            let engine_capabilities = self.exchange_capabilities().await?;
            *lock = Some(CachedResponse::new(engine_capabilities));
            Ok(engine_capabilities)
        }
    }

    /// This method fetches the response from the engine without checking
    /// any caches or storing the result in the cache. It is better to use
    /// `get_engine_version(Some(Duration::ZERO))` if you want to force
    /// fetching from the EE as this will cache the result.
    pub async fn get_client_version_v1(&self) -> Result<Vec<ClientVersionV1>, Error> {
        let params = json!([*LIGHTHOUSE_JSON_CLIENT_VERSION]);

        let response: Vec<JsonClientVersionV1> = self
            .rpc_request(
                ENGINE_GET_CLIENT_VERSION_V1,
                params,
                ENGINE_GET_CLIENT_VERSION_TIMEOUT * self.execution_timeout_multiplier,
            )
            .await?;

        response
            .into_iter()
            .map(TryInto::try_into)
            .collect::<Result<Vec<_>, _>>()
            .map_err(Error::InvalidClientVersion)
    }

    pub async fn clear_engine_version_cache(&self) {
        *self.engine_version_cache.lock().await = None;
    }

    /// Returns the execution engine version resulting from a call to
    /// engine_getClientVersionV1. If the version cache is not populated, or if it
    /// is populated with a cached result of age >= `age_limit`, this method will
    /// fetch the result from the execution engine and populate the cache before
    /// returning it. Otherwise it will return the cached result from an earlier
    /// call.
    ///
    /// Set `age_limit` to `None` to always return the cached result
    /// Set `age_limit` to `Some(Duration::ZERO)` to force fetching from EE
    pub async fn get_engine_version(
        &self,
        age_limit: Option<Duration>,
    ) -> Result<Vec<ClientVersionV1>, Error> {
        // check engine capabilities first (avoids holding two locks at once)
        let engine_capabilities = self.get_engine_capabilities(None).await?;
        if !engine_capabilities.get_client_version_v1 {
            // We choose an empty vec to denote that this method is not
            // supported instead of an error since this method is optional
            // & we don't want to log a warning and concern the user
            return Ok(vec![]);
        }
        let mut lock = self.engine_version_cache.lock().await;
        if let Some(lock) = lock
            .as_ref()
            .filter(|cached_response| !cached_response.older_than(age_limit))
        {
            Ok(lock.data())
        } else {
            let engine_version = self.get_client_version_v1().await?;
            *lock = Some(CachedResponse::new(engine_version.clone()));
            if !engine_version.is_empty() {
                // reset metric gauge when there's a fresh fetch
                crate::metrics::reset_execution_layer_info_gauge();
            }
            Ok(engine_version)
        }
    }

    // automatically selects the latest version of
    // new_payload that the execution engine supports
    pub async fn new_payload<E: EthSpec>(
        &self,
        new_payload_request: NewPayloadRequest<'_, E>,
    ) -> Result<PayloadStatusV1, Error> {
        let engine_capabilities = self.get_engine_capabilities(None).await?;
        match new_payload_request {
            NewPayloadRequest::Bellatrix(_) | NewPayloadRequest::Capella(_) => {
                if engine_capabilities.new_payload_v2 {
                    self.new_payload_v2(new_payload_request.into_execution_payload())
                        .await
                } else if engine_capabilities.new_payload_v1 {
                    self.new_payload_v1(new_payload_request.into_execution_payload())
                        .await
                } else {
                    Err(Error::RequiredMethodUnsupported("engine_newPayload"))
                }
            }
            NewPayloadRequest::Deneb(new_payload_request_deneb) => {
                if engine_capabilities.new_payload_v3 {
                    self.new_payload_v3_deneb(new_payload_request_deneb).await
                } else {
                    Err(Error::RequiredMethodUnsupported("engine_newPayloadV3"))
                }
            }
            NewPayloadRequest::Electra(new_payload_request_electra) => {
                if engine_capabilities.new_payload_v4 {
                    self.new_payload_v4_electra(new_payload_request_electra)
                        .await
                } else {
                    Err(Error::RequiredMethodUnsupported("engine_newPayloadV4"))
                }
            }
            NewPayloadRequest::Fulu(new_payload_request_fulu) => {
                if engine_capabilities.new_payload_v4 {
                    self.new_payload_v4_fulu(new_payload_request_fulu).await
                } else {
                    Err(Error::RequiredMethodUnsupported("engine_newPayloadV4"))
                }
            }
            NewPayloadRequest::Gloas(new_payload_request_gloas) => {
                if (self.native_pq_il
                    && if new_payload_request_gloas
                        .native_inclusion_list_materials
                        .is_some()
                    {
                        engine_capabilities.new_payload_pq_il_v2
                    } else {
                        engine_capabilities.new_payload_pq_il_v1
                    }
                    && engine_capabilities.get_payload_v8)
                    || (!self.native_pq_il
                        && self.has_dependency_proof_transport()
                        && engine_capabilities.new_payload_v7_pq8288
                        && engine_capabilities.get_payload_v8)
                    || (!self.has_dependency_proof_transport()
                        && engine_capabilities.new_payload_v5)
                {
                    self.new_payload_v5_gloas(new_payload_request_gloas).await
                } else {
                    Err(Error::RequiredMethodUnsupported("engine_newPayloadV5"))
                }
            }
            NewPayloadRequest::Heze(new_payload_request_heze) => {
                if engine_capabilities.new_payload_v6 {
                    self.new_payload_v6_heze(new_payload_request_heze).await
                } else {
                    Err(Error::RequiredMethodUnsupported("engine_newPayloadV6"))
                }
            }
        }
    }

    // automatically selects the latest version of
    // get_payload that the execution engine supports
    pub async fn get_payload<E: EthSpec>(
        &self,
        fork_name: ForkName,
        payload_id: PayloadId,
    ) -> Result<GetPayloadResponse<E>, Error> {
        let engine_capabilities = self.get_engine_capabilities(None).await?;
        match fork_name {
            ForkName::Bellatrix | ForkName::Capella => {
                if engine_capabilities.get_payload_v2 {
                    self.get_payload_v2(fork_name, payload_id).await
                } else if engine_capabilities.get_payload_v1 {
                    self.get_payload_v1(payload_id).await
                } else {
                    Err(Error::RequiredMethodUnsupported("engine_getPayload"))
                }
            }
            ForkName::Deneb => {
                if engine_capabilities.get_payload_v3 {
                    self.get_payload_v3(fork_name, payload_id).await
                } else {
                    Err(Error::RequiredMethodUnsupported("engine_getPayloadv3"))
                }
            }
            ForkName::Electra => {
                if engine_capabilities.get_payload_v4 {
                    self.get_payload_v4(fork_name, payload_id).await
                } else {
                    Err(Error::RequiredMethodUnsupported("engine_getPayloadv4"))
                }
            }
            ForkName::Fulu => {
                if engine_capabilities.get_payload_v5 {
                    self.get_payload_v5(fork_name, payload_id).await
                } else {
                    Err(Error::RequiredMethodUnsupported("engine_getPayloadv5"))
                }
            }
            ForkName::Gloas
            | ForkName::Eip8483
            | ForkName::Pq
            | ForkName::Heze
            | ForkName::HezeCurrent
            | ForkName::Eip8483Current
            | ForkName::PqCurrent => {
                if (self.has_dependency_proof_transport()
                    && engine_capabilities.get_payload_v8
                    && engine_capabilities.new_payload_v7_pq8288)
                    || (!self.has_dependency_proof_transport()
                        && engine_capabilities.get_payload_v6)
                {
                    self.get_payload_v6(fork_name, payload_id).await
                } else {
                    Err(Error::RequiredMethodUnsupported("engine_getPayloadV6"))
                }
            }
            ForkName::Pq022 => {
                if (self.native_pq_il
                    && engine_capabilities.get_payload_v8
                    && if self.native_pq_material {
                        engine_capabilities.new_payload_pq_il_v2
                    } else {
                        engine_capabilities.new_payload_pq_il_v1
                    })
                    || (!self.has_dependency_proof_transport()
                        && engine_capabilities.get_payload_v6)
                {
                    self.get_payload_v6(fork_name, payload_id).await
                } else {
                    Err(Error::RequiredMethodUnsupported("engine_getPayloadV6"))
                }
            }
            ForkName::Base | ForkName::Altair => Err(Error::UnsupportedForkVariant(format!(
                "called get_payload with {}",
                fork_name
            ))),
        }
    }

    // automatically selects the latest version of
    // forkchoice_updated that the execution engine supports
    pub async fn forkchoice_updated(
        &self,
        forkchoice_state: ForkchoiceState,
        maybe_payload_attributes: Option<PayloadAttributes>,
        custody_columns: Option<&[ColumnIndex]>,
    ) -> Result<ForkchoiceUpdatedResponse, Error> {
        let engine_capabilities = self.get_engine_capabilities(None).await?;
        if let Some(PayloadAttributes::V5(attributes)) = maybe_payload_attributes.as_ref()
            && let Some(materials) = attributes.dependency_inclusion_materials.as_ref()
        {
            if !self.native_pq_il || materials.len() > types::MAX_NATIVE_IL_MATERIALS {
                return Err(Error::BadResponse(
                    "native IL FCU material profile/count mismatch".into(),
                ));
            }
            if !engine_capabilities.new_payload_pq_il_v2 {
                return Err(Error::RequiredMethodUnsupported(
                    ENGINE_NEW_PAYLOAD_PQ_IL_V2,
                ));
            }
        }
        if self.native_pq_material {
            if !engine_capabilities.new_payload_pq_il_v2
                || !engine_capabilities.get_inclusion_list_pq_v1
                || !engine_capabilities.verify_inclusion_list_pq_v1
            {
                return Err(Error::RequiredMethodUnsupported(
                    ENGINE_NEW_PAYLOAD_PQ_IL_V2,
                ));
            }
            if let Some(PayloadAttributes::V5(attributes)) = maybe_payload_attributes.as_ref()
                && attributes.dependency_inclusion_materials.is_none()
            {
                return Err(Error::BadResponse(
                    "complete native IL FCU requires explicit materials".into(),
                ));
            }
        }
        if self.native_pq_il {
            if maybe_payload_attributes
                .as_ref()
                .is_some_and(|attributes| !matches!(attributes, PayloadAttributes::V5(_)))
            {
                return Err(Error::UnsupportedForkVariant(
                    "native PQ IL requires V5 attributes".into(),
                ));
            }
            if !engine_capabilities.forkchoice_updated_v5
                || if self.native_pq_material {
                    !engine_capabilities.new_payload_pq_il_v2
                } else {
                    !engine_capabilities.new_payload_pq_il_v1
                }
            {
                return Err(Error::RequiredMethodUnsupported(
                    "native PQ IL Engine capability",
                ));
            }
            return self
                .forkchoice_updated_v5(forkchoice_state, maybe_payload_attributes, custody_columns)
                .await;
        }
        if self.has_dependency_proof_transport() {
            if maybe_payload_attributes
                .as_ref()
                .is_some_and(|attributes| !matches!(attributes, PayloadAttributes::V4(_)))
            {
                return Err(Error::UnsupportedForkVariant(
                    "private PQ8288 requires Amsterdam V4 attributes".into(),
                ));
            }
            if !engine_capabilities.forkchoice_updated_v4 {
                return Err(Error::RequiredMethodUnsupported(
                    "engine_forkchoiceUpdatedV4",
                ));
            }
            return self
                .forkchoice_updated_v4(forkchoice_state, maybe_payload_attributes, custody_columns)
                .await;
        }
        if let Some(payload_attributes) = maybe_payload_attributes.as_ref() {
            match payload_attributes {
                PayloadAttributes::V1(_) | PayloadAttributes::V2(_) => {
                    if engine_capabilities.forkchoice_updated_v2 {
                        self.forkchoice_updated_v2(forkchoice_state, maybe_payload_attributes)
                            .await
                    } else if engine_capabilities.forkchoice_updated_v1 {
                        self.forkchoice_updated_v1(forkchoice_state, maybe_payload_attributes)
                            .await
                    } else {
                        Err(Error::RequiredMethodUnsupported("engine_forkchoiceUpdated"))
                    }
                }
                PayloadAttributes::V3(_) => {
                    if engine_capabilities.forkchoice_updated_v3 {
                        self.forkchoice_updated_v3(forkchoice_state, maybe_payload_attributes)
                            .await
                    } else {
                        Err(Error::RequiredMethodUnsupported(
                            "engine_forkchoiceUpdatedV3",
                        ))
                    }
                }
                PayloadAttributes::V4(_) => {
                    if engine_capabilities.forkchoice_updated_v4 {
                        self.forkchoice_updated_v4(
                            forkchoice_state,
                            maybe_payload_attributes,
                            custody_columns,
                        )
                        .await
                    } else {
                        Err(Error::RequiredMethodUnsupported(
                            "engine_forkchoiceUpdatedV4",
                        ))
                    }
                }
                PayloadAttributes::V5(_) => {
                    if engine_capabilities.forkchoice_updated_v5 {
                        self.forkchoice_updated_v5(
                            forkchoice_state,
                            maybe_payload_attributes,
                            custody_columns,
                        )
                        .await
                    } else {
                        Err(Error::RequiredMethodUnsupported(
                            "engine_forkchoiceUpdatedV5",
                        ))
                    }
                }
            }
        } else if engine_capabilities.forkchoice_updated_v5 {
            self.forkchoice_updated_v5(forkchoice_state, maybe_payload_attributes, custody_columns)
                .await
        } else if engine_capabilities.forkchoice_updated_v4 {
            self.forkchoice_updated_v4(forkchoice_state, maybe_payload_attributes, custody_columns)
                .await
        } else if engine_capabilities.forkchoice_updated_v3 {
            self.forkchoice_updated_v3(forkchoice_state, maybe_payload_attributes)
                .await
        } else if engine_capabilities.forkchoice_updated_v2 {
            self.forkchoice_updated_v2(forkchoice_state, maybe_payload_attributes)
                .await
        } else if engine_capabilities.forkchoice_updated_v1 {
            self.forkchoice_updated_v1(forkchoice_state, maybe_payload_attributes)
                .await
        } else {
            Err(Error::RequiredMethodUnsupported("engine_forkchoiceUpdated"))
        }
    }
}

#[cfg(test)]
mod test {
    use super::auth::JwtKey;
    use super::*;
    use crate::test_utils::{DEFAULT_JWT_SECRET, MockServer};
    use fixed_bytes::FixedBytesExtended;
    use ssz_types::{ProgressiveVariableList, VariableList};
    use std::future::Future;
    use std::str::FromStr;
    use std::sync::Arc;
    use typenum::Unsigned;
    use types::Spec;

    struct Tester {
        server: MockServer<Spec>,
        rpc_client: Arc<HttpJsonRpc>,
        echo_client: Arc<HttpJsonRpc>,
    }

    impl Tester {
        pub fn new(with_auth: bool) -> Self {
            let server = MockServer::unit_testing();

            let rpc_url = SensitiveUrl::parse(&server.url()).unwrap();
            let echo_url = SensitiveUrl::parse(&format!("{}/echo", server.url())).unwrap();
            // Create rpc clients that include JWT auth headers if `with_auth` is true.
            let (rpc_client, echo_client) = if with_auth {
                let rpc_auth =
                    Auth::new(JwtKey::from_slice(&DEFAULT_JWT_SECRET).unwrap(), None, None)
                        .unwrap();
                let echo_auth =
                    Auth::new(JwtKey::from_slice(&DEFAULT_JWT_SECRET).unwrap(), None, None)
                        .unwrap();
                (
                    Arc::new(HttpJsonRpc::new_with_auth(rpc_url, rpc_auth, None).unwrap()),
                    Arc::new(HttpJsonRpc::new_with_auth(echo_url, echo_auth, None).unwrap()),
                )
            } else {
                (
                    Arc::new(HttpJsonRpc::new(rpc_url, None).unwrap()),
                    Arc::new(HttpJsonRpc::new(echo_url, None).unwrap()),
                )
            };

            Self {
                server,
                rpc_client,
                echo_client,
            }
        }

        pub async fn assert_request_equals<R, F>(
            self,
            request_func: R,
            expected_json: serde_json::Value,
        ) -> Self
        where
            R: Fn(Arc<HttpJsonRpc>) -> F,
            F: Future<Output = ()>,
        {
            request_func(self.echo_client.clone()).await;
            let request_bytes = self.server.last_echo_request();
            let request_json: serde_json::Value =
                serde_json::from_slice(&request_bytes).expect("request was not valid json");
            if request_json != expected_json {
                panic!(
                    "json mismatch!\n\nobserved: {}\n\nexpected: {}\n\n",
                    request_json, expected_json,
                )
            }
            self
        }

        pub async fn assert_auth_failure<R, F, T>(self, request_func: R) -> Self
        where
            R: Fn(Arc<HttpJsonRpc>) -> F,
            F: Future<Output = Result<T, Error>>,
            T: std::fmt::Debug,
        {
            let res = request_func(self.echo_client.clone()).await;
            if !matches!(res, Err(Error::Auth(_))) {
                panic!(
                    "No authentication provided, rpc call should have failed.\nResult: {:?}",
                    res
                )
            }
            self
        }

        pub async fn with_preloaded_responses<R, F>(
            self,
            preloaded_responses: Vec<serde_json::Value>,
            request_func: R,
        ) -> Self
        where
            R: Fn(Arc<HttpJsonRpc>) -> F,
            F: Future<Output = ()>,
        {
            for response in preloaded_responses {
                self.server.push_preloaded_response(response);
            }
            request_func(self.rpc_client.clone()).await;
            self
        }
    }

    const HASH_00: &str = "0x0000000000000000000000000000000000000000000000000000000000000000";
    const HASH_01: &str = "0x0101010101010101010101010101010101010101010101010101010101010101";

    const ADDRESS_00: &str = "0x0000000000000000000000000000000000000000";
    const ADDRESS_01: &str = "0x0101010101010101010101010101010101010101";

    const JSON_NULL: serde_json::Value = serde_json::Value::Null;
    const LOGS_BLOOM_00: &str = "0x00000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000";
    const LOGS_BLOOM_01: &str = "0x01010101010101010101010101010101010101010101010101010101010101010101010101010101010101010101010101010101010101010101010101010101010101010101010101010101010101010101010101010101010101010101010101010101010101010101010101010101010101010101010101010101010101010101010101010101010101010101010101010101010101010101010101010101010101010101010101010101010101010101010101010101010101010101010101010101010101010101010101010101010101010101010101010101010101010101010101010101010101010101010101010101010101010101010101010101";

    fn encode_transactions<E: EthSpec>(
        transactions: Transactions<E>,
    ) -> Result<serde_json::Value, serde_json::Error> {
        let ep: JsonExecutionPayload<E> =
            JsonExecutionPayload::Bellatrix(JsonExecutionPayloadBellatrix {
                transactions,
                ..<_>::default()
            });
        let json = serde_json::to_value(ep)?;
        Ok(json.get("transactions").unwrap().clone())
    }

    fn decode_transactions<E: EthSpec>(
        transactions: serde_json::Value,
    ) -> Result<Transactions<E>, serde_json::Error> {
        let mut json = json!({
            "parentHash": HASH_00,
            "feeRecipient": ADDRESS_01,
            "stateRoot": HASH_01,
            "receiptsRoot": HASH_00,
            "logsBloom": LOGS_BLOOM_01,
            "prevRandao": HASH_01,
            "blockNumber": "0x0",
            "gasLimit": "0x1",
            "gasUsed": "0x2",
            "timestamp": "0x2a",
            "extraData": "0x",
            "baseFeePerGas": "0x1",
            "blockHash": HASH_01,
        });
        // Take advantage of the fact that we own `transactions` and don't need to reserialize it.
        json.as_object_mut()
            .unwrap()
            .insert("transactions".into(), transactions);
        let ep: JsonExecutionPayload<E> = serde_json::from_value(json)?;
        Ok(ep.transactions_bounded().unwrap().clone())
    }

    fn assert_transactions_serde<E: EthSpec>(
        name: &str,
        as_obj: Transactions<E>,
        as_json: serde_json::Value,
    ) {
        assert_eq!(
            encode_transactions::<E>(as_obj.clone()).unwrap(),
            as_json,
            "encoding for {}",
            name
        );
        assert_eq!(
            decode_transactions::<E>(as_json).unwrap(),
            as_obj,
            "decoding for {}",
            name
        );
    }

    /// Example: if `spec == &[1, 1]`, then two one-byte transactions will be created.
    fn generate_transactions<E: EthSpec>(spec: &[usize]) -> Transactions<E> {
        let mut txs = VariableList::default();

        for &num_bytes in spec {
            let mut tx = VariableList::default();
            for _ in 0..num_bytes {
                tx.push(0).unwrap();
            }
            txs.push(tx).unwrap();
        }

        txs
    }

    fn generate_progressive_transactions(spec: &[usize]) -> ProgressiveTransactions {
        let mut txs = ProgressiveTransactions::empty();
        for &num_bytes in spec {
            txs.push(ProgressiveVariableList::new(vec![0; num_bytes]).unwrap())
                .unwrap();
        }

        txs
    }

    #[test]
    fn transaction_serde() {
        assert_transactions_serde::<Spec>("empty", generate_transactions::<Spec>(&[]), json!([]));
        assert_transactions_serde::<Spec>(
            "one empty tx",
            generate_transactions::<Spec>(&[0]),
            json!(["0x"]),
        );
        assert_transactions_serde::<Spec>(
            "two empty txs",
            generate_transactions::<Spec>(&[0, 0]),
            json!(["0x", "0x"]),
        );
        assert_transactions_serde::<Spec>(
            "one one-byte tx",
            generate_transactions::<Spec>(&[1]),
            json!(["0x00"]),
        );
        assert_transactions_serde::<Spec>(
            "two one-byte txs",
            generate_transactions::<Spec>(&[1, 1]),
            json!(["0x00", "0x00"]),
        );
        assert_transactions_serde::<Spec>(
            "mixed bag",
            generate_transactions::<Spec>(&[0, 1, 3, 0]),
            json!(["0x", "0x00", "0x000000", "0x"]),
        );

        /*
         * Check for too many transactions
         */

        let num_max_txs = <Spec as EthSpec>::MaxTransactionsPerPayload::to_usize();
        let max_txs = (0..num_max_txs).map(|_| "0x00").collect::<Vec<_>>();
        let too_many_txs = (0..=num_max_txs).map(|_| "0x00").collect::<Vec<_>>();

        decode_transactions::<Spec>(serde_json::to_value(max_txs).unwrap()).unwrap();
        assert!(decode_transactions::<Spec>(serde_json::to_value(too_many_txs).unwrap()).is_err());
    }

    fn assert_inclusion_list_serde(
        name: &str,
        as_obj: ProgressiveTransactions,
        as_json: serde_json::Value,
    ) {
        assert_eq!(
            serde_json::to_value(JsonInclusionListV1(as_obj.clone())).unwrap(),
            as_json,
            "encoding for {}",
            name
        );
        assert_eq!(
            serde_json::from_value::<JsonInclusionListV1>(as_json)
                .unwrap()
                .0,
            as_obj,
            "decoding for {}",
            name
        );
    }

    #[test]
    fn inclusion_list_serde() {
        assert_inclusion_list_serde("empty", generate_progressive_transactions(&[]), json!([]));
        assert_inclusion_list_serde(
            "one empty tx",
            generate_progressive_transactions(&[0]),
            json!(["0x"]),
        );
        assert_inclusion_list_serde(
            "mixed bag",
            generate_progressive_transactions(&[0, 1, 3, 0]),
            json!(["0x", "0x00", "0x000000", "0x"]),
        );
    }

    #[tokio::test]
    async fn get_block_by_number_request() {
        Tester::new(true)
            .assert_request_equals(
                |client| async move {
                    let _ = client
                        .get_block_by_number(BlockByNumberQuery::Tag(LATEST_TAG))
                        .await;
                },
                json!({
                    "id": STATIC_ID,
                    "jsonrpc": JSONRPC_VERSION,
                    "method": ETH_GET_BLOCK_BY_NUMBER,
                    "params": ["latest", false]
                }),
            )
            .await;

        Tester::new(false)
            .assert_auth_failure(|client| async move {
                client
                    .get_block_by_number(BlockByNumberQuery::Tag(LATEST_TAG))
                    .await
            })
            .await;
    }

    #[tokio::test]
    async fn get_inclusion_list_v1_request() {
        Tester::new(true)
            .assert_request_equals(
                |client| async move {
                    let _ = client.get_inclusion_list_v1().await;
                },
                json!({
                    "id": STATIC_ID,
                    "jsonrpc": JSONRPC_VERSION,
                    "method": ENGINE_GET_INCLUSION_LIST_V1,
                    "params": []
                }),
            )
            .await;

        Tester::new(false)
            .assert_auth_failure(|client| async move { client.get_inclusion_list_v1().await })
            .await;
    }

    #[tokio::test]
    async fn forkchoice_updated_v1_with_payload_attributes_request() {
        Tester::new(true)
            .assert_request_equals(
                |client| async move {
                    let _ = client
                        .forkchoice_updated_v1(
                            ForkchoiceState {
                                head_block_hash: ExecutionBlockHash::repeat_byte(1),
                                safe_block_hash: ExecutionBlockHash::repeat_byte(1),
                                finalized_block_hash: ExecutionBlockHash::zero(),
                            },
                            Some(PayloadAttributes::V1(PayloadAttributesV1 {
                                timestamp: 5,
                                prev_randao: Hash256::zero(),
                                suggested_fee_recipient: Address::repeat_byte(0),
                            })),
                        )
                        .await;
                },
                json!({
                    "id": STATIC_ID,
                    "jsonrpc": JSONRPC_VERSION,
                    "method": ENGINE_FORKCHOICE_UPDATED_V1,
                    "params": [{
                        "headBlockHash": HASH_01,
                        "safeBlockHash": HASH_01,
                        "finalizedBlockHash": HASH_00,
                    },
                    {
                        "timestamp":"0x5",
                        "prevRandao": HASH_00,
                        "suggestedFeeRecipient": ADDRESS_00
                    }]
                }),
            )
            .await;

        Tester::new(false)
            .assert_auth_failure(|client| async move {
                client
                    .forkchoice_updated_v1(
                        ForkchoiceState {
                            head_block_hash: ExecutionBlockHash::repeat_byte(1),
                            safe_block_hash: ExecutionBlockHash::repeat_byte(1),
                            finalized_block_hash: ExecutionBlockHash::zero(),
                        },
                        Some(PayloadAttributes::V1(PayloadAttributesV1 {
                            timestamp: 5,
                            prev_randao: Hash256::zero(),
                            suggested_fee_recipient: Address::repeat_byte(0),
                        })),
                    )
                    .await
            })
            .await;
    }

    #[tokio::test]
    async fn forkchoice_updated_v5_with_payload_attributes_request() {
        let payload_attributes = || {
            Some(PayloadAttributes::V5(PayloadAttributesV5 {
                timestamp: 5,
                prev_randao: Hash256::zero(),
                suggested_fee_recipient: Address::repeat_byte(0),
                withdrawals: vec![],
                parent_beacon_block_root: Hash256::zero(),
                slot_number: 7,
                target_gas_limit: 30_000_000,
                dependency_inclusion_materials: None,
                inclusion_list_transactions: ProgressiveVariableList::new(vec![
                    ProgressiveVariableList::new(vec![0x02, 0xf8, 0x6f]).unwrap(),
                ])
                .unwrap(),
            }))
        };

        // Columns 0, 7, 8 and 127: first byte 0x81, second byte 0x01, last byte 0x80.
        let custody_columns: [ColumnIndex; 4] = [0, 7, 8, 127];

        Tester::new(true)
            .assert_request_equals(
                |client| async move {
                    let _ = client
                        .forkchoice_updated_v5(
                            ForkchoiceState {
                                head_block_hash: ExecutionBlockHash::repeat_byte(1),
                                safe_block_hash: ExecutionBlockHash::repeat_byte(1),
                                finalized_block_hash: ExecutionBlockHash::zero(),
                            },
                            payload_attributes(),
                            Some(&custody_columns),
                        )
                        .await;
                },
                json!({
                    "id": STATIC_ID,
                    "jsonrpc": JSONRPC_VERSION,
                    "method": ENGINE_FORKCHOICE_UPDATED_V5,
                    "params": [{
                        "headBlockHash": HASH_01,
                        "safeBlockHash": HASH_01,
                        "finalizedBlockHash": HASH_00,
                    },
                    {
                        "timestamp": "0x5",
                        "prevRandao": HASH_00,
                        "suggestedFeeRecipient": ADDRESS_00,
                        "withdrawals": [],
                        "parentBeaconBlockRoot": HASH_00,
                        "slotNumber": "0x7",
                        "targetGasLimit": "0x1c9c380",
                        "inclusionListTransactions": ["0x02f86f"],
                    },
                    "0x81010000000000000000000000000080"]
                }),
            )
            .await
            .with_preloaded_responses(
                // engine_forkchoiceUpdatedV5 response validation
                vec![json!({
                    "id": STATIC_ID,
                    "jsonrpc": JSONRPC_VERSION,
                    "result": {
                        "payloadStatus": {
                            "status": "VALID",
                            "latestValidHash": HASH_01,
                            "validationError": null,
                            "inclusionListSatisfied": true,
                        },
                        "payloadId": "0xa247243752eb10b4"
                    }
                })],
                |client| async move {
                    let response = client
                        .forkchoice_updated_v5(
                            ForkchoiceState {
                                head_block_hash: ExecutionBlockHash::repeat_byte(1),
                                safe_block_hash: ExecutionBlockHash::repeat_byte(1),
                                finalized_block_hash: ExecutionBlockHash::zero(),
                            },
                            payload_attributes(),
                            None,
                        )
                        .await
                        .unwrap();
                    assert_eq!(
                        response,
                        ForkchoiceUpdatedResponse {
                            payload_status: PayloadStatusV1 {
                                status: PayloadStatusV1Status::Valid,
                                latest_valid_hash: Some(ExecutionBlockHash::repeat_byte(1)),
                                validation_error: None,
                                inclusion_list_satisfied: Some(true),
                            },
                            payload_id: Some(str_to_payload_id("0xa247243752eb10b4")),
                        }
                    );
                },
            )
            .await;

        Tester::new(false)
            .assert_auth_failure(|client| async move {
                client
                    .forkchoice_updated_v5(
                        ForkchoiceState {
                            head_block_hash: ExecutionBlockHash::repeat_byte(1),
                            safe_block_hash: ExecutionBlockHash::repeat_byte(1),
                            finalized_block_hash: ExecutionBlockHash::zero(),
                        },
                        payload_attributes(),
                        None,
                    )
                    .await
            })
            .await;
    }

    #[tokio::test]
    async fn get_payload_v1_request() {
        Tester::new(true)
            .assert_request_equals(
                |client| async move {
                    let _ = client.get_payload_v1::<Spec>([42; 8]).await;
                },
                json!({
                    "id": STATIC_ID,
                    "jsonrpc": JSONRPC_VERSION,
                    "method": ENGINE_GET_PAYLOAD_V1,
                    "params": ["0x2a2a2a2a2a2a2a2a"]
                }),
            )
            .await;

        Tester::new(false)
            .assert_auth_failure(
                |client| async move { client.get_payload_v1::<Spec>([42; 8]).await },
            )
            .await;
    }

    #[tokio::test]
    async fn new_payload_v1_request() {
        Tester::new(true)
            .assert_request_equals(
                |client| async move {
                    let _ = client
                        .new_payload_v1::<Spec>(ExecutionPayload::Bellatrix(
                            ExecutionPayloadBellatrix {
                                parent_hash: ExecutionBlockHash::repeat_byte(0),
                                fee_recipient: Address::repeat_byte(1),
                                state_root: Hash256::repeat_byte(1),
                                receipts_root: Hash256::repeat_byte(0),
                                logs_bloom: vec![1; 256].try_into().unwrap(),
                                prev_randao: Hash256::repeat_byte(1),
                                block_number: 0,
                                gas_limit: 1,
                                gas_used: 2,
                                timestamp: 42,
                                extra_data: vec![].try_into().unwrap(),
                                base_fee_per_gas: Uint256::from(1),
                                block_hash: ExecutionBlockHash::repeat_byte(1),
                                transactions: vec![].try_into().unwrap(),
                            },
                        ))
                        .await;
                },
                json!({
                    "id": STATIC_ID,
                    "jsonrpc": JSONRPC_VERSION,
                    "method": ENGINE_NEW_PAYLOAD_V1,
                    "params": [{
                        "parentHash": HASH_00,
                        "feeRecipient": ADDRESS_01,
                        "stateRoot": HASH_01,
                        "receiptsRoot": HASH_00,
                        "logsBloom": LOGS_BLOOM_01,
                        "prevRandao": HASH_01,
                        "blockNumber": "0x0",
                        "gasLimit": "0x1",
                        "gasUsed": "0x2",
                        "timestamp": "0x2a",
                        "extraData": "0x",
                        "baseFeePerGas": "0x1",
                        "blockHash": HASH_01,
                        "transactions": [],
                    }]
                }),
            )
            .await;

        Tester::new(false)
            .assert_auth_failure(|client| async move {
                client
                    .new_payload_v1::<Spec>(ExecutionPayload::Bellatrix(
                        ExecutionPayloadBellatrix {
                            parent_hash: ExecutionBlockHash::repeat_byte(0),
                            fee_recipient: Address::repeat_byte(1),
                            state_root: Hash256::repeat_byte(1),
                            receipts_root: Hash256::repeat_byte(0),
                            logs_bloom: vec![1; 256].try_into().unwrap(),
                            prev_randao: Hash256::repeat_byte(1),
                            block_number: 0,
                            gas_limit: 1,
                            gas_used: 2,
                            timestamp: 42,
                            extra_data: vec![].try_into().unwrap(),
                            base_fee_per_gas: Uint256::from(1),
                            block_hash: ExecutionBlockHash::repeat_byte(1),
                            transactions: vec![].try_into().unwrap(),
                        },
                    ))
                    .await
            })
            .await;
    }

    #[tokio::test]
    async fn forkchoice_updated_v1_request() {
        Tester::new(true)
            .assert_request_equals(
                |client| async move {
                    let _ = client
                        .forkchoice_updated_v1(
                            ForkchoiceState {
                                head_block_hash: ExecutionBlockHash::repeat_byte(0),
                                safe_block_hash: ExecutionBlockHash::repeat_byte(0),
                                finalized_block_hash: ExecutionBlockHash::repeat_byte(1),
                            },
                            None,
                        )
                        .await;
                },
                json!({
                    "id": STATIC_ID,
                    "jsonrpc": JSONRPC_VERSION,
                    "method": ENGINE_FORKCHOICE_UPDATED_V1,
                    "params": [{
                        "headBlockHash": HASH_00,
                        "safeBlockHash": HASH_00,
                        "finalizedBlockHash": HASH_01,
                    }, JSON_NULL]
                }),
            )
            .await;

        Tester::new(false)
            .assert_auth_failure(|client| async move {
                client
                    .forkchoice_updated_v1(
                        ForkchoiceState {
                            head_block_hash: ExecutionBlockHash::repeat_byte(0),
                            safe_block_hash: ExecutionBlockHash::repeat_byte(0),
                            finalized_block_hash: ExecutionBlockHash::repeat_byte(1),
                        },
                        None,
                    )
                    .await
            })
            .await;
    }

    fn str_to_payload_id(s: &str) -> PayloadId {
        serde_json::from_str::<TransparentJsonPayloadId>(&format!("\"{}\"", s))
            .unwrap()
            .into()
    }

    #[test]
    fn str_payload_id() {
        assert_eq!(
            str_to_payload_id("0x002a2a2a2a2a2a01"),
            [0, 42, 42, 42, 42, 42, 42, 1]
        );
    }

    /// Test vectors provided by Geth:
    ///
    /// https://notes.ethereum.org/@9AeMAlpyQYaAAyuj47BzRw/rkwW3ceVY
    ///
    /// The `id` field has been modified on these vectors to match the one we use.
    #[tokio::test]
    async fn geth_test_vectors() {
        Tester::new(true)
            .assert_request_equals(
                // engine_forkchoiceUpdatedV1 (prepare payload) REQUEST validation
                |client| async move {
                    let _ = client
                        .forkchoice_updated_v1(
                            ForkchoiceState {
                                head_block_hash: ExecutionBlockHash::from_str("0x3b8fb240d288781d4aac94d3fd16809ee413bc99294a085798a589dae51ddd4a").unwrap(),
                                safe_block_hash: ExecutionBlockHash::from_str("0x3b8fb240d288781d4aac94d3fd16809ee413bc99294a085798a589dae51ddd4a").unwrap(),
                                finalized_block_hash: ExecutionBlockHash::zero(),
                            },
                            Some(PayloadAttributes::V1(PayloadAttributesV1 {
                                timestamp: 5,
                                prev_randao: Hash256::zero(),
                                suggested_fee_recipient: Address::from_str("0xa94f5374fce5edbc8e2a8697c15331677e6ebf0b").unwrap(),
                            }))
                        )
                        .await;
                },
                json!({
                    "id": STATIC_ID,
                    "jsonrpc": JSONRPC_VERSION,
                    "method": ENGINE_FORKCHOICE_UPDATED_V1,
                    "params": [{
                        "headBlockHash": "0x3b8fb240d288781d4aac94d3fd16809ee413bc99294a085798a589dae51ddd4a",
                        "safeBlockHash": "0x3b8fb240d288781d4aac94d3fd16809ee413bc99294a085798a589dae51ddd4a",
                        "finalizedBlockHash": HASH_00,
                    },
                    {
                        "timestamp":"0x5",
                        "prevRandao": HASH_00,
                        "suggestedFeeRecipient":"0xa94f5374fce5edbc8e2a8697c15331677e6ebf0b"
                    }]
                })
            )
            .await
            .with_preloaded_responses(
                // engine_forkchoiceUpdatedV1 (prepare payload) RESPONSE validation
                vec![json!({
                    "id": STATIC_ID,
                    "jsonrpc": JSONRPC_VERSION,
                    "result": {
                        "payloadStatus": {
                            "status": "VALID",
                            "latestValidHash": HASH_00,
                            "validationError": ""
                        },
                        "payloadId": "0xa247243752eb10b4"
                    }
                })],
                |client| async move {
                    let response = client
                        .forkchoice_updated_v1(
                            ForkchoiceState {
                                head_block_hash: ExecutionBlockHash::from_str("0x3b8fb240d288781d4aac94d3fd16809ee413bc99294a085798a589dae51ddd4a").unwrap(),
                                safe_block_hash: ExecutionBlockHash::from_str("0x3b8fb240d288781d4aac94d3fd16809ee413bc99294a085798a589dae51ddd4a").unwrap(),
                                finalized_block_hash: ExecutionBlockHash::zero(),
                            },
                            Some(PayloadAttributes::V1(PayloadAttributesV1 {
                                timestamp: 5,
                                prev_randao: Hash256::zero(),
                                suggested_fee_recipient: Address::from_str("0xa94f5374fce5edbc8e2a8697c15331677e6ebf0b").unwrap(),
                            }))
                        )
                        .await
                        .unwrap();
                    assert_eq!(response, ForkchoiceUpdatedResponse {
                        payload_status: PayloadStatusV1 {
                            status: PayloadStatusV1Status::Valid,
                            latest_valid_hash: Some(ExecutionBlockHash::zero()),
                            validation_error: Some(String::new()),
                            inclusion_list_satisfied: None,
                        },
                        payload_id:
                            Some(str_to_payload_id("0xa247243752eb10b4")),
                    });
                },
            )
            .await
            .assert_request_equals(
                // engine_getPayloadV1 REQUEST validation
                |client| async move {
                    let _ = client
                        .get_payload_v1::<Spec>(str_to_payload_id("0xa247243752eb10b4"))
                        .await;
                },
                json!({
                    "id": STATIC_ID,
                    "jsonrpc": JSONRPC_VERSION,
                    "method": ENGINE_GET_PAYLOAD_V1,
                    "params": ["0xa247243752eb10b4"]
                })
            )
            .await
            .with_preloaded_responses(
                // engine_getPayloadV1 RESPONSE validation
                vec![json!({
                    "jsonrpc":JSONRPC_VERSION,
                    "id":STATIC_ID,
                    "result":{
                        "parentHash":"0x3b8fb240d288781d4aac94d3fd16809ee413bc99294a085798a589dae51ddd4a",
                        "feeRecipient":"0xa94f5374fce5edbc8e2a8697c15331677e6ebf0b",
                        "stateRoot":"0xca3149fa9e37db08d1cd49c9061db1002ef1cd58db2210f2115c8c989b2bdf45",
                        "receiptsRoot":"0x56e81f171bcc55a6ff8345e692c0f86e5b48e01b996cadc001622fb5e363b421",
                        "logsBloom": LOGS_BLOOM_00,
                        "prevRandao": HASH_00,
                        "blockNumber":"0x1",
                        "gasLimit":"0x1c95111",
                        "gasUsed":"0x0",
                        "timestamp":"0x5",
                        "extraData":"0x",
                        "baseFeePerGas":"0x7",
                        "blockHash":"0x6359b8381a370e2f54072a5784ddd78b6ed024991558c511d4452eb4f6ac898c",
                        "transactions":[],
                    }
                })],
                |client| async move {
                    let payload: ExecutionPayload<_> = client
                        .get_payload_v1::<Spec>(str_to_payload_id("0xa247243752eb10b4"))
                        .await
                        .unwrap()
                        .into();

                    let expected = ExecutionPayload::Bellatrix(ExecutionPayloadBellatrix {
                            parent_hash: ExecutionBlockHash::from_str("0x3b8fb240d288781d4aac94d3fd16809ee413bc99294a085798a589dae51ddd4a").unwrap(),
                            fee_recipient: Address::from_str("0xa94f5374fce5edbc8e2a8697c15331677e6ebf0b").unwrap(),
                            state_root: Hash256::from_str("0xca3149fa9e37db08d1cd49c9061db1002ef1cd58db2210f2115c8c989b2bdf45").unwrap(),
                            receipts_root: Hash256::from_str("0x56e81f171bcc55a6ff8345e692c0f86e5b48e01b996cadc001622fb5e363b421").unwrap(),
                            logs_bloom: vec![0; 256].try_into().unwrap(),
                            prev_randao: Hash256::zero(),
                            block_number: 1,
                            gas_limit: u64::from_str_radix("1c95111",16).unwrap(),
                            gas_used: 0,
                            timestamp: 5,
                            extra_data: vec![].try_into().unwrap(),
                            base_fee_per_gas: Uint256::from(7),
                            block_hash: ExecutionBlockHash::from_str("0x6359b8381a370e2f54072a5784ddd78b6ed024991558c511d4452eb4f6ac898c").unwrap(),
                            transactions: vec![].try_into().unwrap(),
                        });

                    assert_eq!(payload, expected);
                },
            )
            .await
            .assert_request_equals(
                // engine_newPayloadV1 REQUEST validation
                |client| async move {
                    let _ = client
                        .new_payload_v1::<Spec>(ExecutionPayload::Bellatrix(ExecutionPayloadBellatrix{
                            parent_hash: ExecutionBlockHash::from_str("0x3b8fb240d288781d4aac94d3fd16809ee413bc99294a085798a589dae51ddd4a").unwrap(),
                            fee_recipient: Address::from_str("0xa94f5374fce5edbc8e2a8697c15331677e6ebf0b").unwrap(),
                            state_root: Hash256::from_str("0xca3149fa9e37db08d1cd49c9061db1002ef1cd58db2210f2115c8c989b2bdf45").unwrap(),
                            receipts_root: Hash256::from_str("0x56e81f171bcc55a6ff8345e692c0f86e5b48e01b996cadc001622fb5e363b421").unwrap(),
                            logs_bloom: vec![0; 256].try_into().unwrap(),
                            prev_randao: Hash256::zero(),
                            block_number: 1,
                            gas_limit: u64::from_str_radix("1c9c380",16).unwrap(),
                            gas_used: 0,
                            timestamp: 5,
                            extra_data: vec![].try_into().unwrap(),
                            base_fee_per_gas: Uint256::from(7),
                            block_hash: ExecutionBlockHash::from_str("0x3559e851470f6e7bbed1db474980683e8c315bfce99b2a6ef47c057c04de7858").unwrap(),
                            transactions: vec![].try_into().unwrap(),
                        }))
                        .await;
                },
                json!({
                    "id": STATIC_ID,
                    "jsonrpc": JSONRPC_VERSION,
                    "method": ENGINE_NEW_PAYLOAD_V1,
                    "params": [{
                        "parentHash":"0x3b8fb240d288781d4aac94d3fd16809ee413bc99294a085798a589dae51ddd4a",
                        "feeRecipient":"0xa94f5374fce5edbc8e2a8697c15331677e6ebf0b",
                        "stateRoot":"0xca3149fa9e37db08d1cd49c9061db1002ef1cd58db2210f2115c8c989b2bdf45",
                        "receiptsRoot":"0x56e81f171bcc55a6ff8345e692c0f86e5b48e01b996cadc001622fb5e363b421",
                        "logsBloom": LOGS_BLOOM_00,
                        "prevRandao": HASH_00,
                        "blockNumber":"0x1",
                        "gasLimit":"0x1c9c380",
                        "gasUsed":"0x0",
                        "timestamp":"0x5",
                        "extraData":"0x",
                        "baseFeePerGas":"0x7",
                        "blockHash":"0x3559e851470f6e7bbed1db474980683e8c315bfce99b2a6ef47c057c04de7858",
                        "transactions":[],
                    }],
                })
            )
            .await
            .with_preloaded_responses(
                // engine_newPayloadV1 RESPONSE validation
                vec![json!({
                    "jsonrpc": JSONRPC_VERSION,
                    "id": STATIC_ID,
                    "result":{
                        "status":"VALID",
                        "latestValidHash":"0x3559e851470f6e7bbed1db474980683e8c315bfce99b2a6ef47c057c04de7858",
                        "validationError":"",
                    }
                })],
                |client| async move {
                    let response = client
                        .new_payload_v1::<Spec>(ExecutionPayload::Bellatrix(ExecutionPayloadBellatrix::default()))
                        .await
                        .unwrap();

                    assert_eq!(response,
                               PayloadStatusV1 {
                            status: PayloadStatusV1Status::Valid,
                            latest_valid_hash: Some(ExecutionBlockHash::from_str("0x3559e851470f6e7bbed1db474980683e8c315bfce99b2a6ef47c057c04de7858").unwrap()),
                            validation_error: Some(String::new()),
                            inclusion_list_satisfied: None,
                        }
                    );
                },
            )
            .await
            .assert_request_equals(
                // engine_forkchoiceUpdatedV1 REQUEST validation
                |client| async move {
                    let _ = client
                        .forkchoice_updated_v1(
                            ForkchoiceState {
                                head_block_hash: ExecutionBlockHash::from_str("0x3559e851470f6e7bbed1db474980683e8c315bfce99b2a6ef47c057c04de7858").unwrap(),
                                safe_block_hash: ExecutionBlockHash::from_str("0x3559e851470f6e7bbed1db474980683e8c315bfce99b2a6ef47c057c04de7858").unwrap(),
                                finalized_block_hash: ExecutionBlockHash::from_str("0x3b8fb240d288781d4aac94d3fd16809ee413bc99294a085798a589dae51ddd4a").unwrap(),
                            },
                            None,
                        )
                        .await;
                },
                json!({
                    "jsonrpc": JSONRPC_VERSION,
                    "method": ENGINE_FORKCHOICE_UPDATED_V1,
                    "params": [
                        {
                            "headBlockHash":"0x3559e851470f6e7bbed1db474980683e8c315bfce99b2a6ef47c057c04de7858",
                            "safeBlockHash":"0x3559e851470f6e7bbed1db474980683e8c315bfce99b2a6ef47c057c04de7858",
                            "finalizedBlockHash":"0x3b8fb240d288781d4aac94d3fd16809ee413bc99294a085798a589dae51ddd4a"
                        }, JSON_NULL],
                    "id": STATIC_ID
                })
            )
            .await
            .with_preloaded_responses(
                // engine_forkchoiceUpdatedV1 RESPONSE validation
                vec![json!({
                    "jsonrpc": JSONRPC_VERSION,
                    "id": STATIC_ID,
                    "result": {
                        "payloadStatus": {
                            "status": "VALID",
                            "latestValidHash": HASH_00,
                            "validationError": ""
                        },
                        "payloadId": JSON_NULL,
                    }
                })],
                |client| async move {
                    let response = client
                        .forkchoice_updated_v1(
                            ForkchoiceState {
                                head_block_hash: ExecutionBlockHash::from_str("0x3559e851470f6e7bbed1db474980683e8c315bfce99b2a6ef47c057c04de7858").unwrap(),
                                safe_block_hash: ExecutionBlockHash::from_str("0x3559e851470f6e7bbed1db474980683e8c315bfce99b2a6ef47c057c04de7858").unwrap(),
                                finalized_block_hash: ExecutionBlockHash::from_str("0x3b8fb240d288781d4aac94d3fd16809ee413bc99294a085798a589dae51ddd4a").unwrap(),
                            },
                            None,
                        )
                        .await
                        .unwrap();
                    assert_eq!(response, ForkchoiceUpdatedResponse {
                        payload_status: PayloadStatusV1 {
                            status: PayloadStatusV1Status::Valid,
                            latest_valid_hash: Some(ExecutionBlockHash::zero()),
                            validation_error: Some(String::new()),
                            inclusion_list_satisfied: None,
                        },
                        payload_id: None,
                    });
                },
            )
            .await;
    }
}

#[cfg(test)]
mod private_pq8288_tests {
    use super::*;
    use crate::auth::JwtKey;
    use crate::test_utils::{DEFAULT_ENGINE_CAPABILITIES, DEFAULT_JWT_SECRET, MockServer};
    use types::{ConsensusProfile, ExecutionRequestsPqCurrent, ExecutionRequestsRef, Spec};

    fn client(server: &MockServer<Spec>, echo: bool, private: bool) -> HttpJsonRpc {
        let url = if echo {
            format!("{}/echo", server.url())
        } else {
            server.url()
        };
        HttpJsonRpc::new_with_auth(
            SensitiveUrl::parse(&url).unwrap(),
            Auth::new(JwtKey::from_slice(&DEFAULT_JWT_SECRET).unwrap(), None, None).unwrap(),
            None,
        )
        .unwrap()
        .with_consensus_profile(if private {
            ConsensusProfile::Pq8288Genesis
        } else {
            ConsensusProfile::HezeFe2a31bd
        })
    }
    fn last(server: &MockServer<Spec>) -> serde_json::Value {
        serde_json::from_slice(&server.last_echo_request()).unwrap()
    }
    fn payload() -> types::ExecutionPayloadGloas<Spec> {
        types::ExecutionPayloadGloas {
            dependency_proof: Some(types::DependencyProof8288::empty()),
            ..Default::default()
        }
    }

    #[tokio::test]
    async fn public8288_engine_requires_gloas_and_v8() {
        let server = MockServer::unit_testing();
        let api = client(&server, true, false).with_consensus_profile(ConsensusProfile::Public8288);
        let _ = api.get_payload_v6::<Spec>(ForkName::Gloas, [0; 8]).await;
        assert_eq!(last(&server)["method"], "engine_getPayloadV8");
        for fork in [ForkName::PqCurrent, ForkName::Pq022] {
            assert!(matches!(
                api.get_payload_v6::<Spec>(fork, [0; 8]).await,
                Err(Error::UnsupportedForkVariant(_))
            ));
        }
        assert!(matches!(
            client(&server, true, true)
                .get_payload_v6::<Spec>(ForkName::Gloas, [0; 8])
                .await,
            Err(Error::UnsupportedForkVariant(_))
        ));
    }

    #[tokio::test]
    async fn private_8288_engine_uses_four_parameter_v7_and_v8_and_v4_forkchoice() {
        let server = MockServer::unit_testing();
        let api = client(&server, true, true);
        let payload = payload();
        let requests = ExecutionRequestsPqCurrent::default();
        let request = NewPayloadRequestGloas {
            native_inclusion_list_materials: None,
            native_inclusion_list_transactions: None,
            execution_payload: &payload,
            versioned_hashes: vec![],
            parent_beacon_block_root: Hash256::ZERO,
            execution_requests: ExecutionRequestsRef::PqCurrent(&requests),
        };
        let _ = api.new_payload_v5_gloas(request).await;
        let sent = last(&server);
        assert_eq!(sent["method"], "engine_newPayloadV7");
        assert_eq!(sent["params"].as_array().unwrap().len(), 4);
        assert_eq!(sent["params"][0]["dependencyProof"], "0x");
        let _ = api
            .get_payload_v6::<Spec>(ForkName::PqCurrent, [0; 8])
            .await;
        assert_eq!(last(&server)["method"], "engine_getPayloadV8");
        let mut capabilities = DEFAULT_ENGINE_CAPABILITIES;
        capabilities.forkchoice_updated_v5 = true;
        *api.engine_capabilities_cache.lock().await = Some(CachedResponse::new(capabilities));
        let state = ForkchoiceState {
            head_block_hash: ExecutionBlockHash::default(),
            safe_block_hash: ExecutionBlockHash::default(),
            finalized_block_hash: ExecutionBlockHash::default(),
        };
        let _ = api.forkchoice_updated(state, None, None).await;
        assert_eq!(last(&server)["method"], "engine_forkchoiceUpdatedV4");
    }

    #[tokio::test]
    async fn private_8288_engine_requires_explicit_profile_and_both_method_capabilities() {
        let server = MockServer::unit_testing();
        let payload = payload();
        let requests = ExecutionRequestsPqCurrent::default();
        let request = || {
            NewPayloadRequest::Gloas(NewPayloadRequestGloas {
                native_inclusion_list_materials: None,
                native_inclusion_list_transactions: None,
                execution_payload: &payload,
                versioned_hashes: vec![],
                parent_beacon_block_root: Hash256::ZERO,
                execution_requests: ExecutionRequestsRef::PqCurrent(&requests),
            })
        };
        let old = client(&server, true, false);
        assert!(matches!(
            old.new_payload_v5_gloas(request().as_gloas().unwrap().clone())
                .await,
            Err(Error::BadResponse(_))
        ));
        let private = client(&server, true, true);
        for (new, get) in [(false, false), (true, false), (false, true)] {
            let mut capabilities = DEFAULT_ENGINE_CAPABILITIES;
            capabilities.new_payload_v7_pq8288 = new;
            capabilities.get_payload_v8 = get;
            *private.engine_capabilities_cache.lock().await =
                Some(CachedResponse::new(capabilities));
            assert!(matches!(
                private.new_payload(request()).await,
                Err(Error::RequiredMethodUnsupported(_))
            ));
            assert!(matches!(
                private
                    .get_payload::<Spec>(ForkName::PqCurrent, [0; 8])
                    .await,
                Err(Error::RequiredMethodUnsupported(_))
            ));
        }
    }

    #[tokio::test]
    async fn private_8288_body_v3_distinguishes_empty_and_unavailable_proof() {
        for proof in [json!("0x"), serde_json::Value::Null] {
            let server = MockServer::unit_testing();
            let api = client(&server, false, true);
            server.push_preloaded_response(json!({"id": STATIC_ID, "jsonrpc": JSONRPC_VERSION, "result": [{"transactions": [], "withdrawals": [], "blockAccessList": "0xc0", "dependencyProof": proof}]}));
            let response = api
                .get_payload_bodies_by_hash_v2::<Spec>(vec![ExecutionBlockHash::default()])
                .await
                .unwrap();
            let body = response[0].as_ref().unwrap();
            assert_eq!(body.dependency_proof.is_some(), !proof.is_null());
            if let Some(bytes) = &body.dependency_proof {
                assert!(bytes.is_empty());
            }
        }
        let server = MockServer::unit_testing();
        let api = client(&server, false, true);
        server.push_preloaded_response(
            json!([{"transactions": [], "withdrawals": [], "blockAccessList": "0xc0"}]),
        );
        assert!(
            api.get_payload_bodies_by_hash_v2::<Spec>(vec![ExecutionBlockHash::default()])
                .await
                .is_err()
        );
        let echo = client(&server, true, true);
        let _ = echo.get_payload_bodies_by_hash_v2::<Spec>(vec![]).await;
        assert_eq!(last(&server)["method"], "engine_getPayloadBodiesByHashV3");
    }
}

#[cfg(test)]
mod native_pq_il_engine_tests {
    use super::*;
    use crate::test_utils::{DEFAULT_ENGINE_CAPABILITIES, MockServer};
    use types::{ConsensusProfile, ExecutionRequestsPq022, ExecutionRequestsRef, MinimalEthSpec};
    type E = MinimalEthSpec;

    fn client(server: &MockServer<E>) -> HttpJsonRpc {
        use crate::auth::JwtKey;
        use crate::test_utils::DEFAULT_JWT_SECRET;
        HttpJsonRpc::new_with_auth(
            SensitiveUrl::parse(&server.url()).unwrap(),
            Auth::new(JwtKey::from_slice(&DEFAULT_JWT_SECRET).unwrap(), None, None).unwrap(),
            None,
        )
        .unwrap()
        .with_consensus_profile(ConsensusProfile::Dependency8288Pq022)
    }
    fn response(status: &str, satisfaction: Option<bool>) -> serde_json::Value {
        let mut value = json!({"id": STATIC_ID, "jsonrpc": JSONRPC_VERSION,
            "result": {"status": status, "latestValidHash": null, "validationError": null}});
        if let Some(satisfied) = satisfaction {
            value["result"]["inclusionListSatisfied"] = json!(satisfied);
        }
        value
    }

    #[tokio::test]
    async fn native_il_engine_preserves_proof_requests_and_exact_valid_only_verdict() {
        let server = MockServer::<E>::unit_testing();
        let api = client(&server);
        let payload = types::ExecutionPayloadGloas::<E> {
            dependency_proof: Some(types::DependencyProof8288::empty()),
            ..Default::default()
        };
        let requests = ExecutionRequestsPq022::<E>::default();
        for (status, verdict, valid) in [
            ("VALID", Some(false), true),
            ("VALID", Some(true), true),
            ("VALID", None, false),
            ("SYNCING", None, true),
            ("ACCEPTED", None, true),
            ("INVALID", None, true),
            ("SYNCING", Some(false), false),
            ("INVALID", Some(true), false),
        ] {
            server.push_preloaded_response(response(status, verdict));
            let result = api
                .new_payload_v5_gloas(NewPayloadRequestGloas {
                    execution_payload: &payload,
                    versioned_hashes: vec![],
                    parent_beacon_block_root: Hash256::ZERO,
                    execution_requests: ExecutionRequestsRef::Pq022(&requests),
                    native_inclusion_list_materials: None,
                    native_inclusion_list_transactions: Some(
                        ProgressiveTransactions::new(vec![
                            ssz_types::ProgressiveVariableList::new(vec![3_u8, 0, 1]).unwrap(),
                        ])
                        .unwrap(),
                    ),
                })
                .await;
            assert_eq!(result.is_ok(), valid, "{status}/{verdict:?}: {result:?}");
            if let Ok(result) = result {
                assert_eq!(result.inclusion_list_satisfied, verdict);
            }
            let sent: serde_json::Value = server.ctx.previous_request.lock().clone().unwrap();
            assert_eq!(sent["method"], ENGINE_NEW_PAYLOAD_PQ_IL_V1);
            assert_eq!(sent["params"].as_array().unwrap().len(), 5);
            assert_eq!(sent["params"][0]["dependencyProof"], "0x");
            assert_eq!(sent["params"][3], json!([]));
            assert_eq!(sent["params"][4], json!(["0x030001"]));
        }
    }

    #[tokio::test]
    async fn native_il_engine_never_falls_back_to_legacy_payload_or_forkchoice() {
        let server = MockServer::<E>::unit_testing();
        let api = client(&server);
        let payload = types::ExecutionPayloadGloas::<E> {
            dependency_proof: Some(types::DependencyProof8288::empty()),
            ..Default::default()
        };
        let requests = ExecutionRequestsPq022::<E>::default();
        let request = || {
            NewPayloadRequest::Gloas(NewPayloadRequestGloas {
                execution_payload: &payload,
                versioned_hashes: vec![],
                parent_beacon_block_root: Hash256::ZERO,
                execution_requests: ExecutionRequestsRef::Pq022(&requests),
                native_inclusion_list_materials: None,
                native_inclusion_list_transactions: Some(ProgressiveTransactions::empty()),
            })
        };
        for (new, get, fcu) in [
            (false, true, true),
            (true, false, true),
            (true, true, false),
        ] {
            let mut capabilities = DEFAULT_ENGINE_CAPABILITIES;
            capabilities.new_payload_v7_pq8288 = true;
            capabilities.new_payload_pq_il_v1 = new;
            capabilities.get_payload_v8 = get;
            capabilities.forkchoice_updated_v5 = fcu;
            *api.engine_capabilities_cache.lock().await = Some(CachedResponse::new(capabilities));
            if !new || !get {
                assert!(matches!(
                    api.new_payload(request()).await,
                    Err(Error::RequiredMethodUnsupported(_))
                ));
            }
            if !new || !fcu {
                assert!(matches!(
                    api.forkchoice_updated(
                        ForkchoiceState {
                            head_block_hash: ExecutionBlockHash::default(),
                            safe_block_hash: ExecutionBlockHash::default(),
                            finalized_block_hash: ExecutionBlockHash::default(),
                        },
                        None,
                        None
                    )
                    .await,
                    Err(Error::RequiredMethodUnsupported(_))
                ));
            }
        }
        let mut missing = request().as_gloas().unwrap().clone();
        missing.native_inclusion_list_transactions = None;
        assert!(matches!(
            api.new_payload_v5_gloas(missing).await,
            Err(Error::BadResponse(_))
        ));
        let mut capabilities = DEFAULT_ENGINE_CAPABILITIES;
        capabilities.new_payload_pq_il_v1 = true;
        capabilities.get_payload_v8 = true;
        *api.engine_capabilities_cache.lock().await = Some(CachedResponse::new(capabilities));
        server.push_preloaded_response(json!({"id": STATIC_ID, "jsonrpc": JSONRPC_VERSION,
            "result": {"payloadStatus": {"status":"VALID", "latestValidHash": null,
                "validationError":null, "inclusionListSatisfied":false}, "payloadId":null}}));
        let result = api
            .forkchoice_updated(
                ForkchoiceState {
                    head_block_hash: ExecutionBlockHash::default(),
                    safe_block_hash: ExecutionBlockHash::default(),
                    finalized_block_hash: ExecutionBlockHash::default(),
                },
                None,
                None,
            )
            .await
            .unwrap();
        assert_eq!(result.payload_status.inclusion_list_satisfied, Some(false));
        let sent: serde_json::Value = server.ctx.previous_request.lock().clone().unwrap();
        assert_eq!(sent["method"], ENGINE_FORKCHOICE_UPDATED_V5);
    }
    // These are actual HTTP wire/capability controls. They do not claim a mock
    // response is cryptographic authority; the paired EL probe is independent.
    fn material() -> types::NativeInclusionMaterial8288 {
        let vectors: serde_json::Value = serde_json::from_str(include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../consensus/types/tests/fixtures/native-il-material/codec.json"
        )))
        .unwrap();
        serde_json::from_value(vectors[1]["material"].clone()).unwrap()
    }
    #[tokio::test]
    async fn native_il_material_engine_v2_binds_complete_scope_and_refuses_legacy_fallback() {
        let server = MockServer::<E>::unit_testing();
        let api = client(&server);
        let material = material();
        let payload = types::ExecutionPayloadGloas::<E> {
            dependency_proof: Some(types::DependencyProof8288::empty()),
            ..Default::default()
        };
        let requests = ExecutionRequestsPq022::<E>::default();
        let request = || {
            NewPayloadRequest::Gloas(NewPayloadRequestGloas {
                execution_payload: &payload,
                versioned_hashes: vec![],
                parent_beacon_block_root: Hash256::ZERO,
                execution_requests: ExecutionRequestsRef::Pq022(&requests),
                native_inclusion_list_transactions: Some(material.decode().unwrap().transactions),
                native_inclusion_list_materials: Some(vec![material.clone()]),
            })
        };
        let mut caps = DEFAULT_ENGINE_CAPABILITIES;
        caps.new_payload_pq_il_v1 = true;
        caps.new_payload_pq_il_v2 = true;
        caps.get_payload_v8 = true;
        *api.engine_capabilities_cache.lock().await = Some(CachedResponse::new(caps));
        server.push_preloaded_response(response("VALID", Some(false)));
        let result = api.new_payload(request()).await.unwrap();
        assert_eq!(result.inclusion_list_satisfied, Some(false));
        let sent = server.ctx.previous_request.lock().clone().unwrap();
        assert_eq!(sent["method"], ENGINE_NEW_PAYLOAD_PQ_IL_V2);
        assert_eq!(sent["params"].as_array().unwrap().len(), 6);
        assert_eq!(sent["params"][5], json!([material]));
        assert_eq!(sent["params"][4].as_array().unwrap().len(), 2);
        caps.new_payload_pq_il_v2 = false;
        *api.engine_capabilities_cache.lock().await = Some(CachedResponse::new(caps));
        *server.ctx.previous_request.lock() = None;
        assert!(matches!(
            api.new_payload(request()).await,
            Err(Error::RequiredMethodUnsupported(_))
        ));
        assert!(server.ctx.previous_request.lock().is_none());
        let mut too_many = request().as_gloas().unwrap().clone();
        too_many.native_inclusion_list_materials = Some(vec![material; 17]);
        assert!(matches!(
            api.new_payload_v5_gloas(too_many).await,
            Err(Error::BadResponse(_))
        ));
    }
    #[tokio::test]
    async fn native_il_material_service_uses_strict_data_and_crypto_only_boolean() {
        let server = MockServer::<E>::unit_testing();
        let api = client(&server);
        let material = material();
        server.push_preloaded_response(
            json!({"id":STATIC_ID,"jsonrpc":JSONRPC_VERSION,"result":material}),
        );
        assert_eq!(
            api.get_inclusion_list_pq_v1(ExecutionBlockHash::default(), 12)
                .await
                .unwrap(),
            material
        );
        let sent = server.ctx.previous_request.lock().clone().unwrap();
        assert_eq!(sent["method"], ENGINE_GET_INCLUSION_LIST_PQ_V1);
        assert_eq!(sent["params"][1], "0xc");
        for valid in [true, false] {
            server.push_preloaded_response(
                json!({"id":STATIC_ID,"jsonrpc":JSONRPC_VERSION,"result":valid}),
            );
            assert_eq!(
                api.verify_inclusion_list_pq_v1(&material, 12)
                    .await
                    .unwrap(),
                valid
            );
            let sent = server.ctx.previous_request.lock().clone().unwrap();
            assert_eq!(sent["method"], ENGINE_VERIFY_INCLUSION_LIST_PQ_V1);
            assert_eq!(sent["params"], json!([material, "0xc"]));
        }
        server.push_preloaded_response(
            json!({"id":STATIC_ID,"jsonrpc":JSONRPC_VERSION,"result":"false"}),
        );
        assert!(
            api.verify_inclusion_list_pq_v1(&material, 12)
                .await
                .is_err()
        );
        server.push_preloaded_response(
            json!({"id":STATIC_ID,"jsonrpc":JSONRPC_VERSION,"result":"AA=="}),
        );
        assert!(
            api.get_inclusion_list_pq_v1(ExecutionBlockHash::default(), 12)
                .await
                .is_err()
        );
    }
    #[tokio::test]
    async fn native_il_material_fcu_attributes_require_capability_and_preserve_old_wire() {
        let server = MockServer::<E>::unit_testing();
        let api = client(&server);
        let material = material();
        let mut attrs = PayloadAttributes::new(
            12,
            Hash256::ZERO,
            types::Address::ZERO,
            Some(vec![]),
            Some(Hash256::ZERO),
            Some(1),
            Some(30_000_000),
            Some(ProgressiveTransactions::empty()),
        );
        assert!(
            serde_json::to_value(JsonPayloadAttributes::from(attrs.clone()))
                .unwrap()
                .get("dependencyInclusionMaterials")
                .is_none()
        );
        if let PayloadAttributes::V5(value) = &mut attrs {
            value.dependency_inclusion_materials = Some(vec![material.clone()]);
        } else {
            panic!("V5 fixture")
        }
        let state = ForkchoiceState {
            head_block_hash: ExecutionBlockHash::default(),
            safe_block_hash: ExecutionBlockHash::default(),
            finalized_block_hash: ExecutionBlockHash::default(),
        };
        let mut caps = DEFAULT_ENGINE_CAPABILITIES;
        caps.new_payload_pq_il_v1 = true;
        caps.forkchoice_updated_v5 = true;
        *api.engine_capabilities_cache.lock().await = Some(CachedResponse::new(caps));
        assert!(matches!(
            api.forkchoice_updated(state, Some(attrs.clone()), None)
                .await,
            Err(Error::RequiredMethodUnsupported(
                ENGINE_NEW_PAYLOAD_PQ_IL_V2
            ))
        ));
        caps.new_payload_pq_il_v2 = true;
        *api.engine_capabilities_cache.lock().await = Some(CachedResponse::new(caps));
        server.push_preloaded_response(json!({"id":STATIC_ID,"jsonrpc":JSONRPC_VERSION,"result":{"payloadStatus":{"status":"VALID","latestValidHash":null,"validationError":null,"inclusionListSatisfied":true},"payloadId":null}}));
        api.forkchoice_updated(state, Some(attrs), None)
            .await
            .unwrap();
        let sent = server.ctx.previous_request.lock().clone().unwrap();
        assert_eq!(
            sent["params"][1]["dependencyInclusionMaterials"],
            json!([material])
        );
    }
    #[tokio::test]
    async fn native_il_material_capabilities_are_advertised_and_parsed_over_actual_http() {
        let server = MockServer::<E>::unit_testing();
        let api = client(&server);
        server.push_preloaded_response(json!({"id":STATIC_ID,"jsonrpc":JSONRPC_VERSION,"result":[ENGINE_NEW_PAYLOAD_PQ_IL_V2,ENGINE_GET_INCLUSION_LIST_PQ_V1,ENGINE_VERIFY_INCLUSION_LIST_PQ_V1]}));
        let capabilities = api.exchange_capabilities().await.unwrap();
        assert!(
            capabilities.new_payload_pq_il_v2
                && capabilities.get_inclusion_list_pq_v1
                && capabilities.verify_inclusion_list_pq_v1
        );
        let sent = server.ctx.previous_request.lock().clone().unwrap();
        let advertised = sent["params"][0].as_array().unwrap();
        for method in [
            ENGINE_NEW_PAYLOAD_PQ_IL_V2,
            ENGINE_GET_INCLUSION_LIST_PQ_V1,
            ENGINE_VERIFY_INCLUSION_LIST_PQ_V1,
        ] {
            assert!(advertised.contains(&json!(method)));
            assert!(capabilities.to_response().contains(&method));
        }
    }
    #[tokio::test]
    async fn native_complete_profile_requires_explicit_material_snapshot_and_service_capabilities()
    {
        let server = MockServer::<E>::unit_testing();
        let api =
            client(&server).with_consensus_profile(ConsensusProfile::Dependency8288Pq022Material);
        let payload = types::ExecutionPayloadGloas::<E> {
            dependency_proof: Some(types::DependencyProof8288::empty()),
            ..Default::default()
        };
        let requests = ExecutionRequestsPq022::<E>::default();
        let mut request = NewPayloadRequestGloas {
            execution_payload: &payload,
            versioned_hashes: vec![],
            parent_beacon_block_root: Hash256::ZERO,
            execution_requests: ExecutionRequestsRef::Pq022(&requests),
            native_inclusion_list_transactions: Some(ProgressiveTransactions::empty()),
            native_inclusion_list_materials: None,
        };
        assert!(matches!(
            api.new_payload_v5_gloas(request.clone()).await,
            Err(Error::BadResponse(_))
        ));
        request.native_inclusion_list_materials = Some(vec![]);
        server.push_preloaded_response(response("VALID", Some(true)));
        assert!(api.new_payload_v5_gloas(request).await.is_ok());
        let sent = server.ctx.previous_request.lock().clone().unwrap();
        assert_eq!(sent["method"], ENGINE_NEW_PAYLOAD_PQ_IL_V2);
        assert_eq!(sent["params"][5], json!([]));
        let mut caps = DEFAULT_ENGINE_CAPABILITIES;
        caps.forkchoice_updated_v5 = true;
        caps.new_payload_pq_il_v1 = true;
        caps.new_payload_pq_il_v2 = true;
        *api.engine_capabilities_cache.lock().await = Some(CachedResponse::new(caps));
        let state = ForkchoiceState {
            head_block_hash: ExecutionBlockHash::default(),
            safe_block_hash: ExecutionBlockHash::default(),
            finalized_block_hash: ExecutionBlockHash::default(),
        };
        assert!(matches!(
            api.forkchoice_updated(state, None, None).await,
            Err(Error::RequiredMethodUnsupported(_))
        ));
        caps.get_inclusion_list_pq_v1 = true;
        caps.verify_inclusion_list_pq_v1 = true;
        *api.engine_capabilities_cache.lock().await = Some(CachedResponse::new(caps));
        let mut attrs = PayloadAttributes::new(
            12,
            Hash256::ZERO,
            types::Address::ZERO,
            Some(vec![]),
            Some(Hash256::ZERO),
            Some(1),
            Some(30_000_000),
            Some(ProgressiveTransactions::empty()),
        );
        assert!(matches!(
            api.forkchoice_updated(state, Some(attrs.clone()), None)
                .await,
            Err(Error::BadResponse(_))
        ));
        if let PayloadAttributes::V5(value) = &mut attrs {
            value.dependency_inclusion_materials = Some(vec![]);
        }
        caps.new_payload_pq_il_v1 = false;
        caps.get_payload_v8 = true;
        *api.engine_capabilities_cache.lock().await = Some(CachedResponse::new(caps));
        server.push_preloaded_response(json!({"id":STATIC_ID,"jsonrpc":JSONRPC_VERSION,"result":{"payloadStatus":{"status":"VALID","latestValidHash":null,"validationError":null,"inclusionListSatisfied":true},"payloadId":null}}));
        assert!(
            api.forkchoice_updated(state, Some(attrs), None)
                .await
                .is_ok()
        );
    }
}
