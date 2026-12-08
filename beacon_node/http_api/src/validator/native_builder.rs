//! Private material-aware external builder inputs, with bounded response memory.
use super::*;
use beacon_chain::payload_bid_verification::native_coverage::{
    NativeCoverageError, ingress::NativeCoverageIngressError,
};
use eth2::native_builder::MAX_NATIVE_BUILDER_INPUT_BYTES;
use std::time::Duration;

#[derive(serde::Deserialize)]
struct Query {
    parent_root: Option<types::Hash256>,
}

fn reject(error: NativeCoverageIngressError) -> Rejection {
    match error {
        NativeCoverageIngressError::Authentication(
            NativeCoverageError::ProfileRequired | NativeCoverageError::Scope(_),
        ) => warp_utils::reject::custom_bad_request(format!(
            "native builder input rejected: {error:?}"
        )),
        _ => warp_utils::reject::custom_server_error(format!(
            "native builder input unavailable: {error:?}"
        )),
    }
}

/// Bytes owns the admission permit even after Hyper splits/clones transport
/// buffers. Release only after the final body clone is dropped, not at EOF.
struct OwnedResponse {
    buffer: Vec<u8>,
    _admission: tokio::sync::OwnedSemaphorePermit,
}
impl AsRef<[u8]> for OwnedResponse {
    fn as_ref(&self) -> &[u8] {
        &self.buffer
    }
}

pub fn get<T: BeaconChainTypes>(
    eth_v1: EthV1Filter,
    not_syncing: NotWhileSyncingFilter,
    spawner: TaskSpawnerFilter<T>,
    chain: ChainFilter<T>,
) -> ResponseFilter {
    eth_v1
        .and(warp::path("builder"))
        .and(warp::path("native_inputs"))
        .and(warp::path::param::<u64>())
        .and(warp::path::param::<u64>())
        .and(warp::path::param::<u64>())
        .and(warp::path::end())
        .and(warp::query::<Query>())
        .and(not_syncing)
        .and(spawner)
        .and(chain)
        .then(
            |slot,
             index,
             value,
             query: Query,
             not_synced: Result<(), Rejection>,
             spawner: TaskSpawner<T::EthSpec>,
             chain: Arc<BeaconChain<T>>| {
                let encoder = spawner.clone();
                spawner.spawn_async_with_rejection(Priority::P0, async move {
                    not_synced?;
                    let (inputs, admission) = chain
                        .native_builder_inputs(Slot::new(slot), index, value, query.parent_root)
                        .await
                        .map_err(reject)?;
                    // JSON encoding and branch locks stay off the networking runtime.
                    let task = encoder.blocking_task(Priority::P0, move || {
                        let response = GenericResponse::from(inputs);
                        chain
                            .check_native_builder_input_scope(&response.data)
                            .map_err(reject)?;
                        let buffer = serde_json::to_vec(&response).map_err(|error| {
                            warp_utils::reject::custom_server_error(format!(
                                "native builder JSON: {error:?}"
                            ))
                        })?;
                        if buffer.len() > MAX_NATIVE_BUILDER_INPUT_BYTES {
                            return Err(warp_utils::reject::custom_server_error(
                                "native builder input exceeds response limit".into(),
                            ));
                        }
                        chain
                            .check_native_builder_input_scope(&response.data)
                            .map_err(reject)?;
                        Ok(Bytes::from_owner(OwnedResponse {
                            buffer,
                            _admission: admission,
                        }))
                    });
                    let bytes = tokio::time::timeout(Duration::from_secs(8), task)
                        .await
                        .map_err(|_| {
                            warp_utils::reject::custom_server_error(
                                "native builder encoding deadline".into(),
                            )
                        })??;
                    let mut response = warp::reply::Response::new(bytes.into());
                    response.headers_mut().insert(
                        "content-type",
                        warp::http::HeaderValue::from_static("application/json"),
                    );
                    Ok(response)
                })
            },
        )
        .boxed()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn native_builder_response_lease_survives_transport_clone_and_partial_slice() {
        let admission = Arc::new(tokio::sync::Semaphore::new(1));
        let bytes = Bytes::from_owner(OwnedResponse {
            buffer: b"builder input".to_vec(),
            _admission: admission.clone().acquire_owned().await.unwrap(),
        });
        let cloned = bytes.clone();
        let partial = bytes.slice(1..4);
        drop(bytes);
        assert!(admission.clone().try_acquire_owned().is_err());
        drop(cloned);
        assert!(admission.clone().try_acquire_owned().is_err());
        assert_eq!(partial.as_ref(), b"uil");
        drop(partial);
        assert!(admission.try_acquire_owned().is_ok());
    }
}
