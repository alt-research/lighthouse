//! Wire schemas pinned to consensus-specs 2f2bf7128c (Heze → EIP-8483 → PQ).
//!
//! These types are deliberately separate from the retained FOCIL Heze and
//! Gloas-based PQ profiles. Decoding a wire type does not activate a node fork.
use crate::state::{BalancesGloas, ValidatorsGloas, ValidatorsPq};
use crate::*;
use bls::Signature;
use milhouse::{List, ProgressiveList, Vector};
use ssz_types::{BitVector, FixedVector, ProgressiveVariableList};
use std::sync::Arc;

pub const SPEC_REVISION: &str = "2f2bf7128c2431f947d4c605fbeda819b9301212";

#[derive(Debug, Clone, ssz_derive::Encode, ssz_derive::Decode, tree_hash_derive::TreeHash)]
#[tree_hash(
    struct_behaviour = "progressive_container",
    active_fields(
        1, 1, 1, 1, 1, 1, 1, 1, 0, 0, 0, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 0, 1,
        1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1
    )
)]
pub struct BeaconStateHezeWire<E: EthSpec> {
    pub genesis_time: u64,
    pub genesis_validators_root: Hash256,
    pub slot: Slot,
    pub fork: Fork,
    pub latest_block_header: BeaconBlockHeader,
    pub block_roots: Vector<Hash256, E::SlotsPerHistoricalRoot>,
    pub state_roots: Vector<Hash256, E::SlotsPerHistoricalRoot>,
    pub historical_roots: List<Hash256, E::HistoricalRootsLimit>,
    pub validators: ValidatorsGloas,
    pub balances: BalancesGloas,
    pub randao_mixes: Vector<Hash256, E::EpochsPerHistoricalVector>,
    pub slashings: Vector<u64, E::EpochsPerSlashingsVector>,
    pub previous_epoch_participation: ProgressiveList<ParticipationFlags>,
    pub current_epoch_participation: ProgressiveList<ParticipationFlags>,
    pub justification_bits: BitVector<E::JustificationBitsLength>,
    pub previous_justified_checkpoint: Checkpoint,
    pub current_justified_checkpoint: Checkpoint,
    pub finalized_checkpoint: Checkpoint,
    pub inactivity_scores: ProgressiveList<u64>,
    pub current_sync_committee: Arc<SyncCommittee<E>>,
    pub next_sync_committee: Arc<SyncCommittee<E>>,
    pub latest_block_hash: ExecutionBlockHash,
    pub next_withdrawal_index: u64,
    pub next_withdrawal_validator_index: u64,
    pub historical_summaries: List<HistoricalSummary, E::HistoricalRootsLimit>,
    pub deposit_balance_to_consume: u64,
    pub exit_balance_to_consume: u64,
    pub earliest_exit_epoch: Epoch,
    pub consolidation_balance_to_consume: u64,
    pub earliest_consolidation_epoch: Epoch,
    pub pending_deposits: ProgressiveList<PendingDeposit>,
    pub pending_partial_withdrawals: ProgressiveList<PendingPartialWithdrawal>,
    pub pending_consolidations: ProgressiveList<PendingConsolidation>,
    pub proposer_lookahead: Vector<u64, E::ProposerLookaheadSlots>,
    pub builders: ProgressiveList<LegacyBuilder>,
    pub next_withdrawal_builder_index: BuilderIndex,
    pub execution_payload_availability: BitVector<E::SlotsPerHistoricalRoot>,
    pub builder_pending_payments: Vector<BuilderPendingPayment, E::BuilderPendingPaymentsLimit>,
    pub builder_pending_withdrawals: ProgressiveList<BuilderPendingWithdrawal>,
    pub latest_execution_payload_bid: ExecutionPayloadBidGloas<E>,
    pub payload_expected_withdrawals: ProgressiveList<Withdrawal>,
    pub ptc_window: Vector<FixedVector<u64, E::PTCSize>, E::PtcWindowLength>,
}

