//! Private durable builder plans. A decoded plan is not an execution verdict.
//! Production accepts newly built plans only after the real native Engine check.
use eth2::native_builder::NativeBuilderInputs8288;
use execution_layer::{BlockProposalContentsGloas, calculate_execution_block_hash_with_profile};
use serde::{Deserialize, Serialize};
use slashing_protection::{
    xmss_builder_journal_v022::{
        BuilderJournal, CommittedPlan, MAX_BUILDER_PLAN_BYTES, MAX_LIVE_BUILDER_PLANS,
        MAX_TOTAL_BUILDER_PLAN_BYTES, PlanKind, PlanMetadata,
    },
    xmss_signer_v022::Duty,
};
use tree_hash::TreeHash;
use types::*;

const VERSION: &str = "eth2030-native8288-builder-plan-v1";

#[derive(Clone, Serialize, Deserialize)]
#[serde(bound = "E: EthSpec", deny_unknown_fields)]
pub(super) struct Plan<E: EthSpec> {
    version: String,
    pub genesis: Hash256,
    pub key: XmssPublicKey,
    pub fork: Fork,
    pub bid: ExecutionPayloadBidGloas<E>,
    pub coverage: NativeILCoverage8288,
    pub payload: ExecutionPayloadGloas<E>,
    pub requests: ExecutionRequestsPq022<E>,
    pub blobs: BlobsList<E>,
    pub proofs: KzgProofs<E>,
}

impl<E: EthSpec> Plan<E> {
    pub fn from_engine(
        input: &NativeBuilderInputs8288,
        contents: BlockProposalContentsGloas<E>,
        spec: &ChainSpec,
    ) -> Result<Self, String> {
        if !input.builder_eligible()
            || !input.consensus_profile.requires_native_il_materials()
            || input.consensus_profile != spec.consensus_profile
            || input.fork.current_version != spec.pq_fork_version
            || input.genesis_validators_root.is_zero()
            || input.slot == Slot::new(0)
            || input.parent_block_root.is_zero()
            || input.builder_index == consts::gloas::BUILDER_INDEX_SELF_BUILD
        {
            return Err("native builder input identity/activity mismatch".into());
        }
        let payload = contents.payload;
        if payload.parent_hash != input.parent_block_hash
            || payload.prev_randao != input.prev_randao
            || payload.timestamp != input.timestamp
            || payload.slot_number != input.slot
            || payload.fee_recipient != input.builder_execution_address
            || payload.withdrawals.as_slice() != input.withdrawals.as_slice()
            || !gas_limit_compatible(
                input.parent_gas_limit,
                payload.gas_limit,
                input.target_gas_limit,
            )
        {
            return Err(
                "native built payload differs from actual branch/preferences/withdrawals".into(),
            );
        }
        let Some(ExecutionRequests::Pq022(requests)) = contents.current_requests else {
            return Err("native Engine must preserve exact SDK022 execution requests".into());
        };
        let bid = ExecutionPayloadBidGloas {
            parent_block_hash: payload.parent_hash,
            parent_block_root: input.parent_block_root,
            block_hash: payload.block_hash,
            prev_randao: payload.prev_randao,
            fee_recipient: input.fee_recipient,
            gas_limit: payload.gas_limit,
            builder_index: input.builder_index,
            slot: input.slot,
            value: input.bid_value_gwei,
            execution_payment: 0,
            blob_kzg_commitments: contents.blob_kzg_commitments,
            execution_requests_root: requests.tree_hash_root(),
        };
        let coverage = NativeILCoverage8288 {
            slot: input.slot,
            proposer_index: input.proposer_index,
            builder_index: input.builder_index,
            parent_block_root: input.parent_block_root,
            bid_root: bid.tree_hash_root(),
            inclusion_list_slot: input.inclusion_list_slot,
            dependent_root: input.dependent_root,
            committee_bits: input.committee_bits.clone(),
            inclusion_list_roots: input.inclusion_list_roots.clone(),
        };
        let (blobs, proofs) = contents.blobs_and_proofs;
        let plan = Self {
            version: VERSION.into(),
            genesis: input.genesis_validators_root,
            key: input.builder_pubkey,
            fork: input.fork,
            bid,
            coverage,
            payload,
            requests,
            blobs,
            proofs,
        };
        plan.validate(spec)?;
        Ok(plan)
    }

