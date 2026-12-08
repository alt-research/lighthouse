//! Native full-package authentication gate. Parse/scope, signature/committee/
//! branch and EL crypto must all finish before any store or seen mutation.
use super::InclusionListVerificationError;
use super::gossip_verified_inclusion_list::{
    GossipVerifiedInclusionList, verify_propagation_slot_range,
};
use crate::inclusion_list_store::InsertOutcome;
use crate::{BeaconChain, BeaconChainTypes};
use slot_clock::SlotClock;
use std::sync::Arc;
use std::time::Duration;
use types::{NativeInclusionMaterial8288, NativeInclusionPackage8288, SignedInclusionListPq022};

#[derive(Debug)]
pub enum NativeILPackageError {
    ProfileRequired,
    Scope(String),
    Authentication(InclusionListVerificationError),
    InvalidDependencyProof,
    LocalUnavailable(String),
}
impl From<InclusionListVerificationError> for NativeILPackageError {
    fn from(error: InclusionListVerificationError) -> Self {
        Self::Authentication(error)
    }
}

pub struct VerifiedNativeILPackage {
    auth: GossipVerifiedInclusionList<SignedInclusionListPq022>,
    material: NativeInclusionMaterial8288,
    genesis_validators_root: types::Hash256,
    profile: types::ConsensusProfile,
}

/// Bounded ingress ownership, not cryptographic authority. Acquire before
/// putting a full packet on the beacon processor/HTTP work queue.
pub struct PendingNativeILPackage {
    package: NativeInclusionPackage8288,
    seen: Duration,
    admission: tokio::sync::OwnedSemaphorePermit,
}

/// Memory reservation acquired before reading a full HTTP packet body.
pub struct NativeILIngress {
    admission: tokio::sync::OwnedSemaphorePermit,
}
impl VerifiedNativeILPackage {
    pub(crate) fn into_parts(
        self,
    ) -> (
        GossipVerifiedInclusionList<SignedInclusionListPq022>,
        NativeInclusionMaterial8288,
    ) {
        (self.auth, self.material)
    }
    #[cfg(test)]
    pub(crate) fn store_test_double(
        auth: GossipVerifiedInclusionList<SignedInclusionListPq022>,
        material: NativeInclusionMaterial8288,
    ) -> Self {
        Self {
            auth,
            material,
            genesis_validators_root: types::Hash256::ZERO,
            profile: types::ConsensusProfile::Dependency8288Pq022Material,
        }
    }
}

fn verify_arrival<T: BeaconChainTypes>(
    chain: &BeaconChain<T>,
    slot: types::Slot,
    seen: Duration,
    from_rpc: bool,
) -> Result<(), NativeILPackageError> {
    let arrival_clock = chain.slot_clock.freeze_at(seen);
    if !from_rpc {
        return verify_propagation_slot_range(&arrival_clock, slot, &chain.spec)
            .map_err(Into::into);
    }
    let current = arrival_clock
        .now()
        .ok_or_else(|| NativeILPackageError::LocalUnavailable("native IL slot clock".into()))?;
    let earliest = current.saturating_sub(chain.spec.min_slots_for_inclusion_lists_requests);
    if slot < earliest {
        return Err(InclusionListVerificationError::PastSlot {
            message_slot: slot,
            earliest_permissible_slot: earliest,
        }
        .into());
    }
    if slot > current {
        return Err(InclusionListVerificationError::FutureSlot {
            message_slot: slot,
            latest_permissible_slot: current,
        }
        .into());
    }
    Ok(())
}

// An original eligible packet may finish validation while the previous slot's
// payload is processed.7805 retains lists for MIN_RPC_SLOTS+1, independently of
// the narrower fresh-RPC request window. This local context changes no network
// configuration, signing domain, consensus root or fresh-message eligibility.
fn authenticate_existing_arrival<T: BeaconChainTypes>(
    chain: &BeaconChain<T>,
    list: SignedInclusionListPq022,
    seen: Duration,
) -> Result<GossipVerifiedInclusionList<SignedInclusionListPq022>, InclusionListVerificationError> {
    let mut retained_spec = (*chain.spec).clone();
    retained_spec.min_slots_for_inclusion_lists_requests = retained_spec
        .min_slots_for_inclusion_lists_requests
        .saturating_add(1);
    let mut context = chain.inclusion_list_gossip_verification_context();
    context.spec = &retained_spec;
    GossipVerifiedInclusionList::verify_native(list, seen, &context, true)
}

