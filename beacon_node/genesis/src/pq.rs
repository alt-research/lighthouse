//! PQ key material: the VRF tree of a validator, and the legacy pq-devnet-1 derivation of both
//! seeds from a BLS secret key.
//!
//! pq-devnet-2 validators take their seeds from an ERC-8517 account seed instead. The `legacy_*`
//! functions remain only for interop genesis and the test harnesses that still start from BLS
//! keypairs.

use bls::SecretKey;
use ethereum_hashing::hash32_concat;
use state_processing::pq::{VRF_TREE_DEPTH, compute_vrf_leaf, compute_vrf_secret, hash_vrf_node};
use types::{Hash256, Slot, VrfProof};
use xmss::XmssSecretKey;
use zeroize::Zeroizing;

const POPULATED_DEPTH: usize = 20;
pub const POPULATED_LEAVES: u64 = 1 << POPULATED_DEPTH;
// Keep roots of small subtrees instead of the full 64 MiB tree of each key.
const SUBTREE_DEPTH: usize = 10;
const SUBTREE_LEAVES: u64 = 1 << SUBTREE_DEPTH;

/// The pq-devnet-1 leanXMSS seed, `sha256("leanxmss-seed" || bls_sk)`.
pub fn legacy_xmss_seed_from_bls(key: &SecretKey) -> Zeroizing<[u8; 32]> {
    Zeroizing::new(hash32_concat(b"leanxmss-seed", key.serialize().as_bytes()))
}

/// The pq-devnet-1 VRF seed, `sha256("vrf-seed" || bls_sk)`.
pub fn legacy_vrf_seed_from_bls(key: &SecretKey) -> Zeroizing<[u8; 32]> {
    Zeroizing::new(hash32_concat(b"vrf-seed", key.serialize().as_bytes()))
}

/// Stores one bounded2^20-leaf window, anchored to the immutable full-tree root.
/// The historical private prefix remains window zero with explicit zero padding.
pub struct VrfTree {
    seed: Zeroizing<[u8; 32]>,
    subtree_roots: Vec<Hash256>,
    first_slot: u64,
    upper_branch: Option<[Hash256; VRF_TREE_DEPTH - POPULATED_DEPTH]>,
}

impl VrfTree {
    /// Build the populated part of the tree from a VRF seed.
    pub fn from_seed(seed: &[u8; 32]) -> Self {
        Self::from_seed_window(seed, 0)
    }

    fn from_seed_window(seed: &[u8; 32], first_slot: u64) -> Self {
        let seed = Zeroizing::new(*seed);
        let subtree_roots = (first_slot..first_slot + POPULATED_LEAVES)
            .step_by(SUBTREE_LEAVES as usize)
            .map(|start| {
                let mut nodes = populated_subtree(&seed, start);
                reduce_merkle_nodes(&mut nodes, 0, &mut Vec::new());
                nodes.first().copied().unwrap_or_default()
            })
            .collect();
        Self {
            seed,
            subtree_roots,
            first_slot,
            upper_branch: None,
        }
    }

