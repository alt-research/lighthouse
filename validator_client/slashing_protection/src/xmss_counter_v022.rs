//! SDK0.22 key-global counters, isolated from historical fixed-leaf signing.
//! The caller must complete duty-specific slashability checks in the same DB
//! transaction, commit the reservation, then invoke the signer at that leaf.
//! Neither a keystore nor BLS interchange grants counter-history readiness.

use crate::{NotSafe, Safe, SlashingDatabase};
use bls::PublicKeyBytes;
use rusqlite::{OptionalExtension, Transaction, params};
use types::Hash256;

const PROFILE: &str = "pq-97ce1a2d-xmss022-counter-v1";

#[derive(Debug, Clone, Copy)]
pub(crate) struct CounterReady {
    genesis: Hash256,
    first: u32,
    last: u32,
    minimum_next: u64,
}
struct Counter {
    validator_id: i64,
    first: u32,
    last: u32,
    next: u64,
}

impl SlashingDatabase {
    /// Explicit operator assertion for a never-used SDK0.22 key, including the
    /// pruned range of an independent devnet key. Existing histories cannot be
    /// initialized or converted by this method. No counter resets are allowed.
    pub fn initialize_unused_xmss_counter_v022(
        &self,
        key: &PublicKeyBytes,
        genesis: Hash256,
        first: u32,
        last: u32,
    ) -> Result<(), NotSafe> {
        let bytes = key.serialize();
        if first > last || genesis.is_zero() || bytes[..16] != [0; 16] || bytes[16..] == [0; 32] {
            return Err(NotSafe::ConsistencyError);
        }
        self.with_transaction(|txn| {
            let id = self.get_validator_id_in_txn(txn, key)?;
            let used: bool = txn.query_row(
                "SELECT EXISTS(SELECT 1 FROM signed_leaves WHERE validator_id = ?1)
                 OR EXISTS(SELECT 1 FROM signed_blocks WHERE validator_id = ?1)
                 OR EXISTS(SELECT 1 FROM signed_attestations WHERE validator_id = ?1)
                 OR EXISTS(SELECT 1 FROM xmss_signing_history WHERE validator_id = ?1)
                 OR EXISTS(SELECT 1 FROM xmss_leaf_counters_v022 WHERE validator_id = ?1)",
                [id],
                |row| row.get(0),
            )?;
            if used {
                return Err(NotSafe::XmssCounterProfileMismatch(*key));
            }
            txn.execute(
                "INSERT INTO xmss_leaf_counters_v022
                 (validator_id, genesis_validators_root, profile, first_leaf, last_leaf, next_leaf)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?4)",
                params![id, genesis.as_slice(), PROFILE, first, last],
            )?;
            Ok(())
        })?;
        self.check_xmss_counter_history_v022(key, genesis, first, last, u64::from(first))?;
        Ok(())
    }

    fn counter_v022(
        &self,
        txn: &Transaction,
        key: &PublicKeyBytes,
        genesis: Hash256,
    ) -> Result<Counter, NotSafe> {
        let id = self.get_validator_id_in_txn(txn, key)?;
        let row: Option<(Vec<u8>, String, u32, u32, i64)> = txn
            .query_row(
                "SELECT genesis_validators_root, profile, first_leaf, last_leaf, next_leaf
             FROM xmss_leaf_counters_v022 WHERE validator_id = ?1",
                [id],
                |row| {
                    Ok((
                        row.get(0)?,
                        row.get(1)?,
                        row.get(2)?,
                        row.get(3)?,
                        row.get(4)?,
                    ))
                },
            )
            .optional()?;
        let (root, profile, first, last, next) =
            row.ok_or(NotSafe::MissingXmssCounterHistory(*key))?;
        let next = u64::try_from(next).map_err(|_| NotSafe::ConsistencyError)?;
        if root != genesis.as_slice() {
            return Err(NotSafe::XmssSigningHistoryNetworkMismatch(*key));
        }
        if profile != PROFILE {
            return Err(NotSafe::XmssCounterProfileMismatch(*key));
        }
        let end = u64::from(last)
            .checked_add(1)
            .ok_or(NotSafe::ConsistencyError)?;
        if first > last || next < u64::from(first) || next > end {
            return Err(NotSafe::ConsistencyError);
        }
        Ok(Counter {
            validator_id: id,
            first,
            last,
            next,
        })
    }

    fn builder_journal_root_in_txn(
        &self,
        txn: &Transaction,
        counter: &Counter,
    ) -> Result<Option<Hash256>, NotSafe> {
        let root: Option<Vec<u8>> = txn
            .query_row(
                "SELECT manifest_root FROM xmss_builder_journal_v022 WHERE validator_id = ?1",
                [counter.validator_id],
                |row| row.get(0),
            )
            .optional()?;
        root.map(|bytes| {
            if bytes.len() != 32 || bytes.iter().all(|byte| *byte == 0) {
                return Err(NotSafe::ConsistencyError);
            }
            Ok(Hash256::from_slice(&bytes))
        })
        .transpose()
    }

    /// A local operational checkpoint, never a new key/history initializer.
    /// The complete SQLite backup retains this root alongside every reservation.
    pub fn xmss_builder_journal_root_v022(
        &self,
        key: &PublicKeyBytes,
        genesis: Hash256,
    ) -> Result<Option<Hash256>, NotSafe> {
        self.with_transaction(|txn| {
            let counter = self.counter_v022(txn, key, genesis)?;
            self.builder_journal_root_in_txn(txn, &counter)
        })
    }

    /// First fsync an immutable candidate manifest and all referenced bodies;
    /// then commit its hash here, before requesting any associated signatures.
    /// A stale/missing manifest cannot silently replace an already-used journal.
    /// These commits do not allocate or change a signing counter/leaf.
    pub fn commit_xmss_builder_journal_root_v022(
        &self,
        key: &PublicKeyBytes,
        genesis: Hash256,
        previous: Option<Hash256>,
        next: Hash256,
    ) -> Result<(), NotSafe> {
        if next.is_zero() || previous.is_some_and(|root| root.is_zero()) {
            return Err(NotSafe::ConsistencyError);
        }
        self.with_transaction(|txn| {
            let counter = self.counter_v022(txn, key, genesis)?;
            let actual = self.builder_journal_root_in_txn(txn, &counter)?;
            if actual == Some(next) {
                return Ok(()); // Exact checkpoint retry does not allocate a leaf.
            }
            if actual != previous {
                return Err(NotSafe::ConflictingXmssBuilderJournal(*key));
            }
            if actual.is_none() {
                use crate::xmss_signer_v022::{Duty, purpose};
                let used: bool = txn.query_row(
                    "SELECT EXISTS(SELECT 1 FROM xmss_counter_reservations_v022
                     WHERE validator_id = ?1 AND purpose IN (?2, ?3, ?4))",
                    params![counter.validator_id,
                        purpose(Duty::ExecutionPayloadBid as u8).as_slice(),
                        purpose(Duty::ExecutionPayloadEnvelope as u8).as_slice(),
                        purpose(Duty::NativeILCoverage8288 as u8).as_slice()],
                    |row| row.get(0),
                )?;
                if used {
                    return Err(NotSafe::MissingXmssBuilderJournal(*key));
                }
                txn.execute(
                    "INSERT INTO xmss_builder_journal_v022 (validator_id, manifest_root)
                     VALUES (?1, ?2)",
                    params![counter.validator_id, next.as_slice()],
                )?;
            } else {
                txn.execute(
                    "UPDATE xmss_builder_journal_v022 SET manifest_root = ?2 WHERE validator_id = ?1",
                    params![counter.validator_id, next.as_slice()],
                )?;
            }
            Ok(())
        })
    }

    /// Startup/recovery gate: validate every reservation and its shared leaf
    /// record, plus an externally retained minimum high-water mark. A stale
    /// *complete* DB rollback cannot be detected without that external fence;
    /// callers must not invent a smaller fence when recovering a used key.
    /// Successful checks are process-local and are lost when the DB is reopened.
    pub fn check_xmss_counter_history_v022(
        &self,
        key: &PublicKeyBytes,
        genesis: Hash256,
        first: u32,
        last: u32,
        minimum_next: u64,
    ) -> Result<u64, NotSafe> {
        let cached = self
            .xmss_counter_ready
            .lock()
            .map_err(|_| NotSafe::ConsistencyError)?
            .get(key)
            .copied();
        let minimum_next =
            cached.map_or(minimum_next, |known| minimum_next.max(known.minimum_next));
        let next = self.with_transaction(|txn| {
            let c = self.counter_v022(txn, key, genesis)?;
            if c.first != first || c.last != last { return Err(NotSafe::XmssCounterProfileMismatch(*key)); }
            if c.next < minimum_next { return Err(NotSafe::XmssCounterHistoryRollback(*key)); }
            let (count, min, max): (i64, Option<u32>, Option<u32>) = txn.query_row(
                "SELECT COUNT(*), MIN(leaf_index), MAX(leaf_index) FROM xmss_counter_reservations_v022 WHERE validator_id = ?1",
                [c.validator_id], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )?;
            let count = u64::try_from(count).map_err(|_| NotSafe::ConsistencyError)?;
            let expected = c.next.checked_sub(u64::from(c.first)).ok_or(NotSafe::ConsistencyError)?;
            if count != expected || (count == 0 && (min.is_some() || max.is_some()))
                || (count > 0 && (min != Some(c.first) || max.map(u64::from).and_then(|x| x.checked_add(1)) != Some(c.next))) {
                return Err(NotSafe::XmssCounterHistoryRollback(*key));
            }
            let all_leaves: i64 = txn.query_row("SELECT COUNT(*) FROM signed_leaves WHERE validator_id = ?1", [c.validator_id], |row| row.get(0))?;
            let all_leaves = u64::try_from(all_leaves).map_err(|_| NotSafe::ConsistencyError)?;
            let mismatched: bool = txn.query_row(
                "SELECT EXISTS(SELECT 1 FROM xmss_counter_reservations_v022 r LEFT JOIN signed_leaves s
                 ON r.validator_id = s.validator_id AND r.leaf_index = s.leaf_index
                 WHERE r.validator_id = ?1 AND (s.signing_root IS NULL OR s.signing_root != r.signing_root))",
                [c.validator_id], |row| row.get(0),
            )?;
            if all_leaves != count || mismatched { return Err(NotSafe::XmssCounterHistoryRollback(*key)); }
            Ok(c.next)
        })?;
        let mut ready = self
            .xmss_counter_ready
            .lock()
            .map_err(|_| NotSafe::ConsistencyError)?;
        let minimum_next = ready
            .get(key)
            .map_or(next, |known| next.max(known.minimum_next));
        ready.insert(
            *key,
            CounterReady {
                genesis,
                first,
                last,
                minimum_next,
            },
        );
        Ok(next)
    }

    /// Atomically commit duty-specific slashability checks and the leaf before
    /// returning it to a signer. The check closure must not invoke a signer.
    /// Failed native signing after this method returns never reclaims the leaf.
    pub fn reserve_xmss_counter_v022<F>(
        &self,
        key: &PublicKeyBytes,
        genesis: Hash256,
        purpose: Hash256,
        object_id: Hash256,
        signing_root: Hash256,
        check: F,
    ) -> Result<(u32, Safe), NotSafe>
    where
        F: FnOnce(&Self, &Transaction) -> Result<(), NotSafe>,
    {
        let reserved = self.with_transaction(|txn| {
            check(self, txn)?;
            self.reserve_xmss_counter_leaf_v022(txn, key, genesis, purpose, object_id, signing_root)
        })?;
        let mut ready = self
            .xmss_counter_ready
            .lock()
            .map_err(|_| NotSafe::ConsistencyError)?;
        let known = ready
            .get_mut(key)
            .ok_or(NotSafe::MissingXmssCounterHistory(*key))?;
        let high = u64::from(reserved.0)
            .checked_add(1)
            .ok_or(NotSafe::ConsistencyError)?;
        known.minimum_next = known.minimum_next.max(high);
        Ok(reserved)
    }

    /// Reserve in the caller's duty/slashability transaction; return only after
    /// that outer transaction commits. Native signing must use exactly this
    /// returned leaf. Failed signing burns its reservation; an identical retry
    /// returns the original leaf, whereas a conflicting root is refused.
    fn reserve_xmss_counter_leaf_v022(
        &self,
        txn: &Transaction,
        key: &PublicKeyBytes,
        genesis: Hash256,
        purpose: Hash256,
        object_id: Hash256,
        signing_root: Hash256,
    ) -> Result<(u32, Safe), NotSafe> {
        if purpose.is_zero() || object_id.is_zero() || signing_root.is_zero() {
            return Err(NotSafe::ConsistencyError);
        }
        let ready = self
            .xmss_counter_ready
            .lock()
            .map_err(|_| NotSafe::ConsistencyError)?
            .get(key)
            .copied()
            .ok_or(NotSafe::MissingXmssCounterHistory(*key))?;
        let c = self.counter_v022(txn, key, genesis)?;
        if ready.genesis != genesis || ready.first != c.first || ready.last != c.last {
            return Err(NotSafe::XmssCounterProfileMismatch(*key));
        }
        if c.next < ready.minimum_next {
            return Err(NotSafe::XmssCounterHistoryRollback(*key));
        }
        let max: Option<u32> = txn.query_row(
            "SELECT MAX(leaf_index) FROM xmss_counter_reservations_v022 WHERE validator_id = ?1",
            [c.validator_id],
            |row| row.get(0),
        )?;
        if (max.is_none() && c.next != u64::from(c.first))
            || max.is_some_and(|max| u64::from(max).checked_add(1) != Some(c.next))
        {
            return Err(NotSafe::XmssCounterHistoryRollback(*key));
        }
        let existing: Option<(u32, Vec<u8>)> = txn.query_row(
            "SELECT leaf_index, signing_root FROM xmss_counter_reservations_v022 WHERE validator_id = ?1 AND purpose = ?2 AND object_id = ?3",
            params![c.validator_id, purpose.as_slice(), object_id.as_slice()], |row| Ok((row.get(0)?, row.get(1)?)),
        ).optional()?;
        if let Some((leaf, root)) = existing {
            if root == signing_root.as_slice() {
                return Ok((leaf, Safe::SameData));
            }
            return Err(NotSafe::ConflictingXmssCounterRequest(*key));
        }
        if c.next > u64::from(c.last) {
            return Err(NotSafe::XmssCounterExhausted(*key));
        }
        let leaf = u32::try_from(c.next).map_err(|_| NotSafe::XmssCounterExhausted(*key))?;
        // Deliberately share the global key/leaf protection table while refusing
        // the legacy allocator for counter-initialized keys.
        txn.execute("INSERT INTO signed_leaves (validator_id, leaf_index, signing_root) VALUES (?1, ?2, ?3)", params![c.validator_id, leaf, signing_root.as_slice()])?;
        txn.execute(
            "INSERT INTO xmss_counter_reservations_v022 (validator_id, leaf_index, purpose, object_id, signing_root) VALUES (?1, ?2, ?3, ?4, ?5)",
            params![c.validator_id, leaf, purpose.as_slice(), object_id.as_slice(), signing_root.as_slice()],
        )?;
        let next = c.next.checked_add(1).ok_or(NotSafe::ConsistencyError)?;
        let next = i64::try_from(next).map_err(|_| NotSafe::ConsistencyError)?;
        txn.execute(
            "UPDATE xmss_leaf_counters_v022 SET next_leaf = ?1 WHERE validator_id = ?2",
            params![next, c.validator_id],
        )?;
        Ok((leaf, Safe::Valid))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;
    use types::{XmssPublicKey, encode_deposit_pubkey};

    fn key(byte: u8) -> PublicKeyBytes {
        encode_deposit_pubkey(XmssPublicKey::from([byte; 32])).unwrap()
    }
    fn reserve(
        db: &SlashingDatabase,
        key: &PublicKeyBytes,
        object: u8,
    ) -> Result<(u32, Safe), NotSafe> {
        db.reserve_xmss_counter_v022(
            key,
            Hash256::with_last_byte(7),
            Hash256::with_last_byte(8),
            Hash256::with_last_byte(object),
            Hash256::with_last_byte(object),
            |_, _| Ok(()),
        )
    }
    fn setup(first: u32, last: u32) -> (tempfile::TempDir, SlashingDatabase, PublicKeyBytes) {
        let dir = tempdir().unwrap();
        let db = SlashingDatabase::create(&dir.path().join("counter")).unwrap();
        let key = key(1);
        db.register_validator(key).unwrap();
        db.initialize_unused_xmss_counter_v022(&key, Hash256::with_last_byte(7), first, last)
            .unwrap();
        (dir, db, key)
    }

    #[test]
    fn counter_commits_before_signing_and_retries_exact_request_only() {
        let (_dir, db, key) = setup(3, 10);
        assert_eq!(reserve(&db, &key, 1).unwrap(), (3, Safe::Valid));
        // Simulate a worker failure: no signature produced, reservation retained.
        assert_eq!(reserve(&db, &key, 1).unwrap(), (3, Safe::SameData));
        assert_eq!(reserve(&db, &key, 2).unwrap(), (4, Safe::Valid));
        assert_eq!(
            db.reserve_xmss_counter_v022(
                &key,
                Hash256::with_last_byte(7),
                Hash256::with_last_byte(8),
                Hash256::with_last_byte(1),
                Hash256::with_last_byte(99),
                |_, _| Ok(())
            ),
            Err(NotSafe::ConflictingXmssCounterRequest(key))
        );
        // Different signing purposes share one key-global allocation stream.
        assert_eq!(
            db.reserve_xmss_counter_v022(
                &key,
                Hash256::with_last_byte(7),
                Hash256::with_last_byte(9),
                Hash256::with_last_byte(1),
                Hash256::with_last_byte(1),
                |_, _| Ok(())
            )
            .unwrap(),
            (5, Safe::Valid)
        );
        assert_eq!(
            db.reserve_xmss_counter_v022(
                &key,
                Hash256::with_last_byte(7),
                Hash256::with_last_byte(8),
                Hash256::with_last_byte(3),
                Hash256::with_last_byte(3),
                |_, _| Err(NotSafe::ConsistencyError)
            ),
            Err(NotSafe::ConsistencyError)
        );
        assert_eq!(reserve(&db, &key, 3).unwrap(), (6, Safe::Valid));
    }

    #[test]
    fn counter_sdk_u32_boundary_exhaustion_and_retry() {
        let (_dir, db, key) = setup(u32::MAX - 1, u32::MAX);
        assert_eq!(reserve(&db, &key, 1).unwrap().0, u32::MAX - 1);
        assert_eq!(reserve(&db, &key, 2).unwrap().0, u32::MAX);
        assert_eq!(
            reserve(&db, &key, 3),
            Err(NotSafe::XmssCounterExhausted(key))
        );
        assert_eq!(reserve(&db, &key, 2).unwrap(), (u32::MAX, Safe::SameData));
        assert_eq!(
            db.check_xmss_counter_history_v022(
                &key,
                Hash256::with_last_byte(7),
                u32::MAX - 1,
                u32::MAX,
                1u64 << 32
            )
            .unwrap(),
            1u64 << 32
        );
    }

    #[test]
    fn concurrent_counter_reservations_never_reuse_a_leaf() {
        let (_dir, db, key) = setup(0, 100);
        let threads: Vec<_> = (1..=24)
            .map(|object| {
                let db = db.clone();
                std::thread::spawn(move || reserve(&db, &key, object).unwrap().0)
            })
            .collect();
        let mut leaves: Vec<_> = threads
            .into_iter()
            .map(|thread| thread.join().unwrap())
            .collect();
        leaves.sort_unstable();
        assert_eq!(leaves, (0..24).collect::<Vec<_>>());
        assert_eq!(
            db.check_xmss_counter_history_v022(&key, Hash256::with_last_byte(7), 0, 100, 24)
                .unwrap(),
            24
        );
    }

    #[test]
    fn complete_counter_restore_requires_readiness_and_external_high_water() {
        let (dir, db, key) = setup(0, 100);
        reserve(&db, &key, 1).unwrap();
        drop(db);
        std::fs::copy(dir.path().join("counter"), dir.path().join("stale")).unwrap();
        let db = SlashingDatabase::open(&dir.path().join("counter")).unwrap();
        assert_eq!(
            reserve(&db, &key, 2),
            Err(NotSafe::MissingXmssCounterHistory(key))
        );
        assert_eq!(
            db.check_xmss_counter_history_v022(&key, Hash256::with_last_byte(7), 0, 100, 1)
                .unwrap(),
            1
        );
        assert_eq!(reserve(&db, &key, 2).unwrap().0, 1);
        drop(db);
        std::fs::copy(dir.path().join("counter"), dir.path().join("restored")).unwrap();
        let restored = SlashingDatabase::open(&dir.path().join("restored")).unwrap();
        assert_eq!(
            restored
                .check_xmss_counter_history_v022(&key, Hash256::with_last_byte(7), 0, 100, 2)
                .unwrap(),
            2
        );
        assert_eq!(reserve(&restored, &key, 3).unwrap().0, 2);
        let stale = SlashingDatabase::open(&dir.path().join("stale")).unwrap();
        assert_eq!(
            stale.check_xmss_counter_history_v022(&key, Hash256::with_last_byte(7), 0, 100, 2),
            Err(NotSafe::XmssCounterHistoryRollback(key))
        );
        assert_eq!(
            stale.check_xmss_counter_history_v022(&key, Hash256::with_last_byte(6), 0, 100, 1),
            Err(NotSafe::XmssSigningHistoryNetworkMismatch(key))
        );
        assert_eq!(
            stale.check_xmss_counter_history_v022(&key, Hash256::with_last_byte(7), 1, 100, 1),
            Err(NotSafe::XmssCounterProfileMismatch(key))
        );
    }

    #[test]
    fn counter_refuses_partial_history_and_legacy_allocator() {
        let (_dir, db, key) = setup(0, 100);
        reserve(&db, &key, 1).unwrap();
        reserve(&db, &key, 2).unwrap();
        assert_eq!(
            db.initialize_unused_xmss_counter_v022(&key, Hash256::with_last_byte(7), 0, 100),
            Err(NotSafe::XmssCounterProfileMismatch(key))
        );
        assert_eq!(
            db.initialize_unused_xmss_keys(&[key], Hash256::with_last_byte(7)),
            Err(NotSafe::MissingXmssSigningHistory(key))
        );
        assert_eq!(
            db.with_transaction(|txn| db.reserve_xmss_leaf(
                txn,
                &key,
                2,
                Hash256::with_last_byte(3)
            )),
            Err(NotSafe::XmssCounterProfileMismatch(key))
        );
        db.with_transaction(|txn| -> Result<(), NotSafe> {
            txn.execute(
                "DELETE FROM xmss_counter_reservations_v022 WHERE leaf_index = 0",
                [],
            )?;
            Ok(())
        })
        .unwrap();
        assert_eq!(
            db.check_xmss_counter_history_v022(&key, Hash256::with_last_byte(7), 0, 100, 2),
            Err(NotSafe::XmssCounterHistoryRollback(key))
        );

        let (_dir, rollback, other_key) = setup(0, 100);
        reserve(&rollback, &other_key, 1).unwrap();
        reserve(&rollback, &other_key, 2).unwrap();
        rollback
            .with_transaction(|txn| -> Result<(), NotSafe> {
                txn.execute(
                    "DELETE FROM xmss_counter_reservations_v022 WHERE leaf_index = 1",
                    [],
                )?;
                txn.execute("DELETE FROM signed_leaves WHERE leaf_index = 1", [])?;
                txn.execute("UPDATE xmss_leaf_counters_v022 SET next_leaf = 1", [])?;
                Ok(())
            })
            .unwrap();
        assert_eq!(
            reserve(&rollback, &other_key, 3),
            Err(NotSafe::XmssCounterHistoryRollback(other_key))
        );
        // A caller cannot lower a high-water mark already observed by this DB
        // handle, even if the persisted rows form a consistent older prefix.
        assert_eq!(
            rollback.check_xmss_counter_history_v022(
                &other_key,
                Hash256::with_last_byte(7),
                0,
                100,
                0
            ),
            Err(NotSafe::XmssCounterHistoryRollback(other_key))
        );
    }

    #[test]
    fn keystore_or_legacy_history_does_not_initialize_latest_counter() {
        let dir = tempdir().unwrap();
        let db = SlashingDatabase::create(&dir.path().join("legacy")).unwrap();
        let key = key(2);
        db.register_validator(key).unwrap();
        assert_eq!(
            reserve(&db, &key, 1),
            Err(NotSafe::MissingXmssCounterHistory(key))
        );
        db.initialize_unused_xmss_keys(&[key], Hash256::with_last_byte(7))
            .unwrap();
        assert_eq!(
            db.initialize_unused_xmss_counter_v022(&key, Hash256::with_last_byte(7), 0, 100),
            Err(NotSafe::XmssCounterProfileMismatch(key))
        );

        let (_source_dir, source, latest_key) = setup(0, 100);
        let interchange = source
            .export_all_interchange_info(Hash256::with_last_byte(7))
            .unwrap();
        reserve(&source, &latest_key, 1).unwrap();
        assert!(matches!(
            source.export_all_interchange_info(Hash256::with_last_byte(7)),
            Err(crate::InterchangeError::XmssLeavesNotRepresentable(_))
        ));
        let target = SlashingDatabase::create(&dir.path().join("interchange")).unwrap();
        target
            .import_interchange_info(interchange, Hash256::with_last_byte(7))
            .unwrap();
        assert_eq!(
            reserve(&target, &latest_key, 2),
            Err(NotSafe::MissingXmssCounterHistory(latest_key))
        );
        assert_eq!(
            target.check_xmss_counter_history_v022(
                &latest_key,
                Hash256::with_last_byte(7),
                0,
                100,
                1
            ),
            Err(NotSafe::MissingXmssCounterHistory(latest_key))
        );
    }

    #[test]
    fn builder_journal_checkpoint_is_chain_bound_cas_without_consuming_a_leaf() {
        let (_dir, db, key) = setup(42, 51);
        let genesis = Hash256::with_last_byte(7);
        let first = Hash256::repeat_byte(0x41);
        let second = Hash256::repeat_byte(0x42);
        assert_eq!(
            db.xmss_builder_journal_root_v022(&key, genesis).unwrap(),
            None
        );
        db.commit_xmss_builder_journal_root_v022(&key, genesis, None, first)
            .unwrap();
        db.commit_xmss_builder_journal_root_v022(&key, genesis, None, first)
            .unwrap();
        assert_eq!(
            db.check_xmss_counter_history_v022(&key, genesis, 42, 51, 42)
                .unwrap(),
            42
        );
        assert_eq!(
            db.commit_xmss_builder_journal_root_v022(&key, genesis, None, second),
            Err(NotSafe::ConflictingXmssBuilderJournal(key))
        );
        db.commit_xmss_builder_journal_root_v022(&key, genesis, Some(first), second)
            .unwrap();
        assert_eq!(
            db.xmss_builder_journal_root_v022(&key, genesis).unwrap(),
            Some(second)
        );
        assert_eq!(
            db.xmss_builder_journal_root_v022(&key, Hash256::repeat_byte(8)),
            Err(NotSafe::XmssSigningHistoryNetworkMismatch(key))
        );
        assert!(
            db.commit_xmss_builder_journal_root_v022(&key, genesis, Some(second), Hash256::ZERO)
                .is_err()
        );
        assert_eq!(
            db.check_xmss_counter_history_v022(&key, genesis, 42, 51, 42)
                .unwrap(),
            42
        );
    }

    #[test]
    fn builder_journal_missing_used_history_binding_cannot_be_reinitialized() {
        use crate::xmss_signer_v022::{Duty, purpose};
        for duty in [
            Duty::ExecutionPayloadBid,
            Duty::ExecutionPayloadEnvelope,
            Duty::NativeILCoverage8288,
        ] {
            let (_dir, db, key) = setup(42, 51);
            let genesis = Hash256::with_last_byte(7);
            db.reserve_xmss_counter_v022(
                &key,
                genesis,
                purpose(duty as u8),
                Hash256::repeat_byte(1),
                Hash256::repeat_byte(2),
                |_, _| Ok(()),
            )
            .unwrap();
            assert_eq!(
                db.commit_xmss_builder_journal_root_v022(
                    &key,
                    genesis,
                    None,
                    Hash256::repeat_byte(3)
                ),
                Err(NotSafe::MissingXmssBuilderJournal(key))
            );
            assert_eq!(
                db.check_xmss_counter_history_v022(&key, genesis, 42, 51, 43)
                    .unwrap(),
                43
            );
        }
        // An original preregistration already has a durable counter reservation
        // before the builder process exists. First journal binding must preserve it.
        let (_dir, db, key) = setup(42, 51);
        let genesis = Hash256::with_last_byte(7);
        db.reserve_xmss_counter_v022(
            &key,
            genesis,
            purpose(Duty::BuilderPreregistration as u8),
            Hash256::repeat_byte(1),
            Hash256::repeat_byte(2),
            |_, _| Ok(()),
        )
        .unwrap();
        db.commit_xmss_builder_journal_root_v022(&key, genesis, None, Hash256::repeat_byte(3))
            .unwrap();
        assert_eq!(
            db.check_xmss_counter_history_v022(&key, genesis, 42, 51, 43)
                .unwrap(),
            43
        );
    }

    #[test]
    fn builder_journal_checkpoint_survives_complete_db_restore_and_bounds_competing_updates() {
        use std::sync::Arc;
        let (dir, db, key) = setup(42, 51);
        let genesis = Hash256::with_last_byte(7);
        let first = Hash256::repeat_byte(0x31);
        let db = Arc::new(db);
        db.commit_xmss_builder_journal_root_v022(&key, genesis, None, first)
            .unwrap();
        let threads: Vec<_> = [Hash256::repeat_byte(0x32), Hash256::repeat_byte(0x33)]
            .into_iter()
            .map(|next| {
                let db = db.clone();
                std::thread::spawn(move || {
                    db.commit_xmss_builder_journal_root_v022(&key, genesis, Some(first), next)
                })
            })
            .collect();
        let results: Vec<_> = threads
            .into_iter()
            .map(|thread| thread.join().unwrap())
            .collect();
        assert_eq!(results.iter().filter(|result| result.is_ok()).count(), 1);
        let current = db.xmss_builder_journal_root_v022(&key, genesis).unwrap();
        let backup = dir.path().join("complete-builder-history.sqlite");
        // Close/checkpoint and copy the complete database, as required by the
        // independent fence recovery procedure. No BLS interchange substitution.
        let db = Arc::try_unwrap(db).ok().unwrap();
        drop(db);
        std::fs::copy(dir.path().join("counter"), &backup).unwrap();
        let restored = SlashingDatabase::open(&backup).unwrap();
        restored
            .check_xmss_counter_history_v022(&key, genesis, 42, 51, 42)
            .unwrap();
        assert_eq!(
            restored
                .xmss_builder_journal_root_v022(&key, genesis)
                .unwrap(),
            current
        );
    }
}
