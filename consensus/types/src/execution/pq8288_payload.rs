//! Explicit private extension of the fe2a31bd Gloas payload. The old 19-field
//! bytes and roots are preserved; private payloads append one bounded ByteList.
use super::execution_payload::{
    BlockAccessList, ExecutionPayloadGloas, ProgressiveTransactions, ProgressiveWithdrawals,
};
use crate::{Address, EthSpec, ExecutionBlockHash, Hash256, Slot, Uint256};
use ssz::{Decode, Encode};
use ssz_derive::{Decode, Encode};
use ssz_types::{FixedVector, VariableList};
use tree_hash::{PackedEncoding, TreeHash, TreeHashType};
use tree_hash_derive::TreeHash;
use typenum::Unsigned;

pub type DependencyProof8288 = VariableList<u8, typenum::U1048576>;

#[derive(Decode)]
struct LegacyOwned<E: EthSpec> {
    parent_hash: ExecutionBlockHash,
    fee_recipient: Address,
    state_root: Hash256,
    receipts_root: Hash256,
    logs_bloom: FixedVector<u8, E::BytesPerLogsBloom>,
    prev_randao: Hash256,
    block_number: u64,
    gas_limit: u64,
    gas_used: u64,
    timestamp: u64,
    extra_data: VariableList<u8, E::MaxExtraDataBytes>,
    base_fee_per_gas: Uint256,
    block_hash: ExecutionBlockHash,
    transactions: ProgressiveTransactions,
    withdrawals: ProgressiveWithdrawals<E>,
    blob_gas_used: u64,
    excess_blob_gas: u64,
    block_access_list: BlockAccessList,
    slot_number: Slot,
}

#[derive(Encode, TreeHash)]
#[tree_hash(
    struct_behaviour = "progressive_container",
    active_fields(1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1)
)]
struct LegacyBorrowed<'a, E: EthSpec> {
    parent_hash: &'a ExecutionBlockHash,
    fee_recipient: &'a Address,
    state_root: &'a Hash256,
    receipts_root: &'a Hash256,
    logs_bloom: &'a FixedVector<u8, E::BytesPerLogsBloom>,
    prev_randao: &'a Hash256,
    block_number: &'a u64,
    gas_limit: &'a u64,
    gas_used: &'a u64,
    timestamp: &'a u64,
    extra_data: &'a VariableList<u8, E::MaxExtraDataBytes>,
    base_fee_per_gas: &'a Uint256,
    block_hash: &'a ExecutionBlockHash,
    transactions: &'a ProgressiveTransactions,
    withdrawals: &'a ProgressiveWithdrawals<E>,
    blob_gas_used: &'a u64,
    excess_blob_gas: &'a u64,
    block_access_list: &'a BlockAccessList,
    slot_number: &'a Slot,
}

impl<'a, E: EthSpec> LegacyBorrowed<'a, E> {
    fn new(payload: &'a ExecutionPayloadGloas<E>) -> Self {
        Self {
            parent_hash: &payload.parent_hash,
            fee_recipient: &payload.fee_recipient,
            state_root: &payload.state_root,
            receipts_root: &payload.receipts_root,
            logs_bloom: &payload.logs_bloom,
            prev_randao: &payload.prev_randao,
            block_number: &payload.block_number,
            gas_limit: &payload.gas_limit,
            gas_used: &payload.gas_used,
            timestamp: &payload.timestamp,
            extra_data: &payload.extra_data,
            base_fee_per_gas: &payload.base_fee_per_gas,
            block_hash: &payload.block_hash,
            transactions: &payload.transactions,
            withdrawals: &payload.withdrawals,
            blob_gas_used: &payload.blob_gas_used,
            excess_blob_gas: &payload.excess_blob_gas,
            block_access_list: &payload.block_access_list,
            slot_number: &payload.slot_number,
        }
    }
}

impl<E: EthSpec> From<LegacyOwned<E>> for ExecutionPayloadGloas<E> {
    fn from(payload: LegacyOwned<E>) -> Self {
        Self {
            parent_hash: payload.parent_hash,
            fee_recipient: payload.fee_recipient,
            state_root: payload.state_root,
            receipts_root: payload.receipts_root,
            logs_bloom: payload.logs_bloom,
            prev_randao: payload.prev_randao,
            block_number: payload.block_number,
            gas_limit: payload.gas_limit,
            gas_used: payload.gas_used,
            timestamp: payload.timestamp,
            extra_data: payload.extra_data,
            base_fee_per_gas: payload.base_fee_per_gas,
            block_hash: payload.block_hash,
            transactions: payload.transactions,
            withdrawals: payload.withdrawals,
            blob_gas_used: payload.blob_gas_used,
            excess_blob_gas: payload.excess_blob_gas,
            block_access_list: payload.block_access_list,
            slot_number: payload.slot_number,
            dependency_proof: None,
        }
    }
}

