//! Utilities for managing database schema changes.
mod migration_schema_v29;
mod migration_schema_v30;
mod migration_schema_v31;
mod migration_schema_v32;

use crate::beacon_chain::BeaconChainTypes;
use migration_schema_v29::{downgrade_from_v29, upgrade_to_v29};
use migration_schema_v30::{downgrade_from_v30, upgrade_to_v30};
use migration_schema_v31::{downgrade_from_v31, upgrade_to_v31};
use migration_schema_v32::{downgrade_from_v32, upgrade_to_v32};
use std::sync::Arc;
use store::Error as StoreError;
use store::hot_cold_store::{HotColdDB, HotColdDBError};
use store::metadata::{CURRENT_SCHEMA_VERSION, SchemaVersion};

/// Migrate the database from one schema version to another, applying all requisite mutations.
///
/// Migrations from schema versions prior to v28 are no longer supported.
pub fn migrate_schema<T: BeaconChainTypes>(
    db: Arc<HotColdDB<T::EthSpec, T::HotStore, T::ColdStore>>,
    from: SchemaVersion,
    to: SchemaVersion,
) -> Result<(), StoreError> {
    match (from, to) {
        // Migrating from the current schema version to itself is always OK, a no-op.
        (_, _) if from == to && to == CURRENT_SCHEMA_VERSION => Ok(()),
        // Current Heze removes physical fields and uses native extended authentication.
        // Reject incompatible retained history before any metadata is changed.
        (_, _)
            if from.as_u64() >= 35 && to.as_u64() < 35 && db.has_current_profile_history()? =>
        {
            Err(HotColdDBError::UnsupportedSchemaVersion {
                target_version: to,
                current_version: from,
            }
            .into())
        }
        (SchemaVersion(34), SchemaVersion(35)) | (SchemaVersion(35), SchemaVersion(34)) => {
            db.store_schema_version_atomically(to, vec![])
        }
        // Pre-PQ BLS registries retain their schema-32 bytes. PQ registries, XOR
        // diffs and retained dual identities must never be exposed to an older reader.
        (_, _) if (from.as_u64() < 33) != (to.as_u64() < 33) && db.has_pq_registry_history()? => {
            Err(HotColdDBError::UnsupportedSchemaVersion {
                target_version: to,
                current_version: from,
            }
            .into())
        }
        (SchemaVersion(32), SchemaVersion(33)) | (SchemaVersion(33), SchemaVersion(32)) => {
            db.store_schema_version_atomically(to, vec![])
        }
        // Schema 34 retains native EIP-8483 requests separately from old payload summaries.
        // Older readers cannot serve native predecessor data. Keep lossless BLS-only
        // metadata changes available, and reject retained incompatible history first.
        (_, _)
            if from.as_u64() >= 34
                && to.as_u64() < 34
                && (db.has_eip8483_registry_history()? || db.has_pq_registry_history()?) =>
        {
            Err(HotColdDBError::UnsupportedSchemaVersion {
                target_version: to,
                current_version: from,
            }
            .into())
        }
        (SchemaVersion(33), SchemaVersion(34)) | (SchemaVersion(34), SchemaVersion(33)) => {
            db.store_schema_version_atomically(to, vec![])
        }
        // Upgrade across multiple versions by recursively migrating one step at a time.
        (_, _) if from.as_u64() + 1 < to.as_u64() => {
            let next = SchemaVersion(from.as_u64() + 1);
            migrate_schema::<T>(db.clone(), from, next)?;
            migrate_schema::<T>(db, next, to)
        }
        // Downgrade across multiple versions by recursively migrating one step at a time.
        (_, _) if to.as_u64() + 1 < from.as_u64() => {
            let next = SchemaVersion(from.as_u64() - 1);
            migrate_schema::<T>(db.clone(), from, next)?;
            migrate_schema::<T>(db, next, to)
        }
        // Upgrade from v28 to v29.
        (SchemaVersion(28), SchemaVersion(29)) => {
            let ops = upgrade_to_v29::<T>(&db)?;
            db.store_schema_version_atomically(to, ops)
        }
        // Downgrade from v29 to v28.
        (SchemaVersion(29), SchemaVersion(28)) => {
            let ops = downgrade_from_v29::<T>(&db)?;
            db.store_schema_version_atomically(to, ops)
        }
        // Upgrade from v29 to v30.
        (SchemaVersion(29), SchemaVersion(30)) => {
            let ops = upgrade_to_v30::<T>(&db)?;
            db.store_schema_version_atomically(to, ops)
        }
        // Downgrade from v30 to v29.
        (SchemaVersion(30), SchemaVersion(29)) => {
            let ops = downgrade_from_v30::<T>(&db)?;
            db.store_schema_version_atomically(to, ops)
        }
        // Upgrade from v30 to v31.
        (SchemaVersion(30), SchemaVersion(31)) => {
            let ops = upgrade_to_v31::<T>(&db)?;
            db.store_schema_version_atomically(to, ops)
        }
        // Downgrade from v31 to v30.
        (SchemaVersion(31), SchemaVersion(30)) => {
            let ops = downgrade_from_v31::<T>(&db)?;
            db.store_schema_version_atomically(to, ops)
        }
        // Upgrade from v31 to v32.
        (SchemaVersion(31), SchemaVersion(32)) => {
            let ops = upgrade_to_v32::<T>(&db)?;
            db.store_schema_version_atomically(to, ops)
        }
        // Downgrade from v32 to v31.
        (SchemaVersion(32), SchemaVersion(31)) => {
            let ops = downgrade_from_v32::<T>(&db)?;
            db.store_schema_version_atomically(to, ops)
        }
        // Anything else is an error.
        (_, _) => Err(HotColdDBError::UnsupportedSchemaVersion {
            target_version: to,
            current_version: from,
        }
        .into()),
    }
}

