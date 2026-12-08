//! Private complete IL package endpoints. Native consensus messages are unchanged.
use super::*;
use beacon_chain::inclusion_list_verification::native_package::{
    NativeILIngress, NativeILPackageError,
};
use types::{NativeInclusionCandidate8288, NativeInclusionPackage8288};

// Maximum proof hex plus worst-case transaction JSON, signature and field names.
const MAX_PACKAGE_JSON_BYTES: u64 = types::MAX_NATIVE_IL_PACKAGE_JSON_BYTES as u64;

fn reject(error: NativeILPackageError) -> Rejection {
    match error {
        NativeILPackageError::LocalUnavailable(_)
        | NativeILPackageError::Authentication(
            InclusionListVerificationError::BeaconChainError(_)
            | InclusionListVerificationError::BeaconStateError(_)
            | InclusionListVerificationError::UnableToReadSlot,
        ) => warp_utils::reject::custom_server_error(format!(
            "native IL package unavailable: {error:?}"
        )),
        _ => {
            warp_utils::reject::custom_bad_request(format!("native IL package rejected: {error:?}"))
        }
    }
}

pub fn get<T: BeaconChainTypes>(
    eth_v1: EthV1Filter,
    not_syncing: NotWhileSyncingFilter,
    spawner: TaskSpawnerFilter<T>,
    chain: ChainFilter<T>,
) -> ResponseFilter {
    eth_v1
        .and(warp::path("validator"))
        .and(warp::path("inclusion_list_package"))
        .and(warp::path::param::<u64>())
        .and(warp::path::param::<u64>())
        .and(warp::path::param::<types::Hash256>())
        .and(warp::path::end())
        .and(not_syncing)
        .and(spawner)
        .and(chain)
        .then(
            |slot: u64,
             index,
             root,
             not_synced: Result<(), Rejection>,
             spawner: TaskSpawner<T::EthSpec>,
             chain: Arc<BeaconChain<T>>| {
                spawner.spawn_async_with_rejection(Priority::P0, async move {
                    not_synced?;
                    let candidate: NativeInclusionCandidate8288 = chain
                        .produce_native_inclusion_candidate(Slot::new(slot), index, root)
                        .await
                        .map_err(reject)?;
                    Ok(warp::reply::json(&GenericResponse::from(candidate)).into_response())
                })
            },
        )
        .boxed()
}