#[derive(Decode)]
struct PrivateOwned<E: EthSpec> {
    parent_hash: ExecutionBlockHash,
    fee_recipient: Address,
    state_root: Hash256,
    receipts_root: Hash256,
    logs_bloom: FixedVector<u8, E::BytesPerLogsBloom>,
    prev_randao: Hash256,
    block_number: u64,
    gas_limit: u64,
    gas_used: u64,
    timestamp: u64,
    extra_data: VariableList<u8, E::MaxExtraDataBytes>,
    base_fee_per_gas: Uint256,
    block_hash: ExecutionBlockHash,
    transactions: ProgressiveTransactions,
    withdrawals: ProgressiveWithdrawals<E>,
    blob_gas_used: u64,
    excess_blob_gas: u64,
    block_access_list: BlockAccessList,
    slot_number: Slot,
    dependency_proof: DependencyProof8288,
}

#[derive(Encode, TreeHash)]
#[tree_hash(
    struct_behaviour = "progressive_container",
    active_fields(1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1)
)]
struct PrivateBorrowed<'a, E: EthSpec> {
    parent_hash: &'a ExecutionBlockHash,
    fee_recipient: &'a Address,
    state_root: &'a Hash256,
    receipts_root: &'a Hash256,
    logs_bloom: &'a FixedVector<u8, E::BytesPerLogsBloom>,
    prev_randao: &'a Hash256,
    block_number: &'a u64,
    gas_limit: &'a u64,
    gas_used: &'a u64,
    timestamp: &'a u64,
    extra_data: &'a VariableList<u8, E::MaxExtraDataBytes>,
    base_fee_per_gas: &'a Uint256,
    block_hash: &'a ExecutionBlockHash,
    transactions: &'a ProgressiveTransactions,
    withdrawals: &'a ProgressiveWithdrawals<E>,
    blob_gas_used: &'a u64,
    excess_blob_gas: &'a u64,
    block_access_list: &'a BlockAccessList,
    slot_number: &'a Slot,
    dependency_proof: &'a DependencyProof8288,
}

impl<'a, E: EthSpec> PrivateBorrowed<'a, E> {
    fn new(payload: &'a ExecutionPayloadGloas<E>, proof: &'a DependencyProof8288) -> Self {
        Self {
            parent_hash: &payload.parent_hash,
            fee_recipient: &payload.fee_recipient,
            state_root: &payload.state_root,
            receipts_root: &payload.receipts_root,
            logs_bloom: &payload.logs_bloom,
            prev_randao: &payload.prev_randao,
            block_number: &payload.block_number,
            gas_limit: &payload.gas_limit,
            gas_used: &payload.gas_used,
            timestamp: &payload.timestamp,
            extra_data: &payload.extra_data,
            base_fee_per_gas: &payload.base_fee_per_gas,
            block_hash: &payload.block_hash,
            transactions: &payload.transactions,
            withdrawals: &payload.withdrawals,
            blob_gas_used: &payload.blob_gas_used,
            excess_blob_gas: &payload.excess_blob_gas,
            block_access_list: &payload.block_access_list,
            slot_number: &payload.slot_number,
            dependency_proof: proof,
        }
    }
}

impl<E: EthSpec> From<PrivateOwned<E>> for ExecutionPayloadGloas<E> {
    fn from(payload: PrivateOwned<E>) -> Self {
        Self {
            parent_hash: payload.parent_hash,
            fee_recipient: payload.fee_recipient,
            state_root: payload.state_root,
            receipts_root: payload.receipts_root,
            logs_bloom: payload.logs_bloom,
            prev_randao: payload.prev_randao,
            block_number: payload.block_number,
            gas_limit: payload.gas_limit,
            gas_used: payload.gas_used,
            timestamp: payload.timestamp,
            extra_data: payload.extra_data,
            base_fee_per_gas: payload.base_fee_per_gas,
            block_hash: payload.block_hash,
            transactions: payload.transactions,
            withdrawals: payload.withdrawals,
            blob_gas_used: payload.blob_gas_used,
            excess_blob_gas: payload.excess_blob_gas,
            block_access_list: payload.block_access_list,
            slot_number: payload.slot_number,
            dependency_proof: Some(payload.dependency_proof),
        }
    }
}

