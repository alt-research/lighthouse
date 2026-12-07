//! Local ERC-8519 signing-history readiness. This is not EIP-3076 interchange.
//!
//! A complete offline copy of this database preserves both readiness and every
//! leaf reservation. A keystore alone, or BLS interchange, cannot grant readiness.
use crate::{NotSafe, SlashingDatabase};
use bls::PublicKeyBytes;
use rusqlite::{OptionalExtension, Transaction, params};
use types::Hash256;

impl SlashingDatabase {
    /// Explicit operator assertion for never-used keys, not a recovery operation.
    /// Existing reservations without readiness must never be relabelled fresh.
    pub fn initialize_unused_xmss_keys(
        &self,
        public_keys: &[PublicKeyBytes],
        genesis_validators_root: Hash256,
    ) -> Result<(), NotSafe> {
        self.with_transaction(|txn| {
            for public_key in public_keys {
                let validator_id = self.get_validator_id_in_txn(txn, public_key)?;
                let bytes = public_key.serialize();
                if bytes.get(..16) != Some(&[0; 16]) || bytes.get(16..) == Some(&[0; 32]) {
                    return Err(NotSafe::ConsistencyError);
                }
                if self.xmss_history_root(txn, validator_id)?.is_some() {
                    self.check_xmss_signing_history(txn, public_key, genesis_validators_root)?;
                    continue;
                }
                let used: bool = txn.query_row(
                    "SELECT EXISTS(SELECT 1 FROM signed_leaves WHERE validator_id = ?1)
                     OR EXISTS(SELECT 1 FROM signed_blocks WHERE validator_id = ?1)
                     OR EXISTS(SELECT 1 FROM signed_attestations WHERE validator_id = ?1)
                     OR EXISTS(SELECT 1 FROM xmss_leaf_counters_v022 WHERE validator_id = ?1)",
                    [validator_id],
                    |row| row.get(0),
                )?;
                if used {
                    return Err(NotSafe::MissingXmssSigningHistory(*public_key));
                }
                txn.execute(
                    "INSERT INTO xmss_signing_history (validator_id, genesis_validators_root)
                     VALUES (?1, ?2)",
                    params![validator_id, genesis_validators_root.as_slice()],
                )?;
            }
            Ok(())
        })
    }

    fn xmss_history_root(
        &self,
        txn: &Transaction,
        validator_id: i64,
    ) -> Result<Option<Vec<u8>>, NotSafe> {
        Ok(txn
            .query_row(
                "SELECT genesis_validators_root FROM xmss_signing_history WHERE validator_id = ?1",
                [validator_id],
                |row| row.get(0),
            )
            .optional()?)
    }

    /// Check readiness in the same transaction as the leaf reservation.
    pub fn check_xmss_signing_history(
        &self,
        txn: &Transaction,
        public_key: &PublicKeyBytes,
        genesis_validators_root: Hash256,
    ) -> Result<(), NotSafe> {
        let validator_id = self.get_validator_id_in_txn(txn, public_key)?;
        let root = self
            .xmss_history_root(txn, validator_id)?
            .ok_or(NotSafe::MissingXmssSigningHistory(*public_key))?;
        if root != genesis_validators_root.as_slice() {
            return Err(NotSafe::XmssSigningHistoryNetworkMismatch(*public_key));
        }
        Ok(())
    }

    pub fn check_xmss_signing_histories(
        &self,
        public_keys: &[PublicKeyBytes],
        genesis_validators_root: Hash256,
    ) -> Result<(), NotSafe> {
        self.with_transaction(|txn| {
            for key in public_keys {
                self.check_xmss_signing_history(txn, key, genesis_validators_root)?;
            }
            Ok(())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Safe, interchange::Interchange};
    use tempfile::tempdir;
    use types::{XmssPublicKey, encode_deposit_pubkey};

    fn key(byte: u8) -> PublicKeyBytes {
        encode_deposit_pubkey(XmssPublicKey::from([byte; 32])).unwrap()
    }

    #[test]
    fn keystore_only_or_bls_interchange_cannot_grant_xmss_history() {
        let dir = tempdir().unwrap();
        let source = SlashingDatabase::create(&dir.path().join("source")).unwrap();
        let key = key(1);
        let root = Hash256::with_last_byte(2);
        source.register_validator(key).unwrap();
        source.initialize_unused_xmss_keys(&[key], root).unwrap();
        let interchange = source.export_all_interchange_info(root).unwrap();
        let interchange =
            Interchange::from_json_str(&serde_json::to_string(&interchange).unwrap()).unwrap();
        let target = SlashingDatabase::create(&dir.path().join("target")).unwrap();
        target.import_interchange_info(interchange, root).unwrap();
        assert_eq!(
            target.check_xmss_signing_histories(&[key], root),
            Err(NotSafe::MissingXmssSigningHistory(key))
        );
    }

    #[test]
    fn full_offline_database_restore_preserves_network_and_leaf_protection() {
        let dir = tempdir().unwrap();
        let source_path = dir.path().join("source");
        let source = SlashingDatabase::create(&source_path).unwrap();
        let key = key(2);
        let network = Hash256::with_last_byte(3);
        source.register_validator(key).unwrap();
        source.initialize_unused_xmss_keys(&[key], network).unwrap();
        source
            .with_transaction(|txn| source.reserve_xmss_leaf(txn, &key, 32_768, Hash256::ZERO))
            .unwrap();
        drop(source);
        let target_path = dir.path().join("target");
        std::fs::copy(&source_path, &target_path).unwrap();
        let restored = SlashingDatabase::open(&target_path).unwrap();
        restored
            .check_xmss_signing_histories(&[key], network)
            .unwrap();
        // An explicit fresh assertion is idempotent only for an already-ready key.
        restored
            .initialize_unused_xmss_keys(&[key], network)
            .unwrap();
        assert_eq!(
            restored.check_xmss_signing_histories(&[key], Hash256::ZERO),
            Err(NotSafe::XmssSigningHistoryNetworkMismatch(key))
        );
        assert_eq!(
            restored.with_transaction(|txn| restored.reserve_xmss_leaf(
                txn,
                &key,
                32_768,
                Hash256::ZERO
            )),
            Ok(Safe::SameData)
        );
        assert_eq!(
            restored.with_transaction(|txn| restored.reserve_xmss_leaf(txn, &key, 32_768, network)),
            Err(NotSafe::ConflictingXmssLeaf(32_768))
        );
    }

    #[test]
    fn fresh_initialization_cannot_erase_existing_history_or_partially_commit() {
        let dir = tempdir().unwrap();
        let db = SlashingDatabase::create(&dir.path().join("db")).unwrap();
        let keys = [key(3), key(4)];
        db.register_validators(keys.iter()).unwrap();
        db.with_transaction(|txn| db.reserve_xmss_leaf(txn, &keys[1], 7, Hash256::ZERO))
            .unwrap();
        assert_eq!(
            db.initialize_unused_xmss_keys(&keys, Hash256::ZERO),
            Err(NotSafe::MissingXmssSigningHistory(keys[1]))
        );
        assert_eq!(
            db.check_xmss_signing_histories(&keys[..1], Hash256::ZERO),
            Err(NotSafe::MissingXmssSigningHistory(keys[0]))
        );
    }
}
