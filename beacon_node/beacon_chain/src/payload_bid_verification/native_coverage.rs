//! Authentication for the private IL coverage sidecar. Call on a blocking
//! worker with a proposal state advanced from the *claimed parent's branch*.
//! This seal authenticates a claim only; selection still needs an independently
//! valid native bid, complete local IL packages and a fresh coverage comparison.
use std::sync::Arc;
use types::{
    BeaconState, ChainSpec, Domain, EthSpec, ForkName, Hash256, InclusionListCommittee,
    SignedExecutionPayloadBid, SignedNativeILCoverage8288, SignedRoot,
    consts::gloas::{BUILDER_INDEX_SELF_BUILD, PAYLOAD_BUILDER_VERSION},
};

#[derive(Debug)]
pub enum NativeCoverageError {
    ProfileRequired,
    Scope(&'static str),
    InvalidSignature,
    State(String),
    Bid(super::PayloadBidError),
}

/// Expected roots must be resolved independently from the claimed parent.
/// No field supplied by the sender may substitute for these local values.
pub struct NativeCoverageContext<'a, E: EthSpec> {
    pub proposal_state: &'a BeaconState<E>,
    pub parent_root: Hash256,
    pub dependent_root: Hash256,
    pub committee: &'a InclusionListCommittee<E>,
    pub spec: &'a ChainSpec,
}

#[derive(Clone, Debug)]
pub struct VerifiedNativeILCoverage {
    signed: Arc<SignedNativeILCoverage8288>,
    genesis_validators_root: Hash256,
    fork_version: [u8; 4],
}

impl VerifiedNativeILCoverage {
    /// Verify identity and branch bindings even when the bid arrives later.
    /// An unknown bid root remains an opaque signed assertion, never a bid.
    pub fn authenticate<E: EthSpec>(
        signed: Arc<SignedNativeILCoverage8288>,
        context: &NativeCoverageContext<'_, E>,
    ) -> Result<Self, NativeCoverageError> {
        let state = context.proposal_state;
        if !context
            .spec
            .consensus_profile
            .requires_native_il_materials()
            || state.fork_name_unchecked() != ForkName::Pq022
            || state.fork().current_version != context.spec.pq_fork_version
        {
            return Err(NativeCoverageError::ProfileRequired);
        }
        let message = &signed.message;
        message
            .validate_committee::<E>(context.committee)
            .map_err(NativeCoverageError::Scope)?;
        if message.slot != state.slot()
            || message.parent_block_root != context.parent_root
            || message.dependent_root != context.dependent_root
        {
            return Err(NativeCoverageError::Scope(
                "coverage slot or parent/dependent branch",
            ));
        }
        let proposer = state
            .get_beacon_proposer_index(state.slot(), context.spec)
            .map_err(|error| NativeCoverageError::State(format!("coverage proposer: {error:?}")))?;
        if message.proposer_index != proposer as u64 {
            return Err(NativeCoverageError::Scope("coverage proposer index"));
        }
        let key = if message.builder_index == BUILDER_INDEX_SELF_BUILD {
            state
                .get_validator(proposer)
                .map_err(|error| {
                    NativeCoverageError::State(format!("coverage proposer key: {error:?}"))
                })?
                .pubkey
        } else {
            let builder = state
                .get_builder(message.builder_index)
                .map_err(|_| NativeCoverageError::Scope("coverage builder index out of range"))?;
            if builder.version != PAYLOAD_BUILDER_VERSION
                || !state
                    .is_active_builder(message.builder_index, context.spec)
                    .map_err(|error| {
                        NativeCoverageError::State(format!("coverage builder activity: {error:?}"))
                    })?
            {
                return Err(NativeCoverageError::Scope(
                    "coverage builder is not an active payload builder",
                ));
            }
            builder.pubkey
        };
        let genesis_validators_root = state.genesis_validators_root();
        let fork_version = state.fork().current_version;
        if !state_processing::pq::verify_signature_v022(
            &key,
            message.private_signing_root(fork_version, genesis_validators_root),
            &signed.signature,
        ) {
            return Err(NativeCoverageError::InvalidSignature);
        }
        Ok(Self {
            signed,
            genesis_validators_root,
            fork_version,
        })
    }

