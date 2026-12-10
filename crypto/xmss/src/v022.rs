//! leanXMSS at consensus-specs 97ce1a2d / SDK bindings-v0.22.0.
//!
//! This module always uses real cryptography, including in historical
//! `fake_crypto` builds. Its fixed-size SSZ type does not change the old
//! 2404-byte type. Verification accepts the leaf carried by the signature;
//! signing must use a leaf reserved durably by the caller before calling us.
//!
//! Pruned keys are an explicit private-devnet setup: their public parameter
//! binds the range and their public key differs from the specification's
//! full-tree key. Full-tree keys can be restored from an authenticated cache.

use super::{Error, LeafIndex, XmssPublicKey, decode_hex, fixed_bytes};
use lean_xmss_v022::{LeanXmssExpandedSecretKey, LeanXmssPublicKey, LeanXmssSignature};
use serde::de::{Deserialize, Deserializer};
use serde::ser::{Serialize, Serializer};
use ssz::{Decode, DecodeError, Encode};
use std::fmt;
use std::ops::RangeInclusive;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::str::FromStr;
use tree_hash::{Hash256, PackedEncoding, TreeHash, TreeHashType};

pub const SDK_REVISION: &str = "9d84a9bf3f07f812c6ad7b7126787defa8db61f4";
pub const XMSS_SIGNATURE_BYTES_LEN: usize = 1556;
/// A full tree's cached level contains at most 2^22 16-byte nodes.
pub const MAX_CACHE_BYTES: usize = 8 + (1 << 22) * 16;
/// Generating a complete 2^32-leaf key synchronously is not a devnet operation.
pub const MAX_PRUNED_GENERATION_LEAVES: u64 = 1 << 20;

const _: () = assert!(lean_xmss_v022::SIG_SIZE == XMSS_SIGNATURE_BYTES_LEN);
const _: () = assert!(lean_xmss_v022::PUB_KEY_SIZE == 32);

#[derive(Clone, PartialEq, Eq, Hash)]
pub struct XmssSignature([u8; XMSS_SIGNATURE_BYTES_LEN]);

impl_bytes_traits!(XmssSignature, XMSS_SIGNATURE_BYTES_LEN);

impl XmssSignature {
    pub fn leaf_index(&self) -> LeafIndex {
        // The type always has exactly 1556 bytes.
        let [a, b, c, d, ..] = self.0;
        u32::from_le_bytes([a, b, c, d])
    }
}

/// Verify at the signature's actual leaf, without a slot-derived leaf policy.
pub fn verify(public_key: &XmssPublicKey, message: &[u8; 32], signature: &XmssSignature) -> bool {
    lean_xmss_v022::verify(
        &LeanXmssPublicKey::from_bytes(public_key.as_bytes()),
        message,
        &LeanXmssSignature::from_bytes(signature.as_bytes()),
    )
}

/// Bind a local signing response to the leaf that was durably reserved.
pub fn verify_at(
    public_key: &XmssPublicKey,
    leaf_index: LeafIndex,
    message: &[u8; 32],
    signature: &XmssSignature,
) -> bool {
    signature.leaf_index() == leaf_index && verify(public_key, message, signature)
}

/// Strict bounded framing before the SDK hashes or allocates cache levels.
pub fn cache_leaf_range(bytes: &[u8]) -> Option<RangeInclusive<LeafIndex>> {
    if bytes.len() > MAX_CACHE_BYTES {
        return None;
    }
    let (first, rest) = bytes.split_first_chunk::<4>()?;
    let (last, cached) = rest.split_first_chunk::<4>()?;
    let first = u32::from_le_bytes(*first);
    let last = u32::from_le_bytes(*last);
    let nodes = u64::from(last >> 10)
        .checked_sub(u64::from(first >> 10))?
        .checked_add(1)?;
    let expected = nodes.checked_mul(16)?;
    if first > last || u64::try_from(cached.len()).ok()? != expected {
        return None;
    }
    Some(first..=last)
}

/// Not Clone or serializable. This is a low-level key, not a leaf allocator.
/// The SDK internally owns its seed; it currently exposes no zeroizing Drop.
pub struct XmssSecretKey {
    expanded: LeanXmssExpandedSecretKey,
}

impl fmt::Debug for XmssSecretKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("XmssSecretKeyV022")
            .field("public_key", &self.public_key())
            .field("leaf_range", &self.leaf_range())
            .finish_non_exhaustive()
    }
}

