//! Provides the `InclusionListStore`, an in-memory store of the `SignedInclusionList`s received
//! for recent slots ([New in Heze:EIP7805]).
//!
//! It backs the gossip first-or-second and equivocation checks, the fork-choice enforcement reads
//! (timely inclusion lists only), and the block-production reads (all inclusion lists). Entries are
//! keyed by `(slot, dependent_root)`, which pins an inclusion list to the committee it was produced
//! against.

use crate::inclusion_list_verification::gossip_verified_inclusion_list::GossipVerifiedInclusionList;
use ssz_types::{BitVector, ProgressiveVariableList};
use std::collections::{HashMap, HashSet};
use std::marker::PhantomData;
use std::sync::Arc;
use tokio::sync::Semaphore;
use tree_hash::TreeHash;
use types::{
    ChainSpec, EthSpec, Hash256, InclusionListCommittee, ProgressiveTransactions,
    SignedInclusionList, SignedInclusionListPq022, Slot,
};

/// Authentication is retained exactly; shared unsigned views never replace
/// native signatures with BLS placeholders. Network decoders select by fork.
#[derive(Debug, Clone)]
enum AuthenticatedInclusionList {
    Bls(Box<SignedInclusionList>),
    Pq022(Box<SignedInclusionListPq022>),
}
impl AuthenticatedInclusionList {
    fn message(&self) -> &types::InclusionList {
        match self {
            Self::Bls(list) => &list.message,
            Self::Pq022(list) => &list.message,
        }
    }
}

/// The shuffling `dependent_root` an inclusion list was produced against.
pub type DependentRoot = Hash256;

/// A signed list as observed by this node, including equivocation and arrival time.
#[derive(serde::Serialize, serde::Deserialize)]
pub struct ObservedInclusionList {
    pub signed_inclusion_list: SignedInclusionList,
    pub timely: bool,
    pub equivocated: bool,
}

#[derive(serde::Serialize, serde::Deserialize)]
pub struct ObservedInclusionListPq022 {
    pub signed_inclusion_list: SignedInclusionListPq022,
    pub timely: bool,
    pub equivocated: bool,
}

pub struct ProposerInclusionLists<E: EthSpec> {
    pub transactions: ProgressiveTransactions,
    pub bits: BitVector<E::InclusionListCommitteeSize>,
    pub materials: Option<Vec<types::NativeInclusionMaterial8288>>,
}

#[derive(Debug, Clone)]
pub struct NativeILMaterialSnapshot {
    pub transactions: Vec<ProgressiveVariableList<u8>>,
    pub materials: Vec<types::NativeInclusionMaterial8288>,
}

/// One immutable proposer view: unsigned roots and exact original materials
/// are read under the same store lock. All observed lists are included; the
/// timely-only fork-choice policy is independent of private builder selection.
#[derive(Debug, Clone)]
pub struct NativeILBuilderView {
    pub inclusion_list_slot: Slot,
    pub dependent_root: Hash256,
    pub committee_bits: BitVector<typenum::U16>,
    pub inclusion_list_roots: ssz_types::FixedVector<Hash256, typenum::U16>,
    pub material: NativeILMaterialSnapshot,
}
impl NativeILBuilderView {
    /// Structural comparison only. The caller must authenticate the coverage
    /// and bind its bid, proposer and actual parent independently.
    pub fn matches_claim(&self, claim: &types::NativeILCoverage8288) -> bool {
        claim.validate_shape().is_ok()
            && claim.inclusion_list_slot == self.inclusion_list_slot
            && claim.dependent_root == self.dependent_root
            && claim.committee_bits == self.committee_bits
            && claim.inclusion_list_roots == self.inclusion_list_roots
    }
}

/// The result of inserting a `SignedInclusionList`. Drives the gossip accept/ignore verdict.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InsertOutcome {
    /// Stored for the first time.
    New,
    /// An exact duplicate of an already-stored inclusion list.
    Seen,
    /// A second native signature over the same message. It consumes the valid
    /// wire-message budget and is propagated, without marking equivocation.
    SecondSignature,
    /// A second, differing inclusion list from this validator. The validator is now flagged as an
    /// equivocator and this message is not stored, but it is still forwarded per the spec.
    Equivocating,
    /// A further inclusion list from an already-flagged equivocator.
    SubsequentEquivocation,
    /// The inclusion list's slot is older than the retained window.
    Old,
    /// This private profile cannot import an authenticated signature alone.
    MaterialRequired,
    /// Local bounded storage is full; do not penalize a valid remote package.
    Capacity,
}

#[derive(Debug, PartialEq)]
pub enum Error {
    /// A bit index was out of range for the committee bitvector.
    Bitfield(ssz::BitfieldError),
    NativeMaterialUnavailable {
        slot: Slot,
        dependent_root: Hash256,
        validator_index: u64,
    },
    NativeMaterialProfileRequired,
    NativeCoverageScope(&'static str),
}

impl From<ssz::BitfieldError> for Error {
    fn from(e: ssz::BitfieldError) -> Self {
        Error::Bitfield(e)
    }
}

#[derive(Default)]
struct SlotEntry {
    /// Keyed by validator index, so a validator holds at most one inclusion list per dependent
    /// root. The `bool` records whether it arrived timely.
    by_dependent_root: HashMap<DependentRoot, HashMap<u64, (AuthenticatedInclusionList, bool)>>,
    /// Validator indices flagged as equivocators.
    equivocators: HashMap<DependentRoot, HashSet<u64>>,
    /// Native signatures can differ only by carried leaf while signing identical
    /// messages. Count at most two distinct authenticated wire roots separately
    /// from equivocation, so this cannot bypass the gossip signature budget.
    native_message_roots: HashMap<DependentRoot, HashMap<u64, HashSet<Hash256>>>,
    native_materials: HashMap<DependentRoot, HashMap<u64, types::NativeInclusionMaterial8288>>,
}

pub struct InclusionListStore<E: EthSpec> {
    slots: HashMap<Slot, SlotEntry>,
    lowest_permissible_slot: Slot,
    /// One more than `MIN_SLOTS_FOR_INCLUSION_LISTS_REQUESTS` requires. A slot `S` payload
    /// envelope reads the slot `S-1` lists, and might not be processed until the clock is at `S+1`.
    slots_retained: u64,
    native_materials_required: bool,
    native_admissions: Arc<Semaphore>,
    native_work: Arc<Semaphore>,
    _phantom: PhantomData<E>,
}

impl<E: EthSpec> InclusionListStore<E> {
    pub fn new(spec: &ChainSpec) -> Self {
        // `heze_fork_epoch` holds the far future sentinel when Heze is unscheduled.
        let first_il_epoch = if spec.consensus_profile.is_pq022() {
            spec.pq_fork_epoch.filter(|_| spec.is_pq_scheduled())
        } else {
            spec.heze_fork_epoch.filter(|_| spec.is_heze_scheduled())
        };
        let first_heze_slot = first_il_epoch
            .map(|epoch| epoch.start_slot(E::slots_per_epoch()))
            .unwrap_or_else(|| Slot::new(0));
        Self {
            slots: HashMap::new(),
            lowest_permissible_slot: first_heze_slot,
            slots_retained: spec
                .min_slots_for_inclusion_lists_requests
                .saturating_add(1),
            native_materials_required: spec.consensus_profile.requires_native_il_materials(),
            native_admissions: Arc::new(Semaphore::new(16)),
            native_work: Arc::new(Semaphore::new(4)),
            _phantom: PhantomData,
        }
    }

