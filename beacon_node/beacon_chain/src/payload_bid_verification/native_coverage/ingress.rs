//! Bounded runtime gateway. Resolve scope from actual imported parent state;
//! untrusted roots never supply validator/builder identities or committee data.
use super::{NativeCoverageContext, NativeCoverageError, VerifiedNativeILCoverage};
use crate::payload_bid_verification::gossip_verified_bid::{
    verify_bid_slot_with_tolerance, verify_pq_bid_ptc_deadline,
};
use crate::{BeaconChain, BeaconChainTypes};
use slot_clock::SlotClock;
use state_processing::{AllCaches, state_advance::complete_state_advance};
use std::{sync::Arc, time::Duration};
use tokio::sync::OwnedSemaphorePermit;
use types::{EthSpec, ForkName, Hash256, SignedNativeILCoverage8288, Slot};

#[derive(Debug)]
pub enum NativeCoverageIngressError {
    Authentication(NativeCoverageError),
    Unavailable(String),
}
impl From<NativeCoverageError> for NativeCoverageIngressError {
    fn from(error: NativeCoverageError) -> Self {
        Self::Authentication(error)
    }
}

/// Reserve before reading/queueing a packet. Shared with complete IL ingress;
/// a reservation from another chain/store cannot authorize this gateway.
pub struct NativeCoverageIngress {
    admission: OwnedSemaphorePermit,
}
pub struct PendingNativeCoverage {
    signed: Arc<SignedNativeILCoverage8288>,
    seen: Duration,
    admission: OwnedSemaphorePermit,
}

fn arrival<T: BeaconChainTypes>(
    chain: &BeaconChain<T>,
    slot: Slot,
    seen: Duration,
) -> Result<(), NativeCoverageIngressError> {
    let clock = chain.slot_clock.freeze_at(seen);
    verify_bid_slot_with_tolerance(slot, &clock, chain.spec.maximum_gossip_clock_disparity())
        .map_err(|error| {
            NativeCoverageIngressError::Unavailable(format!("coverage slot window: {error:?}"))
        })?;
    verify_pq_bid_ptc_deadline(ForkName::Pq022, slot, &clock, &chain.spec).map_err(|error| {
        NativeCoverageIngressError::Unavailable(format!("coverage PTC deadline: {error:?}"))
    })
}

impl<T: BeaconChainTypes> BeaconChain<T> {
    pub fn reserve_native_coverage_ingress(
        &self,
    ) -> Result<NativeCoverageIngress, NativeCoverageIngressError> {
        if !self.spec.consensus_profile.requires_native_il_materials() {
            return Err(NativeCoverageError::ProfileRequired.into());
        }
        let (admissions, _) = self.inclusion_list_store.read().native_validation_limits();
        let admission = admissions.try_acquire_owned().map_err(|_| {
            NativeCoverageIngressError::Unavailable("coverage pending capacity".into())
        })?;
        Ok(NativeCoverageIngress { admission })
    }

    pub fn admit_native_coverage(
        &self,
        signed: Arc<SignedNativeILCoverage8288>,
        seen: Duration,
        ingress: NativeCoverageIngress,
    ) -> Result<PendingNativeCoverage, NativeCoverageIngressError> {
        if !self.spec.consensus_profile.requires_native_il_materials() {
            return Err(NativeCoverageError::ProfileRequired.into());
        }
        signed
            .message
            .validate_shape()
            .map_err(NativeCoverageError::Scope)?;
        arrival(self, signed.message.slot, seen)?;
        let (admissions, _) = self.inclusion_list_store.read().native_validation_limits();
        if !Arc::ptr_eq(ingress.admission.semaphore(), &admissions) {
            return Err(NativeCoverageError::Scope(
                "coverage ingress belongs to another chain store",
            )
            .into());
        }
        Ok(PendingNativeCoverage {
            signed,
            seen,
            admission: ingress.admission,
        })
    }