impl XmssSecretKey {
    /// Explicit independent-devnet key generation. Run on a blocking worker.
    pub fn from_pruned_seed(seed: &[u8; 32], leaves: RangeInclusive<u32>) -> Result<Self, Error> {
        let count = u64::from(*leaves.end())
            .checked_sub(u64::from(*leaves.start()))
            .and_then(|n| n.checked_add(1))
            .filter(|n| *n <= MAX_PRUNED_GENERATION_LEAVES)
            .ok_or(Error::SigningFailed)?;
        if count == 0 {
            return Err(Error::SigningFailed);
        }
        catch_unwind(AssertUnwindSafe(|| {
            LeanXmssExpandedSecretKey::pruned(seed, leaves)
                .map(|expanded| Self { expanded })
                .ok_or(Error::SigningFailed)
        }))
        .map_err(|_| Error::SigningFailed)?
    }

    /// The caller supplies the independently trusted key and range. Neither
    /// cached nodes nor a keystore establish leaf-history readiness.
    pub fn from_cache_bytes(
        seed: &[u8; 32],
        public_key: XmssPublicKey,
        expected_range: RangeInclusive<u32>,
        bytes: &[u8],
    ) -> Option<Self> {
        if cache_leaf_range(bytes)? != expected_range {
            return None;
        }
        catch_unwind(AssertUnwindSafe(|| {
            LeanXmssExpandedSecretKey::from_cache_bytes(
                seed,
                &LeanXmssPublicKey::from_bytes(public_key.as_bytes()),
                bytes,
            )
            .map(|expanded| Self { expanded })
        }))
        .ok()?
    }

    /// Only public tree nodes and the range are serialized, never the seed.
    pub fn cache_to_bytes(&self) -> Result<Vec<u8>, Error> {
        catch_unwind(AssertUnwindSafe(|| self.expanded.cache_to_bytes()))
            .map_err(|_| Error::SigningFailed)
    }

    pub fn public_key(&self) -> XmssPublicKey {
        XmssPublicKey::from(self.expanded.public_key().to_bytes())
    }

    pub fn leaf_range(&self) -> RangeInclusive<u32> {
        self.expanded.leaf_indices()
    }