    /// Insert a `GossipVerifiedInclusionList`, detecting equivocation.
    pub fn process_inclusion_list(
        &mut self,
        verified_inclusion_list: GossipVerifiedInclusionList,
    ) -> InsertOutcome {
        self.process_authenticated(
            AuthenticatedInclusionList::Bls(Box::new(
                verified_inclusion_list.signed_inclusion_list,
            )),
            verified_inclusion_list.is_timely,
        )
    }

    pub fn process_native_inclusion_list(
        &mut self,
        verified: GossipVerifiedInclusionList<SignedInclusionListPq022>,
    ) -> InsertOutcome {
        if self.native_materials_required {
            return InsertOutcome::MaterialRequired;
        }
        self.process_authenticated(
            AuthenticatedInclusionList::Pq022(Box::new(verified.signed_inclusion_list)),
            verified.is_timely,
        )
    }

    pub(crate) fn native_validation_limits(&self) -> (Arc<Semaphore>, Arc<Semaphore>) {
        (self.native_admissions.clone(), self.native_work.clone())
    }

    // A package token can only be constructed by the signature + EL verifier
    // module. Budget checks precede every seen/equivocation mutation.
    pub(crate) fn process_native_package(
        &mut self,
        verified: crate::inclusion_list_verification::native_package::VerifiedNativeILPackage,
    ) -> InsertOutcome {
        let (auth, material) = verified.into_parts();
        let message = &auth.signed_inclusion_list.message;
        let (slot, root, index) = (
            message.slot,
            message.dependent_root,
            message.validator_index,
        );
        if slot < self.lowest_permissible_slot {
            return InsertOutcome::Old;
        }
        let exists = self
            .slots
            .get(&slot)
            .and_then(|entry| entry.native_materials.get(&root))
            .is_some_and(|by_validator| by_validator.contains_key(&index));
        if !exists {
            let mut count = 0usize;
            let mut bytes = 0usize;
            for entry in self.slots.values() {
                for material in entry
                    .native_materials
                    .values()
                    .flat_map(|values| values.values())
                {
                    count = count.saturating_add(1);
                    bytes = bytes.saturating_add(material.as_rlp_bytes().len());
                }
            }
            if count >= 256
                || bytes.saturating_add(material.as_rlp_bytes().len()) > 64 * 1024 * 1024
            {
                return InsertOutcome::Capacity;
            }
        }
        let outcome = self.process_authenticated(
            AuthenticatedInclusionList::Pq022(Box::new(auth.signed_inclusion_list)),
            auth.is_timely,
        );
        if outcome == InsertOutcome::New {
            self.slots
                .entry(slot)
                .or_default()
                .native_materials
                .entry(root)
                .or_default()
                .insert(index, material);
        }
        outcome
    }

    /// All original verified materials and their union come from one retained
    /// view. A missing package is an availability error, never an empty view.
    pub fn native_material_snapshot(
        &self,
        slot: Slot,
        root: Hash256,
        only_timely: bool,
    ) -> Result<NativeILMaterialSnapshot, Error> {
        if !self.native_materials_required {
            return Err(Error::NativeMaterialProfileRequired);
        }
        let mut snapshot = NativeILMaterialSnapshot {
            transactions: Vec::new(),
            materials: Vec::new(),
        };
        let Some(entry) = self.slots.get(&slot) else {
            return Ok(snapshot);
        };
        let Some(lists) = entry.by_dependent_root.get(&root) else {
            return Ok(snapshot);
        };
        let mut ordered = lists.iter().collect::<Vec<_>>();
        ordered.sort_by_key(|(index, _)| **index);
        let mut seen = HashSet::new();
        for (index, (list, timely)) in ordered {
            if only_timely && !*timely
                || entry
                    .equivocators
                    .get(&root)
                    .is_some_and(|set| set.contains(index))
            {
                continue;
            }
            let material = entry
                .native_materials
                .get(&root)
                .and_then(|values| values.get(index))
                .ok_or(Error::NativeMaterialUnavailable {
                    slot,
                    dependent_root: root,
                    validator_index: *index,
                })?;
            snapshot.materials.push(material.clone());
            for wire in list.message().transactions.iter() {
                if seen.insert(wire.to_vec()) {
                    snapshot.transactions.push(wire.clone());
                }
            }
        }
        Ok(snapshot)
    }