#[cfg(test)]
mod legacy_registry_tests {
    use super::*;
    use crate::test_utils::EphemeralHarnessType;
    use store::{DBColumn, KeyValueStore, MemoryStore, StoreConfig};
    use types::{EthSpec, Hash256, MinimalEthSpec};
    type E = MinimalEthSpec;
    type T = EphemeralHarnessType<E>;

    #[test]
    fn schema_35_legacy_round_trip_and_native_authentication_fence_preserve_every_byte() {
        use types::{EthSpec, ForkName};
        let spec = Arc::new(ForkName::HezeCurrent.make_genesis_spec(E::default_spec()));
        let db = Arc::new(
            HotColdDB::<E, MemoryStore, MemoryStore>::open_ephemeral(StoreConfig::default(), spec)
                .unwrap(),
        );
        let key = Hash256::repeat_byte(0x35);
        let legacy = types::test_utils::generate_deterministic_keypair(0)
            .pk
            .compress()
            .serialize();
        db.hot_db
            .put_bytes(DBColumn::PubkeyCache, key.as_slice(), &legacy)
            .unwrap();
        db.store_schema_version(SchemaVersion(34)).unwrap();
        migrate_schema::<T>(db.clone(), SchemaVersion(34), SchemaVersion(35)).unwrap();
        migrate_schema::<T>(db.clone(), SchemaVersion(35), SchemaVersion(34)).unwrap();
        assert_eq!(
            db.hot_db
                .get_bytes(DBColumn::PubkeyCache, key.as_slice())
                .unwrap()
                .unwrap(),
            legacy
        );
        migrate_schema::<T>(db.clone(), SchemaVersion(34), SchemaVersion(35)).unwrap();
        let auth =
            types::CurrentEnvelopeAuth::<E>::Heze((Default::default(), bls::Signature::empty()));
        use ssz::Encode;
        let bytes = auth.as_ssz_bytes();
        db.hot_db
            .put_bytes(DBColumn::CurrentPayloadAuth, key.as_slice(), &bytes)
            .unwrap();
        for target in [34, 33, 32] {
            assert!(
                migrate_schema::<T>(db.clone(), SchemaVersion(35), SchemaVersion(target)).is_err()
            );
            assert_eq!(
                db.get_item::<SchemaVersion>(&store::metadata::SCHEMA_VERSION_KEY)
                    .unwrap(),
                Some(SchemaVersion(35))
            );
            assert_eq!(
                db.hot_db
                    .get_bytes(DBColumn::CurrentPayloadAuth, key.as_slice())
                    .unwrap()
                    .unwrap(),
                bytes
            );
            assert_eq!(
                db.hot_db
                    .get_bytes(DBColumn::PubkeyCache, key.as_slice())
                    .unwrap()
                    .unwrap(),
                legacy
            );
        }
    }