    /// The caller MUST commit the leaf reservation before invoking this.
    /// Failure does not make that leaf reusable for a different message.
    pub fn sign(&self, message: &[u8; 32], leaf: LeafIndex) -> Result<XmssSignature, Error> {
        if !self.leaf_range().contains(&leaf) {
            return Err(Error::SigningFailed);
        }
        let signature = catch_unwind(AssertUnwindSafe(|| {
            XmssSignature(lean_xmss_v022::sign(&self.expanded, message, leaf).to_bytes())
        }))
        .map_err(|_| Error::SigningFailed)?;
        if !verify_at(&self.public_key(), leaf, message, &signature) {
            return Err(Error::SigningFailed);
        }
        Ok(signature)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ethereum_hashing::hash32_concat;

    #[derive(serde::Deserialize)]
    struct KnownAnswer {
        leaf_index: u32,
        pubkey: String,
        message: String,
        signature: String,
    }

    #[test]
    fn official_v022_full_tree_known_answer_and_negative_mutations() {
        // Public verification only: never reconstruct or sign with this fixture's seed.
        let fixture: KnownAnswer =
            serde_json::from_str(include_str!("../test_vectors/xmss-v022-97ce1a2d.json")).unwrap();
        let key = XmssPublicKey::from_bytes(&hex::decode(fixture.pubkey).unwrap()).unwrap();
        let mut message: [u8; 32] = hex::decode(fixture.message).unwrap().try_into().unwrap();
        let bytes = hex::decode(fixture.signature).unwrap();
        let signature = XmssSignature::from_bytes(&bytes).unwrap();
        assert_eq!(signature.leaf_index(), 2_781_052_441);
        assert_eq!(fixture.leaf_index, signature.leaf_index());
        assert!(verify(&key, &message, &signature));
        assert!(verify_at(&key, fixture.leaf_index, &message, &signature));
        assert!(!verify_at(
            &key,
            fixture.leaf_index - 1,
            &message,
            &signature
        ));
        for index in [0, 4, 20, 1044, 1555] {
            let mut changed = bytes.clone();
            changed[index] ^= 1;
            assert!(!verify(
                &key,
                &message,
                &XmssSignature::from_bytes(&changed).unwrap()
            ));
        }
        message[1] ^= 1;
        assert!(!verify(&key, &message, &signature));
        message[1] ^= 1;
        for index in [0, 16, 31] {
            let mut changed = key.to_bytes();
            changed[index] ^= 1;
            assert!(!verify(&XmssPublicKey::from(changed), &message, &signature));
        }
        assert!(XmssSignature::from_bytes(&[0; 2404]).is_err());
        assert!(super::super::XmssSignature::from_bytes(&bytes).is_err());
        assert_eq!(super::super::XMSS_SIGNATURE_BYTES_LEN, 2404);
    }

    #[test]
    fn v022_fixed_ssz_and_independent_merkle_root() {
        let mut bytes = [0; XMSS_SIGNATURE_BYTES_LEN];
        for (index, byte) in bytes.iter_mut().enumerate() {
            *byte = (index.wrapping_mul(17) % 251) as u8;
        }
        let signature = XmssSignature::from(bytes);
        assert!(<XmssSignature as Encode>::is_ssz_fixed_len());
        assert_eq!(<XmssSignature as Decode>::ssz_fixed_len(), 1556);
        assert_eq!(signature.as_ssz_bytes(), bytes);
        assert_eq!(XmssSignature::from_ssz_bytes(&bytes).unwrap(), signature);
        for length in [0, 1555, 1557, 2404] {
            assert!(XmssSignature::from_ssz_bytes(&vec![0; length]).is_err());
        }
        let mut nodes: Vec<[u8; 32]> = bytes
            .chunks(32)
            .map(|chunk| {
                let mut node = [0; 32];
                node[..chunk.len()].copy_from_slice(chunk);
                node
            })
            .collect();
        nodes.resize(64, [0; 32]);
        while nodes.len() > 1 {
            nodes = nodes
                .as_chunks::<2>()
                .0
                .iter()
                .map(|pair| hash32_concat(&pair[0], &pair[1]))
                .collect();
        }
        assert_eq!(signature.tree_hash_root().as_slice(), nodes[0]);
        let json = serde_json::to_string(&signature).unwrap();
        assert_eq!(
            serde_json::from_str::<XmssSignature>(&json).unwrap(),
            signature
        );
    }

    #[test]
    fn real_v022_pruned_cache_binds_range_seed_key_and_reserved_leaf() {
        let seed = [0x49; 32];
        let key = XmssSecretKey::from_pruned_seed(&seed, 1023..=1025).unwrap();
        let message = [0x92; 32];
        let cached = key.cache_to_bytes().unwrap();
        assert_eq!(cache_leaf_range(&cached), Some(1023..=1025));
        assert_eq!(cached.len(), 8 + 2 * 16);
        let public_key = key.public_key();
        let loaded =
            XmssSecretKey::from_cache_bytes(&seed, public_key, 1023..=1025, &cached).unwrap();
        for leaf in [1023, 1024, 1025] {
            let signature = key.sign(&message, leaf).unwrap();
            assert!(verify_at(&public_key, leaf, &message, &signature));
            assert_eq!(loaded.sign(&message, leaf).unwrap(), signature);
        }
        assert!(key.sign(&message, 1022).is_err());
        assert!(key.sign(&message, 1026).is_err());
        assert!(XmssSecretKey::from_cache_bytes(&seed, public_key, 1023..=1024, &cached).is_none());
        assert!(
            XmssSecretKey::from_cache_bytes(&[0x48; 32], public_key, 1023..=1025, &cached)
                .is_none()
        );
        let mut bad_key = public_key.to_bytes();
        bad_key[0] ^= 1;
        assert!(
            XmssSecretKey::from_cache_bytes(
                &seed,
                XmssPublicKey::from(bad_key),
                1023..=1025,
                &cached
            )
            .is_none()
        );
        let mut bad_cache = cached.clone();
        bad_cache[8] ^= 1;
        assert!(
            XmssSecretKey::from_cache_bytes(&seed, public_key, 1023..=1025, &bad_cache).is_none()
        );
        for length in [0, 7, 8, 23, 39] {
            assert!(cache_leaf_range(&cached[..length]).is_none());
        }
        let mut trailing = cached.clone();
        trailing.push(0);
        assert!(cache_leaf_range(&trailing).is_none());
        let mut reversed = cached.clone();
        reversed[..4].copy_from_slice(&1026u32.to_le_bytes());
        assert!(cache_leaf_range(&reversed).is_none());
        assert!(XmssSecretKey::from_pruned_seed(&seed, 0..=u32::MAX).is_err());
        assert!(XmssSecretKey::from_pruned_seed(&seed, RangeInclusive::new(5, 4)).is_err());
        let other_range = XmssSecretKey::from_pruned_seed(&seed, 1023..=1024).unwrap();
        assert_ne!(public_key, other_range.public_key());
        // Debug never contains a seed or the public cache itself.
        assert!(!format!("{key:?}").contains(&hex::encode(seed)));
    }
}
