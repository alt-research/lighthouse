//! Private builder-selection sidecar for our independent PQ/8288 genesis.
//! Neither this message nor its domain is an upstream consensus assignment.
//! Decoding and structural checks grant no IL, builder or execution authority.
use crate::{
    EthSpec, ExecutionPayloadBidGloas, ForkData, Hash256, InclusionListCommittee, SignedRoot, Slot,
    XmssSignatureV022,
};
use serde::{Deserialize, Serialize};
use ssz_derive::{Decode, Encode};
use ssz_types::{BitVector, FixedVector};
use tree_hash::TreeHash;
use tree_hash_derive::TreeHash;
use typenum::U16;

/// Private domain prefix, deliberately outside the upstream Domain enum.
pub const NATIVE_IL_COVERAGE_DOMAIN_8288: [u8; 4] = [0x82, 0x88, 0x0c, 0x01];
pub const MAX_NATIVE_IL_COVERAGE_BYTES: usize = 642 + 1556;

/// Roots are unsigned inclusion-list *message* roots in committee order.
/// A validator repeated in the committee must have identical bits and roots.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Encode, Decode, TreeHash)]
#[serde(deny_unknown_fields)]
pub struct NativeILCoverage8288 {
    pub slot: Slot,
    #[serde(with = "serde_utils::quoted_u64")]
    pub proposer_index: u64,
    #[serde(with = "serde_utils::quoted_u64")]
    pub builder_index: u64,
    pub parent_block_root: Hash256,
    pub bid_root: Hash256,
    pub inclusion_list_slot: Slot,
    pub dependent_root: Hash256,
    pub committee_bits: BitVector<U16>,
    pub inclusion_list_roots: FixedVector<Hash256, U16>,
}
impl SignedRoot for NativeILCoverage8288 {}

impl NativeILCoverage8288 {
    pub fn validate_shape(&self) -> Result<(), &'static str> {
        if self.slot == Slot::new(0)
            || self.inclusion_list_slot.as_u64().checked_add(1) != Some(self.slot.as_u64())
        {
            return Err("coverage must describe the previous-slot inclusion lists");
        }
        if self.bid_root == Hash256::ZERO {
            return Err("coverage requires a complete unsigned bid root");
        }
        for (index, root) in self.inclusion_list_roots.iter().enumerate() {
            let included = self
                .committee_bits
                .get(index)
                .map_err(|_| "coverage committee width")?;
            if included == (*root == Hash256::ZERO) {
                return Err("coverage bits and nonzero unsigned roots disagree");
            }
        }
        Ok(())
    }

    pub fn validate_committee<E: EthSpec>(
        &self,
        committee: &InclusionListCommittee<E>,
    ) -> Result<(), &'static str> {
        self.validate_shape()?;
        if committee.len() != self.inclusion_list_roots.len() {
            return Err("coverage committee width");
        }
        let mut seen = std::collections::BTreeMap::new();
        for (position, validator) in committee.iter().enumerate() {
            let root = self
                .inclusion_list_roots
                .get(position)
                .ok_or("coverage committee root")?;
            if seen
                .insert(validator, root)
                .is_some_and(|previous| previous != root)
            {
                return Err("coverage disagrees across duplicate committee positions");
            }
        }
        Ok(())
    }

    /// Binding only. The bid's native signature and current parent-branch
    /// conditions must be independently verified before selection.
    pub fn matches_bid<E: EthSpec>(&self, bid: &ExecutionPayloadBidGloas<E>) -> bool {
        self.slot == bid.slot
            && self.builder_index == bid.builder_index
            && self.parent_block_root == bid.parent_block_root
            && self.bid_root == bid.tree_hash_root()
    }

    pub fn private_domain(fork_version: [u8; 4], genesis_validators_root: Hash256) -> Hash256 {
        let fork_root = ForkData {
            current_version: fork_version,
            genesis_validators_root,
        }
        .tree_hash_root();
        let mut bytes = [0u8; 32];
        bytes[..4].copy_from_slice(&NATIVE_IL_COVERAGE_DOMAIN_8288);
        bytes[4..].copy_from_slice(&fork_root.as_slice()[..28]);
        Hash256::from(bytes)
    }

    pub fn private_signing_root(
        &self,
        fork_version: [u8; 4],
        genesis_validators_root: Hash256,
    ) -> Hash256 {
        self.signing_root(Self::private_domain(fork_version, genesis_validators_root))
    }

    /// Claimed roots are untrusted until the complete-package gateway imports
    /// them. Order is stable and repeated committee positions are requested once.
    pub fn claimed_roots(&self) -> Vec<Hash256> {
        let mut roots = Vec::new();
        for root in self
            .inclusion_list_roots
            .iter()
            .filter(|root| **root != Hash256::ZERO)
        {
            if !roots.contains(root) {
                roots.push(*root);
            }
        }
        roots
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Encode, Decode, TreeHash)]
#[serde(deny_unknown_fields)]
pub struct SignedNativeILCoverage8288 {
    pub message: NativeILCoverage8288,
    pub signature: XmssSignatureV022,
}

