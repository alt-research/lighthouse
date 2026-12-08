use super::Context;
use crate::engine_api::{http::*, *};
use crate::json_structures::*;
use crate::test_utils::{DEFAULT_CLIENT_VERSION, DEFAULT_MOCK_EL_PAYLOAD_VALUE_WEI};
use serde::de::DeserializeOwned;
use serde_json::Value as JsonValue;
use std::sync::Arc;
use tracing::debug;
use types::{ProgressiveTransactions, ProgressiveWithdrawals};

pub const GENERIC_ERROR_CODE: i64 = -1234;
pub const BAD_PARAMS_ERROR_CODE: i64 = -32602;
pub const UNKNOWN_PAYLOAD_ERROR_CODE: i64 = -38001;
pub const FORK_REQUEST_MISMATCH_ERROR_CODE: i64 = -32000;

fn mock_forkchoice_response(
    method: &str,
    mut payload_status: PayloadStatusV1,
    payload_id: Option<TransparentJsonPayloadId>,
) -> JsonValue {
    let payload_id = if payload_status.status == PayloadStatusV1Status::Valid {
        payload_id
    } else {
        None
    };
    if method == ENGINE_FORKCHOICE_UPDATED_V5 {
        if payload_status.status == PayloadStatusV1Status::Valid {
            payload_status.inclusion_list_satisfied.get_or_insert(true);
        }
        serde_json::to_value(JsonForkchoiceUpdatedV2Response {
            payload_status: payload_status.into(),
            payload_id,
        })
        .unwrap()
    } else {
        serde_json::to_value(JsonForkchoiceUpdatedV1Response {
            payload_status: payload_status.into(),
            payload_id,
        })
        .unwrap()
    }
}