    pub fn signed(&self) -> &Arc<SignedNativeILCoverage8288> {
        &self.signed
    }

    /// Recheck against the live production state. This never substitutes for
    /// complete payload validation or the actual IL satisfaction predicate.
    pub fn verify_bound_bid<E: EthSpec>(
        &self,
        signed_bid: &SignedExecutionPayloadBid<E>,
        context: &NativeCoverageContext<'_, E>,
    ) -> Result<(), NativeCoverageError> {
        let state = context.proposal_state;
        if state.genesis_validators_root() != self.genesis_validators_root
            || state.fork().current_version != self.fork_version
        {
            return Err(NativeCoverageError::Scope("coverage chain or fork changed"));
        }
        // Re-resolve branch/proposer/role authority, including builder exits.
        Self::authenticate(self.signed.clone(), context)?;
        let SignedExecutionPayloadBid::Pq022(bid) = signed_bid else {
            return Err(NativeCoverageError::ProfileRequired);
        };
        if !self.signed.message.matches_bid(&bid.message) {
            return Err(NativeCoverageError::Scope(
                "coverage differs from the complete unsigned bid",
            ));
        }
        super::gossip_verified_bid::verify_bid_block_hash_not_parent(signed_bid.message())
            .map_err(NativeCoverageError::Bid)?;
        if bid.message.builder_index == BUILDER_INDEX_SELF_BUILD {
            if bid.message.value != 0 || bid.signature != types::XmssSignatureV022::empty() {
                return Err(NativeCoverageError::Scope(
                    "self-built bid value or signature",
                ));
            }
        } else {
            super::gossip_verified_bid::verify_bid_state_conditions(
                signed_bid.message(),
                state,
                context.spec,
            )
            .map_err(NativeCoverageError::Bid)?;
            let builder = state
                .get_builder(bid.message.builder_index)
                .map_err(|error| {
                    NativeCoverageError::State(format!("bound bid builder: {error:?}"))
                })?;
            let domain = context.spec.get_domain(
                state.current_epoch(),
                Domain::BeaconBuilder,
                &state.fork(),
                state.genesis_validators_root(),
            );
            if !state_processing::pq::verify_signature_v022(
                &builder.pubkey,
                signed_bid.message().signing_root(domain),
                &bid.signature,
            ) {
                return Err(NativeCoverageError::InvalidSignature);
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests;

pub const MAX_NATIVE_COVERAGE_SIDECARS: usize = 256;
pub const MAX_NATIVE_BUILDER_INPUTS_IN_FLIGHT: usize = 4;
#[derive(Debug, PartialEq)]
pub enum NativeCoverageCacheError {
    WrongChain,
    OutsideWindow,
    ConflictingClaim,
    Capacity,
}

type CoverageKey = (types::Slot, Hash256, Hash256);

struct CoverageEntry {
    coverage: VerifiedNativeILCoverage,
    cold_in_flight: bool,
    cold_last_attempt: Option<std::time::Instant>,
}

struct CoverageCacheInner {
    // Slot/parent/full unsigned bid root. No unauthenticated message enters.
    entries: std::collections::HashMap<CoverageKey, CoverageEntry>,
    floor: types::Slot,
}

/// Bounded authenticated assertions. Never evict an earlier candidate merely
/// because another builder claims an unknown, more valuable bid. The canonical
/// bid gossip cache and its highest-value/count rules remain independent.
pub struct NativeCoverageCache {
    genesis_validators_root: Hash256,
    fork_version: [u8; 4],
    inner: Arc<parking_lot::RwLock<CoverageCacheInner>>,
    builder_inputs: Arc<tokio::sync::Semaphore>,
}
impl NativeCoverageCache {
    pub fn new(genesis_validators_root: Hash256, fork_version: [u8; 4]) -> Self {
        Self {
            genesis_validators_root,
            fork_version,
            builder_inputs: Arc::new(tokio::sync::Semaphore::new(
                MAX_NATIVE_BUILDER_INPUTS_IN_FLIGHT,
            )),
            inner: Arc::new(parking_lot::RwLock::new(CoverageCacheInner {
                entries: Default::default(),
                floor: types::Slot::new(0),
            })),
        }
    }
    /// Separate response-memory admission: slow builder HTTP readers must not
    /// occupy the critical complete-IL/coverage ingress reservations.
    pub(crate) fn reserve_builder_inputs(
        &self,
    ) -> Result<tokio::sync::OwnedSemaphorePermit, tokio::sync::TryAcquireError> {
        self.builder_inputs.clone().try_acquire_owned()
    }

    pub fn observe(
        &self,
        coverage: VerifiedNativeILCoverage,
        current: types::Slot,
    ) -> Result<bool, NativeCoverageCacheError> {
        if coverage.genesis_validators_root != self.genesis_validators_root
            || coverage.fork_version != self.fork_version
        {
            return Err(NativeCoverageCacheError::WrongChain);
        }
        let message = &coverage.signed.message;
        let mut inner = self.inner.write();
        let floor = inner.floor.max(current.saturating_sub(1u64));
        inner.entries.retain(|(slot, _, _), _| *slot >= floor);
        inner.floor = floor;
        if message.slot < floor || message.slot > current.saturating_add(1u64) {
            return Err(NativeCoverageCacheError::OutsideWindow);
        }
        let key = (message.slot, message.parent_block_root, message.bid_root);
        if let Some(previous) = inner.entries.get(&key) {
            // A second leaf for identical content is harmless; a different
            // assertion for the same complete bid cannot overwrite the first.
            return if previous.coverage.signed.message == *message {
                Ok(false)
            } else {
                Err(NativeCoverageCacheError::ConflictingClaim)
            };
        }
        if inner.entries.len() >= MAX_NATIVE_COVERAGE_SIDECARS {
            return Err(NativeCoverageCacheError::Capacity);
        }
        inner.entries.insert(
            key,
            CoverageEntry {
                coverage,
                cold_in_flight: false,
                cold_last_attempt: None,
            },
        );
        Ok(true)
    }
    pub fn get(
        &self,
        slot: types::Slot,
        parent_root: Hash256,
        bid_root: Hash256,
    ) -> Option<VerifiedNativeILCoverage> {
        self.inner
            .read()
            .entries
            .get(&(slot, parent_root, bid_root))
            .map(|entry| entry.coverage.clone())
    }
    /// A duplicate authenticated relay may be the first usable peer after HTTP
    /// ingress. Deduplicate recovery independently of first-observation status.
    /// One lease per retained claim and a one-second retry cooldown bound work.
    pub fn begin_cold_fetch(
        &self,
        slot: types::Slot,
        parent_root: Hash256,
        bid_root: Hash256,
        now: std::time::Instant,
    ) -> Option<NativeCoverageColdFetch> {
        let key = (slot, parent_root, bid_root);
        let mut inner = self.inner.write();
        let entry = inner.entries.get_mut(&key)?;
        if entry.cold_in_flight
            || entry.cold_last_attempt.is_some_and(|last| {
                now.saturating_duration_since(last) < std::time::Duration::from_secs(1)
            })
        {
            return None;
        }
        entry.cold_in_flight = true;
        entry.cold_last_attempt = Some(now);
        Some(NativeCoverageColdFetch {
            inner: self.inner.clone(),
            key,
            signed: entry.coverage.signed.clone(),
        })
    }

    pub fn prune(&self, floor: types::Slot) {
        let mut inner = self.inner.write();
        let floor = inner.floor.max(floor);
        inner.entries.retain(|(slot, _, _), _| *slot >= floor);
        inner.floor = floor;
    }
}

/// A resource lease, not material or execution authority. Cancellation and
/// shutdown release it. Pruning is monotonic, so a removed key cannot reappear
/// and an old lease cannot clear a replacement claim's in-flight state.
pub struct NativeCoverageColdFetch {
    inner: Arc<parking_lot::RwLock<CoverageCacheInner>>,
    key: CoverageKey,
    signed: Arc<SignedNativeILCoverage8288>,
}
impl NativeCoverageColdFetch {
    pub fn signed(&self) -> &Arc<SignedNativeILCoverage8288> {
        &self.signed
    }
}
impl Drop for NativeCoverageColdFetch {
    fn drop(&mut self) {
        if let Some(entry) = self.inner.write().entries.get_mut(&self.key) {
            entry.cold_in_flight = false;
        }
    }
}

pub mod ingress;

pub(crate) mod selection;