    /// Exact builder-side coverage view, with no unsigned/empty fallback when
    /// an authenticated original is unavailable. Duplicate committee positions
    /// share one unsigned root and one retained original material.
    pub fn native_builder_view(
        &self,
        slot: Slot,
        dependent_root: Hash256,
        committee: &InclusionListCommittee<E>,
    ) -> Result<NativeILBuilderView, Error> {
        if slot < self.lowest_permissible_slot {
            return Err(Error::NativeCoverageScope(
                "native IL builder view was pruned",
            ));
        }
        if committee.len() != 16 {
            return Err(Error::NativeCoverageScope(
                "native IL builder committee width",
            ));
        }
        let material = self.native_material_snapshot(slot, dependent_root, false)?;
        let lists = self.get_native_signed_inclusion_lists(slot, dependent_root, committee);
        // Do not silently project away a retained statement outside this view.
        let covered_materials = lists.len();
        if covered_materials != material.materials.len() {
            return Err(Error::NativeCoverageScope(
                "native IL builder view has unrepresented originals",
            ));
        }
        let mut view = NativeILBuilderView {
            inclusion_list_slot: slot,
            dependent_root,
            committee_bits: Default::default(),
            inclusion_list_roots: Default::default(),
            material,
        };
        for (position, validator) in committee.iter().enumerate() {
            if let Some(list) = lists
                .iter()
                .find(|list| list.message.validator_index == *validator)
            {
                view.committee_bits.set(position, true)?;
                *view.inclusion_list_roots.get_mut(position).ok_or(
                    Error::NativeCoverageScope("native IL builder root position"),
                )? = list.message.tree_hash_root();
            }
        }
        Ok(view)
    }

    fn process_authenticated(
        &mut self,
        signed_inclusion_list: AuthenticatedInclusionList,
        is_timely: bool,
    ) -> InsertOutcome {
        let inclusion_list = signed_inclusion_list.message();
        let slot = inclusion_list.slot;
        let dependent_root = inclusion_list.dependent_root;
        let validator_index = inclusion_list.validator_index;

        if slot < self.lowest_permissible_slot {
            return InsertOutcome::Old;
        }

        let entry = self.slots.entry(slot).or_default();
        let mut second_signature = false;
        if let AuthenticatedInclusionList::Pq022(list) = &signed_inclusion_list {
            let roots = entry
                .native_message_roots
                .entry(dependent_root)
                .or_default()
                .entry(validator_index)
                .or_default();
            let root = list.tree_hash_root();
            if !roots.contains(&root) {
                // Concurrent verifiers may race the cheap precheck. Do not import
                // a third valid wire message or mutate equivocation on its behalf.
                if roots.len() >= 2 {
                    return InsertOutcome::Seen;
                }
                roots.insert(root);
                second_signature = roots.len() == 2;
            }
        }
        let stored_differs = entry
            .by_dependent_root
            .get(&dependent_root)
            .and_then(|by_validator| by_validator.get(&validator_index))
            .map(|(stored, _)| stored.message() != inclusion_list);

        match stored_differs {
            // An exact duplicate is not a second valid message.
            Some(false) if second_signature => InsertOutcome::SecondSignature,
            Some(false) => InsertOutcome::Seen,
            Some(true) => {
                let newly_flagged = entry
                    .equivocators
                    .entry(dependent_root)
                    .or_default()
                    .insert(validator_index);
                if newly_flagged {
                    InsertOutcome::Equivocating
                } else {
                    InsertOutcome::SubsequentEquivocation
                }
            }
            None => {
                entry
                    .by_dependent_root
                    .entry(dependent_root)
                    .or_default()
                    .insert(validator_index, (signed_inclusion_list, is_timely));
                InsertOutcome::New
            }
        }
    }

    /// Answers the gossip "first or second valid message from this validator" check.
    ///
    /// A validator's second valid message is always the one that flags it as an equivocator.
    pub fn seen_twice(
        &self,
        slot: Slot,
        dependent_root: DependentRoot,
        validator_index: u64,
    ) -> bool {
        self.slots
            .get(&slot)
            .and_then(|entry| entry.equivocators.get(&dependent_root))
            .is_some_and(|equivocators| equivocators.contains(&validator_index))
    }

    pub fn seen_two_valid_messages(
        &self,
        slot: Slot,
        dependent_root: DependentRoot,
        validator_index: u64,
    ) -> bool {
        self.seen_twice(slot, dependent_root, validator_index)
            || self
                .slots
                .get(&slot)
                .and_then(|entry| entry.native_message_roots.get(&dependent_root))
                .and_then(|validators| validators.get(&validator_index))
                .is_some_and(|roots| roots.len() >= 2)
    }

    /// Validator indices that submitted a valid, non-equivocating inclusion list for
    /// `(slot, dependent_root)`, timely-filtered when `only_timely` is set.
    fn submitted_validators(
        &self,
        slot: Slot,
        dependent_root: DependentRoot,
        only_timely: bool,
    ) -> HashSet<u64> {
        let Some(entry) = self.slots.get(&slot) else {
            return HashSet::new();
        };
        let Some(stored) = entry.by_dependent_root.get(&dependent_root) else {
            return HashSet::new();
        };
        let equivocators = entry.equivocators.get(&dependent_root);

        stored
            .iter()
            .filter(|(_, (_, is_timely))| !only_timely || *is_timely)
            .map(|(validator, _)| *validator)
            .filter(|validator| !equivocators.is_some_and(|set| set.contains(validator)))
            .collect()
    }

    /// The union of transactions from all valid, non-equivocating inclusion lists for
    /// `(slot, dependent_root)`, deduplicated. Timely-filtered when `only_timely` is set.
    pub fn get_inclusion_list_transactions(
        &self,
        slot: Slot,
        dependent_root: DependentRoot,
        only_timely: bool,
    ) -> Vec<ProgressiveVariableList<u8>> {
        let Some(entry) = self.slots.get(&slot) else {
            return Vec::new();
        };
        let Some(stored) = entry.by_dependent_root.get(&dependent_root) else {
            return Vec::new();
        };
        let equivocators = entry.equivocators.get(&dependent_root);

        let mut seen = HashSet::new();
        let mut transactions = Vec::new();
        for (validator, (il, is_timely)) in stored.iter() {
            if only_timely && !is_timely {
                continue;
            }
            if equivocators.is_some_and(|set| set.contains(validator)) {
                continue;
            }
            for tx in il.message().transactions.iter() {
                if seen.insert(tx.tree_hash_root()) {
                    transactions.push(tx.clone());
                }
            }
        }
        transactions
    }