impl<T: BeaconChainTypes> BeaconChain<T> {
    /// Obtain an unchanged unsigned IL and its complete original EL statement.
    /// No leaf is reserved here: the VC validates scope before its durable duty.
    pub async fn produce_native_inclusion_candidate(
        self: &Arc<Self>,
        slot: types::Slot,
        validator_index: u64,
        expected_root: types::Hash256,
    ) -> Result<types::NativeInclusionCandidate8288, NativeILPackageError> {
        if !self.spec.consensus_profile.requires_native_il_materials() {
            return Err(NativeILPackageError::ProfileRequired);
        }
        let check_slot = || {
            let due = self
                .slot_clock
                .start_of(slot)
                .and_then(|start| start.checked_add(self.spec.get_inclusion_list_due()))
                .ok_or_else(|| {
                    NativeILPackageError::LocalUnavailable("native IL deadline clock".into())
                })?;
            if self.slot_clock.now() != Some(slot)
                || self.slot_clock.now_duration().is_none_or(|now| now >= due)
            {
                return Err(NativeILPackageError::LocalUnavailable(
                    "native IL producer duty expired".into(),
                ));
            }
            Ok(due)
        };
        let due = check_slot()?;
        let head = self.canonical_head.cached_head();
        let head_root = head.head_block_root();
        let parent = head.head_hash().ok_or_else(|| {
            NativeILPackageError::LocalUnavailable("native IL execution head absent".into())
        })?;
        let chain = self.clone();
        let (committee, dependent_root) = self
            .spawn_blocking_handle(
                move || chain.inclusion_list_committee(head_root, slot),
                "native_il_producer_committee",
            )
            .await
            .map_err(|error| NativeILPackageError::LocalUnavailable(format!("{error:?}")))?
            .map_err(|error| NativeILPackageError::LocalUnavailable(format!("{error:?}")))?;
        if expected_root != dependent_root || !committee.contains(&validator_index) {
            return Err(NativeILPackageError::Scope(
                "native IL producer duty/committee changed".into(),
            ));
        }
        let timestamp = self.native_il_target_timestamp(slot)?;
        let execution = self.execution_layer.as_ref().ok_or_else(|| {
            NativeILPackageError::LocalUnavailable("native IL execution layer absent".into())
        })?;
        let remaining = due
            .checked_sub(
                self.slot_clock.now_duration().ok_or_else(|| {
                    NativeILPackageError::LocalUnavailable("native IL clock".into())
                })?,
            )
            .ok_or_else(|| {
                NativeILPackageError::LocalUnavailable("native IL producer deadline".into())
            })?;
        let material = tokio::time::timeout(
            remaining,
            execution.get_inclusion_list_pq_v1(parent, timestamp),
        )
        .await
        .map_err(|_| NativeILPackageError::LocalUnavailable("native IL producer deadline".into()))?
        .map_err(|error| NativeILPackageError::LocalUnavailable(format!("{error:?}")))?;
        check_slot()?;
        let current = self.canonical_head.cached_head();
        if current.head_block_root() != head_root || current.head_hash() != Some(parent) {
            return Err(NativeILPackageError::LocalUnavailable(
                "native IL producer head changed".into(),
            ));
        }
        let decoded = material.decode().map_err(NativeILPackageError::Scope)?;
        let candidate = types::NativeInclusionCandidate8288 {
            inclusion_list: types::InclusionList {
                slot,
                validator_index,
                dependent_root,
                transactions: decoded.transactions,
            },
            material,
        };
        candidate
            .validate_scope()
            .map_err(NativeILPackageError::Scope)?;
        Ok(candidate)
    }

