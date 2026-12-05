//! The pre-PQ registry record. Its BLS key is part of the consensus value, never a cache.
use crate::{Epoch, Hash256, Validator, compute_legacy_xmss_pubkey};
use bls::PublicKeyBytes;
use context_deserialize::context_deserialize;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use ssz::{Decode, DecodeError, Encode};
use std::ops::{Deref, DerefMut};
use tree_hash::{PackedEncoding, TreeHash, TreeHashType};

#[derive(Debug, Clone, PartialEq, Eq)]
#[context_deserialize(crate::ForkName)]
pub struct LegacyValidator {
    pubkey: PublicKeyBytes,
    value: Validator,
}

// A separate fixed-size SSZ type keeps the old field order and root intact.
#[derive(
    Debug,
    Clone,
    Serialize,
    Deserialize,
    ssz_derive::Encode,
    ssz_derive::Decode,
    tree_hash_derive::TreeHash,
)]
struct Wire {
    pubkey: PublicKeyBytes,
    withdrawal_credentials: Hash256,
    #[serde(with = "serde_utils::quoted_u64")]
    effective_balance: u64,
    slashed: bool,
    activation_eligibility_epoch: Epoch,
    activation_epoch: Epoch,
    exit_epoch: Epoch,
    withdrawable_epoch: Epoch,
}

impl LegacyValidator {
    pub fn new(pubkey: PublicKeyBytes, value: Validator) -> Self {
        let mut value = value;
        value.pubkey = compute_legacy_xmss_pubkey(&pubkey);
        value.vrf_root = Hash256::ZERO;
        Self { pubkey, value }
    }

    pub fn bls_pubkey(&self) -> &PublicKeyBytes {
        &self.pubkey
    }
    fn wire(&self) -> Wire {
        Wire {
            pubkey: self.pubkey,
            withdrawal_credentials: self.value.withdrawal_credentials,
            effective_balance: self.value.effective_balance,
            slashed: self.value.slashed,
            activation_eligibility_epoch: self.value.activation_eligibility_epoch,
            activation_epoch: self.value.activation_epoch,
            exit_epoch: self.value.exit_epoch,
            withdrawable_epoch: self.value.withdrawable_epoch,
        }
    }
}
impl From<Wire> for LegacyValidator {
    fn from(wire: Wire) -> Self {
        let value = Validator {
            pubkey: compute_legacy_xmss_pubkey(&wire.pubkey),
            vrf_root: Hash256::ZERO,
            withdrawal_credentials: wire.withdrawal_credentials,
            effective_balance: wire.effective_balance,
            slashed: wire.slashed,
            activation_eligibility_epoch: wire.activation_eligibility_epoch,
            activation_epoch: wire.activation_epoch,
            exit_epoch: wire.exit_epoch,
            withdrawable_epoch: wire.withdrawable_epoch,
        };
        Self {
            pubkey: wire.pubkey,
            value,
        }
    }
}
impl Deref for LegacyValidator {
    type Target = Validator;
    fn deref(&self) -> &Validator {
        &self.value
    }
}
impl DerefMut for LegacyValidator {
    fn deref_mut(&mut self) -> &mut Validator {
        &mut self.value
    }
}
impl Serialize for LegacyValidator {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.wire().serialize(serializer)
    }
}
impl<'de> Deserialize<'de> for LegacyValidator {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        Wire::deserialize(deserializer).map(Into::into)
    }
}
impl Encode for LegacyValidator {
    fn is_ssz_fixed_len() -> bool {
        true
    }
    fn ssz_fixed_len() -> usize {
        <Wire as Encode>::ssz_fixed_len()
    }
    fn ssz_bytes_len(&self) -> usize {
        <Self as Encode>::ssz_fixed_len()
    }
    fn ssz_append(&self, buf: &mut Vec<u8>) {
        self.wire().ssz_append(buf);
    }
}
impl Decode for LegacyValidator {
    fn is_ssz_fixed_len() -> bool {
        true
    }
    fn ssz_fixed_len() -> usize {
        <Wire as Decode>::ssz_fixed_len()
    }
    fn from_ssz_bytes(bytes: &[u8]) -> Result<Self, DecodeError> {
        Wire::from_ssz_bytes(bytes).map(Into::into)
    }
}
impl TreeHash for LegacyValidator {
    fn tree_hash_type() -> TreeHashType {
        TreeHashType::Container
    }
    fn tree_hash_packed_encoding(&self) -> PackedEncoding {
        self.wire().tree_hash_packed_encoding()
    }
    fn tree_hash_packing_factor() -> usize {
        Wire::tree_hash_packing_factor()
    }
    fn tree_hash_root(&self) -> Hash256 {
        self.wire().tree_hash_root()
    }
}

impl crate::state::registry::LegacyRecord<Validator> for LegacyValidator {
    fn view(&self) -> &Validator {
        &self.value
    }
    fn view_mut(&mut self) -> &mut Validator {
        &mut self.value
    }
}
impl From<LegacyValidator> for crate::state::registry::RegistryEntry<LegacyValidator, Validator> {
    fn from(v: LegacyValidator) -> Self {
        Self::Legacy(v)
    }
}
impl From<Validator> for crate::state::registry::RegistryEntry<LegacyValidator, Validator> {
    fn from(v: Validator) -> Self {
        Self::Pq(v)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn legacy_validator_retains_full_key_and_exact_fixed_wire() {
        let key = bls::Keypair::random().pk.compress();
        let value = Validator {
            effective_balance: 32_000_000_000,
            ..Validator::default()
        };
        let legacy = LegacyValidator::new(key, value);
        let bytes = legacy.as_ssz_bytes();
        assert_eq!(bytes.len(), 121);
        assert_eq!(&bytes[..48], key.as_serialized());
        let decoded = LegacyValidator::from_ssz_bytes(&bytes).unwrap();
        assert_eq!(decoded.bls_pubkey(), &key);
        assert_eq!(decoded.as_ssz_bytes(), bytes);
        assert_eq!(<Validator as Encode>::ssz_fixed_len(), 137);
        let root = legacy.tree_hash_root();
        let mut changed_view = legacy.clone();
        changed_view.value.pubkey = [42; 32].into();
        changed_view.vrf_root = Hash256::with_last_byte(7);
        assert_eq!(changed_view.as_ssz_bytes(), bytes);
        assert_eq!(changed_view.tree_hash_root(), root);
        changed_view.effective_balance += 1;
        assert_ne!(changed_view.tree_hash_root(), root);
        let json = serde_json::to_value(&legacy).unwrap();
        assert_eq!(json["pubkey"].as_str().unwrap().len(), 98);
        assert!(json.get("vrf_root").is_none());
    }
}