#[derive(Debug, Clone, ssz_derive::Encode, ssz_derive::Decode, tree_hash_derive::TreeHash)]
#[tree_hash(
    struct_behaviour = "progressive_container",
    active_fields(
        1, 1, 1, 1, 1, 1, 1, 1, 0, 0, 0, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 0, 1,
        1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1
    )
)]
pub struct BeaconStateEip8483Wire<E: EthSpec> {
    pub genesis_time: u64,
    pub genesis_validators_root: Hash256,
    pub slot: Slot,
    pub fork: Fork,
    pub latest_block_header: BeaconBlockHeader,
    pub block_roots: Vector<Hash256, E::SlotsPerHistoricalRoot>,
    pub state_roots: Vector<Hash256, E::SlotsPerHistoricalRoot>,
    pub historical_roots: List<Hash256, E::HistoricalRootsLimit>,
    pub validators: ValidatorsGloas,
    pub balances: BalancesGloas,
    pub randao_mixes: Vector<Hash256, E::EpochsPerHistoricalVector>,
    pub slashings: Vector<u64, E::EpochsPerSlashingsVector>,
    pub previous_epoch_participation: ProgressiveList<ParticipationFlags>,
    pub current_epoch_participation: ProgressiveList<ParticipationFlags>,
    pub justification_bits: BitVector<E::JustificationBitsLength>,
    pub previous_justified_checkpoint: Checkpoint,
    pub current_justified_checkpoint: Checkpoint,
    pub finalized_checkpoint: Checkpoint,
    pub inactivity_scores: ProgressiveList<u64>,
    pub current_sync_committee: Arc<SyncCommittee<E>>,
    pub next_sync_committee: Arc<SyncCommittee<E>>,
    pub latest_block_hash: ExecutionBlockHash,
    pub next_withdrawal_index: u64,
    pub next_withdrawal_validator_index: u64,
    pub historical_summaries: List<HistoricalSummary, E::HistoricalRootsLimit>,
    pub deposit_balance_to_consume: u64,
    pub exit_balance_to_consume: u64,
    pub earliest_exit_epoch: Epoch,
    pub consolidation_balance_to_consume: u64,
    pub earliest_consolidation_epoch: Epoch,
    pub pending_deposits: ProgressiveList<PendingDeposit>,
    pub pending_partial_withdrawals: ProgressiveList<PendingPartialWithdrawal>,
    pub pending_consolidations: ProgressiveList<PendingConsolidation>,
    pub proposer_lookahead: Vector<u64, E::ProposerLookaheadSlots>,
    pub builders: ProgressiveList<LegacyBuilder>,
    pub next_withdrawal_builder_index: BuilderIndex,
    pub execution_payload_availability: BitVector<E::SlotsPerHistoricalRoot>,
    pub builder_pending_payments: Vector<BuilderPendingPayment, E::BuilderPendingPaymentsLimit>,
    pub builder_pending_withdrawals: ProgressiveList<BuilderPendingWithdrawal>,
    pub latest_execution_payload_bid: ExecutionPayloadBidGloas<E>,
    pub payload_expected_withdrawals: ProgressiveList<Withdrawal>,
    pub ptc_window: Vector<FixedVector<u64, E::PTCSize>, E::PtcWindowLength>,
    pub validator_pq_registrations: ProgressiveList<crate::ValidatorPqRegistration>,
    pub builder_pq_registrations: ProgressiveList<crate::BuilderPqRegistration>,
}