    #[test]
    fn legacy_registry_schema_round_trip_preserves_full_bls_records() {
        let db = Arc::new(
            HotColdDB::<E, MemoryStore, MemoryStore>::open_ephemeral(
                StoreConfig::default(),
                Arc::new(E::default_spec()),
            )
            .unwrap(),
        );
        let key = Hash256::repeat_byte(1);
        let bytes = types::test_utils::generate_deterministic_keypair(0)
            .pk
            .compress()
            .serialize();
        db.hot_db
            .put_bytes(DBColumn::PubkeyCache, key.as_slice(), &bytes)
            .unwrap();
        db.store_schema_version(SchemaVersion(33)).unwrap();
        for (from, to) in [(33, 32), (32, 33)] {
            migrate_schema::<T>(db.clone(), SchemaVersion(from), SchemaVersion(to)).unwrap();
            assert_eq!(
                db.get_item::<SchemaVersion>(&store::metadata::SCHEMA_VERSION_KEY)
                    .unwrap(),
                Some(SchemaVersion(to))
            );
            assert_eq!(
                db.hot_db
                    .get_bytes(DBColumn::PubkeyCache, key.as_slice())
                    .unwrap()
                    .unwrap(),
                bytes
            );
        }
    }

    #[test]
    fn pq_and_dual_identity_schema_downgrade_rejects_before_any_mutation() {
        for bytes in [
            vec![4; 32],
            [b"LHP1".as_slice(), &[5; 48], &[6; 32]].concat(),
        ] {
            let db = Arc::new(
                HotColdDB::<E, MemoryStore, MemoryStore>::open_ephemeral(
                    StoreConfig::default(),
                    Arc::new(E::default_spec()),
                )
                .unwrap(),
            );
            let key = Hash256::repeat_byte(1);
            db.hot_db
                .put_bytes(DBColumn::PubkeyCache, key.as_slice(), &bytes)
                .unwrap();
            db.store_schema_version(SchemaVersion(33)).unwrap();
            assert!(migrate_schema::<T>(db.clone(), SchemaVersion(33), SchemaVersion(28)).is_err());
            assert_eq!(
                db.get_item::<SchemaVersion>(&store::metadata::SCHEMA_VERSION_KEY)
                    .unwrap(),
                Some(SchemaVersion(33))
            );
            assert_eq!(
                db.hot_db
                    .get_bytes(DBColumn::PubkeyCache, key.as_slice())
                    .unwrap()
                    .unwrap(),
                bytes
            );
        }
    }
}

#[cfg(test)]
mod eip8483_schema_tests {
    use super::*;
    use crate::test_utils::EphemeralHarnessType;
    use store::{DBColumn, KeyValueStore, MemoryStore, StoreConfig};
    use types::{EthSpec, Hash256, MinimalEthSpec};

    #[test]
    fn schema_34_legacy_bls_round_trips_without_rewriting_records() {
        type E = MinimalEthSpec;
        type T = EphemeralHarnessType<E>;
        let mut spec = types::ForkName::Gloas.make_genesis_spec(E::default_spec());
        spec.eip8483_fork_epoch = Some(types::Epoch::new(2));
        let db = Arc::new(
            HotColdDB::<E, MemoryStore, MemoryStore>::open_ephemeral(
                StoreConfig::default(),
                Arc::new(spec),
            )
            .unwrap(),
        );
        let key = Hash256::repeat_byte(1);
        let bytes = types::test_utils::generate_deterministic_keypair(0)
            .pk
            .compress()
            .serialize();
        db.hot_db
            .put_bytes(DBColumn::PubkeyCache, key.as_slice(), &bytes)
            .unwrap();
        db.store_schema_version(SchemaVersion(32)).unwrap();
        for (from, to) in [(32, 34), (34, 32), (32, 33), (33, 34), (34, 33)] {
            migrate_schema::<T>(db.clone(), SchemaVersion(from), SchemaVersion(to)).unwrap();
            assert_eq!(
                db.get_item::<SchemaVersion>(&store::metadata::SCHEMA_VERSION_KEY)
                    .unwrap(),
                Some(SchemaVersion(to))
            );
            assert_eq!(
                db.hot_db
                    .get_bytes(DBColumn::PubkeyCache, key.as_slice())
                    .unwrap()
                    .unwrap(),
                bytes
            );
        }
    }