    /// The committee bits for `(slot, dependent_root)`: bit `i` is set iff `il_committee[i]`
    /// submitted a valid, non-equivocating inclusion list. Timely-filtered when `only_timely` is
    /// set.
    ///
    /// `il_committee` is the ordered inclusion list committee.
    pub fn get_inclusion_list_bits(
        &self,
        slot: Slot,
        dependent_root: DependentRoot,
        il_committee: &InclusionListCommittee<E>,
        only_timely: bool,
    ) -> Result<BitVector<E::InclusionListCommitteeSize>, Error> {
        let submitted = self.submitted_validators(slot, dependent_root, only_timely);

        let mut bits = BitVector::new();
        for (i, validator) in il_committee.iter().enumerate() {
            if submitted.contains(validator) {
                bits.set(i, true)?;
            }
        }
        Ok(bits)
    }

    /// Whether `bits` is inclusive of the node's own view, i.e. every member we saw an inclusion
    /// list from is also set in `bits`. Used to validate an incoming bid's `inclusion_list_bits`.
    pub fn is_inclusion_list_bits_inclusive(
        &self,
        slot: Slot,
        dependent_root: DependentRoot,
        il_committee: &InclusionListCommittee<E>,
        bits: &BitVector<E::InclusionListCommitteeSize>,
        only_timely: bool,
    ) -> Result<bool, Error> {
        let local =
            self.get_inclusion_list_bits(slot, dependent_root, il_committee, only_timely)?;
        for i in 0..local.len() {
            if local.get(i)? && !bits.get(i)? {
                return Ok(false);
            }
        }
        Ok(true)
    }

    /// The stored signed inclusion lists for the given `validators`, used to serve
    /// `InclusionListsByIndices`. Equivocators and missing entries are skipped.
    pub fn get_signed_inclusion_lists(
        &self,
        slot: Slot,
        dependent_root: DependentRoot,
        validators: &[u64],
    ) -> Vec<SignedInclusionList> {
        self.get_authenticated_inclusion_lists(slot, dependent_root, validators)
            .into_iter()
            .filter_map(|list| match list {
                AuthenticatedInclusionList::Bls(list) => Some(*list),
                _ => None,
            })
            .collect()
    }
    pub fn get_native_signed_inclusion_lists(
        &self,
        slot: Slot,
        dependent_root: DependentRoot,
        validators: &[u64],
    ) -> Vec<SignedInclusionListPq022> {
        self.get_authenticated_inclusion_lists(slot, dependent_root, validators)
            .into_iter()
            .filter_map(|list| match list {
                AuthenticatedInclusionList::Pq022(list) => Some(*list),
                _ => None,
            })
            .collect()
    }

    /// Identify missing original packages without copying their large proof
    /// buffers. Caller runs this under the bounded blocking recovery worker.
    /// A signed statement alone, or an equivocated entry, is not complete.
    pub fn missing_native_package_roots(
        &self,
        slot: Slot,
        dependent_root: DependentRoot,
        roots: &[Hash256],
    ) -> Vec<Hash256> {
        let Some(entry) = self.slots.get(&slot) else {
            return roots.to_vec();
        };
        let mut present = HashSet::new();
        if let Some(stored) = entry.by_dependent_root.get(&dependent_root) {
            for (index, (authenticated, _)) in stored {
                if let AuthenticatedInclusionList::Pq022(list) = authenticated
                    && !entry
                        .equivocators
                        .get(&dependent_root)
                        .is_some_and(|set| set.contains(index))
                    && entry
                        .native_materials
                        .get(&dependent_root)
                        .is_some_and(|materials| materials.contains_key(index))
                {
                    present.insert(list.message.tree_hash_root());
                }
            }
        }
        roots
            .iter()
            .filter(|root| !present.contains(*root))
            .copied()
            .collect()
    }

    /// Export only retained, authenticated complete packages. Missing material
    /// for a known statement is local unavailability, never an empty success.
    pub fn native_packages_by_root(
        &self,
        slot: Slot,
        dependent_root: DependentRoot,
        roots: &[Hash256],
    ) -> Result<Vec<types::NativeInclusionPackage8288>, Error> {
        use tree_hash::TreeHash;
        let mut packages = Vec::new();
        let Some(entry) = self.slots.get(&slot) else {
            return Ok(packages);
        };
        let Some(stored) = entry.by_dependent_root.get(&dependent_root) else {
            return Ok(packages);
        };
        for (index, (authenticated, _)) in stored {
            let AuthenticatedInclusionList::Pq022(list) = authenticated else {
                continue;
            };
            if entry
                .equivocators
                .get(&dependent_root)
                .is_some_and(|set| set.contains(index))
                || !roots.contains(&list.message.tree_hash_root())
            {
                continue;
            }
            let material = entry
                .native_materials
                .get(&dependent_root)
                .and_then(|materials| materials.get(index))
                .ok_or(Error::NativeMaterialUnavailable {
                    slot,
                    dependent_root,
                    validator_index: *index,
                })?;
            packages.push(types::NativeInclusionPackage8288 {
                signed_inclusion_list: list.as_ref().clone(),
                material: material.clone(),
            });
        }
        // Request order is stable; do not depend on HashMap iteration order.
        packages.sort_by_key(|package| {
            roots
                .iter()
                .position(|root| *root == package.signed_inclusion_list.message.tree_hash_root())
        });
        Ok(packages)
    }

    fn get_authenticated_inclusion_lists(
        &self,
        slot: Slot,
        dependent_root: DependentRoot,
        validators: &[u64],
    ) -> Vec<AuthenticatedInclusionList> {
        let Some(entry) = self.slots.get(&slot) else {
            return Vec::new();
        };
        let Some(stored) = entry.by_dependent_root.get(&dependent_root) else {
            return Vec::new();
        };
        let equivocators = entry.equivocators.get(&dependent_root);
        let requested: HashSet<u64> = validators.iter().copied().collect();

        stored
            .iter()
            .filter(|(validator, _)| requested.contains(validator))
            .filter(|(validator, _)| !equivocators.is_some_and(|set| set.contains(validator)))
            .map(|(_, (il, _))| il.clone())
            .collect()
    }