    /// Root-only eligibility for an out-of-order assertion. A future selected
    /// bid must still pass the full FULL/EMPTY execution-parent compatibility.
    pub(crate) fn native_coverage_parent(
        &self,
        slot: Slot,
        root: Hash256,
    ) -> Result<(), NativeCoverageIngressError> {
        let head = self.canonical_head.cached_head();
        let fork_choice = self.canonical_head.fork_choice_read_lock();
        let parent = fork_choice.get_block(&root).ok_or_else(|| {
            NativeCoverageIngressError::Unavailable("coverage parent is not imported".into())
        })?;
        if slot <= parent.slot {
            return Err(
                NativeCoverageError::Scope("coverage is not a descendant of its parent").into(),
            );
        }
        if root == head.head_block_root() {
            return Ok(());
        }
        let head_block = fork_choice
            .get_block(&head.head_block_root())
            .ok_or_else(|| {
                NativeCoverageIngressError::Unavailable("coverage head unavailable".into())
            })?;
        let proto = fork_choice.proto_array().core_proto_array();
        let head_node = proto
            .indices
            .get(&head.head_block_root())
            .and_then(|index| proto.nodes.get(*index));
        let late = head_node.is_some_and(|node| {
            node.block_timeliness_attestation_threshold()
                .is_ok_and(|timely| !timely)
        });
        let equivocated = fork_choice
            .proto_array()
            .is_proposer_equivocation(head.head_block_root());
        if head_block.parent_root == Some(root)
            && head_block.slot.saturating_add(1u64) == slot
            && (late || equivocated)
        {
            return Ok(());
        }
        Err(NativeCoverageIngressError::Unavailable(
            "coverage parent is no longer compatible with head".into(),
        ))
    }

    /// Shared actual-branch state resolution for coverage and native builder
    /// inputs. Call only from bounded blocking work; no sender state is trusted.
    pub(crate) fn native_parent_proposal_state(
        &self,
        parent_root: Hash256,
        slot: Slot,
    ) -> Result<types::BeaconState<T::EthSpec>, NativeCoverageIngressError> {
        if !self.spec.consensus_profile.requires_native_il_materials() {
            return Err(NativeCoverageError::ProfileRequired.into());
        }
        self.native_coverage_parent(slot, parent_root)?;
        let head = self.canonical_head.cached_head();
        let parent = {
            let fork_choice = self.canonical_head.fork_choice_read_lock();
            fork_choice.get_block(&parent_root).ok_or_else(|| {
                NativeCoverageIngressError::Unavailable("coverage parent disappeared".into())
            })?
        };
        let mut state = if parent_root == head.head_block_root() {
            head.snapshot.beacon_state.clone()
        } else {
            self.store
                .get_advanced_hot_state(parent_root, parent.slot, parent.state_root)
                .map_err(|error| {
                    NativeCoverageIngressError::Unavailable(format!(
                        "coverage parent state: {error:?}"
                    ))
                })?
                .ok_or_else(|| {
                    NativeCoverageIngressError::Unavailable(
                        "coverage parent state unavailable".into(),
                    )
                })?
                .1
        };
        if slot.epoch(T::EthSpec::slots_per_epoch())
            > state
                .current_epoch()
                .saturating_add(self.spec.min_seed_lookahead)
        {
            return Err(NativeCoverageIngressError::Unavailable(
                "coverage exceeds parent proposer lookahead".into(),
            ));
        }
        state.build_all_caches(&self.spec).map_err(|error| {
            NativeCoverageIngressError::Unavailable(format!("coverage parent caches: {error:?}"))
        })?;
        complete_state_advance(
            &mut state,
            None,
            slot,
            self.builder_onboarding_cache.as_deref(),
            &self.spec,
        )
        .map_err(|error| {
            NativeCoverageIngressError::Unavailable(format!("coverage parent advance: {error:?}"))
        })?;
        Ok(state)
    }

    fn authenticate_native_coverage_parent(
        &self,
        signed: Arc<SignedNativeILCoverage8288>,
        seen: Duration,
    ) -> Result<VerifiedNativeILCoverage, NativeCoverageIngressError> {
        let message = &signed.message;
        arrival(self, message.slot, seen)?;
        self.native_coverage_parent(message.slot, message.parent_block_root)?;
        let (committee, dependent_root) = self
            .inclusion_list_committee(message.parent_block_root, message.inclusion_list_slot)
            .map_err(|error| {
                NativeCoverageIngressError::Unavailable(format!("coverage committee: {error:?}"))
            })?;
        let state = self.native_parent_proposal_state(message.parent_block_root, message.slot)?;
        let context = NativeCoverageContext {
            proposal_state: &state,
            parent_root: message.parent_block_root,
            dependent_root,
            committee: &committee,
            spec: &self.spec,
        };
        VerifiedNativeILCoverage::authenticate(signed, &context).map_err(Into::into)
    }