#[derive(Debug, Clone, ssz_derive::Encode, ssz_derive::Decode, tree_hash_derive::TreeHash)]
#[tree_hash(
    struct_behaviour = "progressive_container",
    active_fields(
        1, 1, 1, 1, 1, 1, 1, 1, 0, 0, 0, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 0, 0, 1, 1, 1, 1, 0, 1,
        1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 0, 0, 1, 1, 1
    )
)]
pub struct BeaconStatePqWire<E: EthSpec> {
    pub genesis_time: u64,
    pub genesis_validators_root: Hash256,
    pub slot: Slot,
    pub fork: Fork,
    pub latest_block_header: BeaconBlockHeader,
    pub block_roots: Vector<Hash256, E::SlotsPerHistoricalRoot>,
    pub state_roots: Vector<Hash256, E::SlotsPerHistoricalRoot>,
    pub historical_roots: List<Hash256, E::HistoricalRootsLimit>,
    pub validators: ValidatorsPq,
    pub balances: BalancesGloas,
    pub randao_mixes: Vector<Hash256, E::EpochsPerHistoricalVector>,
    pub slashings: Vector<u64, E::EpochsPerSlashingsVector>,
    pub previous_epoch_participation: ProgressiveList<ParticipationFlags>,
    pub current_epoch_participation: ProgressiveList<ParticipationFlags>,
    pub justification_bits: BitVector<E::JustificationBitsLength>,
    pub previous_justified_checkpoint: Checkpoint,
    pub current_justified_checkpoint: Checkpoint,
    pub finalized_checkpoint: Checkpoint,
    pub inactivity_scores: ProgressiveList<u64>,
    pub latest_block_hash: ExecutionBlockHash,
    pub next_withdrawal_index: u64,
    pub next_withdrawal_validator_index: u64,
    pub historical_summaries: List<HistoricalSummary, E::HistoricalRootsLimit>,
    pub deposit_balance_to_consume: u64,
    pub exit_balance_to_consume: u64,
    pub earliest_exit_epoch: Epoch,
    pub consolidation_balance_to_consume: u64,
    pub earliest_consolidation_epoch: Epoch,
    pub pending_deposits: ProgressiveList<PendingDeposit>,
    pub pending_partial_withdrawals: ProgressiveList<PendingPartialWithdrawal>,
    pub pending_consolidations: ProgressiveList<PendingConsolidation>,
    pub proposer_lookahead: Vector<u64, E::ProposerLookaheadSlots>,
    pub builders: ProgressiveList<Builder>,
    pub next_withdrawal_builder_index: BuilderIndex,
    pub execution_payload_availability: BitVector<E::SlotsPerHistoricalRoot>,
    pub builder_pending_payments: Vector<BuilderPendingPayment, E::BuilderPendingPaymentsLimit>,
    pub builder_pending_withdrawals: ProgressiveList<BuilderPendingWithdrawal>,
    pub latest_execution_payload_bid: ExecutionPayloadBidGloas<E>,
    pub payload_expected_withdrawals: ProgressiveList<Withdrawal>,
    pub ptc_window: Vector<FixedVector<u64, E::PTCSize>, E::PtcWindowLength>,
    pub validator_preregistrations: ProgressiveList<ValidatorPreregistration>,
    pub builder_preregistrations: ProgressiveList<BuilderPreregistration>,
    pub aggregation_committee_window: AggregationCommitteeWindow<E>,
}

#[derive(Debug, Clone, ssz_derive::Encode, ssz_derive::Decode, tree_hash_derive::TreeHash)]
#[tree_hash(
    struct_behaviour = "progressive_container",
    active_fields(1, 0, 1, 1, 1, 1, 0, 1, 1, 1, 1, 1, 1)
)]
pub struct BeaconBlockBodyHezeWire<E: EthSpec> {
    pub randao_reveal: Signature,
    pub graffiti: Graffiti,
    pub proposer_slashings: ProgressiveVariableList<ProposerSlashingBase, E::MaxProposerSlashings>,
    pub attester_slashings:
        ProgressiveVariableList<AttesterSlashingGloas<E>, E::MaxAttesterSlashingsElectra>,
    pub attestations: ProgressiveVariableList<AttestationGloas<E>, E::MaxAttestationsElectra>,
    pub voluntary_exits: ProgressiveVariableList<SignedVoluntaryExit, E::MaxVoluntaryExits>,
    pub sync_aggregate: SyncAggregate<E>,
    pub bls_to_execution_changes:
        ProgressiveVariableList<SignedBlsToExecutionChange, E::MaxBlsToExecutionChanges>,
    pub signed_execution_payload_bid: SignedExecutionPayloadBidGloas<E>,
    pub payload_attestations:
        ProgressiveVariableList<PayloadAttestation<E>, E::MaxPayloadAttestations>,
    pub parent_execution_requests: ExecutionRequestsGloas<E>,
}

