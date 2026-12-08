//! Independent SDK0.22 high-water fence. Keep this directory on an independently
//! retained volume, outside snapshots of the signing database. Opening a used
//! signer never creates or repairs a fence. One lifetime lock prevents two DB
//! copies from signing for the same key, while threads share one locked handle.

use crate::SlashingDatabase;
use fs2::FileExt;
use serde::{Deserialize, Serialize};
use std::{
    fs::{self, File, OpenOptions},
    io::Write,
    path::{Path, PathBuf},
    sync::Mutex,
};
use types::{Hash256, XmssPublicKey, encode_deposit_pubkey};

const PROFILE: &str = "pq-xmss022-independent-counter-fence-v1";

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Binding {
    pub genesis_validators_root: Hash256,
    pub public_key: XmssPublicKey,
    pub first_leaf: u32,
    pub last_leaf: u32,
}

impl Binding {
    fn validate(&self) -> Result<(), String> {
        if self.genesis_validators_root.is_zero()
            || self.first_leaf > self.last_leaf
            || self.public_key.as_bytes() == &[0; 32]
        {
            return Err("invalid SDK0.22 fence identity or key range".into());
        }
        Ok(())
    }
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Record {
    profile: String,
    binding: Binding,
    next_leaf: u64,
}

/// Production signers require an independent fence before invoking native crypto.
pub trait CounterFence: Send + Sync {
    fn minimum_next(&self, binding: &Binding) -> Result<u64, String>;
    fn advance(&self, binding: &Binding, next_leaf: u64) -> Result<(), String>;
}

pub struct FileCounterFence {
    binding: Binding,
    directory: PathBuf,
    // The inode of this file never changes. Hold its exclusive lock for the entire
    // signing session, not merely during replace(), to exclude cloned databases.
    _lock: File,
    writer: Mutex<()>,
}

impl FileCounterFence {
    fn acquire(directory: &Path, binding: Binding) -> Result<Self, String> {
        binding.validate()?;
        if !fs::symlink_metadata(directory)
            .map_err(|e| e.to_string())?
            .file_type()
            .is_dir()
        {
            return Err("fence directory must be an existing real directory".into());
        }
        let lock_path = directory.join("counter.lock");
        if fs::symlink_metadata(&lock_path).is_ok_and(|m| !m.file_type().is_file()) {
            return Err("fence lock must be a regular file".into());
        }
        let mut options = OpenOptions::new();
        options.read(true).write(true).create(true).truncate(false);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        let lock = options.open(lock_path).map_err(|e| e.to_string())?;
        lock.try_lock_exclusive()
            .map_err(|e| format!("fence signing session already locked: {e}"))?;
        Ok(Self {
            binding,
            directory: directory.into(),
            _lock: lock,
            writer: Mutex::new(()),
        })
    }

    /// Explicit fresh-key initialization. Requires a complete unused DB history.
    /// Existing or missing used-key fences are never reset by this operation.
    pub fn create_unused(
        directory: &Path,
        binding: Binding,
        db: &SlashingDatabase,
    ) -> Result<Self, String> {
        let fence = Self::acquire(directory, binding)?;
        if fs::symlink_metadata(fence.path()).is_ok() {
            return Err("independent fence already exists".into());
        }
        let b = &fence.binding;
        let identity = encode_deposit_pubkey(b.public_key).map_err(|e| format!("{e:?}"))?;
        let next = db
            .check_xmss_counter_history_v022(
                &identity,
                b.genesis_validators_root,
                b.first_leaf,
                b.last_leaf,
                u64::from(b.first_leaf),
            )
            .map_err(|e| format!("{e:?}"))?;
        if next != u64::from(b.first_leaf) {
            return Err("cannot initialize a fence for a previously used key".into());
        }
        fence.store(next)?;
        Ok(fence)
    }

    pub fn open(directory: &Path, binding: Binding) -> Result<Self, String> {
        let fence = Self::acquire(directory, binding)?;
        fence.load(&fence.binding)?;
        Ok(fence)
    }

    fn path(&self) -> PathBuf {
        self.directory.join("counter.json")
    }