impl<E: EthSpec> Encode for ExecutionPayloadGloas<E> {
    fn is_ssz_fixed_len() -> bool {
        false
    }
    fn ssz_bytes_len(&self) -> usize {
        match &self.dependency_proof {
            Some(proof) => PrivateBorrowed::new(self, proof).ssz_bytes_len(),
            None => LegacyBorrowed::new(self).ssz_bytes_len(),
        }
    }
    fn ssz_append(&self, buffer: &mut Vec<u8>) {
        match &self.dependency_proof {
            Some(proof) => PrivateBorrowed::new(self, proof).ssz_append(buffer),
            None => LegacyBorrowed::new(self).ssz_append(buffer),
        }
    }
}
impl<E: EthSpec> Decode for ExecutionPayloadGloas<E> {
    fn is_ssz_fixed_len() -> bool {
        false
    }
    fn from_ssz_bytes(bytes: &[u8]) -> Result<Self, ssz::DecodeError> {
        // extra_data is the first variable field. Canonical offsets distinguish the
        // schemas without a union selector or an ambiguous fallback decoder.
        let offset_position = 180usize.saturating_add(E::BytesPerLogsBloom::to_usize());
        let end = offset_position.saturating_add(4);
        let encoded_offset = bytes.get(offset_position..end).ok_or_else(|| {
            ssz::DecodeError::BytesInvalid("PQ8288 payload lacks first offset".into())
        })?;
        let offset = u32::from_ssz_bytes(encoded_offset)?;
        let legacy_fixed = 284u32.saturating_add(E::BytesPerLogsBloom::to_u32());
        if offset == legacy_fixed {
            LegacyOwned::<E>::from_ssz_bytes(bytes).map(Into::into)
        } else if offset == legacy_fixed.saturating_add(4) {
            PrivateOwned::<E>::from_ssz_bytes(bytes).map(Into::into)
        } else {
            Err(ssz::DecodeError::BytesInvalid(
                "noncanonical PQ8288/legacy payload fixed section".into(),
            ))
        }
    }
}
impl<E: EthSpec> TreeHash for ExecutionPayloadGloas<E> {
    fn tree_hash_type() -> TreeHashType {
        TreeHashType::Container
    }
    fn tree_hash_packed_encoding(&self) -> PackedEncoding {
        LegacyBorrowed::new(self).tree_hash_packed_encoding()
    }
    fn tree_hash_packing_factor() -> usize {
        LegacyBorrowed::<E>::tree_hash_packing_factor()
    }
    fn tree_hash_root(&self) -> Hash256 {
        match &self.dependency_proof {
            Some(proof) => PrivateBorrowed::new(self, proof).tree_hash_root(),
            None => LegacyBorrowed::new(self).tree_hash_root(),
        }
    }
}

pub mod optional_proof_json {
    use super::DependencyProof8288;
    use serde::{Deserialize, Deserializer, Serializer};
    pub fn serialize<S: Serializer>(
        proof: &Option<DependencyProof8288>,
        serializer: S,
    ) -> Result<S::Ok, S::Error> {
        match proof {
            Some(proof) => serializer
                .serialize_str(&format!("0x{}", hex::encode(std::ops::Deref::deref(proof)))),
            None => serializer.serialize_none(),
        }
    }
    pub fn deserialize<'de, D: Deserializer<'de>>(
        deserializer: D,
    ) -> Result<Option<DependencyProof8288>, D::Error> {
        let encoded = Option::<String>::deserialize(deserializer)?;
        encoded
            .map(|value| {
                let value = value
                    .strip_prefix("0x")
                    .ok_or_else(|| serde::de::Error::custom("dependency_proof requires 0x DATA"))?;
                if value.len() > 2usize.saturating_mul(1_048_576) {
                    return Err(serde::de::Error::custom("dependency_proof exceeds 1 MiB"));
                }
                let bytes = hex::decode(value).map_err(serde::de::Error::custom)?;
                DependencyProof8288::new(bytes).map_err(serde::de::Error::custom)
            })
            .transpose()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        ConsensusProfile, CurrentEnvelopeAuth, Epoch, ExecutionPayloadBody,
        ExecutionPayloadEnvelopePqCurrent, ForkName, MainnetEthSpec, MinimalEthSpec,
        SignedExecutionPayloadEnvelope, SignedExecutionPayloadEnvelopePqCurrent,
        SignedExecutionPayloadEnvelopeSummary, XmssSignature,
    };
    use std::path::PathBuf;