#[derive(Debug, Clone, ssz_derive::Encode, ssz_derive::Decode, tree_hash_derive::TreeHash)]
#[tree_hash(
    struct_behaviour = "progressive_container",
    active_fields(1, 0, 1, 1, 1, 1, 0, 1, 1, 1, 1, 1, 1)
)]
pub struct BeaconBlockBodyEip8483Wire<E: EthSpec> {
    pub randao_reveal: Signature,
    pub graffiti: Graffiti,
    pub proposer_slashings: ProgressiveVariableList<ProposerSlashingBase, E::MaxProposerSlashings>,
    pub attester_slashings:
        ProgressiveVariableList<AttesterSlashingGloas<E>, E::MaxAttesterSlashingsElectra>,
    pub attestations: ProgressiveVariableList<AttestationGloas<E>, E::MaxAttestationsElectra>,
    pub voluntary_exits: ProgressiveVariableList<SignedVoluntaryExit, E::MaxVoluntaryExits>,
    pub sync_aggregate: SyncAggregate<E>,
    pub bls_to_execution_changes:
        ProgressiveVariableList<SignedBlsToExecutionChange, E::MaxBlsToExecutionChanges>,
    pub signed_execution_payload_bid: SignedExecutionPayloadBidGloas<E>,
    pub payload_attestations:
        ProgressiveVariableList<PayloadAttestation<E>, E::MaxPayloadAttestations>,
    pub parent_execution_requests: ExecutionRequestsEip8483Wire<E>,
}

#[derive(Debug, Clone, ssz_derive::Encode, ssz_derive::Decode, tree_hash_derive::TreeHash)]
#[tree_hash(
    struct_behaviour = "progressive_container",
    active_fields(1, 0, 1, 1, 1, 1, 0, 0, 0, 0, 1, 0, 1, 1)
)]
pub struct BeaconBlockBodyPqWire<E: EthSpec> {
    pub randao_reveal: VrfProof,
    pub graffiti: Graffiti,
    pub proposer_slashings: ProgressiveVariableList<ProposerSlashingPq, E::MaxProposerSlashings>,
    pub attester_slashings:
        ProgressiveVariableList<AttesterSlashingPqWire<E>, E::MaxAttesterSlashingsElectra>,
    pub attestations: ProgressiveVariableList<AttestationPq<E>, E::MaxAttestationsPq>,
    pub signed_execution_payload_bid: SignedExecutionPayloadBidPq<E>,
    pub parent_execution_requests: ExecutionRequestsPqWire<E>,
    pub proof: AttestationProof<E>,
}

/// Current EIP-8483 keeps the seven-list commitment but raises the builder
/// registration decoder cap from the selected older profile's 16 to 1,024.
#[derive(
    Debug, Clone, ssz_derive::Encode, ssz_derive::Decode, tree_hash_derive::TreeHash, Default,
)]
#[tree_hash(
    struct_behaviour = "progressive_container",
    active_fields(1, 1, 1, 1, 1, 1, 1)
)]
pub struct ExecutionRequestsEip8483Wire<E: EthSpec> {
    pub deposits: ProgressiveVariableList<DepositRequest>,
    pub withdrawals: ProgressiveVariableList<WithdrawalRequest, E::MaxWithdrawalRequestsPerPayload>,
    pub consolidations:
        ProgressiveVariableList<ConsolidationRequest, E::MaxConsolidationRequestsPerPayload>,
    pub builder_deposits:
        ProgressiveVariableList<BuilderDepositRequest, E::MaxBuilderDepositRequestsPerPayload>,
    pub builder_exits:
        ProgressiveVariableList<BuilderExitRequest, E::MaxBuilderExitRequestsPerPayload>,
    pub validator_pq_registrations:
        ProgressiveVariableList<crate::ValidatorPqRegistrationRequest, typenum::U1024>,
    pub builder_pq_registrations:
        ProgressiveVariableList<crate::BuilderPqRegistrationRequest, typenum::U1024>,
}