    #[test]
    fn schema_34_retained_native_history_rejects_before_any_metadata_change() {
        use ssz::Encode;
        use store::hot_cold_store::OptionalDiffBaseState;
        type E = MinimalEthSpec;
        type T = EphemeralHarnessType<E>;
        let slot = types::Epoch::new(2).start_slot(E::slots_per_epoch());
        let root = Hash256::repeat_byte(1);
        let hot = store::HotStateSummary {
            slot,
            latest_block_root: root,
            latest_block_slot: slot,
            diff_base_state: OptionalDiffBaseState::Snapshot(0),
            previous_state_root: Hash256::ZERO,
        }
        .as_ssz_bytes();
        // ColdStateSummary is a fixed SSZ container containing only its slot.
        for (column, cold, bytes) in [
            (DBColumn::BeaconStateHotSummary, false, hot),
            (DBColumn::BeaconColdStateSummary, true, slot.as_ssz_bytes()),
            (DBColumn::Eip8483PayloadSummary, false, vec![0]),
        ] {
            let mut spec = types::ForkName::Gloas.make_genesis_spec(E::default_spec());
            spec.eip8483_fork_epoch = Some(types::Epoch::new(2));
            let db = Arc::new(
                HotColdDB::<E, MemoryStore, MemoryStore>::open_ephemeral(
                    StoreConfig::default(),
                    Arc::new(spec),
                )
                .unwrap(),
            );
            if cold {
                db.cold_db
                    .put_bytes(column, root.as_slice(), &bytes)
                    .unwrap();
            } else {
                db.hot_db
                    .put_bytes(column, root.as_slice(), &bytes)
                    .unwrap();
            }
            db.store_schema_version(SchemaVersion(34)).unwrap();
            for target in [33, 32, 28] {
                assert!(
                    migrate_schema::<T>(db.clone(), SchemaVersion(34), SchemaVersion(target))
                        .is_err()
                );
                assert_eq!(
                    db.get_item::<SchemaVersion>(&store::metadata::SCHEMA_VERSION_KEY)
                        .unwrap(),
                    Some(SchemaVersion(34))
                );
                let retained = if cold {
                    db.cold_db.get_bytes(column, root.as_slice())
                } else {
                    db.hot_db.get_bytes(column, root.as_slice())
                };
                assert_eq!(retained.unwrap().unwrap(), bytes);
            }
        }
    }

    #[test]
    fn schema_34_preserves_existing_bls_and_pq_records_and_rejects_downgrade() {
        type E = MinimalEthSpec;
        type T = EphemeralHarnessType<E>;
        let db = Arc::new(
            HotColdDB::<E, MemoryStore, MemoryStore>::open_ephemeral(
                StoreConfig::default(),
                Arc::new(E::default_spec()),
            )
            .unwrap(),
        );
        let key = types::test_utils::generate_deterministic_keypair(0)
            .pk
            .compress();
        let bls_bytes = key.serialize().to_vec();
        let pq_bytes = ssz::Encode::as_ssz_bytes(&types::compute_legacy_xmss_pubkey(&key));
        let bls_index = Hash256::repeat_byte(1);
        let pq_index = Hash256::repeat_byte(2);
        db.hot_db
            .put_bytes(DBColumn::PubkeyCache, bls_index.as_slice(), &bls_bytes)
            .unwrap();
        db.hot_db
            .put_bytes(DBColumn::PubkeyCache, pq_index.as_slice(), &pq_bytes)
            .unwrap();
        db.store_schema_version(SchemaVersion(33)).unwrap();
        migrate_schema::<T>(db.clone(), SchemaVersion(33), SchemaVersion(34)).unwrap();
        assert_eq!(
            db.get_item::<SchemaVersion>(&store::metadata::SCHEMA_VERSION_KEY)
                .unwrap(),
            Some(SchemaVersion(34))
        );
        assert_eq!(
            db.hot_db
                .get_bytes(DBColumn::PubkeyCache, bls_index.as_slice())
                .unwrap()
                .unwrap(),
            bls_bytes
        );
        assert_eq!(
            db.hot_db
                .get_bytes(DBColumn::PubkeyCache, pq_index.as_slice())
                .unwrap()
                .unwrap(),
            pq_bytes
        );
        assert!(migrate_schema::<T>(db.clone(), SchemaVersion(34), SchemaVersion(33)).is_err());
        assert_eq!(
            db.get_item::<SchemaVersion>(&store::metadata::SCHEMA_VERSION_KEY)
                .unwrap(),
            Some(SchemaVersion(34))
        );
    }
}