    fn check_vectors<E: EthSpec>(preset: &str) {
        let directory = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../state_processing/tests/fixtures/pq8288-genesis-private")
            .join(preset);
        for name in ["empty", "proof"] {
            for schema in ["legacy", "private"] {
                let stem = format!("{name}.{schema}");
                let bytes = std::fs::read(directory.join(format!("{stem}.ssz"))).unwrap();
                let root = std::fs::read_to_string(directory.join(format!("{stem}.root"))).unwrap();
                let payload = ExecutionPayloadGloas::<E>::from_ssz_bytes(&bytes).unwrap();
                assert_eq!(payload.as_ssz_bytes(), bytes);
                assert_eq!(
                    payload.tree_hash_root().as_slice(),
                    hex::decode(root.trim().trim_start_matches("0x")).unwrap()
                );
                assert_eq!(payload.dependency_proof.is_some(), schema == "private");
                let json = serde_json::to_value(&payload).unwrap();
                assert_eq!(json.get("dependency_proof").is_some(), schema == "private");
                assert_eq!(
                    serde_json::from_value::<ExecutionPayloadGloas<E>>(json).unwrap(),
                    payload
                );
            }
        }
        let legacy = ExecutionPayloadGloas::<E>::default();
        let mut private = legacy.clone();
        private.dependency_proof = Some(DependencyProof8288::empty());
        assert_ne!(private.tree_hash_root(), legacy.tree_hash_root());
        assert_eq!(
            private.as_ssz_bytes().len(),
            legacy.as_ssz_bytes().len() + 4
        );
        let mut malformed = private.as_ssz_bytes();
        let position = 180 + E::BytesPerLogsBloom::to_usize();
        malformed[position..position + 4].copy_from_slice(&u32::MAX.to_le_bytes());
        assert!(ExecutionPayloadGloas::<E>::from_ssz_bytes(&malformed).is_err());
        assert!(DependencyProof8288::new(vec![0; 1_048_577]).is_err());
    }

    #[test]
    fn private_8288_payload_matches_independent_mainnet_ssz_and_roots() {
        check_vectors::<MainnetEthSpec>("mainnet");
    }
    #[test]
    fn private_8288_payload_matches_independent_minimal_ssz_and_roots() {
        check_vectors::<MinimalEthSpec>("minimal");
    }

    #[test]
    fn private_8288_auth_retains_proof_after_shared_body_projection() {
        type E = MinimalEthSpec;
        for proof in [vec![], vec![1, 2, 3, 4]] {
            let mut message = ExecutionPayloadEnvelopePqCurrent::<E> {
                payload: ExecutionPayloadGloas::default(),
                execution_requests: Default::default(),
                builder_index: 0,
                beacon_block_root: Hash256::ZERO,
                parent_beacon_block_root: Hash256::ZERO,
            };
            message.payload.dependency_proof = Some(DependencyProof8288::new(proof).unwrap());
            let original = SignedExecutionPayloadEnvelope::PqCurrent(
                SignedExecutionPayloadEnvelopePqCurrent {
                    message,
                    signature: XmssSignature::empty(),
                },
            );
            let bytes = original.as_ssz_bytes();
            let root = original.tree_hash_root();
            let (projection, auth) = original.into_current_projection().unwrap();
            assert!(matches!(auth, CurrentEnvelopeAuth::Pq8288(_)));
            let stored = auth.as_ssz_bytes();
            assert_eq!(stored[0], 3);
            let auth = CurrentEnvelopeAuth::<E>::from_ssz_bytes(&stored).unwrap();
            let summary = SignedExecutionPayloadEnvelopeSummary::from(&projection);
            let body = ExecutionPayloadBody::from(&projection.message.payload);
            let projected = summary.into_envelope(body);
            assert!(projected.message.payload.dependency_proof.is_none());
            assert!(auth.matches_summary(&SignedExecutionPayloadEnvelopeSummary::from(&projected)));
            let restored = auth.restore(projected);
            assert_eq!(restored.as_ssz_bytes(), bytes);
            assert_eq!(restored.tree_hash_root(), root);
        }
    }

    #[test]
    fn private_8288_profile_requires_fresh_genesis_and_distinct_fork_version() {
        let mut spec = ForkName::PqCurrent.make_genesis_spec(MinimalEthSpec::default_spec());
        spec.consensus_profile = ConsensusProfile::Pq8288Genesis;
        spec.eip8483_fork_epoch = None;
        spec.pq_fork_version = [0x82, 0x88, 0, 1];
        spec.validate_consensus_profile().unwrap();
        let encoded = serde_json::to_string(&spec.consensus_profile).unwrap();
        assert_eq!(encoded, "\"pq8288-87000095-sighash-v1\"");
        spec.pq_fork_epoch = Some(Epoch::new(1));
        assert!(spec.validate_consensus_profile().is_err());
        spec.pq_fork_epoch = Some(Epoch::new(0));
        spec.pq_fork_version = [0xe0, 0, 0, 1];
        assert!(spec.validate_consensus_profile().is_err());
    }
}