    /// Check local structural/commitment bindings after decoding. Full execution
    /// and original IL material verification remain the Engine's responsibility.
    pub(super) fn validate(&self, spec: &ChainSpec) -> Result<(), String> {
        if self.version != VERSION
            || !spec.consensus_profile.requires_native_il_materials()
            || self.fork.current_version != spec.pq_fork_version
            || self.bid.slot.epoch(E::slots_per_epoch()) < self.fork.epoch
            || self.genesis.is_zero()
            || self.bid.slot == Slot::new(0)
            || self.bid.parent_block_root.is_zero()
            || self.bid.builder_index == consts::gloas::BUILDER_INDEX_SELF_BUILD
            || self.bid.execution_payment != 0
            || self.bid.parent_block_hash == self.bid.block_hash
            || self.bid.block_hash == ExecutionBlockHash::zero()
            || self.bid.parent_block_hash != self.payload.parent_hash
            || self.bid.block_hash != self.payload.block_hash
            || self.bid.prev_randao != self.payload.prev_randao
            || self.bid.gas_limit != self.payload.gas_limit
            || self.bid.slot != self.payload.slot_number
            || self.bid.execution_requests_root != self.requests.tree_hash_root()
            || self.payload.dependency_proof.is_none()
            || self.bid.blob_kzg_commitments.len() != self.blobs.len()
            || self.bid.blob_kzg_commitments.len()
                > spec.max_blobs_per_block(self.bid.slot.epoch(E::slots_per_epoch())) as usize
            || self.proofs.len() != self.blobs.len().saturating_mul(E::number_of_columns())
            || self.coverage.slot != self.bid.slot
            || self.coverage.builder_index != self.bid.builder_index
            || self.coverage.parent_block_root != self.bid.parent_block_root
            || self.coverage.bid_root != self.bid.tree_hash_root()
            || self.coverage.inclusion_list_slot != self.bid.slot.saturating_sub(1u64)
        {
            return Err("native retained builder plan binding mismatch".into());
        }
        let (hash, _) = calculate_execution_block_hash_with_profile(
            ExecutionPayloadRef::Gloas(&self.payload),
            Some(self.bid.parent_block_root),
            Some(ExecutionRequestsRef::Pq022(&self.requests)),
            spec.consensus_profile,
        )
        .map_err(|error| format!("native builder payload header: {error:?}"))?;
        if hash != self.payload.block_hash {
            return Err("native retained builder payload hash mismatch".into());
        }
        Ok(())
    }

    pub fn verify_blob_data(&self, kzg: &kzg::Kzg) -> Result<(), String> {
        if self.bid.blob_kzg_commitments.len() != self.blobs.len()
            || self.proofs.len() != self.blobs.len().saturating_mul(E::number_of_columns())
        {
            return Err("native builder blob/commitment/cell-proof count mismatch".into());
        }
        if self.blobs.is_empty() {
            return Ok(());
        }
        if E::number_of_columns() != kzg::CELLS_PER_EXT_BLOB {
            return Err("native builder blob cell preset differs from KZG backend".into());
        }
        for ((blob, commitment), proofs) in self
            .blobs
            .iter()
            .zip(self.bid.blob_kzg_commitments.iter())
            .zip(self.proofs.chunks(E::number_of_columns()))
        {
            let bytes: &[u8] = blob.as_ref();
            let blob: kzg::KzgBlobRef<'_> = bytes
                .try_into()
                .map_err(|_| "native builder blob byte length")?;
            let cells = kzg
                .compute_cells(blob)
                .map_err(|error| format!("native builder blob cells: {error:?}"))?;
            let cell_refs = cells
                .iter()
                .map(|cell| {
                    cell.as_slice()
                        .try_into()
                        .map_err(|_| "native builder computed cell byte length")
                })
                .collect::<Result<Vec<kzg::CellRef<'_>>, _>>()?;
            let proofs = proofs.iter().map(|proof| proof.0).collect::<Vec<_>>();
            let commitments = vec![commitment.0; cells.len()];
            kzg.verify_cell_proof_batch(
                &cell_refs,
                &proofs,
                (0..cells.len() as u64).collect(),
                &commitments,
            )
            .map_err(|error| format!("native builder blob proof: {error:?}"))?;
        }
        Ok(())
    }