    /// Join the derived first subtree to the published full tree using the slot-zero branch.
    pub fn from_slot_zero_state(
        seed: &[u8; 32],
        root: Hash256,
        branch: &[Hash256; VRF_TREE_DEPTH],
    ) -> Result<Self, &'static str> {
        Self::from_window_state(seed, root, Slot::new(0), branch)
    }

    /// Load one full-tree window from its public first-slot branch. All seed-derived
    /// lower siblings and the immutable registered root are authenticated before use.
    /// A nonzero window is never inferred from a historical slot-zero artifact.
    pub fn from_window_state(
        seed: &[u8; 32],
        root: Hash256,
        first_slot: Slot,
        branch: &[Hash256; VRF_TREE_DEPTH],
    ) -> Result<Self, &'static str> {
        let first_slot = first_slot.as_u64();
        if !first_slot.is_multiple_of(POPULATED_LEAVES) || first_slot >= 1u64 << VRF_TREE_DEPTH {
            return Err("VRF window must be aligned and inside the31-bit tree");
        }
        let upper_branch: [Hash256; VRF_TREE_DEPTH - POPULATED_DEPTH] = *branch
            .last_chunk()
            .ok_or("invalid upper VRF branch length")?;
        if upper_branch
            .iter()
            .zip(zero_hashes().iter().skip(POPULATED_DEPTH))
            .any(|(sibling, zero)| sibling == zero)
        {
            return Err("full PQ VRF state cannot use zero-padded upper siblings");
        }
        let mut tree = Self::from_seed_window(seed, first_slot);
        tree.upper_branch = Some(upper_branch);
        let proof = tree
            .proof(Slot::new(first_slot))
            .map_err(|_| "invalid VRF branch length")?;
        if !proof.iter().skip(1).eq(branch.iter()) || tree.root() != root {
            return Err("VRF state does not match the derived key, window and root");
        }
        Ok(tree)
    }

    pub fn first_slot(&self) -> Slot {
        Slot::new(self.first_slot)
    }

    pub fn covers(&self, slot: Slot) -> bool {
        slot.as_u64() >= self.first_slot && slot.as_u64() < self.first_slot + POPULATED_LEAVES
    }

    /// Explicit private-genesis prefix. Preserve the strict full-tree importer:
    /// this mode is bounded to 2^20 slots and must never be inferred from a file.
    pub fn from_private_slot_zero_state(
        seed: &[u8; 32],
        root: Hash256,
        branch: &[Hash256; VRF_TREE_DEPTH],
    ) -> Result<Self, &'static str> {
        let tree = Self::from_seed(seed);
        let proof = tree
            .proof(Slot::new(0))
            .map_err(|_| "invalid private VRF prefix")?;
        if tree.root() != root || !proof.iter().skip(1).eq(branch.iter()) {
            return Err("private VRF prefix does not match the derived seed and registered root");
        }
        Ok(tree)
    }

    pub fn root(&self) -> Hash256 {
        let mut branch = Vec::new();
        let populated = self.populated_root(0, &mut branch).unwrap_or_default();
        if let Some(upper_branch) = self.upper_branch {
            let mut index = self.first_slot >> POPULATED_DEPTH;
            return upper_branch.into_iter().fold(populated, |node, sibling| {
                let root = if index & 1 == 0 {
                    hash_vrf_node(node, sibling)
                } else {
                    hash_vrf_node(sibling, node)
                };
                index >>= 1;
                root
            });
        }
        Some(populated)
            .into_iter()
            .chain(
                zero_hashes()
                    .into_iter()
                    .skip(POPULATED_DEPTH)
                    .take(VRF_TREE_DEPTH - POPULATED_DEPTH),
            )
            .reduce(hash_vrf_node)
            .unwrap_or_default()
    }

    /// A proof opens the absolute slot, with the sibling of each node ordered bottom-up.
    pub fn proof(&self, slot: Slot) -> Result<VrfProof, types::BeaconStateError> {
        if !self.covers(slot) {
            return Err(types::BeaconStateError::SlotOutOfBounds);
        }
        let absolute_index = slot.as_u64();
        let index = absolute_index - self.first_slot;
        let mut proof = Vec::with_capacity(VRF_TREE_DEPTH + 1);
        let zeros = zero_hashes();
        let start = absolute_index & !(SUBTREE_LEAVES - 1);
        let mut nodes = populated_subtree(&self.seed, start);
        proof.push(compute_vrf_secret(&self.seed, absolute_index));
        reduce_merkle_nodes(&mut nodes, (index % SUBTREE_LEAVES) as usize, &mut proof);
        self.populated_root((index / SUBTREE_LEAVES) as usize, &mut proof);
        if let Some(upper_branch) = &self.upper_branch {
            proof.extend_from_slice(upper_branch);
        } else {
            proof.extend_from_slice(&zeros[POPULATED_DEPTH..VRF_TREE_DEPTH]);
        }
        Ok(VrfProof::new(proof)?)
    }

    fn populated_root(&self, subtree_index: usize, branch: &mut Vec<Hash256>) -> Option<Hash256> {
        let mut nodes = self.subtree_roots.clone();
        reduce_merkle_nodes(&mut nodes, subtree_index, branch);
        nodes.first().copied()
    }
}