    pub async fn verify_native_package_for_gossip(
        self: &Arc<Self>,
        package: NativeInclusionPackage8288,
        seen: Duration,
    ) -> Result<VerifiedNativeILPackage, NativeILPackageError> {
        let pending = self.admit_native_package_for_gossip(package, seen)?;
        self.verify_admitted_native_package(pending).await
    }
    pub async fn verify_native_package_from_rpc(
        self: &Arc<Self>,
        package: NativeInclusionPackage8288,
        seen: Duration,
    ) -> Result<VerifiedNativeILPackage, NativeILPackageError> {
        let pending = self.admit_native_package_from_rpc(package, seen)?;
        self.verify_admitted_native_package(pending).await
    }
    pub fn admit_native_package_for_gossip(
        &self,
        package: NativeInclusionPackage8288,
        seen: Duration,
    ) -> Result<PendingNativeILPackage, NativeILPackageError> {
        self.admit_native_package(package, seen, false)
    }
    pub fn reserve_native_il_ingress(&self) -> Result<NativeILIngress, NativeILPackageError> {
        if !self.spec.consensus_profile.requires_native_il_materials() {
            return Err(NativeILPackageError::ProfileRequired);
        }
        let (admissions, _) = self.inclusion_list_store.read().native_validation_limits();
        let admission = admissions.try_acquire_owned().map_err(|_| {
            NativeILPackageError::LocalUnavailable("native IL pending capacity".into())
        })?;
        Ok(NativeILIngress { admission })
    }
    pub fn admit_reserved_native_package_for_gossip(
        &self,
        package: NativeInclusionPackage8288,
        seen: Duration,
        ingress: NativeILIngress,
    ) -> Result<PendingNativeILPackage, NativeILPackageError> {
        self.admit_reserved_native_package(package, seen, false, ingress)
    }
    pub fn admit_native_package_from_rpc(
        &self,
        package: NativeInclusionPackage8288,
        seen: Duration,
    ) -> Result<PendingNativeILPackage, NativeILPackageError> {
        self.admit_native_package(package, seen, true)
    }
    fn admit_native_package(
        &self,
        package: NativeInclusionPackage8288,
        seen: Duration,
        from_rpc: bool,
    ) -> Result<PendingNativeILPackage, NativeILPackageError> {
        let ingress = self.reserve_native_il_ingress()?;
        self.admit_reserved_native_package(package, seen, from_rpc, ingress)
    }
    fn admit_reserved_native_package(
        &self,
        package: NativeInclusionPackage8288,
        seen: Duration,
        from_rpc: bool,
        ingress: NativeILIngress,
    ) -> Result<PendingNativeILPackage, NativeILPackageError> {
        if !self.spec.consensus_profile.requires_native_il_materials() {
            return Err(NativeILPackageError::ProfileRequired);
        }
        package
            .validate_scope()
            .map_err(NativeILPackageError::Scope)?;
        // Check live gossip eligibility before bounded queueing. Post-await
        // checks use retained-window rules so local verification latency cannot
        // erase the original authenticated packet's arrival time.
        verify_arrival(
            self,
            package.signed_inclusion_list.message.slot,
            seen,
            from_rpc,
        )?;
        let (admissions, _) = self.inclusion_list_store.read().native_validation_limits();
        if !Arc::ptr_eq(ingress.admission.semaphore(), &admissions) {
            return Err(NativeILPackageError::Scope(
                "native IL ingress belongs to another chain store".into(),
            ));
        }
        let admission = ingress.admission;
        crate::metrics::inc_counter(&crate::metrics::INCLUSION_LIST_PROCESSING_REQUESTS);
        Ok(PendingNativeILPackage {
            package,
            seen,
            admission,
        })
    }
    pub async fn verify_admitted_native_package(
        self: &Arc<Self>,
        pending: PendingNativeILPackage,
    ) -> Result<VerifiedNativeILPackage, NativeILPackageError> {
        let PendingNativeILPackage {
            package,
            seen,
            admission: _admission,
        } = pending;
        let (admissions, work) = { self.inclusion_list_store.read().native_validation_limits() };
        if !self.spec.consensus_profile.requires_native_il_materials()
            || !Arc::ptr_eq(_admission.semaphore(), &admissions)
        {
            return Err(NativeILPackageError::Scope(
                "native IL ingress belongs to another chain store".into(),
            ));
        }
        let work = tokio::time::timeout(Duration::from_secs(8), work.acquire_owned())
            .await
            .map_err(|_| NativeILPackageError::LocalUnavailable("native IL work deadline".into()))?
            .map_err(|_| NativeILPackageError::LocalUnavailable("native IL work closed".into()))?;
        // Cancellation cannot stop an already running blocking SDK call. Keep
        // its permit alive in that closure until the CPU work actually ends.
        let work = Arc::new(work);
        let authenticate = |list: SignedInclusionListPq022| {
            let chain = self.clone();
            let work = work.clone();
            async move {
                chain
                    .clone()
                    .spawn_blocking_handle(
                        move || {
                            let _work = work;
                            authenticate_existing_arrival(&chain, list, seen)
                        },
                        "native_il_complete_authentication",
                    )
                    .await
                    .map_err(|e| NativeILPackageError::LocalUnavailable(format!("{e:?}")))?
                    .map_err(NativeILPackageError::Authentication)
            }
        };
        let _initial = authenticate(package.signed_inclusion_list.clone()).await?;
        let timestamp =
            self.native_il_target_timestamp(package.signed_inclusion_list.message.slot)?;
        let execution = self.execution_layer.as_ref().ok_or_else(|| {
            NativeILPackageError::LocalUnavailable("native IL execution layer absent".into())
        })?;
        let valid = execution
            .verify_inclusion_list_pq_v1(package.material.clone(), timestamp)
            .await
            .map_err(|e| NativeILPackageError::LocalUnavailable(format!("{e:?}")))?;
        if !valid {
            return Err(NativeILPackageError::InvalidDependencyProof);
        }
        // Revalidate mutable branch/committee/retention/seen eligibility after
        // external work. Atomic insertion independently rechecks wire budgets.
        let auth = authenticate(package.signed_inclusion_list).await?;
        crate::metrics::inc_counter(&crate::metrics::INCLUSION_LIST_PROCESSING_SUCCESSES);
        Ok(VerifiedNativeILPackage {
            auth,
            material: package.material,
            genesis_validators_root: self.genesis_validators_root,
            profile: self.spec.consensus_profile,
        })
    }
    /// A list issued during slotN constrains execution at slotN+1.
    pub fn native_il_target_timestamp(
        &self,
        slot: types::Slot,
    ) -> Result<u64, NativeILPackageError> {
        let target = slot
            .as_u64()
            .checked_add(1)
            .map(types::Slot::new)
            .ok_or_else(|| NativeILPackageError::Scope("native IL target slot overflow".into()))?;
        self.slot_clock
            .start_of(target)
            .map(|time| time.as_secs())
            .ok_or_else(|| {
                NativeILPackageError::LocalUnavailable("native IL target timestamp".into())
            })
    }
    pub fn import_native_package(
        &self,
        verified: VerifiedNativeILPackage,
    ) -> Result<InsertOutcome, NativeILPackageError> {
        if verified.genesis_validators_root != self.genesis_validators_root
            || verified.profile != self.spec.consensus_profile
            || !self.spec.consensus_profile.requires_native_il_materials()
        {
            return Err(NativeILPackageError::Scope(
                "verified native IL package belongs to another genesis/profile".into(),
            ));
        }
        let event = self
            .event_handler
            .as_ref()
            .is_some_and(|handler| handler.has_inclusion_list_subscribers())
            .then(|| verified.auth.signed_inclusion_list.clone());
        let outcome = self
            .inclusion_list_store
            .write()
            .process_native_package(verified);
        self.register_native_inclusion_list_import(event, outcome);
        Ok(outcome)
    }
}

#[cfg(test)]
#[path = "native_package_tests.rs"]
pub(crate) mod tests;