    pub fn matches_inputs(&self, input: &NativeBuilderInputs8288) -> bool {
        input.builder_eligible()
            && input.consensus_profile.requires_native_il_materials()
            && self.genesis == input.genesis_validators_root
            && self.key == input.builder_pubkey
            && self.fork == input.fork
            && self.bid.slot == input.slot
            && self.bid.builder_index == input.builder_index
            && self.bid.value == input.bid_value_gwei
            && self.bid.parent_block_root == input.parent_block_root
            && self.bid.parent_block_hash == input.parent_block_hash
            && self.bid.prev_randao == input.prev_randao
            && self.bid.fee_recipient == input.fee_recipient
            && self.payload.fee_recipient == input.builder_execution_address
            && self.payload.timestamp == input.timestamp
            && self.payload.withdrawals.as_slice() == input.withdrawals.as_slice()
            && gas_limit_compatible(
                input.parent_gas_limit,
                self.payload.gas_limit,
                input.target_gas_limit,
            )
            && self.coverage.proposer_index == input.proposer_index
            && self.coverage.inclusion_list_slot == input.inclusion_list_slot
            && self.coverage.dependent_root == input.dependent_root
            && self.coverage.committee_bits == input.committee_bits
            && self.coverage.inclusion_list_roots == input.inclusion_list_roots
    }

    pub fn commit(
        &self,
        journal: &mut BuilderJournal<'_>,
        block_root: Option<Hash256>,
    ) -> Result<CommittedPlan, String> {
        let identity = journal.identity();
        if self.genesis != identity.genesis_validators_root
            || self.key != identity.public_key
            || self.bid.builder_index != identity.builder_index
            || self.fork.current_version != identity.fork_version
        {
            return Err("native builder plan/journal identity mismatch".into());
        }
        journal.put(
            PlanMetadata {
                kind: if block_root.is_some() {
                    PlanKind::SelectedEnvelope
                } else {
                    PlanKind::Candidate
                },
                slot: self.bid.slot,
                parent_block_root: self.bid.parent_block_root,
                bid_root: self.bid.tree_hash_root(),
                bid_value_gwei: self.bid.value,
                beacon_block_root: block_root,
            },
            &serde_json::to_vec(self).map_err(|error| error.to_string())?,
        )
    }

    pub fn candidate_capacity(&self, journal: &BuilderJournal<'_>) -> Result<bool, String> {
        let bytes = serde_json::to_vec(self)
            .map_err(|error| error.to_string())?
            .len();
        Ok(bytes <= MAX_BUILDER_PLAN_BYTES
            && journal.plans().count() < MAX_LIVE_BUILDER_PLANS / 2
            && journal
                .live_plan_bytes()
                .checked_add(bytes as u64)
                .is_some_and(|total| total <= MAX_TOTAL_BUILDER_PLAN_BYTES / 2))
    }

    pub fn restore(
        token: &CommittedPlan,
        journal: &BuilderJournal<'_>,
        spec: &ChainSpec,
    ) -> Result<Self, String> {
        let plan: Self =
            serde_json::from_slice(token.bytes()).map_err(|error| error.to_string())?;
        plan.validate(spec)?;
        let identity = journal.identity();
        let metadata = token.metadata();
        if plan.genesis != identity.genesis_validators_root
            || plan.key != identity.public_key
            || plan.fork.current_version != identity.fork_version
            || plan.bid.builder_index != identity.builder_index
            || metadata.slot != plan.bid.slot
            || metadata.parent_block_root != plan.bid.parent_block_root
            || metadata.bid_root != plan.bid.tree_hash_root()
            || metadata.bid_value_gwei != plan.bid.value
        {
            return Err("retained native builder typed plan/manifest identity mismatch".into());
        }
        Ok(plan)
    }