    fn load(&self, binding: &Binding) -> Result<u64, String> {
        if binding != &self.binding {
            return Err("SDK0.22 fence handle identity mismatch".into());
        }
        let path = self.path();
        if !fs::symlink_metadata(&path)
            .map_err(|e| format!("missing retained fence: {e}"))?
            .file_type()
            .is_file()
        {
            return Err("fence record must be a regular file".into());
        }
        let file = File::open(path).map_err(|e| e.to_string())?;
        // A fence is tiny; bound corrupt/hostile input before deserializing.
        if file.metadata().map_err(|e| e.to_string())?.len() > 4096 {
            return Err("oversized fence record".into());
        }
        let record: Record =
            serde_json::from_reader(file).map_err(|e| format!("invalid retained fence: {e}"))?;
        if record.profile != PROFILE || record.binding != *binding {
            return Err("SDK0.22 retained fence identity/profile mismatch".into());
        }
        if record.next_leaf < u64::from(binding.first_leaf)
            || record.next_leaf > u64::from(binding.last_leaf) + 1
        {
            return Err("SDK0.22 retained fence counter outside key range".into());
        }
        Ok(record.next_leaf)
    }

    fn store(&self, next_leaf: u64) -> Result<(), String> {
        let record = Record {
            profile: PROFILE.into(),
            binding: self.binding.clone(),
            next_leaf,
        };
        let bytes = serde_json::to_vec(&record).map_err(|e| e.to_string())?;
        let mut tmp =
            tempfile::NamedTempFile::new_in(&self.directory).map_err(|e| e.to_string())?;
        tmp.write_all(&bytes).map_err(|e| e.to_string())?;
        tmp.as_file().sync_all().map_err(|e| e.to_string())?;
        tmp.persist(self.path()).map_err(|e| e.to_string())?;
        // Persist the rename before a signature can be created or released.
        File::open(&self.directory)
            .and_then(|directory| directory.sync_all())
            .map_err(|e| e.to_string())
    }
}

impl CounterFence for FileCounterFence {
    fn minimum_next(&self, binding: &Binding) -> Result<u64, String> {
        self.load(binding)
    }