fn populated_subtree(seed: &[u8; 32], start: u64) -> Vec<Hash256> {
    (0..SUBTREE_LEAVES)
        .map(|offset| {
            let index = start.saturating_add(offset);
            compute_vrf_leaf(&compute_vrf_secret(seed, index).0, index)
        })
        .collect()
}

fn zero_hashes() -> [Hash256; VRF_TREE_DEPTH] {
    let mut previous = Hash256::ZERO;
    std::array::from_fn(|_| {
        let zero = previous;
        previous = hash_vrf_node(zero, zero);
        zero
    })
}

fn reduce_merkle_nodes(nodes: &mut Vec<Hash256>, mut index: usize, branch: &mut Vec<Hash256>) {
    while nodes.len() > 1 {
        if let Some(sibling) = nodes.get(index ^ 1) {
            branch.push(*sibling);
        }
        let next_len = nodes.len() / 2;
        for position in 0..next_len {
            if let Some([left, right]) = nodes.get(position * 2..).and_then(<[_]>::first_chunk) {
                let parent = hash_vrf_node(*left, *right);
                if let Some(node) = nodes.get_mut(position) {
                    *node = parent;
                }
            }
        }
        nodes.truncate(next_len);
        index /= 2;
    }
}

pub struct PqGenesisKeys {
    pub xmss: XmssSecretKey,
    pub vrf: VrfTree,
}

impl PqGenesisKeys {
    pub fn from_seeds(xmss_seed: &[u8; 32], vrf_seed: &[u8; 32]) -> Self {
        Self {
            xmss: XmssSecretKey::from_seed(xmss_seed),
            vrf: VrfTree::from_seed(vrf_seed),
        }
    }

    /// The pq-devnet-1 derivation, for interop genesis and test harnesses only.
    pub fn legacy_from_bls(key: &SecretKey) -> Self {
        Self::from_seeds(
            &legacy_xmss_seed_from_bls(key),
            &legacy_vrf_seed_from_bls(key),
        )
    }
}

#[cfg(all(test, not(debug_assertions)))]
mod tests {
    use super::*;