pub fn post<T: BeaconChainTypes>(
    eth_v1: EthV1Filter,
    not_syncing: NotWhileSyncingFilter,
    spawner: TaskSpawnerFilter<T>,
    chain: ChainFilter<T>,
    network: NetworkTxFilter<T>,
) -> ResponseFilter {
    // Resolve errors locally only after the complete route has matched.
    // Prefix/version rejections must remain available to sibling endpoints.
    let matched = eth_v1
        .and(warp::path("validator"))
        .and(warp::path("inclusion_list_package"))
        .and(warp::path::end());
    let handler = not_syncing
        .and(chain)
        .and_then(
            |not_synced: Result<(), Rejection>, chain: Arc<BeaconChain<T>>| async move {
                not_synced?;
                // Reserve before reading a MiB packet, not after queueing it.
                let ingress = chain.reserve_native_il_ingress().map_err(reject)?;
                Ok::<_, Rejection>((chain, ingress))
            },
        )
        .and(warp::header::<ForkName>(CONSENSUS_VERSION_HEADER))
        .and(warp::header::optional::<String>(CONTENT_TYPE_HEADER))
        .and(crate::native_body::body(MAX_PACKAGE_JSON_BYTES))
        .and(spawner)
        .and(network)
        .then(
            |(chain, ingress): (Arc<BeaconChain<T>>, NativeILIngress),
             fork: ForkName,
             content_type: Option<String>,
             body: Bytes,
             spawner: TaskSpawner<T::EthSpec>,
             network: UnboundedSender<NetworkMessage<T::EthSpec>>| {
                let seen = chain.slot_clock.now_duration();
                spawner.spawn_async_with_rejection(Priority::P0, async move {
                    if chain.spec.resolve_wire_fork(fork) != ForkName::Pq022 {
                        return Err(warp_utils::reject::custom_bad_request(
                            "native IL package consensus version required".into(),
                        ));
                    }
                    let seen = seen.ok_or_else(|| {
                        warp_utils::reject::custom_server_error(
                            "native IL arrival clock unavailable".into(),
                        )
                    })?;
                    let inner_chain = chain.clone();
                    let (publication, pending) = warp_utils::task::blocking_task(move || {
                        let kind = content_type
                            .as_deref()
                            .unwrap_or("application/json")
                            .split(';')
                            .next()
                            .unwrap_or("");
                        let package = match kind {
                            SSZ_CONTENT_TYPE_HEADER => NativeInclusionPackage8288::from_ssz_bytes(
                                &body,
                            )
                            .map_err(|error| {
                                warp_utils::reject::custom_bad_request(format!(
                                    "native IL package SSZ: {error:?}"
                                ))
                            })?,
                            "application/json" => serde_json::from_slice::<
                                GenericResponse<NativeInclusionPackage8288>,
                            >(&body)
                            .map_err(|error| {
                                warp_utils::reject::custom_bad_request(format!(
                                    "native IL package JSON: {error}"
                                ))
                            })?
                            .data,
                            _ => {
                                return Err(warp_utils::reject::custom_bad_request(
                                    "native IL package content type".into(),
                                ));
                            }
                        };
                        let publication = package.clone();
                        let pending = inner_chain
                            .admit_reserved_native_package_for_gossip(package, seen, ingress)
                            .map_err(reject)?;
                        Ok((publication, pending))
                    })
                    .await?;
                    let verified = match chain.verify_admitted_native_package(pending).await {
                        Ok(verified) => verified,
                        Err(NativeILPackageError::Authentication(
                            InclusionListVerificationError::AlreadySeenTwice { .. }
                            | InclusionListVerificationError::EmptyTransactions,
                        )) => return Ok(warp::reply().into_response()),
                        Err(error) => return Err(reject(error)),
                    };
                    let outcome = chain.import_native_package(verified).map_err(reject)?;
                    match outcome {
                        InsertOutcome::New
                        | InsertOutcome::SecondSignature
                        | InsertOutcome::Equivocating => {
                            crate::utils::publish_pubsub_message(
                                &network,
                                PubsubMessage::NativeInclusionPackage(Box::new(publication)),
                            )?;
                            metrics::inc_counter(&metrics::INCLUSION_LISTS_PUBLISHED_TOTAL);
                        }
                        InsertOutcome::Capacity | InsertOutcome::MaterialRequired => {
                            return Err(warp_utils::reject::custom_server_error(
                                "native IL package storage unavailable".into(),
                            ));
                        }
                        _ => {}
                    }
                    Ok(warp::reply().into_response())
                })
            },
        )
        .or_else(|error: Rejection| async move {
            let body_code = if error.find::<warp::reject::PayloadTooLarge>().is_some() {
                Some(StatusCode::PAYLOAD_TOO_LARGE)
            } else if error.find::<warp::reject::LengthRequired>().is_some() {
                Some(StatusCode::LENGTH_REQUIRED)
            } else {
                None
            };
            if let Some(code) = body_code {
                let body = eth2::types::ErrorMessage {
                    code: code.as_u16(),
                    message: "native IL package requires a bounded Content-Length".into(),
                    stacktraces: vec![],
                };
                Ok::<_, Rejection>((
                    warp::reply::with_status(warp::reply::json(&body), code).into_response(),
                ))
            } else if !error.is_not_found() {
                // The private path already matched. Resolve its rejection now;
                // Warp must not backtrack into unrelated JSON/SSZ endpoints and
                // replace a local capacity outage with a client-error response.
                Ok((convert_rejection::<warp::reply::Response>(Err(error)).await,))
            } else {
                Err(error)
            }
        });
    matched.and(handler).boxed()
}
