//! Private authenticated builder-selection sidecars for the material profile.
use super::*;
use beacon_chain::payload_bid_verification::native_coverage::{
    NativeCoverageError,
    ingress::{NativeCoverageIngress, NativeCoverageIngressError},
};
use types::SignedNativeILCoverage8288;

fn reject(error: NativeCoverageIngressError) -> Rejection {
    match error {
        NativeCoverageIngressError::Unavailable(_)
        | NativeCoverageIngressError::Authentication(NativeCoverageError::State(_)) => {
            warp_utils::reject::custom_server_error(format!(
                "native coverage unavailable: {error:?}"
            ))
        }
        _ => warp_utils::reject::custom_bad_request(format!("native coverage rejected: {error:?}")),
    }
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
        .and(warp::path("inclusion_list_coverage"))
        .and(warp::path::end());
    let handler = not_syncing
        .and(chain)
        .and_then(
            |not_synced: Result<(), Rejection>, chain: Arc<BeaconChain<T>>| async move {
                not_synced?;
                let ingress = chain.reserve_native_coverage_ingress().map_err(reject)?;
                Ok::<_, Rejection>((chain, ingress))
            },
        )
        .and(warp::header::<ForkName>(CONSENSUS_VERSION_HEADER))
        .and(warp::header::optional::<String>(CONTENT_TYPE_HEADER))
        .and(crate::native_body::body(8192))
        .and(spawner)
        .and(network)
        .then(
            |(chain, ingress): (Arc<BeaconChain<T>>, NativeCoverageIngress),
             fork: ForkName,
             content_type: Option<String>,
             body: Bytes,
             spawner: TaskSpawner<T::EthSpec>,
             network: UnboundedSender<NetworkMessage<T::EthSpec>>| {
                let seen = chain.slot_clock.now_duration();
                spawner.spawn_async_with_rejection(Priority::P0, async move {
                    if chain.spec.resolve_wire_fork(fork) != ForkName::Pq022 {
                        return Err(warp_utils::reject::custom_bad_request(
                            "native coverage consensus version required".into(),
                        ));
                    }
                    let seen = seen.ok_or_else(|| {
                        warp_utils::reject::custom_server_error(
                            "native coverage clock unavailable".into(),
                        )
                    })?;
                    let inner = chain.clone();
                    let (signed, pending) = warp_utils::task::blocking_task(move || {
                        let kind = content_type
                            .as_deref()
                            .unwrap_or("application/json")
                            .split(';')
                            .next()
                            .unwrap_or("");
                        let signed = match kind {
                            SSZ_CONTENT_TYPE_HEADER => SignedNativeILCoverage8288::from_ssz_bytes(
                                &body,
                            )
                            .map_err(|error| {
                                warp_utils::reject::custom_bad_request(format!(
                                    "native coverage SSZ: {error:?}"
                                ))
                            })?,
                            "application/json" => serde_json::from_slice::<
                                GenericResponse<SignedNativeILCoverage8288>,
                            >(&body)
                            .map_err(|error| {
                                warp_utils::reject::custom_bad_request(format!(
                                    "native coverage JSON: {error}"
                                ))
                            })?
                            .data,
                            _ => {
                                return Err(warp_utils::reject::custom_bad_request(
                                    "native coverage content type".into(),
                                ));
                            }
                        };
                        let signed = Arc::new(signed);
                        let pending = inner
                            .admit_native_coverage(signed.clone(), seen, ingress)
                            .map_err(reject)?;
                        Ok((signed, pending))
                    })
                    .await?;
                    let changed = chain
                        .verify_and_import_native_coverage(pending)
                        .await
                        .map_err(reject)?;
                    if changed {
                        crate::utils::publish_pubsub_message(
                            &network,
                            PubsubMessage::NativeCoverage(signed),
                        )?;
                    }
                    Ok(warp::reply::json(&GenericResponse::from(changed)).into_response())
                })
            },
        )
        .or_else(|error: Rejection| async move {
            let code = if error.find::<warp::reject::PayloadTooLarge>().is_some() {
                Some(StatusCode::PAYLOAD_TOO_LARGE)
            } else if error.find::<warp::reject::LengthRequired>().is_some() {
                Some(StatusCode::LENGTH_REQUIRED)
            } else {
                None
            };
            if let Some(code) = code {
                let body = eth2::types::ErrorMessage {
                    code: code.as_u16(),
                    message: "native coverage requires a bounded Content-Length".into(),
                    stacktraces: vec![],
                };
                Ok::<_, Rejection>((
                    warp::reply::with_status(warp::reply::json(&body), code).into_response(),
                ))
            } else if !error.is_not_found() {
                Ok((convert_rejection::<warp::reply::Response>(Err(error)).await,))
            } else {
                Err(error)
            }
        });
    matched.and(handler).boxed()
}