    #[test]
    fn pq_ethpandaops_keys_and_vrf_tree_boundaries() {
        let secret = "0x2892f3ba475c3640a67fe730798ad9c4eed3a6d934db85f91c41cfc837ce8834"
            .parse::<Hash256>()
            .unwrap();
        let key = SecretKey::deserialize(secret.as_slice()).unwrap();
        let keys = PqGenesisKeys::legacy_from_bls(&key);
        assert_eq!(
            keys.xmss.public_key(),
            "0x155a29b971da2b771fdf52c768af63fa03f78f25487e3e0ed03d012b7039d88b"
                .parse()
                .unwrap(),
        );
        let root = keys.vrf.root();
        assert_eq!(
            root,
            "0x93a7fc225902ec5204cdbe1c5fb81b774e047bf1258e554e2c1314387265358c"
                .parse::<Hash256>()
                .unwrap(),
        );
        // Independently generated with Python/PyCryptodome using the b5d422b2
        // domain-separated secret and leaf rules. SHA-256 fingerprints the proof bytes.
        for (index, digest) in [
            (
                0,
                "0xe5aa3a6b728c37af0622cba01d51c2bce48557e88382ef35619bd22709a5c7d9",
            ),
            (
                5,
                "0xcc48396f54af076274463c5d6893d2bdd3b709dd095036ca874b76815b5e360d",
            ),
            (
                POPULATED_LEAVES - 1,
                "0xbf6b6a5caeecee1ad73336f0a656ced5b80afad8a774c7fc0dc0b24269e4828e",
            ),
        ] {
            let slot = Slot::new(index);
            let proof = keys.vrf.proof(slot).unwrap();
            let proof_bytes: Vec<_> = proof.iter().flat_map(|node| node.0).collect();
            assert_eq!(
                Hash256::from(ethereum_hashing::hash_fixed(&proof_bytes)),
                digest.parse::<Hash256>().unwrap()
            );
            assert_ne!(proof[0], Hash256::ZERO);
            assert!(state_processing::pq::is_valid_vrf_proof(&proof, slot, root));
            assert!(!state_processing::pq::is_valid_vrf_proof(
                &proof,
                slot,
                Hash256::ZERO
            ));
        }
    }
    #[test]
    fn devnet_zero_vrf_state_is_rejected_by_secret_commitments() {
        // Public ethPandaOps devnet mnemonic, EIP-2334 index 5, derived independently in Go.
        let secret = "0x41f692b9306a699ce01ba5b13fd04776ef5898e0ab09f06e37ba22abe43e403e"
            .parse::<Hash256>()
            .unwrap();
        let key = SecretKey::deserialize(secret.as_slice()).unwrap();
        let bytes =
            include_bytes!("../../../consensus/types/tests/fixtures/pq/full-vrf-state.index-5.bin");
        let root = Hash256::from_slice(&bytes[..32]);
        assert_eq!(
            root,
            "0xb81a580c74d39457d22233bd82cc0ac2d651a64e0f0cceb964ac83e2a172e0a2"
                .parse::<Hash256>()
                .unwrap()
        );
        let branch = std::array::from_fn(|height| {
            let start = 36 + 32 * height;
            Hash256::from_slice(&bytes[start..start + 32])
        });
        assert!(
            VrfTree::from_slot_zero_state(&legacy_vrf_seed_from_bls(&key), root, &branch).is_err()
        );
    }

    #[test]
    fn explicit_private_prefix_checks_seed_root_branch_and_slot_limit() {
        let seed = [0xf2; 32];
        let original = VrfTree::from_seed(&seed);
        let root = original.root();
        let proof = original.proof(Slot::new(0)).unwrap();
        let branch = std::array::from_fn(|height| proof[height + 1]);
        assert!(VrfTree::from_slot_zero_state(&seed, root, &branch).is_err());
        let tree = VrfTree::from_private_slot_zero_state(&seed, root, &branch).unwrap();
        for slot in [0, 57, POPULATED_LEAVES - 1] {
            let slot = Slot::new(slot);
            assert!(state_processing::pq::is_valid_vrf_proof(
                &tree.proof(slot).unwrap(),
                slot,
                root
            ));
        }
        assert!(tree.proof(Slot::new(POPULATED_LEAVES)).is_err());
        let mut corrupt = branch;
        corrupt[0] = Hash256::ZERO;
        assert!(VrfTree::from_private_slot_zero_state(&seed, root, &corrupt).is_err());
        assert!(VrfTree::from_private_slot_zero_state(&[0xf3; 32], root, &branch).is_err());
        assert!(VrfTree::from_private_slot_zero_state(&seed, Hash256::ZERO, &branch).is_err());
    }