    fn advance(&self, binding: &Binding, next_leaf: u64) -> Result<(), String> {
        let _guard = self
            .writer
            .lock()
            .map_err(|_| "poisoned fence writer".to_string())?;
        if next_leaf < u64::from(binding.first_leaf) || next_leaf > u64::from(binding.last_leaf) + 1
        {
            return Err("SDK0.22 fence advance outside key range".into());
        }
        let previous = self.load(binding)?;
        // Exact retries and out-of-order concurrent reservations must never lower it.
        if next_leaf > previous {
            self.store(next_leaf)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        NotSafe,
        xmss_signer_v022::{Duty, Error, XmssSigner},
    };
    use xmss::v022::XmssSecretKey;

    fn fixture() -> (tempfile::TempDir, SlashingDatabase, XmssSecretKey, Binding) {
        let directory = tempfile::tempdir().unwrap();
        let db = SlashingDatabase::create(&directory.path().join("counter.sqlite")).unwrap();
        let key = XmssSecretKey::from_pruned_seed(&[0xd3; 32], 17..=32).unwrap();
        let binding = Binding {
            genesis_validators_root: Hash256::with_last_byte(77),
            public_key: key.public_key(),
            first_leaf: 17,
            last_leaf: 32,
        };
        let identity = encode_deposit_pubkey(binding.public_key).unwrap();
        db.register_validator(identity).unwrap();
        db.initialize_unused_xmss_counter_v022(&identity, binding.genesis_validators_root, 17, 32)
            .unwrap();
        fs::create_dir(directory.path().join("independent")).unwrap();
        (directory, db, key, binding)
    }

    #[test]
    fn retained_fence_is_monotone_identity_bound_and_exclusively_locked() {
        let (directory, db, _key, binding) = fixture();
        let path = directory.path().join("independent");
        let fence = FileCounterFence::create_unused(&path, binding.clone(), &db).unwrap();
        assert!(FileCounterFence::open(&path, binding.clone()).is_err());
        assert!(FileCounterFence::create_unused(&path, binding.clone(), &db).is_err());
        std::thread::scope(|scope| {
            for next in 18..=32 {
                let fence = &fence;
                let binding = &binding;
                scope.spawn(move || fence.advance(binding, next).unwrap());
            }
        });
        assert_eq!(fence.minimum_next(&binding).unwrap(), 32);
        fence.advance(&binding, 18).unwrap();
        assert_eq!(fence.minimum_next(&binding).unwrap(), 32);
        let mut wrong = binding.clone();
        wrong.genesis_validators_root = Hash256::with_last_byte(78);
        assert!(fence.minimum_next(&wrong).is_err());
        assert!(fence.advance(&binding, 34).is_err());
        assert!(fence.advance(&binding, 16).is_err());
        drop(fence);
        let reopened = FileCounterFence::open(&path, binding.clone()).unwrap();
        assert_eq!(reopened.minimum_next(&binding).unwrap(), 32);
        drop(reopened);
        for change in 0..3 {
            let mut wrong = binding.clone();
            match change {
                0 => wrong.genesis_validators_root = Hash256::with_last_byte(78),
                1 => wrong.public_key = [3; 32].into(),
                _ => wrong.last_leaf = 33,
            }
            assert!(FileCounterFence::open(&path, wrong).is_err());
        }
        // The terminal next value is u64, so the last u32 leaf has a valid sentinel.
        let terminal = Binding {
            first_leaf: u32::MAX,
            last_leaf: u32::MAX,
            ..binding
        };
        let terminal_path = directory.path().join("terminal");
        fs::create_dir(&terminal_path).unwrap();
        let terminal_fence = FileCounterFence::acquire(&terminal_path, terminal.clone()).unwrap();
        terminal_fence.store(1u64 << 32).unwrap();
        assert_eq!(terminal_fence.minimum_next(&terminal).unwrap(), 1u64 << 32);
        assert!(terminal_fence.advance(&terminal, (1u64 << 32) + 1).is_err());
    }

    #[test]
    fn fenced_real_signing_detects_complete_database_rollback() {
        let (directory, db, key, binding) = fixture();
        let database = directory.path().join("counter.sqlite");
        drop(db);
        let backup = directory.path().join("before.sqlite");
        fs::copy(&database, &backup).unwrap();
        let db = SlashingDatabase::open(&database).unwrap();
        let path = directory.path().join("independent");
        let fence = FileCounterFence::create_unused(&path, binding.clone(), &db).unwrap();
        let signer =
            XmssSigner::open_fenced(&db, &key, binding.genesis_validators_root, &fence).unwrap();
        let root = Hash256::with_last_byte(32);
        let first = signer
            .sign_duty(Duty::InclusionList, Hash256::with_last_byte(1), root)
            .unwrap();
        assert_eq!(first.leaf_index(), 17);
        assert_eq!(fence.minimum_next(&binding).unwrap(), 18);
        assert_eq!(
            signer
                .sign_duty(Duty::InclusionList, Hash256::with_last_byte(1), root)
                .unwrap(),
            first
        );
        let next = signer
            .sign_duty(Duty::ExecutionPayloadBid, Hash256::with_last_byte(1), root)
            .unwrap();
        assert_eq!(next.leaf_index(), 18);
        assert_eq!(fence.minimum_next(&binding).unwrap(), 19);
        drop(db);
        fs::copy(&backup, &database).unwrap();
        let rolled_back = SlashingDatabase::open(&database).unwrap();
        assert!(matches!(
            XmssSigner::open_fenced(&rolled_back, &key, binding.genesis_validators_root, &fence),
            Err(Error::History(NotSafe::XmssCounterHistoryRollback(_)))
        ));
    }

    #[test]
    fn missing_corrupt_and_used_key_fences_are_never_initialized_implicitly() {
        let (directory, db, key, binding) = fixture();
        let path = directory.path().join("independent");
        assert!(FileCounterFence::open(&path, binding.clone()).is_err());
        let signer = XmssSigner::open(&db, &key, binding.genesis_validators_root, 17).unwrap();
        signer
            .sign_duty(
                Duty::ProposerPreferences,
                Hash256::with_last_byte(1),
                Hash256::with_last_byte(2),
            )
            .unwrap();
        assert!(FileCounterFence::create_unused(&path, binding.clone(), &db).is_err());
        fs::write(path.join("counter.json"), b"{}").unwrap();
        assert!(FileCounterFence::open(&path, binding.clone()).is_err());
        fs::write(path.join("counter.json"), vec![0; 4097]).unwrap();
        assert!(FileCounterFence::open(&path, binding).is_err());
    }
}
