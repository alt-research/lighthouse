//! Native full-tree public anchors. These never rotate a registered identity
//! and never turn a private zero-padded prefix into a full-tree key.
use genesis::pq::{POPULATED_LEAVES, VrfTree};
use state_processing::pq::VRF_TREE_DEPTH;
use std::{collections::BTreeMap, path::Path, sync::Arc};
use types::{Hash256, Slot};

pub(super) fn first_slot(slot: Slot) -> Result<u64, String> {
    let slot = slot.as_u64();
    if slot >= 1u64 << VRF_TREE_DEPTH {
        return Err("slot is outside the31-bit VRF tree".into());
    }
    Ok(slot & !(POPULATED_LEAVES - 1))
}

pub(super) struct Record {
    pub root: Hash256,
    pub first_slot: Slot,
    pub branch: [Hash256; VRF_TREE_DEPTH],
}

impl Record {
    pub fn decode(bytes: &[u8], registered_root: Hash256, requested: Slot) -> Result<Self, String> {
        if bytes.len() != super::vrf_state::RECORD_SIZE {
            return Err("native VRF window record must contain exactly1028 public bytes".into());
        }
        let first =
            u32::from_le_bytes(bytes[32..36].try_into().map_err(|_| "invalid slot")?) as u64;
        if first_slot(requested)? != first || !first.is_multiple_of(POPULATED_LEAVES) {
            return Err(
                "native VRF window record does not cover the requested aligned window".into(),
            );
        }
        let root = Hash256::from_slice(&bytes[..32]);
        if root != registered_root {
            return Err("native VRF window root differs from the immutable registered root".into());
        }
        let branch = std::array::from_fn(|i| Hash256::from_slice(&bytes[36 + i * 32..68 + i * 32]));
        Ok(Self {
            root,
            first_slot: Slot::new(first),
            branch,
        })
    }

    pub async fn load(
        directory: &Path,
        registered_root: Hash256,
        requested: Slot,
    ) -> Result<Self, String> {
        let first = first_slot(requested)?;
        let path = directory.join(format!("{registered_root:x}-{first}.vrf"));
        let metadata = tokio::fs::symlink_metadata(&path)
            .await
            .map_err(|_| "native VRF window public record is unavailable".to_string())?;
        if !metadata.is_file() || metadata.len() != super::vrf_state::RECORD_SIZE as u64 {
            return Err("native VRF window anchor must be a regular1028-byte public record".into());
        }
        let bytes = super::vrf_state::read_cache(&path)
            .await
            .ok_or_else(|| "native VRF window public record is unavailable".to_string())?;
        Self::decode(&bytes, registered_root, requested)
    }
}

#[derive(Default)]
pub(super) struct PreparedWindows(BTreeMap<u64, Arc<VrfTree>>);

impl PreparedWindows {
    pub fn get(&self, slot: Slot) -> Option<Arc<VrfTree>> {
        self.0
            .get(&first_slot(slot).ok()?)
            .filter(|tree| tree.covers(slot))
            .cloned()
    }

    /// Keep at most the wall-clock current window and the next one. A late
    /// background completion cannot reinsert an expired window or evict a live one.
    pub fn insert(&mut self, tree: VrfTree, current_slot: Slot) -> Result<(), String> {
        let current = first_slot(current_slot)?;
        let next = current.saturating_add(POPULATED_LEAVES);
        self.0
            .retain(|first, _| *first == current || *first == next);
        let first = tree.first_slot().as_u64();
        if first != current && first != next {
            return Err("completed VRF window is outside current/next readiness".into());
        }
        self.0.insert(first, Arc::new(tree));
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_window_records_bind_root_and_absolute_aligned_slot() {
        let root = Hash256::repeat_byte(7);
        let mut bytes = vec![0; super::super::vrf_state::RECORD_SIZE];
        bytes[..32].copy_from_slice(root.as_slice());
        bytes[32..36].copy_from_slice(&(POPULATED_LEAVES as u32).to_le_bytes());
        assert!(Record::decode(&bytes, root, Slot::new(POPULATED_LEAVES)).is_ok());
        assert!(Record::decode(&bytes, root, Slot::new(2 * POPULATED_LEAVES - 1)).is_ok());
        assert!(Record::decode(&bytes, root, Slot::new(0)).is_err());
        assert!(Record::decode(&bytes, Hash256::ZERO, Slot::new(POPULATED_LEAVES)).is_err());
        assert!(Record::decode(&bytes[..1027], root, Slot::new(POPULATED_LEAVES)).is_err());
        bytes.push(0);
        assert!(Record::decode(&bytes, root, Slot::new(POPULATED_LEAVES)).is_err());
        bytes.pop();
        bytes[32..36].copy_from_slice(&((POPULATED_LEAVES + 1) as u32).to_le_bytes());
        assert!(Record::decode(&bytes, root, Slot::new(POPULATED_LEAVES)).is_err());
        assert!(first_slot(Slot::new(1 << VRF_TREE_DEPTH)).is_err());
        assert_eq!(
            first_slot(Slot::new((1 << VRF_TREE_DEPTH) - 1)).unwrap(),
            (1 << VRF_TREE_DEPTH) - POPULATED_LEAVES
        );
    }

    #[tokio::test]
    async fn native_window_file_recovery_refuses_missing_and_oversized_records() {
        let directory = tempfile::tempdir().unwrap();
        let root = Hash256::repeat_byte(9);
        let slot = Slot::new(POPULATED_LEAVES);
        assert!(Record::load(directory.path(), root, slot).await.is_err());
        let path = directory
            .path()
            .join(format!("{root:x}-{}.vrf", POPULATED_LEAVES));
        tokio::fs::create_dir(&path).await.unwrap();
        assert!(Record::load(directory.path(), root, slot).await.is_err());
        tokio::fs::remove_dir(&path).await.unwrap();
        let mut bytes = vec![0; super::super::vrf_state::RECORD_SIZE];
        bytes[..32].copy_from_slice(root.as_slice());
        bytes[32..36].copy_from_slice(&(POPULATED_LEAVES as u32).to_le_bytes());
        tokio::fs::write(&path, &bytes).await.unwrap();
        assert!(Record::load(directory.path(), root, slot).await.is_ok());
        bytes.push(0);
        tokio::fs::write(&path, &bytes).await.unwrap();
        assert!(Record::load(directory.path(), root, slot).await.is_err());
        // The historical source still requires a slot-zero record.
        assert!(super::super::vrf_state::Record::decode(&bytes[..1028], root).is_err());
    }
}
