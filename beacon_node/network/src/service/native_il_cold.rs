//! Private full-package recovery. Transport completion and authenticated storage
//! completion are separate; neither EOF nor unverified chunks imply success.
use super::*;
use tree_hash::TreeHash;
use types::ForkName;

const MAX_PENDING: usize = 32;
const REQUEST_TIMEOUT: Duration = Duration::from_secs(8);

#[cfg(test)]
#[path = "native_il_cold_tests.rs"]
mod tests;

pub(super) struct PendingNativeIL {
    peer: PeerId,
    request: methods::NativeInclusionPackagesByRootRequest,
    remaining: HashSet<Hash256>,
    in_flight: usize,
    eof: bool,
    started: Instant,
    completion: tokio::sync::oneshot::Sender<Result<(), String>>,
}

impl<T: BeaconChainTypes> NetworkService<T> {
    pub(super) fn expire_native_il_requests(&mut self) {
        let expired: Vec<_> = self
            .pending_native_il
            .iter()
            .filter(|(_, pending)| {
                pending.started.elapsed() >= REQUEST_TIMEOUT || pending.completion.is_closed()
            })
            .map(|(id, _)| *id)
            .collect();
        for id in expired {
            self.fail_native_il_request(id, "Native IL recovery expired or cancelled".into());
        }
    }

    pub(super) fn fail_native_il_request(&mut self, id: u32, error: String) {
        if let Some(pending) = self.pending_native_il.remove(&id) {
            let _ = pending.completion.send(Err(error));
        }
    }

    pub(super) fn fetch_native_il_packages(
        &mut self,
        peer: PeerId,
        request: methods::NativeInclusionPackagesByRootRequest,
        completion: tokio::sync::oneshot::Sender<Result<(), String>>,
    ) {
        self.expire_native_il_requests();
        let Some(current) = self.beacon_chain.slot_clock.now() else {
            let _ = completion.send(Err("Native IL recovery clock unavailable".into()));
            return;
        };
        if !self
            .beacon_chain
            .spec
            .consensus_profile
            .requires_native_il_materials()
            || !request.validate()
            || request.slot > current
            || request.slot
                < current.saturating_sub(
                    self.beacon_chain
                        .spec
                        .min_slots_for_inclusion_lists_requests,
                )
            || self
                .beacon_chain
                .spec
                .fork_name_at_slot::<T::EthSpec>(request.slot)
                != ForkName::Pq022
        {
            let _ = completion.send(Err("Invalid native IL recovery scope".into()));
            return;
        }
        let retained = self
            .beacon_chain
            .inclusion_list_store
            .read()
            .native_packages_by_root(request.slot, request.dependent_root, &request.roots);
        let retained = match retained {
            Ok(retained) => retained,
            Err(error) => {
                let _ = completion.send(Err(format!(
                    "Retained native IL material unavailable: {error:?}"
                )));
                return;
            }
        };
        let mut remaining: HashSet<_> = request.roots.iter().copied().collect();
        for package in retained {
            remaining.remove(&package.signed_inclusion_list.message.tree_hash_root());
        }
        if remaining.is_empty() {
            let _ = completion.send(Ok(()));
            return;
        }
        if self.pending_native_il.len() >= MAX_PENDING {
            let _ = completion.send(Err("Native IL recovery capacity".into()));
            return;
        }
        // Avoid collision with still-pending IDs on counter wrap.
        let Some(id) = (0..=MAX_PENDING)
            .map(|offset| self.native_il_request_id.wrapping_add(offset as u32))
            .find(|id| !self.pending_native_il.contains_key(id))
        else {
            let _ = completion.send(Err("Native IL recovery ID capacity".into()));
            return;
        };
        self.native_il_request_id = id.wrapping_add(1);
        self.pending_native_il.insert(
            id,
            PendingNativeIL {
                peer,
                request: request.clone(),
                remaining,
                in_flight: 0,
                eof: false,
                started: Instant::now(),
                completion,
            },
        );
        if let Err((_, error)) = self.libp2p.send_request(
            peer,
            Some(SyncRequestId::NativeInclusionPackagesByRoot(id)),
            RequestType::NativeInclusionPackagesByRoot(request),
        ) {
            self.fail_native_il_request(id, format!("Native IL transport: {error:?}"));
        }
    }

    pub(super) fn on_native_il_package_response(
        &mut self,
        peer: PeerId,
        id: u32,
        package: Option<Arc<types::NativeInclusionPackage8288>>,
    ) {
        self.expire_native_il_requests();
        let Some(pending) = self.pending_native_il.get_mut(&id) else {
            return;
        };
        if pending.peer != peer {
            return;
        }
        let Some(package) = package else {
            pending.eof = true;
            self.finish_native_il_if_ready(id);
            return;
        };
        if pending.eof {
            return;
        }
        let message = &package.signed_inclusion_list.message;
        let root = message.tree_hash_root();
        if message.slot != pending.request.slot
            || message.dependent_root != pending.request.dependent_root
            || !pending.remaining.contains(&root)
        {
            // Unrequested chunks cannot consume requested membership. Existing
            // RPC framing independently bounds response count and byte sizes.
            return;
        }
        pending.in_flight = pending.in_flight.saturating_add(1);
        if let Err(error) = self
            .network_beacon_processor
            .send_recovered_native_il_package(id, root, (*package).clone())
        {
            if let Some(pending) = self.pending_native_il.get_mut(&id) {
                pending.in_flight = pending.in_flight.saturating_sub(1);
            }
            self.fail_native_il_request(id, format!("Native IL processor unavailable: {error:?}"));
        }
    }

    pub(super) fn native_il_cold_validated(
        &mut self,
        id: u32,
        root: Hash256,
        _result: Result<(), String>,
    ) {
        self.expire_native_il_requests();
        let Some(pending) = self.pending_native_il.get_mut(&id) else {
            return;
        };
        pending.in_flight = pending.in_flight.saturating_sub(1);
        // Re-read the sealed store. An ACK, duplicate, error, capacity outcome or
        // stale async completion cannot invent retained cryptographic authority.
        if pending.remaining.contains(&root)
            && self
                .beacon_chain
                .inclusion_list_store
                .read()
                .native_packages_by_root(
                    pending.request.slot,
                    pending.request.dependent_root,
                    &[root],
                )
                .is_ok_and(|packages| packages.len() == 1)
        {
            pending.remaining.remove(&root);
        }
        self.finish_native_il_if_ready(id);
    }

    fn finish_native_il_if_ready(&mut self, id: u32) {
        if self
            .pending_native_il
            .get(&id)
            .is_some_and(|pending| pending.eof && pending.in_flight == 0)
            && let Some(pending) = self.pending_native_il.remove(&id)
        {
            let result = if pending.remaining.is_empty() {
                Ok(())
            } else {
                Err("Native IL stream ended without all authenticated original packages".into())
            };
            let _ = pending.completion.send(result);
        }
    }
}