    /// Read retained observations in committee order, including the first list from equivocators.
    /// A missing retained entry is distinct from a slot the node has already pruned.
    pub fn observed_inclusion_lists(
        &self,
        slot: Slot,
        dependent_root: DependentRoot,
        committee: &InclusionListCommittee<E>,
    ) -> Option<Vec<ObservedInclusionList>> {
        if slot < self.lowest_permissible_slot {
            return None;
        }
        let Some(stored) = self
            .slots
            .get(&slot)
            .and_then(|entry| entry.by_dependent_root.get(&dependent_root))
        else {
            return Some(Vec::new());
        };
        let mut seen = HashSet::new();
        Some(
            committee
                .iter()
                .filter(|validator| seen.insert(**validator))
                .filter_map(|validator| {
                    let (list, timely) = stored.get(validator)?;
                    let AuthenticatedInclusionList::Bls(list) = list else {
                        return None;
                    };
                    Some(ObservedInclusionList {
                        signed_inclusion_list: list.as_ref().clone(),
                        timely: *timely,
                        equivocated: self.seen_twice(slot, dependent_root, *validator),
                    })
                })
                .collect(),
        )
    }

    pub fn observed_native_inclusion_lists(
        &self,
        slot: Slot,
        dependent_root: DependentRoot,
        committee: &InclusionListCommittee<E>,
    ) -> Option<Vec<ObservedInclusionListPq022>> {
        if slot < self.lowest_permissible_slot {
            return None;
        }
        let Some(stored) = self
            .slots
            .get(&slot)
            .and_then(|entry| entry.by_dependent_root.get(&dependent_root))
        else {
            return Some(Vec::new());
        };
        let mut seen = HashSet::new();
        Some(
            committee
                .iter()
                .filter(|index| seen.insert(**index))
                .filter_map(|index| {
                    let (AuthenticatedInclusionList::Pq022(list), timely) = stored.get(index)?
                    else {
                        return None;
                    };
                    Some(ObservedInclusionListPq022 {
                        signed_inclusion_list: list.as_ref().clone(),
                        timely: *timely,
                        equivocated: self.seen_twice(slot, dependent_root, *index),
                    })
                })
                .collect(),
        )
    }

    /// Drop every slot below `current_slot - slots_retained`. Hooked into the per-slot timer.
    pub fn prune(&mut self, current_slot: Slot) {
        self.lowest_permissible_slot = std::cmp::max(
            current_slot.saturating_sub(self.slots_retained),
            self.lowest_permissible_slot,
        );
        self.slots
            .retain(|slot, _| *slot >= self.lowest_permissible_slot);
    }
}

#[cfg(test)]
mod tests {
    use super::{DependentRoot, InclusionListStore, InsertOutcome};
    use crate::inclusion_list_verification::gossip_verified_inclusion_list::GossipVerifiedInclusionList;
    use bls::Signature;
    use ssz_types::{BitVector, FixedVector, ProgressiveVariableList};
    use types::{
        Epoch, EthSpec, Hash256, InclusionList, InclusionListCommittee, SignedInclusionList, Slot,
        Spec,
    };

    type E = Spec;

    fn new_store() -> InclusionListStore<E> {
        InclusionListStore::new(&E::default_spec())
    }

    fn root(byte: u8) -> Hash256 {
        Hash256::from([byte; 32])
    }

    fn tx(byte: u8) -> ProgressiveVariableList<u8> {
        ProgressiveVariableList::new(vec![byte]).unwrap()
    }

    fn signed_il(
        slot: u64,
        validator_index: u64,
        dependent_root: DependentRoot,
        tx_bytes: &[u8],
    ) -> SignedInclusionList {
        SignedInclusionList {
            message: InclusionList {
                slot: Slot::new(slot),
                validator_index,
                dependent_root,
                transactions: ProgressiveVariableList::new(
                    tx_bytes.iter().map(|b| tx(*b)).collect(),
                )
                .unwrap(),
            },
            signature: Signature::empty(),
        }
    }

    fn verified(
        signed_inclusion_list: SignedInclusionList,
        is_timely: bool,
    ) -> GossipVerifiedInclusionList {
        GossipVerifiedInclusionList {
            signed_inclusion_list,
            is_timely,
        }
    }

    #[test]
    fn native_same_message_different_leaves_use_wire_budget_without_false_equivocation() {
        use ssz::Decode;
        use types::{SignedInclusionListPq022, XmssSignatureV022};
        let spec = types::ForkName::Pq022.make_genesis_spec(Spec::default_spec());
        let mut store = InclusionListStore::<Spec>::new(&spec);
        let message = InclusionList {
            slot: Slot::new(1),
            validator_index: 3,
            dependent_root: Hash256::with_last_byte(1),
            transactions: vec![vec![1].try_into().unwrap()].try_into().unwrap(),
        };
        // Store-only controls start at the verified-object boundary; real signature
        // acceptance and invalid-signature non-pollution have separate chain tests.
        let verified = |leaf: u8, message: InclusionList| {
            let mut signature = vec![0; 1556];
            signature[0] = leaf;
            GossipVerifiedInclusionList {
                signed_inclusion_list: SignedInclusionListPq022 {
                    message,
                    signature: XmssSignatureV022::from_ssz_bytes(&signature).unwrap(),
                },
                is_timely: true,
            }
        };
        assert_eq!(
            store.process_native_inclusion_list(verified(1, message.clone())),
            InsertOutcome::New
        );
        assert_eq!(
            store.process_native_inclusion_list(verified(1, message.clone())),
            InsertOutcome::Seen
        );
        assert!(!store.seen_two_valid_messages(message.slot, message.dependent_root, 3));
        assert_eq!(
            store.process_native_inclusion_list(verified(2, message.clone())),
            InsertOutcome::SecondSignature
        );
        assert!(store.seen_two_valid_messages(message.slot, message.dependent_root, 3));
        assert!(!store.seen_twice(message.slot, message.dependent_root, 3));
        assert_eq!(
            store
                .get_inclusion_list_transactions(message.slot, message.dependent_root, true)
                .len(),
            1
        );
        let mut conflict = message.clone();
        conflict.transactions = vec![vec![2].try_into().unwrap()].try_into().unwrap();
        assert_eq!(
            store.process_native_inclusion_list(verified(3, conflict)),
            InsertOutcome::Seen
        );
        assert!(!store.seen_twice(message.slot, message.dependent_root, 3));
        assert_eq!(
            store.get_native_signed_inclusion_lists(message.slot, message.dependent_root, &[3])[0]
                .message,
            message
        );
    }