    fn domain(&self, spec: &ChainSpec) -> Hash256 {
        spec.get_domain(
            self.bid.slot.epoch(E::slots_per_epoch()),
            Domain::BeaconBuilder,
            &self.fork,
            self.genesis,
        )
    }
    fn check_token(
        &self,
        journal: &BuilderJournal<'_>,
        token: &CommittedPlan,
    ) -> Result<(), String> {
        let metadata = token.metadata();
        let identity = journal.identity();
        if identity.genesis_validators_root != self.genesis
            || identity.public_key != self.key
            || identity.fork_version != self.fork.current_version
            || identity.builder_index != self.bid.builder_index
            || metadata.slot != self.bid.slot
            || metadata.parent_block_root != self.bid.parent_block_root
            || metadata.bid_root != self.bid.tree_hash_root()
            || metadata.bid_value_gwei != self.bid.value
        {
            return Err("native signing plan/token scope mismatch".into());
        }
        Ok(())
    }
    pub fn signed_bid(
        &self,
        journal: &BuilderJournal<'_>,
        token: &CommittedPlan,
        spec: &ChainSpec,
    ) -> Result<SignedExecutionPayloadBidPq022<E>, String> {
        self.check_token(journal, token)?;
        Ok(SignedExecutionPayloadBidPq022 {
            message: self.bid.clone(),
            signature: journal.sign_plan(
                token,
                Duty::ExecutionPayloadBid,
                ExecutionPayloadBidRef::Gloas(&self.bid).signing_root(self.domain(spec)),
            )?,
        })
    }
    pub fn signed_coverage(
        &self,
        journal: &BuilderJournal<'_>,
        token: &CommittedPlan,
    ) -> Result<SignedNativeILCoverage8288, String> {
        self.check_token(journal, token)?;
        Ok(SignedNativeILCoverage8288 {
            message: self.coverage.clone(),
            signature: journal.sign_plan(
                token,
                Duty::NativeILCoverage8288,
                self.coverage
                    .private_signing_root(self.fork.current_version, self.genesis),
            )?,
        })
    }
    pub fn signed_envelope(
        &self,
        journal: &BuilderJournal<'_>,
        token: &CommittedPlan,
        spec: &ChainSpec,
    ) -> Result<eth2::types::Pq022SignedEnvelopeContents<E>, String> {
        self.check_token(journal, token)?;
        let block_root = token
            .metadata()
            .beacon_block_root
            .ok_or("selected block root required before envelope signing")?;
        let message = ExecutionPayloadEnvelopePq022 {
            payload: self.payload.clone(),
            execution_requests: self.requests.clone(),
            builder_index: self.bid.builder_index,
            beacon_block_root: block_root,
            parent_beacon_block_root: self.bid.parent_block_root,
        };
        let signature = journal.sign_plan(
            token,
            Duty::ExecutionPayloadEnvelope,
            message.signing_root(self.domain(spec)),
        )?;
        Ok(eth2::types::Pq022SignedEnvelopeContents {
            signed_execution_payload_envelope: SignedExecutionPayloadEnvelopePq022 {
                message,
                signature,
            },
            kzg_proofs: self.proofs.clone(),
            blobs: self.blobs.clone(),
        })
    }
}

// Same EIP-1559/Gloas bound as the beacon node, including strict delta endpoints.
fn gas_limit_compatible(parent: u64, gas: u64, target: u64) -> bool {
    let delta = (parent / 1024).max(1) - 1;
    let Some(min) = parent.checked_sub(delta) else {
        return false;
    };
    let Some(max) = parent.checked_add(delta) else {
        return false;
    };
    gas == target.clamp(min, max)
}
