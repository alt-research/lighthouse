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
    from_rpc: bool,
) -> Result<(), NativeILPackageError> {
    if !from_rpc {
        return verify_propagation_slot_range(&chain.slot_clock, slot, &chain.spec)
            .map_err(Into::into);
    }
    let current = chain
        .slot_clock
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
    pub async fn verify_native_package_for_gossip(
        self: &Arc<Self>,
        package: NativeInclusionPackage8288,
        seen: Duration,
    ) -> Result<VerifiedNativeILPackage, NativeILPackageError> {
        self.verify_native_package(package, seen, false).await
    }
    pub async fn verify_native_package_from_rpc(
        self: &Arc<Self>,
        package: NativeInclusionPackage8288,
        seen: Duration,
    ) -> Result<VerifiedNativeILPackage, NativeILPackageError> {
        self.verify_native_package(package, seen, true).await
    }
    async fn verify_native_package(
        self: &Arc<Self>,
        package: NativeInclusionPackage8288,
        seen: Duration,
        from_rpc: bool,
    ) -> Result<VerifiedNativeILPackage, NativeILPackageError> {
        if !self.spec.consensus_profile.requires_native_il_materials() {
            return Err(NativeILPackageError::ProfileRequired);
        }
        package
            .validate_scope()
            .map_err(NativeILPackageError::Scope)?;
        // Check live gossip eligibility before bounded queueing. Post-await
        // checks use retained-window rules so local verification latency cannot
        // erase the original authenticated packet's arrival time.
        verify_arrival(self, package.signed_inclusion_list.message.slot, from_rpc)?;
        let (admissions, work) = { self.inclusion_list_store.read().native_validation_limits() };
        let _admission = admissions.try_acquire_owned().map_err(|_| {
            NativeILPackageError::LocalUnavailable("native IL pending capacity".into())
        })?;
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
        let timestamp = self
            .slot_clock
            .start_of(package.signed_inclusion_list.message.slot)
            .ok_or_else(|| {
                NativeILPackageError::LocalUnavailable("native IL slot timestamp".into())
            })?
            .as_secs();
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
        Ok(VerifiedNativeILPackage {
            auth,
            material: package.material,
            genesis_validators_root: self.genesis_validators_root,
            profile: self.spec.consensus_profile,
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
        Ok(self
            .inclusion_list_store
            .write()
            .process_native_package(verified))
    }
}

#[cfg(test)]
#[path = "native_package_tests.rs"]
mod tests;