pub async fn handle_rpc<E: EthSpec>(
    body: JsonValue,
    ctx: Arc<Context<E>>,
) -> Result<JsonValue, (String, i64)> {
    *ctx.previous_request.lock() = Some(body.clone());

    let method = body
        .get("method")
        .and_then(JsonValue::as_str)
        .ok_or_else(|| "missing/invalid method field".to_string())
        .map_err(|s| (s, GENERIC_ERROR_CODE))?;

    let params = body
        .get("params")
        .ok_or_else(|| "missing/invalid params field".to_string())
        .map_err(|s| (s, GENERIC_ERROR_CODE))?;

    debug!(method, "Mock execution engine");

    match method {
        ETH_SYNCING => ctx
            .syncing_response
            .lock()
            .clone()
            .map(JsonValue::Bool)
            .map_err(|message| (message, GENERIC_ERROR_CODE)),
        ETH_GET_BLOCK_BY_NUMBER => {
            let tag = params
                .get(0)
                .and_then(JsonValue::as_str)
                .ok_or_else(|| "missing/invalid params[0] value".to_string())
                .map_err(|s| (s, BAD_PARAMS_ERROR_CODE))?;

            match tag {
                "latest" => Ok(serde_json::to_value(
                    ctx.execution_block_generator
                        .read()
                        .latest_execution_block(),
                )
                .unwrap()),
                "0x0" => Ok(serde_json::to_value(
                    ctx.execution_block_generator
                        .read()
                        .genesis_execution_block(),
                )
                .unwrap()),
                other => Err((
                    format!("The tag {} is not supported", other),
                    BAD_PARAMS_ERROR_CODE,
                )),
            }
        }
        ENGINE_NEW_PAYLOAD_V1
        | ENGINE_NEW_PAYLOAD_V2
        | ENGINE_NEW_PAYLOAD_V3
        | ENGINE_NEW_PAYLOAD_V4
        | ENGINE_NEW_PAYLOAD_V5
        | ENGINE_NEW_PAYLOAD_V6 => {
            let request = match method {
                ENGINE_NEW_PAYLOAD_V1 => JsonExecutionPayload::Bellatrix(
                    get_param::<JsonExecutionPayloadBellatrix<E>>(params, 0)
                        .map_err(|s| (s, BAD_PARAMS_ERROR_CODE))?,
                ),
                ENGINE_NEW_PAYLOAD_V2 => get_param::<JsonExecutionPayloadCapella<E>>(params, 0)
                    .map(|jep| JsonExecutionPayload::Capella(jep))
                    .or_else(|_| {
                        get_param::<JsonExecutionPayloadBellatrix<E>>(params, 0)
                            .map(|jep| JsonExecutionPayload::Bellatrix(jep))
                    })
                    .map_err(|s| (s, BAD_PARAMS_ERROR_CODE))?,
                ENGINE_NEW_PAYLOAD_V3 => get_param::<JsonExecutionPayloadDeneb<E>>(params, 0)
                    .map(|jep| JsonExecutionPayload::Deneb(jep))
                    .map_err(|s| (s, BAD_PARAMS_ERROR_CODE))?,
                ENGINE_NEW_PAYLOAD_V4 => get_param::<JsonExecutionPayloadFulu<E>>(params, 0)
                    .map(|jep| JsonExecutionPayload::Fulu(jep))
                    .or_else(|_| {
                        get_param::<JsonExecutionPayloadElectra<E>>(params, 0)
                            .map(|jep| JsonExecutionPayload::Electra(jep))
                    })
                    .map_err(|s| (s, BAD_PARAMS_ERROR_CODE))?,
                ENGINE_NEW_PAYLOAD_V5 => get_param::<JsonExecutionPayloadGloas<E>>(params, 0)
                    .map(|jep| JsonExecutionPayload::Gloas(jep))
                    .map_err(|s| (s, BAD_PARAMS_ERROR_CODE))?,
                ENGINE_NEW_PAYLOAD_V6 => get_param::<JsonExecutionPayloadHeze<E>>(params, 0)
                    .map(|jep| JsonExecutionPayload::Heze(jep))
                    .map_err(|s| (s, BAD_PARAMS_ERROR_CODE))?,
                _ => unreachable!(),
            };

            let fork = ctx
                .execution_block_generator
                .read()
                .get_fork_at_timestamp(*request.timestamp());
            // validate method called correctly according to fork time
            match fork {
                ForkName::Bellatrix => {
                    if matches!(request, JsonExecutionPayload::Capella(_)) {
                        return Err((
                            format!(
                                "{} called with `ExecutionPayloadCapella` before Capella fork!",
                                method
                            ),
                            GENERIC_ERROR_CODE,
                        ));
                    }
                }
                ForkName::Capella => {
                    if method == ENGINE_NEW_PAYLOAD_V1 {
                        return Err((
                            format!("{} called after Capella fork!", method),
                            GENERIC_ERROR_CODE,
                        ));
                    }
                    if matches!(request, JsonExecutionPayload::Bellatrix(_)) {
                        return Err((
                            format!(
                                "{} called with `ExecutionPayloadBellatrix` after Capella fork!",
                                method
                            ),
                            GENERIC_ERROR_CODE,
                        ));
                    }
                }
                ForkName::Deneb => {
                    if method == ENGINE_NEW_PAYLOAD_V1 || method == ENGINE_NEW_PAYLOAD_V2 {
                        return Err((
                            format!("{} called after Deneb fork!", method),
                            GENERIC_ERROR_CODE,
                        ));
                    }
                    if matches!(request, JsonExecutionPayload::Bellatrix(_)) {
                        return Err((
                            format!(
                                "{} called with `ExecutionPayloadV1` after Deneb fork!",
                                method
                            ),
                            GENERIC_ERROR_CODE,
                        ));
                    }
                    if matches!(request, JsonExecutionPayload::Capella(_)) {
                        return Err((
                            format!(
                                "{} called with `ExecutionPayloadV2` after Deneb fork!",
                                method
                            ),
                            GENERIC_ERROR_CODE,
                        ));
                    }
                }
                ForkName::Electra | ForkName::Fulu => {
                    if method == ENGINE_NEW_PAYLOAD_V1
                        || method == ENGINE_NEW_PAYLOAD_V2
                        || method == ENGINE_NEW_PAYLOAD_V3
                    {
                        return Err((
                            format!("{} called after Electra fork!", method),
                            GENERIC_ERROR_CODE,
                        ));
                    }
                    if matches!(request, JsonExecutionPayload::Bellatrix(_)) {
                        return Err((
                            format!(
                                "{} called with `ExecutionPayloadBellatrix after Electra fork!",
                                method
                            ),
                            GENERIC_ERROR_CODE,
                        ));
                    }
                    if matches!(request, JsonExecutionPayload::Capella(_)) {
                        return Err((
                            format!(
                                "{} called with `ExecutionPayloadCapella` after Electra fork!",
                                method
                            ),
                            GENERIC_ERROR_CODE,
                        ));
                    }
                    if matches!(request, JsonExecutionPayload::Deneb(_)) {
                        return Err((
                            format!(
                                "{} called with `ExecutionPayloadDeneb` after Electra fork!",
                                method
                            ),
                            GENERIC_ERROR_CODE,
                        ));
                    }
                }
                ForkName::Gloas | ForkName::Pq => {
                    if method != ENGINE_NEW_PAYLOAD_V5 {
                        return Err((
                            format!("{} called after Gloas fork!", method),
                            GENERIC_ERROR_CODE,
                        ));
                    }
                }
                ForkName::Heze => {
                    // TODO(heze): drop V5 here once `NewPayloadRequest::Heze` is constructed. The
                    // payload notifier still builds the Gloas request, so Heze blocks send V5.
                    if method != ENGINE_NEW_PAYLOAD_V5 && method != ENGINE_NEW_PAYLOAD_V6 {
                        return Err((
                            format!("{} called after Heze fork!", method),
                            GENERIC_ERROR_CODE,
                        ));
                    }
                }
                _ => unreachable!(),
            };

            // Canned responses set by block hash take priority.
            if let Some(status) = ctx.get_new_payload_status(request.block_hash()) {
                return status
                    .map(|status| {
                        if method == ENGINE_NEW_PAYLOAD_V6 {
                            serde_json::to_value(JsonPayloadStatusV2::from(status)).unwrap()
                        } else {
                            serde_json::to_value(JsonPayloadStatusV1::from(status)).unwrap()
                        }
                    })
                    .map_err(|message| (message, GENERIC_ERROR_CODE));
            }

            let (static_response, should_import) =
                if let Some(mut response) = ctx.static_new_payload_response.lock().clone() {
                    if response.status.status == PayloadStatusV1Status::Valid {
                        response.status.latest_valid_hash = Some(*request.block_hash())
                    }

                    (Some(response.status), response.should_import)
                } else {
                    (None, true)
                };

            let dynamic_response = if should_import {
                Some(
                    ctx.execution_block_generator
                        .write()
                        .new_payload(request.try_into().unwrap()),
                )
            } else {
                None
            };

            let mut response = static_response.or(dynamic_response).unwrap();

            if method == ENGINE_NEW_PAYLOAD_V6 {
                if response.status == PayloadStatusV1Status::Valid {
                    response.inclusion_list_satisfied.get_or_insert(true);
                }
                Ok(serde_json::to_value(JsonPayloadStatusV2::from(response)).unwrap())
            } else {
                Ok(serde_json::to_value(JsonPayloadStatusV1::from(response)).unwrap())
            }
        }
        ENGINE_GET_PAYLOAD_V1
        | ENGINE_GET_PAYLOAD_V2
        | ENGINE_GET_PAYLOAD_V3
        | ENGINE_GET_PAYLOAD_V4
        | ENGINE_GET_PAYLOAD_V5
        | ENGINE_GET_PAYLOAD_V6
        | ENGINE_GET_PAYLOAD_V8 => {
            if method == ENGINE_GET_PAYLOAD_V8 && !ctx.engine_capabilities.read().get_payload_v8 {
                return Err((
                    "native payload transport not enabled in mock".into(),
                    -32601,
                ));
            }
            let request: JsonPayloadIdRequest =
                get_param(params, 0).map_err(|s| (s, BAD_PARAMS_ERROR_CODE))?;
            let id = request.into();

            let response = ctx
                .execution_block_generator
                .write()
                .get_payload(&id)
                .ok_or_else(|| {
                    (
                        format!("no payload for id {:?}", id),
                        UNKNOWN_PAYLOAD_ERROR_CODE,
                    )
                })?;

            let maybe_blobs = ctx.execution_block_generator.write().get_blobs_bundle(&id);
            let maybe_execution_requests = ctx
                .execution_block_generator
                .read()
                .get_execution_requests(&id);

            // validate method called correctly according to shanghai fork time
            if ctx
                .execution_block_generator
                .read()
                .get_fork_at_timestamp(response.timestamp())
                == ForkName::Capella
                && method == ENGINE_GET_PAYLOAD_V1
            {
                return Err((
                    format!("{} called after Capella fork!", method),
                    FORK_REQUEST_MISMATCH_ERROR_CODE,
                ));
            }
            // validate method called correctly according to cancun fork time
            if ctx
                .execution_block_generator
                .read()
                .get_fork_at_timestamp(response.timestamp())
                == ForkName::Deneb
                && (method == ENGINE_GET_PAYLOAD_V1 || method == ENGINE_GET_PAYLOAD_V2)
            {
                return Err((
                    format!("{} called after Deneb fork!", method),
                    FORK_REQUEST_MISMATCH_ERROR_CODE,
                ));
            }
            // validate method called correctly according to prague fork time
            if ctx
                .execution_block_generator
                .read()
                .get_fork_at_timestamp(response.timestamp())
                == ForkName::Electra
                && (method == ENGINE_GET_PAYLOAD_V1
                    || method == ENGINE_GET_PAYLOAD_V2
                    || method == ENGINE_GET_PAYLOAD_V3)
            {
                return Err((
                    format!("{} called after Electra fork!", method),
                    FORK_REQUEST_MISMATCH_ERROR_CODE,
                ));
            }

            // validate method called correctly according to osaka fork time
            if ctx
                .execution_block_generator
                .read()
                .get_fork_at_timestamp(response.timestamp())
                == ForkName::Fulu
                && (method == ENGINE_GET_PAYLOAD_V1
                    || method == ENGINE_GET_PAYLOAD_V2
                    || method == ENGINE_GET_PAYLOAD_V3
                    || method == ENGINE_GET_PAYLOAD_V4)
            {
                return Err((
                    format!("{} called after Fulu fork!", method),
                    FORK_REQUEST_MISMATCH_ERROR_CODE,
                ));
            }

            // validate method called correctly according to amsterdam fork time
            if ctx
                .execution_block_generator
                .read()
                .get_fork_at_timestamp(response.timestamp())
                == ForkName::Gloas
                && (method == ENGINE_GET_PAYLOAD_V1
                    || method == ENGINE_GET_PAYLOAD_V2
                    || method == ENGINE_GET_PAYLOAD_V3
                    || method == ENGINE_GET_PAYLOAD_V4
                    || method == ENGINE_GET_PAYLOAD_V5)
            {
                return Err((
                    format!("{} called after Gloas fork!", method),
                    FORK_REQUEST_MISMATCH_ERROR_CODE,
                ));
            }

            // validate method called correctly according to heze fork time
            if ctx
                .execution_block_generator
                .read()
                .get_fork_at_timestamp(response.timestamp())
                == ForkName::Heze
                && (method == ENGINE_GET_PAYLOAD_V1
                    || method == ENGINE_GET_PAYLOAD_V2
                    || method == ENGINE_GET_PAYLOAD_V3
                    || method == ENGINE_GET_PAYLOAD_V4
                    || method == ENGINE_GET_PAYLOAD_V5)
            {
                return Err((
                    format!("{} called after Heze fork!", method),
                    FORK_REQUEST_MISMATCH_ERROR_CODE,
                ));
            }

            match method {
                // Transport-only native fixture: use the same FCU-generated
                // timestamp/randao/withdrawals, but never manufacture a proof
                // for transactions. Genuine dependency crypto is tested with EL.
                ENGINE_GET_PAYLOAD_V8 => {
                    let bad_response = |error| {
                        (
                            format!("invalid native mock payload: {error}"),
                            GENERIC_ERROR_CODE,
                        )
                    };
                    let json = serde_json::to_value(
                        JsonExecutionPayload::try_from(response)
                            .map_err(|error| bad_response(format!("{error:?}")))?,
                    )
                    .map_err(|error| bad_response(error.to_string()))?;
                    let mut execution_payload: JsonExecutionPayloadGloas<E> =
                        serde_json::from_value(json)
                            .map_err(|error| bad_response(error.to_string()))?;
                    if !execution_payload.transactions.is_empty() {
                        return Err((
                            "native mock cannot prove transaction dependencies".into(),
                            GENERIC_ERROR_CODE,
                        ));
                    }
                    execution_payload.dependency_proof = Some(Default::default());
                    serde_json::to_value(JsonGetPayloadResponseGloas {
                        execution_payload,
                        block_value: Uint256::from(DEFAULT_MOCK_EL_PAYLOAD_VALUE_WEI),
                        blobs_bundle: maybe_blobs
                            .ok_or(("no native mock blobs bundle".into(), GENERIC_ERROR_CODE))?
                            .into(),
                        should_override_builder: false,
                        execution_requests: maybe_execution_requests
                            .unwrap_or_else(|| types::ExecutionRequests::Pq022(Default::default()))
                            .into(),
                    })
                    .map_err(|error| bad_response(error.to_string()))
                }
                ENGINE_GET_PAYLOAD_V1 => Ok(serde_json::to_value(
                    JsonExecutionPayload::try_from(response).unwrap(),
                )
                .unwrap()),
                ENGINE_GET_PAYLOAD_V2 => {
                    Ok(match JsonExecutionPayload::try_from(response).unwrap() {
                        JsonExecutionPayload::Bellatrix(execution_payload) => {
                            serde_json::to_value(JsonGetPayloadResponseBellatrix {
                                execution_payload,
                                block_value: Uint256::from(DEFAULT_MOCK_EL_PAYLOAD_VALUE_WEI),
                            })
                            .unwrap()
                        }
                        JsonExecutionPayload::Capella(execution_payload) => {
                            serde_json::to_value(JsonGetPayloadResponseCapella {
                                execution_payload,
                                block_value: Uint256::from(DEFAULT_MOCK_EL_PAYLOAD_VALUE_WEI),
                            })
                            .unwrap()
                        }
                        _ => unreachable!(),
                    })
                }
                // From v3 onwards, we use the getPayload version only for the corresponding
                // ExecutionPayload version. So we return an error if the ExecutionPayload version
                // we get does not correspond to the getPayload version.
                ENGINE_GET_PAYLOAD_V3 => {
                    Ok(match JsonExecutionPayload::try_from(response).unwrap() {
                        JsonExecutionPayload::Deneb(execution_payload) => {
                            serde_json::to_value(JsonGetPayloadResponseDeneb {
                                execution_payload,
                                block_value: Uint256::from(DEFAULT_MOCK_EL_PAYLOAD_VALUE_WEI),
                                blobs_bundle: maybe_blobs
                                    .ok_or((
                                        "No blobs returned despite V3 Payload".to_string(),
                                        GENERIC_ERROR_CODE,
                                    ))?
                                    .into(),
                                should_override_builder: false,
                            })
                            .unwrap()
                        }
                        _ => unreachable!(),
                    })
                }
                ENGINE_GET_PAYLOAD_V4 => {
                    Ok(match JsonExecutionPayload::try_from(response).unwrap() {
                        JsonExecutionPayload::Electra(execution_payload) => {
                            serde_json::to_value(JsonGetPayloadResponseElectra {
                                execution_payload,
                                block_value: Uint256::from(DEFAULT_MOCK_EL_PAYLOAD_VALUE_WEI),
                                blobs_bundle: maybe_blobs
                                    .ok_or((
                                        "No blobs returned despite V4 Payload".to_string(),
                                        GENERIC_ERROR_CODE,
                                    ))?
                                    .into(),
                                should_override_builder: false,
                                execution_requests: maybe_execution_requests
                                    .clone()
                                    .unwrap_or_else(|| {
                                        types::ExecutionRequests::Electra(Default::default())
                                    })
                                    .into(),
                            })
                            .unwrap()
                        }
                        _ => unreachable!(),
                    })
                }
                ENGINE_GET_PAYLOAD_V5 => {
                    Ok(match JsonExecutionPayload::try_from(response).unwrap() {
                        JsonExecutionPayload::Fulu(execution_payload) => {
                            serde_json::to_value(JsonGetPayloadResponseFulu {
                                execution_payload,
                                block_value: Uint256::from(DEFAULT_MOCK_EL_PAYLOAD_VALUE_WEI),
                                blobs_bundle: maybe_blobs
                                    .ok_or((
                                        "No blobs returned despite V5 Payload".to_string(),
                                        GENERIC_ERROR_CODE,
                                    ))?
                                    .into(),
                                should_override_builder: false,
                                execution_requests: maybe_execution_requests
                                    .clone()
                                    .unwrap_or_else(|| {
                                        types::ExecutionRequests::Electra(Default::default())
                                    })
                                    .into(),
                            })
                            .unwrap()
                        }
                        _ => unreachable!(),
                    })
                }
                ENGINE_GET_PAYLOAD_V6 => {
                    Ok(match JsonExecutionPayload::try_from(response).unwrap() {
                        JsonExecutionPayload::Gloas(execution_payload) => {
                            serde_json::to_value(JsonGetPayloadResponseGloas {
                                execution_payload,
                                block_value: Uint256::from(DEFAULT_MOCK_EL_PAYLOAD_VALUE_WEI),
                                blobs_bundle: maybe_blobs
                                    .ok_or((
                                        "No blobs returned despite V6 Payload".to_string(),
                                        GENERIC_ERROR_CODE,
                                    ))?
                                    .into(),
                                should_override_builder: false,
                                execution_requests: maybe_execution_requests
                                    .unwrap_or_else(|| {
                                        types::ExecutionRequests::Electra(Default::default())
                                    })
                                    .into(),
                            })
                            .unwrap()
                        }
                        JsonExecutionPayload::Heze(execution_payload) => {
                            serde_json::to_value(JsonGetPayloadResponseHeze {
                                execution_payload,
                                block_value: Uint256::from(DEFAULT_MOCK_EL_PAYLOAD_VALUE_WEI),
                                blobs_bundle: maybe_blobs
                                    .ok_or((
                                        "No blobs returned despite V6 Payload".to_string(),
                                        GENERIC_ERROR_CODE,
                                    ))?
                                    .into(),
                                should_override_builder: false,
                                execution_requests: maybe_execution_requests
                                    .unwrap_or_else(|| {
                                        types::ExecutionRequests::Electra(Default::default())
                                    })
                                    .into(),
                            })
                            .unwrap()
                        }
                        _ => unreachable!(),
                    })
                }
                _ => unreachable!(),
            }
        }
        ENGINE_GET_BLOBS_V2 => {
            let versioned_hashes =
                get_param::<Vec<Hash256>>(params, 0).map_err(|s| (s, BAD_PARAMS_ERROR_CODE))?;
            let generator = ctx.execution_block_generator.read();
            // V2: all-or-nothing — null if any blob is missing.
            let results: Vec<Option<BlobAndProofV2<E>>> = versioned_hashes
                .iter()
                .map(|hash| match generator.get_blob_and_proof(hash) {
                    Some(BlobAndProof::V2(v2)) => Some(v2),
                    _ => None,
                })
                .collect();
            let response: Option<Vec<BlobAndProofV2<E>>> = results.into_iter().collect();
            Ok(serde_json::to_value(response).unwrap())
        }
        ENGINE_GET_BLOBS_V4 => {
            let versioned_hashes =
                get_param::<Vec<Hash256>>(params, 0).map_err(|s| (s, BAD_PARAMS_ERROR_CODE))?;
            let indices_bitarray = get_param::<CustodyColumnsBitArray>(params, 1)
                .map_err(|s| (s, BAD_PARAMS_ERROR_CODE))?;
            let requested_indices = indices_bitarray
                .iter_set_bits()
                .map(|i| i as usize)
                .collect::<Vec<_>>();

            let generator = ctx.execution_block_generator.read();
            let response = versioned_hashes
                .iter()
                .map(|hash| {
                    // Pre-Fulu blobs have no cells and cannot be served over V4.
                    let Some((cells, cell_proofs)) = generator.get_blob_cells_and_proofs(hash)
                    else {
                        return Ok(None);
                    };
                    let mut blob_cells = Vec::with_capacity(requested_indices.len());
                    let mut proofs = Vec::with_capacity(requested_indices.len());
                    for &index in &requested_indices {
                        let (cell, proof) =
                            cells.get(index).zip(cell_proofs.get(index)).ok_or((
                                format!("cell index {index} out of range"),
                                BAD_PARAMS_ERROR_CODE,
                            ))?;
                        blob_cells.push(Some(JsonCell(cell.clone())));
                        proofs.push(Some(*proof));
                    }
                    Ok(Some(BlobCellsAndProofsV1::<E> { blob_cells, proofs }))
                })
                .collect::<Result<Vec<_>, (String, i64)>>()?;
            Ok(serde_json::to_value(response).unwrap())
        }
        ENGINE_GET_INCLUSION_LIST_V1 => {
            let transactions = ctx.execution_block_generator.read().get_inclusion_list();

            Ok(serde_json::to_value(JsonInclusionListV1(transactions)).unwrap())
        }
        ENGINE_FORKCHOICE_UPDATED_V1
        | ENGINE_FORKCHOICE_UPDATED_V2
        | ENGINE_FORKCHOICE_UPDATED_V3
        | ENGINE_FORKCHOICE_UPDATED_V4
        | ENGINE_FORKCHOICE_UPDATED_V5 => {
            let forkchoice_state: JsonForkchoiceStateV1 =
                get_param(params, 0).map_err(|s| (s, BAD_PARAMS_ERROR_CODE))?;
            let payload_attributes = match method {
                ENGINE_FORKCHOICE_UPDATED_V1 => {
                    let jpa1: Option<JsonPayloadAttributesV1> =
                        get_param(params, 1).map_err(|s| (s, BAD_PARAMS_ERROR_CODE))?;
                    jpa1.map(JsonPayloadAttributes::V1)
                }
                ENGINE_FORKCHOICE_UPDATED_V2 => {
                    // we can't use `deny_unknown_fields` without breaking compatibility with some
                    // clients that haven't updated to the latest engine_api spec. So instead we'll
                    // need to deserialize based on timestamp
                    get_param::<Option<JsonPayloadAttributes>>(params, 1)
                        .and_then(|pa| {
                            pa.and_then(|pa| {
                                match ctx
                                    .execution_block_generator
                                    .read()
                                    .get_fork_at_timestamp(*pa.timestamp())
                                {
                                    ForkName::Bellatrix => {
                                        get_param::<Option<JsonPayloadAttributesV1>>(params, 1)
                                            .map(|opt| opt.map(JsonPayloadAttributes::V1))
                                            .transpose()
                                    }
                                    ForkName::Capella
                                    | ForkName::Deneb
                                    | ForkName::Electra
                                    | ForkName::Fulu
                                    | ForkName::Gloas => {
                                        get_param::<Option<JsonPayloadAttributesV2>>(params, 1)
                                            .map(|opt| opt.map(JsonPayloadAttributes::V2))
                                            .transpose()
                                    }
                                    _ => unreachable!(),
                                }
                            })
                            .transpose()
                        })
                        .map_err(|s| (s, BAD_PARAMS_ERROR_CODE))?
                }
                ENGINE_FORKCHOICE_UPDATED_V3 => {
                    get_param::<Option<JsonPayloadAttributesV3>>(params, 1)
                        .map(|opt| opt.map(JsonPayloadAttributes::V3))
                        .map_err(|s| (s, BAD_PARAMS_ERROR_CODE))?
                }
                ENGINE_FORKCHOICE_UPDATED_V4 => {
                    get_param::<Option<JsonPayloadAttributesV4>>(params, 1)
                        .map(|opt| opt.map(JsonPayloadAttributes::V4))
                        .map_err(|s| (s, BAD_PARAMS_ERROR_CODE))?
                }
                ENGINE_FORKCHOICE_UPDATED_V5 => {
                    get_param::<Option<JsonPayloadAttributesV5>>(params, 1)
                        .map(|opt| opt.map(JsonPayloadAttributes::V5))
                        .map_err(|s| (s, BAD_PARAMS_ERROR_CODE))?
                }
                _ => unreachable!(),
            };

            debug!(
                ?payload_attributes,
                ?forkchoice_state,
                "ENGINE_FORKCHOICE_UPDATED"
            );

            // validate method called correctly according to fork time
            if let Some(pa) = payload_attributes.as_ref() {
                match ctx
                    .execution_block_generator
                    .read()
                    .get_fork_at_timestamp(*pa.timestamp())
                {
                    ForkName::Bellatrix => {
                        if matches!(pa, JsonPayloadAttributes::V2(_)) {
                            return Err((
                                format!(
                                    "{} called with `JsonPayloadAttributesV2` before Capella fork!",
                                    method
                                ),
                                GENERIC_ERROR_CODE,
                            ));
                        }
                    }
                    ForkName::Capella => {
                        if method == ENGINE_FORKCHOICE_UPDATED_V1 {
                            return Err((
                                format!("{} called after Capella fork!", method),
                                FORK_REQUEST_MISMATCH_ERROR_CODE,
                            ));
                        }
                        if method == ENGINE_FORKCHOICE_UPDATED_V3 {
                            return Err((
                                format!(
                                    "{} called with `JsonPayloadAttributesV3` before Deneb fork!",
                                    method
                                ),
                                GENERIC_ERROR_CODE,
                            ));
                        }
                        if matches!(pa, JsonPayloadAttributes::V1(_)) {
                            return Err((
                                format!(
                                    "{} called with `JsonPayloadAttributesV1` after Capella fork!",
                                    method
                                ),
                                FORK_REQUEST_MISMATCH_ERROR_CODE,
                            ));
                        }
                    }
                    ForkName::Deneb | ForkName::Electra | ForkName::Fulu => {
                        if method == ENGINE_FORKCHOICE_UPDATED_V1 {
                            return Err((
                                format!("{} called after Deneb fork!", method),
                                FORK_REQUEST_MISMATCH_ERROR_CODE,
                            ));
                        }
                        if method == ENGINE_FORKCHOICE_UPDATED_V2 {
                            return Err((
                                format!("{} called after Deneb fork!", method),
                                FORK_REQUEST_MISMATCH_ERROR_CODE,
                            ));
                        }
                    }
                    ForkName::Gloas | ForkName::Pq => {
                        if method != ENGINE_FORKCHOICE_UPDATED_V4 {
                            return Err((
                                format!("{} called after Gloas fork! Use V4.", method),
                                FORK_REQUEST_MISMATCH_ERROR_CODE,
                            ));
                        }
                    }
                    ForkName::Heze => {
                        if method != ENGINE_FORKCHOICE_UPDATED_V5 {
                            return Err((
                                format!("{} called after Heze fork! Use V5.", method),
                                FORK_REQUEST_MISMATCH_ERROR_CODE,
                            ));
                        }
                    }
                    _ => unreachable!(),
                };
            }

            if let Some(hook_response) = ctx
                .hook
                .lock()
                .on_forkchoice_updated(forkchoice_state.clone(), payload_attributes.clone())
            {
                return Ok(mock_forkchoice_response(
                    method,
                    hook_response.payload_status.into(),
                    hook_response.payload_id,
                ));
            }

            let head_block_hash = forkchoice_state.head_block_hash;

            // Canned responses set by block hash take priority.
            if let Some(status) = ctx.get_fcu_payload_status(&head_block_hash) {
                return status
                    .map(|status| mock_forkchoice_response(method, status, None))
                    .map_err(|message| (message, GENERIC_ERROR_CODE));
            }

            // A non-VALID FCU cannot select a canonical head or start a build.
            // Returning a real build ID with a canned SYNCING status made the
            // fallback simulator's disconnected Engine remain usable.
            if let Some(status) = ctx.static_forkchoice_updated_response.lock().clone()
                && status.status != PayloadStatusV1Status::Valid
            {
                return Ok(mock_forkchoice_response(method, status, None));
            }

            let response = ctx
                .execution_block_generator
                .write()
                .forkchoice_updated(
                    forkchoice_state.into(),
                    payload_attributes.map(|json| json.into()),
                )
                .map_err(|s| (s, GENERIC_ERROR_CODE))?;

            let mut status = response.payload_status.into();
            if let Some(mut override_status) = ctx.static_forkchoice_updated_response.lock().clone()
            {
                if override_status.status == PayloadStatusV1Status::Valid {
                    override_status.latest_valid_hash = Some(head_block_hash);
                }
                status = override_status;
            }

            Ok(mock_forkchoice_response(
                method,
                status,
                response.payload_id,
            ))
        }
        ENGINE_EXCHANGE_CAPABILITIES => {
            let engine_capabilities = ctx.engine_capabilities.read();
            Ok(serde_json::to_value(engine_capabilities.to_response()).unwrap())
        }
        ENGINE_GET_CLIENT_VERSION_V1 => {
            Ok(serde_json::to_value([DEFAULT_CLIENT_VERSION.clone()]).unwrap())
        }
        ENGINE_GET_PAYLOAD_BODIES_BY_HASH_V1 => {
            let block_hashes = get_param::<Vec<ExecutionBlockHash>>(params, 0)
                .map_err(|s| (s, BAD_PARAMS_ERROR_CODE))?;

            let mut response = vec![];
            for block_hash in block_hashes {
                let maybe_payload = ctx
                    .execution_block_generator
                    .read()
                    .execution_payload_by_hash(block_hash);

                match maybe_payload {
                    Some(payload) => {
                        let payload_body: ExecutionPayloadBodyV1<E> = ExecutionPayloadBodyV1 {
                            transactions: payload
                                .transactions()
                                .iter()
                                .map(|tx| {
                                    types::Transaction::<E::MaxBytesPerTransaction>::new(
                                        tx.to_vec(),
                                    )
                                })
                                .collect::<Result<Vec<_>, _>>()
                                .and_then(ssz_types::VariableList::new)
                                .unwrap(),
                            withdrawals: payload
                                .withdrawals()
                                .ok()
                                .map(|withdrawals| {
                                    ssz_types::VariableList::new(withdrawals.to_vec())
                                })
                                .transpose()
                                .unwrap(),
                        };
                        let json_payload_body: JsonExecutionPayloadBodyV1<E> =
                            payload_body.try_into().unwrap();
                        response.push(Some(json_payload_body));
                    }
                    None => response.push(None),
                }
            }

            Ok(serde_json::to_value(response).unwrap())
        }
        ENGINE_GET_PAYLOAD_BODIES_BY_HASH_V2 => {
            let block_hashes = get_param::<Vec<ExecutionBlockHash>>(params, 0)
                .map_err(|s| (s, BAD_PARAMS_ERROR_CODE))?;

            let mut response = vec![];
            for block_hash in block_hashes {
                let maybe_payload = ctx
                    .execution_block_generator
                    .read()
                    .execution_payload_by_hash(block_hash);

                match maybe_payload {
                    Some(payload) => {
                        let payload_body = ExecutionPayloadBodyV2::<E> {
                            dependency_proof: None,
                            transactions: ProgressiveTransactions::new(
                                payload
                                    .transactions()
                                    .iter()
                                    .map(|transaction| {
                                        ssz_types::ProgressiveVariableList::new(
                                            transaction.to_vec(),
                                        )
                                    })
                                    .collect::<Result<_, _>>()
                                    .map_err(|e| {
                                        (
                                            format!("invalid transactions: {e:?}"),
                                            BAD_PARAMS_ERROR_CODE,
                                        )
                                    })?,
                            )
                            .map_err(|e| {
                                (
                                    format!("invalid transactions: {e:?}"),
                                    BAD_PARAMS_ERROR_CODE,
                                )
                            })?,
                            withdrawals: payload
                                .withdrawals()
                                .ok()
                                .map(|withdrawals| {
                                    ProgressiveWithdrawals::<E>::new(withdrawals.to_vec())
                                })
                                .transpose()
                                .map_err(|e| {
                                    (format!("invalid withdrawals: {e:?}"), BAD_PARAMS_ERROR_CODE)
                                })?,
                            block_access_list: payload.block_access_list().ok().cloned(),
                        };
                        response.push(Some(
                            JsonExecutionPayloadBodyV2::try_from(payload_body).map_err(|e| {
                                (
                                    format!("invalid payload body: {e:?}"),
                                    BAD_PARAMS_ERROR_CODE,
                                )
                            })?,
                        ));
                    }
                    None => response.push(None),
                }
            }

            Ok(serde_json::to_value(response).unwrap())
        }
        other => Err((
            format!("The method {} does not exist/is not available", other),
            METHOD_NOT_FOUND_CODE,
        )),
    }
}