    #[test]
    fn full_tree_vrf_state_opens_secrets_and_checks_branches() {
        let key = SecretKey::deserialize(&[1; 32]).unwrap();
        let mut original = VrfTree::from_seed(&legacy_vrf_seed_from_bls(&key));
        // A synthetic upper branch isolates import validation from expensive 2^31-leaf
        // generation. These are commitments, never neighboring slot secrets.
        original.upper_branch = Some(std::array::from_fn(|height| {
            Hash256::repeat_byte((height + 1) as u8)
        }));
        let root = original.root();
        let initial = original.proof(Slot::new(0)).unwrap();
        let branch = std::array::from_fn(|height| initial[height + 1]);
        let tree =
            VrfTree::from_slot_zero_state(&legacy_vrf_seed_from_bls(&key), root, &branch).unwrap();
        for slot in [0, 5, POPULATED_LEAVES - 1] {
            let slot = Slot::new(slot);
            let proof = tree.proof(slot).unwrap();
            assert!(state_processing::pq::is_valid_vrf_proof(&proof, slot, root));
            assert!(!state_processing::pq::is_valid_vrf_proof(
                &proof,
                Slot::new(slot.as_u64() ^ 1),
                root
            ));
        }
        assert!(tree.proof(Slot::new(POPULATED_LEAVES)).is_err());
        assert!(tree.proof(Slot::new(1 << VRF_TREE_DEPTH)).is_err());
        for height in [0, POPULATED_DEPTH, VRF_TREE_DEPTH - 1] {
            let mut corrupt = branch;
            corrupt[height] = Hash256::ZERO;
            assert!(
                VrfTree::from_slot_zero_state(&legacy_vrf_seed_from_bls(&key), root, &corrupt)
                    .is_err()
            );
        }
        assert!(
            VrfTree::from_slot_zero_state(&legacy_vrf_seed_from_bls(&key), Hash256::ZERO, &branch)
                .is_err()
        );
    }
}

#[cfg(all(test, not(debug_assertions)))]
mod window_tests {
    use super::*;
    use state_processing::pq::is_valid_vrf_proof;

    #[test]
    fn full_vrf_windows_bind_absolute_slots_and_both_upper_branch_orientations() {
        let seed = [0x8b; 32];
        for start in [
            POPULATED_LEAVES,
            (1u64 << VRF_TREE_DEPTH) - POPULATED_LEAVES,
        ] {
            // These synthetic upper anchors exercise opening/loader semantics;
            // they are not claimed as a full2^31-tree generation/KAT.
            let mut source = VrfTree::from_seed_window(&seed, start);
            source.upper_branch = Some(std::array::from_fn(|i| {
                Hash256::repeat_byte(0x80 + i as u8)
            }));
            let root = source.root();
            let proof = source.proof(Slot::new(start)).unwrap();
            let branch: [Hash256; VRF_TREE_DEPTH] = proof
                .iter()
                .skip(1)
                .copied()
                .collect::<Vec<_>>()
                .try_into()
                .unwrap();
            let restored =
                VrfTree::from_window_state(&seed, root, Slot::new(start), &branch).unwrap();
            assert_eq!(restored.first_slot(), Slot::new(start));
            for slot in [start, start + 1, start + POPULATED_LEAVES - 1] {
                let proof = restored.proof(Slot::new(slot)).unwrap();
                assert_eq!(proof[0], compute_vrf_secret(&seed, slot));
                assert!(is_valid_vrf_proof(&proof, Slot::new(slot), root));
                assert!(!is_valid_vrf_proof(&proof, Slot::new(slot ^ 1), root));
            }
            assert!(restored.proof(Slot::new(start - 1)).is_err());
            assert!(restored.proof(Slot::new(start + POPULATED_LEAVES)).is_err());
            assert!(
                VrfTree::from_window_state(&seed, root, Slot::new(start + 1), &branch).is_err()
            );
            assert!(
                VrfTree::from_window_state(&seed, root, Slot::new(1u64 << VRF_TREE_DEPTH), &branch)
                    .is_err()
            );
            let mut wrong_branch = branch;
            wrong_branch[POPULATED_DEPTH] = Hash256::repeat_byte(0x77);
            assert!(
                VrfTree::from_window_state(&seed, root, Slot::new(start), &wrong_branch).is_err()
            );
            assert!(
                VrfTree::from_window_state(&[0x8c; 32], root, Slot::new(start), &branch).is_err()
            );
            assert!(
                VrfTree::from_window_state(&seed, Hash256::ZERO, Slot::new(start), &branch)
                    .is_err()
            );
            assert!(VrfTree::from_slot_zero_state(&seed, root, &branch).is_err());
            assert!(VrfTree::from_private_slot_zero_state(&seed, root, &branch).is_err());
        }
    }
}