#[cfg(test)]
mod tests {
    use super::*;
    use ssz::{Decode, Encode};

    fn coverage() -> NativeILCoverage8288 {
        NativeILCoverage8288 {
            slot: Slot::new(2),
            proposer_index: 4,
            builder_index: 5,
            parent_block_root: Hash256::repeat_byte(1),
            bid_root: Hash256::repeat_byte(2),
            inclusion_list_slot: Slot::new(1),
            dependent_root: Hash256::repeat_byte(3),
            committee_bits: Default::default(),
            inclusion_list_roots: Default::default(),
        }
    }
    #[test]
    fn native_il_coverage_matches_independent_private_signing_oracle() {
        let vector: serde_json::Value = serde_json::from_str(include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../testing/private-native-coverage/vector.json"
        )))
        .unwrap();
        let message: NativeILCoverage8288 =
            serde_json::from_value(vector["message"].clone()).unwrap();
        let decode = |name: &str| {
            hex::decode(vector[name].as_str().unwrap().strip_prefix("0x").unwrap()).unwrap()
        };
        assert_eq!(message.as_ssz_bytes(), decode("message_ssz"));
        assert_eq!(message.tree_hash_root().as_slice(), decode("message_root"));
        let version: [u8; 4] = decode("fork_version").try_into().unwrap();
        let genesis = Hash256::from_slice(&decode("genesis_validators_root"));
        assert_eq!(
            NativeILCoverage8288::private_domain(version, genesis).as_slice(),
            decode("domain")
        );
        assert_eq!(
            message.private_signing_root(version, genesis).as_slice(),
            decode("signing_root")
        );
    }

    #[test]
    fn native_il_coverage_fixed_private_wire_and_bid_binding() {
        let mut message = coverage();
        let bid = ExecutionPayloadBidGloas::<crate::MinimalEthSpec> {
            slot: message.slot,
            builder_index: message.builder_index,
            parent_block_root: message.parent_block_root,
            ..Default::default()
        };
        message.bid_root = bid.tree_hash_root();
        assert!(message.matches_bid(&bid));
        let mut different = bid.clone();
        different.value = 1;
        assert!(!message.matches_bid(&different));
        let signed = SignedNativeILCoverage8288 {
            message: message.clone(),
            signature: XmssSignatureV022::empty(),
        };
        assert_eq!(message.ssz_bytes_len(), 642);
        assert_eq!(signed.ssz_bytes_len(), MAX_NATIVE_IL_COVERAGE_BYTES);
        assert_eq!(
            SignedNativeILCoverage8288::from_ssz_bytes(&signed.as_ssz_bytes()).unwrap(),
            signed
        );
        let json = serde_json::to_string(&signed).unwrap();
        assert_eq!(
            serde_json::from_str::<SignedNativeILCoverage8288>(&json).unwrap(),
            signed
        );
        for bytes in [
            vec![],
            vec![0; MAX_NATIVE_IL_COVERAGE_BYTES - 1],
            vec![0; MAX_NATIVE_IL_COVERAGE_BYTES + 1],
        ] {
            assert!(SignedNativeILCoverage8288::from_ssz_bytes(&bytes).is_err());
        }
        let root = message.private_signing_root([0x82, 0x88, 0, 4], Hash256::repeat_byte(7));
        assert_ne!(
            root,
            message.private_signing_root([0x82, 0x88, 0, 3], Hash256::repeat_byte(7))
        );
        assert_ne!(
            root,
            message.private_signing_root([0x82, 0x88, 0, 4], Hash256::repeat_byte(8))
        );
    }

    #[test]
    fn native_il_coverage_scope_duplicate_positions_and_unsigned_roots() {
        let mut message = coverage();
        assert!(message.validate_shape().is_ok());
        message.inclusion_list_slot = Slot::new(2);
        assert!(message.validate_shape().is_err());
        message.inclusion_list_slot = Slot::new(1);
        message.committee_bits.set(0, true).unwrap();
        assert!(message.validate_shape().is_err());
        message.inclusion_list_roots[0] = Hash256::repeat_byte(9);
        assert!(message.validate_shape().is_ok());
        let committee: InclusionListCommittee<crate::MinimalEthSpec> =
            vec![4; 16].try_into().unwrap();
        assert!(
            message
                .validate_committee::<crate::MinimalEthSpec>(&committee)
                .is_err()
        );
        message.inclusion_list_roots = vec![Hash256::repeat_byte(9); 16].try_into().unwrap();
        message.committee_bits = BitVector::from_ssz_bytes(&[255, 255]).unwrap();
        assert!(
            message
                .validate_committee::<crate::MinimalEthSpec>(&committee)
                .is_ok()
        );
        assert_eq!(message.claimed_roots(), vec![Hash256::repeat_byte(9)]);
        message.committee_bits.set(15, false).unwrap();
        assert!(message.validate_shape().is_err());
        message.inclusion_list_roots[15] = Hash256::ZERO;
        assert!(
            message
                .validate_committee::<crate::MinimalEthSpec>(&committee)
                .is_err()
        );
    }
}
