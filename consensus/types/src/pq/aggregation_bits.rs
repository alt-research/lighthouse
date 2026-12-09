//! Native PQ's bounded bitlist retains progressive hashing, not fixed-depth
//! BitList hashing. The bound changes admission, never valid wire bytes/roots.
use crate::EthSpec;
use serde::{Deserialize, Serialize};
use ssz::{BitfieldError, ProgressiveBitList};
use ssz_derive::{Decode, Encode};
use ssz_types::BitList;
use std::{
    hash::{Hash, Hasher},
    ops::{Deref, DerefMut},
};
use tree_hash::{Hash256, PackedEncoding, ProgressiveMerkleHasher, TreeHash, TreeHashType};

#[derive(Clone, Debug, Serialize, Deserialize, Encode, Decode)]
#[serde(transparent, bound = "E: EthSpec")]
#[ssz(struct_behaviour = "transparent")]
pub struct PqAggregationBits<E: EthSpec>(BitList<E::MaxValidatorsPerSlotPq>);

impl<E: EthSpec> PqAggregationBits<E> {
    pub fn with_capacity(length: usize) -> Result<Self, BitfieldError> {
        BitList::with_capacity(length).map(Self)
    }

    pub fn from_progressive(bits: ProgressiveBitList) -> Result<Self, BitfieldError> {
        BitList::from_bytes(bits.into_bytes()).map(Self)
    }

    pub fn into_progressive(self) -> ProgressiveBitList {
        ProgressiveBitList::from_bytes(self.0.into_bytes())
            .expect("bounded canonical bitlist is a canonical progressive bitlist")
    }
}

impl<E: EthSpec> Default for PqAggregationBits<E> {
    fn default() -> Self {
        Self::with_capacity(0).expect("zero bits fit the native bound")
    }
}
impl<E: EthSpec> Deref for PqAggregationBits<E> {
    type Target = BitList<E::MaxValidatorsPerSlotPq>;
    fn deref(&self) -> &Self::Target {
        &self.0
    }
}
impl<E: EthSpec> DerefMut for PqAggregationBits<E> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}
impl<E: EthSpec> PartialEq for PqAggregationBits<E> {
    fn eq(&self, other: &Self) -> bool {
        self.0 == other.0
    }
}
impl<E: EthSpec> Eq for PqAggregationBits<E> {}
impl<E: EthSpec> Hash for PqAggregationBits<E> {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.0.hash(state);
    }
}
impl<E: EthSpec> TreeHash for PqAggregationBits<E> {
    fn tree_hash_type() -> TreeHashType {
        TreeHashType::List
    }
    fn tree_hash_packed_encoding(&self) -> PackedEncoding {
        unreachable!("native aggregation bits are not packed")
    }
    fn tree_hash_packing_factor() -> usize {
        unreachable!("native aggregation bits are not packed")
    }
    fn tree_hash_root(&self) -> Hash256 {
        if self.is_empty() {
            return tree_hash::mix_in_length(&Hash256::ZERO, 0);
        }
        let mut hasher = ProgressiveMerkleHasher::new();
        hasher
            .write(self.as_slice())
            .expect("progressive hasher has no leaf limit");
        let root = hasher
            .finish()
            .expect("progressive hasher has no leaf limit");
        tree_hash::mix_in_length(&root, self.len())
    }
}
#[cfg(feature = "arbitrary")]
impl<'a, E: EthSpec> arbitrary::Arbitrary<'a> for PqAggregationBits<E> {
    fn arbitrary(input: &mut arbitrary::Unstructured<'a>) -> arbitrary::Result<Self> {
        <BitList<E::MaxValidatorsPerSlotPq> as arbitrary::Arbitrary>::arbitrary(input).map(Self)
    }
}