#[derive(
    Debug, Clone, ssz_derive::Encode, ssz_derive::Decode, tree_hash_derive::TreeHash, Default,
)]
#[tree_hash(
    struct_behaviour = "progressive_container",
    active_fields(1, 1, 1, 1, 1, 1, 1, 1, 1, 1)
)]
pub struct ExecutionRequestsPqWire<E: EthSpec> {
    pub deposits: ProgressiveVariableList<DepositRequest>,
    pub withdrawals: ProgressiveVariableList<WithdrawalRequest, E::MaxWithdrawalRequestsPerPayload>,
    pub consolidations:
        ProgressiveVariableList<ConsolidationRequest, E::MaxConsolidationRequestsPerPayload>,
    pub builder_deposits:
        ProgressiveVariableList<BuilderDepositRequest, E::MaxBuilderDepositRequestsPerPayload>,
    pub builder_exits:
        ProgressiveVariableList<BuilderExitRequest, E::MaxBuilderExitRequestsPerPayload>,
    pub validator_pq_registrations:
        ProgressiveVariableList<crate::ValidatorPqRegistrationRequest, typenum::U1024>,
    pub builder_pq_registrations:
        ProgressiveVariableList<crate::BuilderPqRegistrationRequest, typenum::U1024>,
    pub validator_preregistrations: ProgressiveVariableList<
        ValidatorPreregistrationRequest,
        E::MaxValidatorPreregistrationRequestsPerPayload,
    >,
    pub builder_preregistrations: ProgressiveVariableList<
        BuilderPreregistrationRequest,
        E::MaxBuilderPreregistrationRequestsPerPayload,
    >,
    pub voluntary_exits:
        ProgressiveVariableList<VoluntaryExitRequest, E::MaxVoluntaryExitRequestsPerPayload>,
}

#[derive(Debug, Clone, ssz_derive::Encode, ssz_derive::Decode, tree_hash_derive::TreeHash)]
#[tree_hash(struct_behaviour = "progressive_container", active_fields(1, 1, 0, 1))]
pub struct IndexedAttestationPqWire<E: EthSpec> {
    pub attesting_indices: ProgressiveVariableList<u64, E::MaxValidatorsPerSlot>,
    pub data: AttestationData,
    pub proof: AttestationProof<E>,
}

#[derive(Debug, Clone, ssz_derive::Encode, ssz_derive::Decode, tree_hash_derive::TreeHash)]
pub struct AttesterSlashingPqWire<E: EthSpec> {
    pub attestation_1: IndexedAttestationPqWire<E>,
    pub attestation_2: IndexedAttestationPqWire<E>,
}

#[cfg(test)]
mod registration_limit_tests {
    use super::*;
    use ssz::{Decode, Encode};
    use tree_hash::TreeHash;

    #[test]
    fn selected_and_current_registration_limits_preserve_distinct_profiles() {
        macro_rules! check {
            ($count:literal) => {{
                let bytes = include_bytes!(concat!(
                    "../../tests/fixtures/eip8483-caps-2f2bf7128c/builders-",
                    stringify!($count),
                    ".ssz"
                ));
                let root = include_str!(concat!(
                    "../../tests/fixtures/eip8483-caps-2f2bf7128c/builders-",
                    stringify!($count),
                    ".root"
                ));
                let current =
                    ExecutionRequestsEip8483Wire::<MinimalEthSpec>::from_ssz_bytes(bytes).unwrap();
                assert_eq!(current.builder_pq_registrations.len(), $count);
                assert_eq!(current.as_ssz_bytes(), bytes);
                assert_eq!(
                    current.tree_hash_root(),
                    root.trim().parse::<Hash256>().unwrap()
                );
                let selected = ExecutionRequestsEip8483::<MinimalEthSpec>::from_ssz_bytes(bytes);
                if current.builder_pq_registrations.len() == 16 {
                    let selected = selected.unwrap();
                    assert_eq!(selected.as_ssz_bytes(), bytes);
                    assert_eq!(selected.tree_hash_root(), current.tree_hash_root());
                } else {
                    assert!(selected.is_err());
                }
            }};
        }
        check!(16);
        check!(17);
        check!(1024);
        let invalid = include_bytes!(
            "../../tests/fixtures/eip8483-caps-2f2bf7128c/builders-1025.invalid.ssz"
        );
        assert!(ExecutionRequestsEip8483Wire::<MinimalEthSpec>::from_ssz_bytes(invalid).is_err());
        assert!(ExecutionRequestsEip8483::<MinimalEthSpec>::from_ssz_bytes(invalid).is_err());
    }
}