    #[test]
    fn new_then_duplicate_is_seen() {
        let mut store = new_store();
        let il = signed_il(10, 1, root(1), &[0xaa]);
        assert_eq!(
            store.process_inclusion_list(verified(il.clone(), true)),
            InsertOutcome::New
        );
        assert_eq!(
            store.process_inclusion_list(verified(il, true)),
            InsertOutcome::Seen
        );
        // A duplicate is not a second valid message.
        assert!(!store.seen_twice(Slot::new(10), root(1), 1));
    }

    #[test]
    fn differing_list_flags_equivocation() {
        let mut store = new_store();
        assert_eq!(
            store.process_inclusion_list(verified(signed_il(10, 1, root(1), &[0xaa]), true)),
            InsertOutcome::New
        );
        assert_eq!(
            store.process_inclusion_list(verified(signed_il(10, 1, root(1), &[0xbb]), true)),
            InsertOutcome::Equivocating
        );
        assert_eq!(
            store.process_inclusion_list(verified(signed_il(10, 1, root(1), &[0xcc]), true)),
            InsertOutcome::SubsequentEquivocation
        );
    }

    #[test]
    fn old_slot_rejected_after_prune() {
        let mut store = new_store();
        store.prune(Slot::new(20));
        assert_eq!(
            store.process_inclusion_list(verified(signed_il(10, 1, root(1), &[0xaa]), true)),
            InsertOutcome::Old
        );
    }

    #[test]
    fn seen_twice_counts_valid_arrivals() {
        let mut store = new_store();
        assert!(!store.seen_twice(Slot::new(10), root(1), 1));
        store.process_inclusion_list(verified(signed_il(10, 1, root(1), &[0xaa]), true));
        assert!(!store.seen_twice(Slot::new(10), root(1), 1));
        // A differing (equivocating) message still counts as a valid arrival.
        store.process_inclusion_list(verified(signed_il(10, 1, root(1), &[0xbb]), true));
        assert!(store.seen_twice(Slot::new(10), root(1), 1));
    }

    #[test]
    fn transactions_are_deduplicated_and_timely_filtered() {
        let mut store = new_store();
        let dr = root(1);
        store.process_inclusion_list(verified(signed_il(10, 1, dr, &[0xaa, 0xbb]), true));
        store.process_inclusion_list(verified(signed_il(10, 2, dr, &[0xbb, 0xcc]), false));

        let all = store.get_inclusion_list_transactions(Slot::new(10), dr, false);
        assert_eq!(all.len(), 3);

        let timely = store.get_inclusion_list_transactions(Slot::new(10), dr, true);
        assert_eq!(timely.len(), 2);
    }

    #[test]
    fn equivocators_excluded_from_reads() {
        let mut store = new_store();
        let dr = root(1);
        store.process_inclusion_list(verified(signed_il(10, 1, dr, &[0xaa]), true));
        store.process_inclusion_list(verified(signed_il(10, 1, dr, &[0xbb]), true));
        assert!(
            store
                .get_inclusion_list_transactions(Slot::new(10), dr, false)
                .is_empty()
        );
    }

    #[test]
    fn bits_reflect_submitters_and_inclusivity() {
        let mut store = new_store();
        let il_committee: InclusionListCommittee<E> =
            FixedVector::new((100..116).collect()).unwrap();
        let dr = root(1);

        store.process_inclusion_list(verified(signed_il(10, il_committee[3], dr, &[0xaa]), true));
        store.process_inclusion_list(verified(signed_il(10, il_committee[7], dr, &[0xbb]), true));

        let bits = store
            .get_inclusion_list_bits(Slot::new(10), dr, &il_committee, false)
            .unwrap();
        assert!(bits.get(3).unwrap());
        assert!(bits.get(7).unwrap());
        assert!(!bits.get(0).unwrap());

        assert!(
            store
                .is_inclusion_list_bits_inclusive(Slot::new(10), dr, &il_committee, &bits, false)
                .unwrap()
        );

        let mut missing = BitVector::<<E as EthSpec>::InclusionListCommitteeSize>::new();
        missing.set(7, true).unwrap();
        assert!(
            !store
                .is_inclusion_list_bits_inclusive(Slot::new(10), dr, &il_committee, &missing, false)
                .unwrap()
        );
    }

    /// Two branches can have different dependent roots, so one list per branch is not equivocation.
    #[test]
    fn differing_dependent_roots_are_not_equivocation() {
        let mut store = new_store();
        assert_eq!(
            store.process_inclusion_list(verified(signed_il(10, 1, root(1), &[0xaa]), true)),
            InsertOutcome::New
        );
        assert_eq!(
            store.process_inclusion_list(verified(signed_il(10, 1, root(2), &[0xbb]), true)),
            InsertOutcome::New
        );

        for dr in [root(1), root(2)] {
            assert_eq!(
                store
                    .get_inclusion_list_transactions(Slot::new(10), dr, false)
                    .len(),
                1
            );
        }

        // Each dependent root is counted separately.
        assert!(!store.seen_twice(Slot::new(10), root(1), 1));
        assert!(!store.seen_twice(Slot::new(10), root(2), 1));
    }

    #[test]
    fn get_signed_inclusion_lists_skips_equivocators_and_missing() {
        let mut store = new_store();
        let dr = root(1);
        store.process_inclusion_list(verified(signed_il(10, 1, dr, &[0xaa]), true));
        store.process_inclusion_list(verified(signed_il(10, 2, dr, &[0xbb]), true));
        store.process_inclusion_list(verified(signed_il(10, 2, dr, &[0xcc]), true));

        let result = store.get_signed_inclusion_lists(Slot::new(10), dr, &[1, 2, 3]);
        assert_eq!(result.len(), 1);
        assert_eq!(result[0].message.validator_index, 1);
    }

    #[test]
    fn prune_drops_old_slots() {
        let mut store = new_store();
        let dr = root(1);
        store.process_inclusion_list(verified(signed_il(10, 1, dr, &[0xaa]), true));
        store.process_inclusion_list(verified(signed_il(12, 1, dr, &[0xbb]), true));

        store.prune(Slot::new(12));
        assert!(
            !store
                .get_inclusion_list_transactions(Slot::new(10), dr, false)
                .is_empty()
        );

        store.prune(Slot::new(13));
        assert!(
            store
                .get_inclusion_list_transactions(Slot::new(10), dr, false)
                .is_empty()
        );
    }

