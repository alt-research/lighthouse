//! The pre-PQ registry record. Its BLS key is part of the consensus value, never a cache.
use crate::{Address, Builder, Epoch, Hash256, compute_legacy_xmss_pubkey};
use bls::PublicKeyBytes;
use context_deserialize::context_deserialize;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use ssz::{Decode, DecodeError, Encode};
use std::ops::{Deref, DerefMut};
use tree_hash::{PackedEncoding, TreeHash, TreeHashType};

#[derive(Debug, Clone, PartialEq, Eq)]
#[context_deserialize(crate::ForkName)]
pub struct LegacyBuilder {
    pubkey: PublicKeyBytes,
    value: Builder,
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
    #[serde(with = "serde_utils::quoted_u8")]
    version: u8,
    execution_address: Address,
    #[serde(with = "serde_utils::quoted_u64")]
    balance: u64,
    deposit_epoch: Epoch,
    withdrawable_epoch: Epoch,
}

impl LegacyBuilder {
    pub fn new(pubkey: PublicKeyBytes, value: Builder) -> Self {
        let mut value = value;
        value.pubkey = compute_legacy_xmss_pubkey(&pubkey);
        Self { pubkey, value }
    }

    pub fn bls_pubkey(&self) -> &PublicKeyBytes {
        &self.pubkey
    }
    fn wire(&self) -> Wire {
        Wire {
            pubkey: self.pubkey,
            version: self.value.version,
            execution_address: self.value.execution_address,
            balance: self.value.balance,
            deposit_epoch: self.value.deposit_epoch,
            withdrawable_epoch: self.value.withdrawable_epoch,
        }
    }
}
impl From<Wire> for LegacyBuilder {
    fn from(wire: Wire) -> Self {
        let value = Builder {
            pubkey: compute_legacy_xmss_pubkey(&wire.pubkey),
            version: wire.version,
            execution_address: wire.execution_address,
            balance: wire.balance,
            deposit_epoch: wire.deposit_epoch,
            withdrawable_epoch: wire.withdrawable_epoch,
        };
        Self {
            pubkey: wire.pubkey,
            value,
        }
    }
}
impl Deref for LegacyBuilder {
    type Target = Builder;
    fn deref(&self) -> &Builder {
        &self.value
    }
}
impl DerefMut for LegacyBuilder {
    fn deref_mut(&mut self) -> &mut Builder {
        &mut self.value
    }
}
impl Serialize for LegacyBuilder {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.wire().serialize(serializer)
    }
}
impl<'de> Deserialize<'de> for LegacyBuilder {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        Wire::deserialize(deserializer).map(Into::into)
    }
}
impl Encode for LegacyBuilder {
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
impl Decode for LegacyBuilder {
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
impl TreeHash for LegacyBuilder {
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

impl crate::state::registry::LegacyRecord<Builder> for LegacyBuilder {
    fn view(&self) -> &Builder {
        &self.value
    }
    fn view_mut(&mut self) -> &mut Builder {
        &mut self.value
    }
}
impl From<LegacyBuilder> for crate::state::registry::RegistryEntry<LegacyBuilder, Builder> {
    fn from(v: LegacyBuilder) -> Self {
        Self::Legacy(v)
    }
}
impl From<Builder> for crate::state::registry::RegistryEntry<LegacyBuilder, Builder> {
    fn from(v: Builder) -> Self {
        Self::Pq(v)
    }
}