    /// Recover only original packages absent from the authenticated local store.
    /// Keep the lease and shared CPU permit inside detached blocking work, then
    /// recheck actual branch/window before the network may send its request.
    pub async fn native_coverage_cold_roots(
        self: &Arc<Self>,
        lease: super::NativeCoverageColdFetch,
    ) -> Result<(super::NativeCoverageColdFetch, Vec<Hash256>), NativeCoverageIngressError> {
        let (_, work) = self.inclusion_list_store.read().native_validation_limits();
        let work = tokio::time::timeout(Duration::from_secs(8), work.acquire_owned())
            .await
            .map_err(|_| {
                NativeCoverageIngressError::Unavailable("coverage recovery queue deadline".into())
            })?
            .map_err(|_| {
                NativeCoverageIngressError::Unavailable("coverage recovery worker closed".into())
            })?;
        let chain = self.clone();
        let job = self.spawn_blocking_handle(
            move || {
                let _work = work;
                let message = &lease.signed().message;
                let now = chain.slot_clock.now_duration().ok_or_else(|| {
                    NativeCoverageIngressError::Unavailable("coverage recovery clock".into())
                })?;
                arrival(&chain, message.slot, now)?;
                chain.native_coverage_parent(message.slot, message.parent_block_root)?;
                let roots = message
                    .inclusion_list_roots
                    .iter()
                    .filter(|root| **root != Hash256::ZERO)
                    .copied()
                    .collect::<std::collections::BTreeSet<_>>()
                    .into_iter()
                    .collect::<Vec<_>>();
                let missing = chain
                    .inclusion_list_store
                    .read()
                    .missing_native_package_roots(
                        message.inclusion_list_slot,
                        message.dependent_root,
                        &roots,
                    );
                Ok::<_, NativeCoverageIngressError>((lease, missing))
            },
            "native_coverage_cold_roots",
        );
        let (lease, roots) = tokio::time::timeout(Duration::from_secs(8), job)
            .await
            .map_err(|_| {
                NativeCoverageIngressError::Unavailable("coverage recovery work deadline".into())
            })?
            .map_err(|error| {
                NativeCoverageIngressError::Unavailable(format!(
                    "coverage recovery task: {error:?}"
                ))
            })??;
        let message = &lease.signed().message;
        let now = self.slot_clock.now_duration().ok_or_else(|| {
            NativeCoverageIngressError::Unavailable("coverage recovery clock".into())
        })?;
        arrival(self, message.slot, now)?;
        self.native_coverage_parent(message.slot, message.parent_block_root)?;
        Ok((lease, roots))
    }

    /// Only successful SDK authentication followed by a fresh clock/branch
    /// check can mutate the auxiliary cache. It never inserts ILs or bids.
    pub async fn verify_and_import_native_coverage(
        self: &Arc<Self>,
        pending: PendingNativeCoverage,
    ) -> Result<bool, NativeCoverageIngressError> {
        let PendingNativeCoverage {
            signed,
            seen,
            admission,
        } = pending;
        let (admissions, work) = self.inclusion_list_store.read().native_validation_limits();
        if !self.spec.consensus_profile.requires_native_il_materials()
            || !Arc::ptr_eq(admission.semaphore(), &admissions)
        {
            return Err(NativeCoverageError::Scope(
                "coverage pending belongs to another chain store",
            )
            .into());
        }
        let work = tokio::time::timeout(Duration::from_secs(8), work.acquire_owned())
            .await
            .map_err(|_| NativeCoverageIngressError::Unavailable("coverage work deadline".into()))?
            .map_err(|_| NativeCoverageIngressError::Unavailable("coverage work closed".into()))?;
        let chain = self.clone();
        let job = self.spawn_blocking_handle(
            move || {
                // Detached/canceled CPU work retains both resource reservations.
                let _admission = admission;
                let _work = work;
                chain.authenticate_native_coverage_parent(signed, seen)
            },
            "native_coverage_authentication",
        );
        let verified = tokio::time::timeout(Duration::from_secs(8), job)
            .await
            .map_err(|_| {
                NativeCoverageIngressError::Unavailable("coverage authentication deadline".into())
            })?
            .map_err(|error| {
                NativeCoverageIngressError::Unavailable(format!(
                    "coverage authentication task: {error:?}"
                ))
            })??;
        let message = &verified.signed().message;
        let now = self.slot_clock.now_duration().ok_or_else(|| {
            NativeCoverageIngressError::Unavailable("coverage clock unavailable".into())
        })?;
        arrival(self, message.slot, now)?;
        self.native_coverage_parent(message.slot, message.parent_block_root)?;
        let current = self.slot_clock.now().ok_or_else(|| {
            NativeCoverageIngressError::Unavailable("coverage slot clock unavailable".into())
        })?;
        self.native_il_coverage_cache
            .observe(verified, current)
            .map_err(|error| {
                NativeCoverageIngressError::Unavailable(format!("coverage retention: {error:?}"))
            })
    }
}

#[cfg(test)]
mod tests;