    /// A devnet may raise `MIN_SLOTS_FOR_INCLUSION_LISTS_REQUESTS`, which must widen the window.
    #[test]
    fn retention_window_follows_the_spec_value() {
        let mut spec = E::default_spec();
        spec.min_slots_for_inclusion_lists_requests = 4;
        let mut store = InclusionListStore::<E>::new(&spec);
        let dr = root(1);
        store.process_inclusion_list(verified(signed_il(10, 1, dr, &[0xaa]), true));

        store.prune(Slot::new(15));
        assert!(
            !store
                .get_inclusion_list_transactions(Slot::new(10), dr, false)
                .is_empty()
        );

        store.prune(Slot::new(16));
        assert!(
            store
                .get_inclusion_list_transactions(Slot::new(10), dr, false)
                .is_empty()
        );
    }

    #[test]
    fn floor_starts_at_the_first_heze_slot() {
        let mut spec = E::default_spec();
        spec.pq_fork_epoch = Some(Epoch::new(4));
        spec.heze_fork_epoch = Some(Epoch::new(4));
        let mut store = InclusionListStore::<E>::new(&spec);
        let first_heze_slot = Epoch::new(4).start_slot(E::slots_per_epoch());
        let dr = root(1);

        assert_eq!(
            store.process_inclusion_list(verified(
                signed_il(first_heze_slot.as_u64() - 1, 1, dr, &[0xaa]),
                true
            )),
            InsertOutcome::Old
        );
        assert_eq!(
            store.process_inclusion_list(verified(
                signed_il(first_heze_slot.as_u64(), 1, dr, &[0xaa]),
                true
            )),
            InsertOutcome::New
        );
    }

    /// The far future sentinel must not become the floor.
    #[test]
    fn unscheduled_heze_leaves_the_floor_at_zero() {
        let mut spec = E::default_spec();
        spec.heze_fork_epoch = Some(spec.far_future_epoch);
        let mut store = InclusionListStore::<E>::new(&spec);

        assert_eq!(
            store.process_inclusion_list(verified(signed_il(10, 1, root(1), &[0xaa]), true)),
            InsertOutcome::New
        );
    }
}

#[cfg(test)]
mod native_complete_storage_tests {
    use super::*;
    use crate::inclusion_list_verification::native_package::VerifiedNativeILPackage;
    fn material(tag: u8, proof: Vec<u8>) -> types::NativeInclusionMaterial8288 {
        let transactions =
            ProgressiveTransactions::new(vec![ProgressiveVariableList::new(vec![tag]).unwrap()])
                .unwrap();
        types::NativeInclusionMaterial8288::from_parts(
            &transactions,
            Hash256::ZERO,
            &types::DependencyProof8288::new(proof).unwrap(),
        )
        .unwrap()
    }
    // Explicit store-only double: these tests grant no crypto/signature authority.
    fn auth(
        slot: Slot,
        root: Hash256,
        index: u64,
        material: &types::NativeInclusionMaterial8288,
    ) -> GossipVerifiedInclusionList<types::SignedInclusionListPq022> {
        GossipVerifiedInclusionList {
            signed_inclusion_list: types::SignedInclusionListPq022 {
                message: types::InclusionList {
                    slot,
                    dependent_root: root,
                    validator_index: index,
                    transactions: material.decode().unwrap().transactions,
                },
                signature: types::XmssSignatureV022::empty(),
            },
            is_timely: true,
        }
    }
    fn store() -> InclusionListStore<types::MinimalEthSpec> {
        let mut spec = ChainSpec::minimal();
        spec.consensus_profile = types::ConsensusProfile::Dependency8288Pq022Material;
        InclusionListStore::new(&spec)
    }
    #[test]
    fn native_il_coverage_builder_view_is_atomic_unsigned_and_complete() {
        use ssz::{Decode, Encode};
        let mut store = store();
        let slot = Slot::new(1);
        let root = Hash256::repeat_byte(7);
        let first = material(1, vec![2]);
        let second = material(2, vec![3]);
        let a = auth(slot, root, 0, &first);
        let unsigned = a.signed_inclusion_list.message.tree_hash_root();
        assert_eq!(
            store.process_native_package(VerifiedNativeILPackage::store_test_double(
                auth(slot, root, 0, &first),
                first.clone()
            )),
            InsertOutcome::New
        );
        let mut late = auth(slot, root, 1, &second);
        late.is_timely = false;
        assert_eq!(
            store.process_native_package(VerifiedNativeILPackage::store_test_double(
                late,
                second.clone()
            )),
            InsertOutcome::New
        );
        let committee: InclusionListCommittee<types::MinimalEthSpec> =
            vec![0, 1, 0, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14]
                .try_into()
                .unwrap();
        let view = store.native_builder_view(slot, root, &committee).unwrap();
        let unknown = Hash256::repeat_byte(0x99);
        assert_eq!(
            store.missing_native_package_roots(slot, root, &[unsigned, unknown]),
            vec![unknown]
        );
        assert_eq!(
            store.missing_native_package_roots(slot, unknown, &[unsigned]),
            vec![unsigned]
        );
        assert_eq!(view.inclusion_list_roots[0], unsigned);
        assert_eq!(view.inclusion_list_roots[2], unsigned);
        assert_eq!(view.committee_bits.as_ssz_bytes(), vec![7, 0]);
        assert_eq!(view.material.materials, vec![first.clone(), second]);
        assert_eq!(view.material.transactions.len(), 2);
        // A second authenticated wire with a different carried leaf leaves the
        // unsigned root and exact original material unchanged (store-only double).
        let mut alternate = a;
        let mut bytes = alternate.signed_inclusion_list.signature.as_ssz_bytes();
        bytes[0] = 1;
        alternate.signed_inclusion_list.signature =
            types::XmssSignatureV022::from_ssz_bytes(&bytes).unwrap();
        store.process_native_package(VerifiedNativeILPackage::store_test_double(alternate, first));
        let repeated = store.native_builder_view(slot, root, &committee).unwrap();
        assert_eq!(repeated.inclusion_list_roots, view.inclusion_list_roots);
        assert_eq!(repeated.material.materials, view.material.materials);
        let mut claim = types::NativeILCoverage8288 {
            slot: Slot::new(2),
            proposer_index: 0,
            builder_index: 0,
            parent_block_root: Hash256::repeat_byte(8),
            bid_root: Hash256::repeat_byte(9),
            inclusion_list_slot: slot,
            dependent_root: root,
            committee_bits: view.committee_bits.clone(),
            inclusion_list_roots: view.inclusion_list_roots.clone(),
        };
        assert!(view.matches_claim(&claim));
        claim.inclusion_list_roots[2] = Hash256::repeat_byte(6);
        assert!(!view.matches_claim(&claim));
        store.slots.get_mut(&slot).unwrap().native_materials.clear();
        assert!(matches!(
            store.native_builder_view(slot, root, &committee),
            Err(Error::NativeMaterialUnavailable { .. })
        ));
    }

