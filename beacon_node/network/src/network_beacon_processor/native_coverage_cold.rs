//! Recovery is auxiliary to unchanged native bid gossip. Only authenticated
//! complete-package ingress can create IL authority; an RPC ACK cannot.
use super::*;
use lighthouse_network::rpc::methods::NativeInclusionPackagesByRootRequest;

impl<T: BeaconChainTypes> NetworkBeaconProcessor<T> {
    pub(super) fn spawn_native_coverage_cold_fetch(
        self: &Arc<Self>,
        peer_id: PeerId,
        (slot, parent_root, bid_root): (Slot, Hash256, Hash256),
    ) {
        let Some(lease) = self.chain.native_il_coverage_cache.begin_cold_fetch(
            slot,
            parent_root,
            bid_root,
            Instant::now(),
        ) else {
            return;
        };
        let processor = self.clone();
        self.executor.spawn(
            async move {
                let Ok((lease, roots)) = processor.chain.native_coverage_cold_roots(lease).await
                else {
                    return;
                };
                if roots.is_empty() {
                    return;
                }
                let message = &lease.signed().message;
                let Ok(roots) = roots.try_into() else {
                    return;
                };
                let request = NativeInclusionPackagesByRootRequest {
                    slot: message.inclusion_list_slot,
                    dependent_root: message.dependent_root,
                    roots,
                };
                let (completion, receiver) = oneshot::channel();
                if processor
                    .network_tx
                    .send(NetworkMessage::FetchNativeInclusionPackages {
                        peer_id,
                        request,
                        completion,
                    })
                    .is_err()
                {
                    return;
                }
                let result = tokio::time::timeout(Duration::from_secs(8), receiver).await;
                trace!(
                    ?result,
                    ?slot,
                    ?parent_root,
                    ?bid_root,
                    "Native coverage recovery completed"
                );
                // Do not mark coverage satisfied here. Production must independently
                // read the current complete store and revalidate the selected bid,
                // branch and authority, including arrivals during this request.
                drop(lease);
            },
            "native_coverage_cold_fetch",
        );
    }
}
