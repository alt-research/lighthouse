//! Explicit offline initialization for a never-used native key. This is not a
//! recovery operation. Startup only opens existing history and its retained fence.
use crate::{
    NotSafe, SlashingDatabase,
    xmss_fence_v022::{Binding, CounterFence, FileCounterFence},
};
use std::{
    fs::{self, File},
    path::Path,
};
use types::encode_deposit_pubkey;

pub fn initialize_unused(
    db: &SlashingDatabase,
    binding: Binding,
    fence_root: &Path,
) -> Result<(), String> {
    if binding.genesis_validators_root.is_zero() || binding.first_leaf > binding.last_leaf {
        return Err("invalid native genesis/range".into());
    }
    let identity = encode_deposit_pubkey(binding.public_key).map_err(|e| format!("{e:?}"))?;
    // Never re-enable a key disabled by slashing protection, even on a failed init.
    db.with_transaction(
        |txn| match db.get_validator_id_with_status(txn, &identity)? {
            Some((_, false)) => Err(NotSafe::DisabledValidator(identity)),
            Some((_, true)) => Ok(()),
            None => db.register_validators_in_txn(std::iter::once(&identity), txn),
        },
    )
    .map_err(|e| format!("native registration refused: {e:?}"))?;
    // Permit finishing an interrupted *unused* initialization without resetting it.
    let first = u64::from(binding.first_leaf);
    let next = match db.check_xmss_counter_history_v022(
        &identity,
        binding.genesis_validators_root,
        binding.first_leaf,
        binding.last_leaf,
        first,
    ) {
        Ok(next) => next,
        Err(NotSafe::MissingXmssCounterHistory(_)) => {
            db.initialize_unused_xmss_counter_v022(
                &identity,
                binding.genesis_validators_root,
                binding.first_leaf,
                binding.last_leaf,
            )
            .map_err(|e| format!("unused native history assertion refused: {e:?}"))?;
            first
        }
        Err(error) => return Err(format!("native history cannot be initialized: {error:?}")),
    };
    if next != first {
        return Err(
            "used native key cannot be initialized; restore its retained DB and fence".into(),
        );
    }
    if !fs::symlink_metadata(fence_root)
        .map_err(|e| e.to_string())?
        .is_dir()
    {
        return Err("independent fence root must be a real existing directory".into());
    }
    let directory = fence_root.join(format!("{}", binding.public_key));
    if !directory.try_exists().map_err(|e| e.to_string())? {
        let mut builder = fs::DirBuilder::new();
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt;
            builder.mode(0o700);
        }
        builder.create(&directory).map_err(|e| e.to_string())?;
        File::open(fence_root)
            .and_then(|f| f.sync_all())
            .map_err(|e| e.to_string())?;
    }
    let fence = if directory
        .join("counter.json")
        .try_exists()
        .map_err(|e| e.to_string())?
    {
        FileCounterFence::open(&directory, binding.clone())?
    } else {
        FileCounterFence::create_unused(&directory, binding.clone(), db)?
    };
    if fence.minimum_next(&binding)? != first {
        return Err("used native fence cannot be reset by unused initialization".into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::xmss_signer_v022::{Duty, FencedXmssSigner};
    use types::Hash256;
    use xmss::v022::XmssSecretKey;

    #[test]
    fn unused_init_is_restartable_but_never_resets_used_history_or_fence() {
        let dir = tempfile::tempdir().unwrap();
        let db = SlashingDatabase::open_or_create(&dir.path().join("history.sqlite")).unwrap();
        let fences = dir.path().join("independent");
        fs::create_dir(&fences).unwrap();
        let key = XmssSecretKey::from_pruned_seed(&[0xd1; 32], 19..=28).unwrap();
        let binding = Binding {
            genesis_validators_root: Hash256::with_last_byte(19),
            public_key: key.public_key(),
            first_leaf: 19,
            last_leaf: 28,
        };
        initialize_unused(&db, binding.clone(), &fences).unwrap();
        initialize_unused(&db, binding.clone(), &fences).unwrap();
        let path = fences.join(format!("{}", binding.public_key));
        let fence = FileCounterFence::open(&path, binding.clone()).unwrap();
        let signer =
            FencedXmssSigner::open(db.clone(), key, binding.genesis_validators_root, fence)
                .unwrap();
        let signature = signer
            .sign_duty(
                Duty::PayloadTimeliness,
                Hash256::with_last_byte(19),
                Hash256::with_last_byte(1),
            )
            .unwrap();
        assert_eq!(signature.leaf_index(), 19);
        drop(signer);
        let retained = fs::read(path.join("counter.json")).unwrap();
        assert!(initialize_unused(&db, binding.clone(), &fences).is_err());
        assert_eq!(fs::read(path.join("counter.json")).unwrap(), retained);
        let wrong = Binding {
            genesis_validators_root: Hash256::with_last_byte(20),
            ..binding.clone()
        };
        assert!(initialize_unused(&db, wrong, &fences).is_err());
        fs::remove_file(path.join("counter.json")).unwrap();
        assert!(initialize_unused(&db, binding.clone(), &fences).is_err());
        assert!(!path.join("counter.json").exists());
    }

    #[test]
    fn disabled_key_is_never_reenabled_by_initialization() {
        let dir = tempfile::tempdir().unwrap();
        let db = SlashingDatabase::open_or_create(&dir.path().join("history.sqlite")).unwrap();
        let key = XmssSecretKey::from_pruned_seed(&[0xd2; 32], 2..=3).unwrap();
        let identity = encode_deposit_pubkey(key.public_key()).unwrap();
        db.register_validator(identity).unwrap();
        db.with_transaction(|txn| {
            let id = db.get_validator_id_in_txn(txn, &identity)?;
            db.update_validator_status(txn, id, false)
        })
        .unwrap();
        let binding = Binding {
            genesis_validators_root: Hash256::with_last_byte(2),
            public_key: key.public_key(),
            first_leaf: 2,
            last_leaf: 3,
        };
        assert!(initialize_unused(&db, binding.clone(), dir.path()).is_err());
        assert!(matches!(
            db.with_transaction(|txn| db.get_validator_id_in_txn(txn, &identity)),
            Err(NotSafe::DisabledValidator(_))
        ));
    }
}
