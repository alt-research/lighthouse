//! Private profile4 builder inputs. This operational snapshot does not change
//! native consensus schemas and grants no bid, material or execution authority.
use serde::{Deserialize, Serialize};
use ssz_types::{BitVector, FixedVector, VariableList, typenum::U16};
use types::{
    Address, ConsensusProfile, ExecutionBlockHash, Fork, Hash256, NativeInclusionMaterial8288,
    ProgressiveTransactions, Slot, Withdrawal, XmssPublicKey,
};

pub const MAX_NATIVE_BUILDER_INPUT_BYTES: usize = 64 * 1024 * 1024;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NativeBuilderObservedBid8288 {
    #[serde(with = "serde_utils::quoted_u64")]
    pub builder_index: u64,
    #[serde(with = "serde_utils::quoted_u64")]
    pub value_gwei: u64,
    pub bid_root: Hash256,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NativeBuilderInputs8288 {
    pub consensus_profile: ConsensusProfile,
    pub genesis_validators_root: Hash256,
    pub fork: Fork,
    pub slot: Slot,
    #[serde(with = "serde_utils::quoted_u64")]
    pub proposer_index: u64,
    #[serde(with = "serde_utils::quoted_u64")]
    pub builder_index: u64,
    pub builder_pubkey: XmssPublicKey,
    pub builder_execution_address: Address,
    pub builder_active: bool,
    #[serde(with = "serde_utils::quoted_u64")]
    pub builder_balance_gwei: u64,
    #[serde(with = "serde_utils::quoted_u64")]
    pub bid_value_gwei: u64,
    pub can_cover_bid: bool,
    pub parent_exits_builder: bool,
    pub builder_banned: bool,
    pub highest_bid: Option<NativeBuilderObservedBid8288>,
    pub parent_block_root: Hash256,
    pub parent_block_hash: ExecutionBlockHash,
    pub parent_is_full: bool,
    #[serde(with = "serde_utils::quoted_u64")]
    pub parent_gas_limit: u64,
    pub safe_block_hash: ExecutionBlockHash,
    pub finalized_block_hash: ExecutionBlockHash,
    #[serde(with = "serde_utils::quoted_u64")]
    pub timestamp: u64,
    pub prev_randao: Hash256,
    pub fee_recipient: Address,
    #[serde(with = "serde_utils::quoted_u64")]
    pub target_gas_limit: u64,
    pub withdrawals: Vec<Withdrawal>,
    pub inclusion_list_slot: Slot,
    pub dependent_root: Hash256,
    pub committee_bits: BitVector<U16>,
    pub inclusion_list_roots: FixedVector<Hash256, U16>,
    #[serde(with = "ssz_types::serde_utils::prog_list_of_hex_prog_var_list")]
    pub inclusion_list_transactions: ProgressiveTransactions,
    pub inclusion_list_materials: VariableList<NativeInclusionMaterial8288, U16>,
}

impl NativeBuilderInputs8288 {
    pub fn builder_eligible(&self) -> bool {
        self.builder_active
            && self.can_cover_bid
            && !self.parent_exits_builder
            && !self.builder_banned
    }
}

#[cfg(test)]
mod tests;