    #[test]
    fn native_il_coverage_builder_view_excludes_equivocation_and_refuses_pruned_or_wrong_committee()
    {
        let mut store = store();
        let slot = Slot::new(1);
        let root = Hash256::repeat_byte(7);
        let first = material(1, vec![2]);
        let changed = material(3, vec![4]);
        for item in [first, changed] {
            store.process_native_package(VerifiedNativeILPackage::store_test_double(
                auth(slot, root, 0, &item),
                item,
            ));
        }
        let committee: InclusionListCommittee<types::MinimalEthSpec> =
            vec![0; 16].try_into().unwrap();
        let view = store.native_builder_view(slot, root, &committee).unwrap();
        assert!(view.material.materials.is_empty());
        assert!(
            view.inclusion_list_roots
                .iter()
                .all(|root| *root == Hash256::ZERO)
        );
        assert_eq!(view.committee_bits.num_set_bits(), 0);
        let material = material(5, vec![6]);
        store.process_native_package(VerifiedNativeILPackage::store_test_double(
            auth(slot, root, 1, &material),
            material,
        ));
        assert!(matches!(
            store.native_builder_view(slot, root, &committee),
            Err(Error::NativeCoverageScope(_))
        ));
        store.prune(Slot::new(10));
        assert!(matches!(
            store.native_builder_view(slot, root, &committee),
            Err(Error::NativeCoverageScope(_))
        ));
    }

    #[test]
    fn native_complete_store_requires_both_authorities_and_keeps_original_material() {
        let mut store = store();
        let slot = Slot::new(1);
        let root = Hash256::repeat_byte(7);
        let material = material(1, vec![2]);
        assert_eq!(
            store.process_native_inclusion_list(auth(slot, root, 0, &material)),
            InsertOutcome::MaterialRequired
        );
        assert!(!store.seen_two_valid_messages(slot, root, 0));
        assert!(
            store
                .native_material_snapshot(slot, root, true)
                .unwrap()
                .transactions
                .is_empty()
        );
        let verified = VerifiedNativeILPackage::store_test_double(
            auth(slot, root, 0, &material),
            material.clone(),
        );
        assert_eq!(store.process_native_package(verified), InsertOutcome::New);
        let mut snapshot = store.native_material_snapshot(slot, root, true).unwrap();
        assert_eq!(snapshot.transactions.len(), 1);
        assert_eq!(snapshot.materials, vec![material.clone()]);
        snapshot.transactions.clear();
        snapshot.materials.clear();
        assert_eq!(
            store
                .native_material_snapshot(slot, root, true)
                .unwrap()
                .materials,
            vec![material.clone()]
        );
        let alternate = types::NativeInclusionMaterial8288::from_parts(
            &material.decode().unwrap().transactions,
            Hash256::ZERO,
            &types::DependencyProof8288::new(vec![9]).unwrap(),
        )
        .unwrap();
        assert_eq!(
            store.process_native_package(VerifiedNativeILPackage::store_test_double(
                auth(slot, root, 0, &alternate),
                alternate
            )),
            InsertOutcome::Seen
        );
        assert!(!store.seen_two_valid_messages(slot, root, 0));
        assert_eq!(
            store
                .native_material_snapshot(slot, root, true)
                .unwrap()
                .materials,
            vec![material]
        );
        store.slots.get_mut(&slot).unwrap().native_materials.clear();
        assert!(matches!(
            store.native_material_snapshot(slot, root, true),
            Err(Error::NativeMaterialUnavailable { .. })
        ));
    }
    #[test]
    fn native_complete_store_capacity_is_local_atomic_and_released_on_prune() {
        let mut store = store();
        let slot = Slot::new(1);
        let material = material(1, vec![2]);
        for branch in 0..16_u8 {
            for index in 0..16_u64 {
                let root = Hash256::repeat_byte(branch);
                assert_eq!(
                    store.process_native_package(VerifiedNativeILPackage::store_test_double(
                        auth(slot, root, index, &material),
                        material.clone()
                    )),
                    InsertOutcome::New
                );
            }
        }
        let root = Hash256::repeat_byte(17);
        assert_eq!(
            store.process_native_package(VerifiedNativeILPackage::store_test_double(
                auth(slot, root, 0, &material),
                material.clone()
            )),
            InsertOutcome::Capacity
        );
        assert!(!store.seen_two_valid_messages(slot, root, 0));
        assert!(
            store
                .get_inclusion_list_transactions(slot, root, false)
                .is_empty()
        );
        store.prune(Slot::new(100));
        assert_eq!(
            store.process_native_package(VerifiedNativeILPackage::store_test_double(
                auth(Slot::new(100), root, 0, &material),
                material
            )),
            InsertOutcome::New
        );
    }
    #[test]
    fn native_complete_store_enforces_proof_byte_capacity_without_consuming_seen_budget() {
        let mut store = store();
        let slot = Slot::new(1);
        let material = material(1, vec![0; 1_048_576]);
        for index in 0..63_u64 {
            let root = Hash256::repeat_byte(index as u8);
            assert_eq!(
                store.process_native_package(VerifiedNativeILPackage::store_test_double(
                    auth(slot, root, 0, &material),
                    material.clone()
                )),
                InsertOutcome::New
            );
        }
        let root = Hash256::repeat_byte(64);
        assert_eq!(
            store.process_native_package(VerifiedNativeILPackage::store_test_double(
                auth(slot, root, 0, &material),
                material
            )),
            InsertOutcome::Capacity
        );
        assert!(!store.seen_two_valid_messages(slot, root, 0));
        assert!(
            store
                .get_inclusion_list_transactions(slot, root, false)
                .is_empty()
        );
    }
}