fn get_param<T: DeserializeOwned>(params: &JsonValue, index: usize) -> Result<T, String> {
    params
        .get(index)
        .ok_or_else(|| format!("missing/invalid params[{}] value", index))
        .and_then(|param| {
            serde_json::from_value(param.clone())
                .map_err(|e| format!("failed to deserialize param[{}]: {:?}", index, e))
        })
}

#[cfg(test)]
mod test {
    use super::*;
    use crate::test_utils::MockServer;
    use fixed_bytes::FixedBytesExtended;
    use types::{
        ExecutionBlockHash, ExecutionPayload, ExecutionPayloadBellatrix, Hash256, MinimalEthSpec,
    };

    #[tokio::test]
    async fn non_valid_forkchoice_neither_builds_nor_changes_head() {
        for syncing in [true, false] {
            let server = MockServer::<MinimalEthSpec>::unit_testing();
            let genesis = server.execution_block_generator().genesis_block().unwrap();
            let payload: ExecutionPayload<MinimalEthSpec> =
                ExecutionPayload::Bellatrix(ExecutionPayloadBellatrix {
                    parent_hash: genesis.block_hash(),
                    block_hash: ExecutionBlockHash::from_root(Hash256::repeat_byte(1)),
                    block_number: 1,
                    timestamp: 1,
                    ..Default::default()
                });
            let hash = payload.block_hash();
            assert_eq!(
                server
                    .execution_block_generator()
                    .new_payload(payload)
                    .status,
                PayloadStatusV1Status::Valid
            );
            if syncing {
                server.all_payloads_syncing(false);
            } else {
                server.all_payloads_invalid(genesis.block_hash());
            }
            let body = serde_json::json!({
                "jsonrpc":"2.0", "id":1, "method":ENGINE_FORKCHOICE_UPDATED_V1,
                "params":[
                    {"headBlockHash":hash,"safeBlockHash":genesis.block_hash(),"finalizedBlockHash":genesis.block_hash()},
                    {"timestamp":"0x2","prevRandao":Hash256::zero(),"suggestedFeeRecipient":types::Address::zero()}
                ]
            });
            let result = handle_rpc(body.clone(), server.ctx.clone()).await.unwrap();
            assert_eq!(
                result["payloadStatus"]["status"],
                if syncing { "SYNCING" } else { "INVALID" }
            );
            assert!(
                result["payloadId"].is_null(),
                "non-VALID FCU must not expose a build ID"
            );
            {
                let generator = server.execution_block_generator();
                assert_eq!(
                    generator.latest_block().unwrap().block_hash(),
                    genesis.block_hash()
                );
                assert!(
                    generator.payload_ids.is_empty(),
                    "non-VALID FCU started a payload build"
                );
            }
            server.all_payloads_valid();
            let valid = handle_rpc(body, server.ctx.clone()).await.unwrap();
            assert_eq!(valid["payloadStatus"]["status"], "VALID");
            assert!(
                !valid["payloadId"].is_null(),
                "VALID FCU must still start the requested build"
            );
            assert_eq!(
                server
                    .execution_block_generator()
                    .latest_block()
                    .unwrap()
                    .block_hash(),
                hash
            );
        }
    }
    #[tokio::test]
    async fn reconnect_obtains_missing_peer_data_before_returning_valid_builds() {
        let peer = MockServer::<MinimalEthSpec>::unit_testing();
        let recovering = MockServer::<MinimalEthSpec>::unit_testing();
        let genesis = peer.execution_block_generator().genesis_block().unwrap();
        let mut parent = genesis.block_hash();
        for number in 1..=2 {
            let payload = ExecutionPayload::Bellatrix(ExecutionPayloadBellatrix {
                parent_hash: parent,
                block_hash: ExecutionBlockHash::from_root(Hash256::repeat_byte(number as u8)),
                block_number: number,
                timestamp: number,
                ..Default::default()
            });
            parent = payload.block_hash();
            assert_eq!(
                peer.execution_block_generator().new_payload(payload).status,
                PayloadStatusV1Status::Valid
            );
        }
        recovering.all_payloads_syncing(false);
        let request = serde_json::json!({"jsonrpc":"2.0","id":1,"method":ENGINE_FORKCHOICE_UPDATED_V1,"params":[
            {"headBlockHash":parent,"safeBlockHash":genesis.block_hash(),"finalizedBlockHash":genesis.block_hash()},
            {"timestamp":"0x3","prevRandao":Hash256::zero(),"suggestedFeeRecipient":types::Address::zero()}
        ]});
        let syncing = handle_rpc(request.clone(), recovering.ctx.clone())
            .await
            .unwrap();
        assert_eq!(syncing["payloadStatus"]["status"], "SYNCING");
        assert!(syncing["payloadId"].is_null());
        assert!(
            recovering
                .execution_block_generator()
                .block_by_hash(parent)
                .is_none()
        );
        assert_eq!(recovering.sync_from_peer_then_resume(&peer).unwrap(), 2);
        assert_eq!(
            recovering
                .execution_block_generator()
                .latest_block()
                .unwrap()
                .block_hash(),
            genesis.block_hash(),
            "catchup must not select a canonical head before FCU"
        );
        let resumed = handle_rpc(request.clone(), recovering.ctx.clone())
            .await
            .unwrap();
        assert_eq!(resumed["payloadStatus"]["status"], "VALID");
        assert!(
            !resumed["payloadId"].is_null(),
            "reconnect must actually obtain the peer chain; canned VALID with no payload ID is not recovery"
        );
        assert_eq!(
            recovering
                .execution_block_generator()
                .latest_block()
                .unwrap()
                .block_hash(),
            parent
        );
        assert_eq!(
            recovering.sync_from_peer_then_resume(&peer).unwrap(),
            0,
            "catchup must be idempotent"
        );
        let mut unknown = request;
        unknown["params"][0]["headBlockHash"] =
            serde_json::to_value(ExecutionBlockHash::from_root(Hash256::repeat_byte(99))).unwrap();
        let not_known = handle_rpc(unknown, recovering.ctx.clone()).await.unwrap();
        assert_eq!(
            not_known["payloadStatus"]["status"], "SYNCING",
            "recovery must clear the static VALID override"
        );
        assert!(not_known["payloadId"].is_null());
    }
    #[tokio::test]
    async fn failed_mock_recovery_does_not_clear_the_outage() {
        let peer = MockServer::<MinimalEthSpec>::unit_testing();
        let recovering = MockServer::<MinimalEthSpec>::unit_testing();
        let genesis = recovering
            .execution_block_generator()
            .genesis_block()
            .unwrap();
        recovering.all_payloads_syncing(false);
        peer.execution_block_generator().drop_all_blocks();
        assert!(recovering.sync_from_peer_then_resume(&peer).is_err());
        let request = serde_json::json!({"jsonrpc":"2.0","id":1,"method":ENGINE_FORKCHOICE_UPDATED_V1,"params":[
            {"headBlockHash":genesis.block_hash(),"safeBlockHash":genesis.block_hash(),"finalizedBlockHash":genesis.block_hash()}, null
        ]});
        let status = handle_rpc(request, recovering.ctx.clone()).await.unwrap();
        assert_eq!(status["payloadStatus"]["status"], "SYNCING");
        assert!(status["payloadId"].is_null());
        assert_eq!(
            recovering
                .execution_block_generator()
                .latest_block()
                .unwrap()
                .block_hash(),
            genesis.block_hash()
        );
    }
}
