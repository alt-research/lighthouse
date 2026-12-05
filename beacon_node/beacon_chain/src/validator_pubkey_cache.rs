use crate::errors::BeaconChainError;
use crate::{BeaconChainTypes, BeaconStore};
use bls::{PublicKey, PublicKeyBytes};
use fixed_bytes::FixedBytesExtended;
use ssz::{Decode, Encode};
use ssz_derive::{Decode, Encode};
use state_processing::per_block_processing::signature_sets;
use std::collections::HashMap;
use std::marker::PhantomData;
use store::{DBColumn, Error as StoreError, StoreItem, StoreOp};
use tracing::instrument;
use types::{BeaconState, BeaconStateError, Hash256, XmssPublicKey};

/// Cached XMSS keys by validator index, with reverse lookup by public key.
///
/// This cache tracks appended indices. For an operation tied to a specific state, consult
/// that state's registry because an index can refer to different validators in different states.
pub struct ValidatorPubkeyCache<T: BeaconChainTypes> {
    pubkeys: Vec<XmssPublicKey>,
    legacy_bls_pubkeys: Vec<Option<PublicKey>>,
    indices: HashMap<XmssPublicKey, usize>,
    pq_identities: Vec<bool>,
    _phantom: PhantomData<T>,
}

impl<T: BeaconChainTypes> ValidatorPubkeyCache<T> {
    fn empty() -> Self {
        Self {
            pubkeys: Vec::new(),
            legacy_bls_pubkeys: Vec::new(),
            indices: HashMap::new(),
            pq_identities: Vec::new(),
            _phantom: PhantomData,
        }
    }

    /// Create a new cache from the validator registry and immediately write it to disk.
    #[instrument(name = "validator_pubkey_cache_new", skip_all)]
    pub fn new(
        state: &BeaconState<T::EthSpec>,
        store: BeaconStore<T>,
    ) -> Result<Self, BeaconChainError> {
        let mut cache = Self::empty();
        let store_ops = cache.import_new_pubkeys(state)?;
        store.do_atomically_with_block_and_blobs_cache(store_ops)?;
        Ok(cache)
    }

    /// Load the pubkey cache from the given on-disk database.
    #[instrument(name = "validator_pubkey_cache_load_from_store", skip_all)]
    pub fn load_from_store(store: BeaconStore<T>) -> Result<Self, BeaconChainError> {
        let mut cache = Self::empty();
        for validator_index in 0.. {
            let Some(DatabasePubkey {
                pubkey,
                legacy_bls_pubkey,
                pq_identity,
            }) = store.get_item(&DatabasePubkey::key_for_index(validator_index))?
            else {
                break;
            };
            if cache.indices.insert(pubkey, validator_index).is_some() {
                return Err(BeaconChainError::DuplicateValidatorPublicKey);
            }
            if let Some(key) = legacy_bls_pubkey {
                let alias = types::compute_legacy_xmss_pubkey(&key);
                if cache
                    .indices
                    .insert(alias, validator_index)
                    .is_some_and(|index| index != validator_index)
                {
                    return Err(BeaconChainError::DuplicateValidatorPublicKey);
                }
            }
            let legacy = legacy_bls_pubkey
                .map(|key| key.decompress())
                .transpose()
                .map_err(BeaconChainError::InvalidValidatorPubkeyBytes)?;
            cache.legacy_bls_pubkeys.push(legacy);
            cache.pubkeys.push(pubkey);
            cache.pq_identities.push(pq_identity);
        }
        Ok(cache)
    }

    /// Add any newly appended validator keys from the registry.
    ///
    /// The caller must commit the returned I/O batch as part of block import.
    #[instrument(skip_all)]
    pub fn import_new_pubkeys(
        &mut self,
        state: &BeaconState<T::EthSpec>,
    ) -> Result<Vec<StoreOp<'static, T::EthSpec>>, BeaconChainError> {
        let is_pq = state.fork_name_unchecked() == types::ForkName::Pq;
        let start = if is_pq && self.pq_identities.iter().any(|value| !value) {
            0
        } else {
            self.len()
        };
        let mut updates = Vec::new();
        let mut seen = HashMap::new();
        for index in start..state.validators().len() {
            let entry = state.validator_entry(index)?;
            let (pubkey, legacy) = match entry {
                types::ValidatorRegistryEntry::Legacy(v) => (
                    v.pubkey,
                    Some(
                        v.bls_pubkey()
                            .decompress()
                            .map_err(BeaconChainError::InvalidValidatorPubkeyBytes)?,
                    ),
                ),
                types::ValidatorRegistryEntry::Pq(v) => (
                    v.pubkey,
                    self.legacy_bls_pubkeys.get(index).cloned().flatten(),
                ),
            };
            // Keep the historical BLS alias when the PQ fork changes the key at the same index.
            let aliases = std::iter::once(pubkey).chain(
                legacy
                    .as_ref()
                    .map(|key| types::compute_legacy_xmss_pubkey(&key.compress())),
            );
            for alias in aliases {
                if self.indices.get(&alias).is_some_and(|old| *old != index)
                    || seen.insert(alias, index).is_some_and(|old| old != index)
                {
                    return Err(BeaconChainError::DuplicateValidatorPublicKey);
                }
            }
            let record = DatabasePubkey {
                pubkey,
                legacy_bls_pubkey: legacy.as_ref().map(PublicKey::compress),
                pq_identity: is_pq,
            };
            updates.push((index, pubkey, legacy, record));
        }
        // Validate the entire batch before changing either the in-memory cache or the I/O batch.
        let mut store_ops = Vec::with_capacity(updates.len());
        for (index, pubkey, legacy, record) in updates {
            store_ops.push(StoreOp::KeyValueOp(
                record.as_kv_store_op(DatabasePubkey::key_for_index(index)),
            ));
            if index == self.len() {
                self.pubkeys.push(pubkey);
                self.legacy_bls_pubkeys.push(legacy);
                self.pq_identities.push(is_pq);
            } else {
                *self
                    .pubkeys
                    .get_mut(index)
                    .ok_or(BeaconStateError::UnknownValidator(index))? = pubkey;
                *self
                    .legacy_bls_pubkeys
                    .get_mut(index)
                    .ok_or(BeaconStateError::UnknownValidator(index))? = legacy;
                *self
                    .pq_identities
                    .get_mut(index)
                    .ok_or(BeaconStateError::UnknownValidator(index))? = is_pq;
            }
        }
        self.indices.extend(seen);
        Ok(store_ops)
    }

    pub fn get(&self, index: usize) -> Option<&XmssPublicKey> {
        self.pubkeys.get(index)
    }

    /// Return an explicit error when a BLS verification path tries to use the XMSS cache.
    pub fn get_bls(&self, index: usize) -> signature_sets::Result<&PublicKey> {
        self.get(index)
            .ok_or(signature_sets::Error::ValidatorUnknown(index as u64))?;
        self.legacy_bls_pubkeys
            .get(index)
            .and_then(Option::as_ref)
            .ok_or(BeaconStateError::BlsRegistryKeysUnavailable.into())
    }

    /// Resolve only a retained BLS identity, never a padded or hashed XMSS key.
    pub fn get_bls_index(&self, public_key: &PublicKeyBytes) -> Option<usize> {
        let index = self.get_index(&types::compute_legacy_xmss_pubkey(public_key))?;
        (self.get_bls(index).ok()?.compress() == *public_key).then_some(index)
    }

    pub fn get_index(&self, pubkey: &XmssPublicKey) -> Option<usize> {
        self.indices.get(pubkey).copied()
    }

    /// Exact records used by persistence and database invariant checks. A projected XMSS
    /// identity cannot stand in for a legacy BLS or a migrated dual-identity record.
    pub fn database_records(&self) -> impl Iterator<Item = DatabasePubkey> + '_ {
        self.pubkeys
            .iter()
            .zip(&self.legacy_bls_pubkeys)
            .zip(&self.pq_identities)
            .map(|((&pubkey, legacy), &pq_identity)| DatabasePubkey {
                pubkey,
                legacy_bls_pubkey: legacy.as_ref().map(PublicKey::compress),
                pq_identity,
            })
    }

    pub fn len(&self) -> usize {
        self.pubkeys.len()
    }

    pub fn is_empty(&self) -> bool {
        self.pubkeys.is_empty()
    }
}

/// XMSS key stored under the validator index as `Hash256::from_low_u64_be(index)`.
#[derive(Encode, Decode)]
pub struct DatabasePubkey {
    pubkey: XmssPublicKey,
    #[ssz(skip_serializing, skip_deserializing)]
    legacy_bls_pubkey: Option<PublicKeyBytes>,
    #[ssz(skip_serializing, skip_deserializing)]
    pq_identity: bool,
}

impl StoreItem for DatabasePubkey {
    fn db_column() -> DBColumn {
        DBColumn::PubkeyCache
    }

    fn as_store_bytes(&self) -> Vec<u8> {
        match (self.legacy_bls_pubkey, self.pq_identity) {
            (Some(key), true) => {
                let mut bytes = b"LHP1".to_vec();
                bytes.extend_from_slice(key.as_serialized());
                bytes.extend_from_slice(self.pubkey.as_bytes());
                bytes
            }
            (Some(key), false) => key.as_ssz_bytes(),
            (None, _) => self.as_ssz_bytes(),
        }
    }

    fn from_store_bytes(bytes: &[u8]) -> Result<Self, StoreError> {
        if bytes.len() == bls::PUBLIC_KEY_BYTES_LEN {
            let legacy = PublicKeyBytes::from_ssz_bytes(bytes)?;
            return Ok(Self {
                pubkey: types::compute_legacy_xmss_pubkey(&legacy),
                legacy_bls_pubkey: Some(legacy),
                pq_identity: false,
            });
        }
        if bytes.len() == 84 && bytes.starts_with(b"LHP1") {
            return Ok(Self {
                legacy_bls_pubkey: Some(PublicKeyBytes::from_ssz_bytes(bytes.get(4..52).ok_or(
                    StoreError::SszDecodeError(ssz::DecodeError::BytesInvalid("hybrid key".into())),
                )?)?),
                pubkey: XmssPublicKey::from_ssz_bytes(bytes.get(52..84).ok_or(
                    StoreError::SszDecodeError(ssz::DecodeError::BytesInvalid("hybrid key".into())),
                )?)?,
                pq_identity: true,
            });
        }
        let mut record = Self::from_ssz_bytes(bytes)?;
        record.pq_identity = true;
        Ok(record)
    }
}

impl DatabasePubkey {
    fn key_for_index(index: usize) -> Hash256 {
        Hash256::from_low_u64_be(index as u64)
    }

    pub fn from_pubkey(pubkey: &XmssPublicKey) -> Self {
        Self {
            pubkey: *pubkey,
            legacy_bls_pubkey: None,
            pq_identity: true,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_utils::EphemeralHarnessType;
    use std::sync::Arc;
    use store::HotColdDB;
    use types::{EthSpec, Spec};

    type T = EphemeralHarnessType<Spec>;

    fn state_with_keys(count: u8) -> BeaconState<Spec> {
        let spec = types::ForkName::Pq.make_genesis_spec(Spec::default_spec());
        let validators = (0..count.max(Spec::slots_per_epoch() as u8))
            .map(|i| state_processing::genesis::PqGenesisValidator {
                pubkey: [i; 32].into(),
                vrf_root: Hash256::ZERO,
                withdrawal_credentials: Hash256::ZERO,
                balance: spec.min_activation_balance,
            })
            .collect();
        let mut state = state_processing::genesis::initialize_pq_genesis(
            Hash256::ZERO,
            0,
            validators,
            None,
            &spec,
        )
        .unwrap();
        // Cache tests need short and duplicate registries, independent of committee
        // feasibility. Build a real PQ state, then select just the requested prefix.
        let entries = state
            .validators()
            .to_vec()
            .into_iter()
            .take(usize::from(count));
        state.set_validators_from_iter(entries).unwrap();
        state
    }

    fn store() -> BeaconStore<T> {
        Arc::new(HotColdDB::open_ephemeral(<_>::default(), Arc::new(Spec::default_spec())).unwrap())
    }

    fn check_cache(cache: &ValidatorPubkeyCache<T>, count: u8) {
        assert_eq!(cache.len(), usize::from(count));
        for i in 0..count {
            let pubkey = XmssPublicKey::from([i; 32]);
            assert_eq!(cache.get(usize::from(i)), Some(&pubkey));
            assert_eq!(cache.get_index(&pubkey), Some(usize::from(i)));
        }
        assert_eq!(cache.get(usize::from(count)), None);
    }

    #[test]
    fn initial_and_incremental_persistence() {
        let store = store();
        let cache = ValidatorPubkeyCache::new(&state_with_keys(32), store.clone()).unwrap();
        check_cache(&cache, 32);
        assert!(matches!(
            cache.get_bls(0),
            Err(signature_sets::Error::BeaconStateError(
                BeaconStateError::BlsRegistryKeysUnavailable
            ))
        ));

        let mut cache = ValidatorPubkeyCache::load_from_store(store.clone()).unwrap();
        check_cache(&cache, 32);
        assert!(
            cache
                .import_new_pubkeys(&state_with_keys(32))
                .unwrap()
                .is_empty()
        );

        let ops = cache.import_new_pubkeys(&state_with_keys(48)).unwrap();
        store.do_atomically_with_block_and_blobs_cache(ops).unwrap();
        check_cache(&cache, 48);

        let cache = ValidatorPubkeyCache::<T>::load_from_store(store).unwrap();
        check_cache(&cache, 48);
    }

    #[test]
    fn legacy_bls_database_records_preserve_exact_bytes_and_typed_lookup() {
        let store = store();
        let key = types::test_utils::generate_deterministic_keypair(7).pk;
        let old_bytes = key.compress().as_ssz_bytes();
        assert_eq!(old_bytes.len(), 48);
        let record = DatabasePubkey::from_store_bytes(&old_bytes).unwrap();
        assert_eq!(record.as_store_bytes(), old_bytes);
        store
            .do_atomically_with_block_and_blobs_cache(vec![StoreOp::KeyValueOp(
                record.as_kv_store_op(DatabasePubkey::key_for_index(0)),
            )])
            .unwrap();
        let cache = ValidatorPubkeyCache::<T>::load_from_store(store).unwrap();
        assert_eq!(cache.get_bls(0).unwrap(), &key);
        assert_eq!(cache.get_bls_index(&key.compress()), Some(0));
        assert_eq!(
            cache.get(0),
            Some(&types::compute_deposit_pubkey(&key.compress()))
        );
        let other = types::test_utils::generate_deterministic_keypair(8).pk;
        assert_eq!(cache.get_bls_index(&other.compress()), None);
        let pq_record = DatabasePubkey::from_pubkey(&XmssPublicKey::from([9; 32]));
        assert_eq!(pq_record.as_store_bytes(), vec![9; 32]);
        for length in [0, 31, 33, 47, 49, 64] {
            assert!(DatabasePubkey::from_store_bytes(&vec![0; length]).is_err());
        }
    }

    #[test]
    fn registered_key_migration_preserves_bls_alias_across_restart_and_reorg() {
        let store = store();
        let spec = Spec::default_spec();
        let key = types::test_utils::generate_deterministic_keypair(7).pk;
        let mut legacy = BeaconState::new(0, types::Eth1Data::default(), &spec);
        legacy
            .add_legacy_validator_to_registry(
                key.compress(),
                Hash256::ZERO,
                spec.min_activation_balance,
                &spec,
            )
            .unwrap();
        let mut cache = ValidatorPubkeyCache::<T>::new(&legacy, store.clone()).unwrap();
        assert_eq!(cache.get_bls_index(&key.compress()), Some(0));
        assert_eq!(
            cache.database_records().next().unwrap().as_store_bytes(),
            key.compress().as_ssz_bytes()
        );
        let pq = state_with_keys(1);
        let ops = cache.import_new_pubkeys(&pq).unwrap();
        assert_eq!(ops.len(), 1);
        store.do_atomically_with_block_and_blobs_cache(ops).unwrap();
        let expected = cache.database_records().next().unwrap().as_store_bytes();
        assert_eq!(expected.len(), 84);
        assert_eq!(
            store
                .get_item::<DatabasePubkey>(&DatabasePubkey::key_for_index(0))
                .unwrap()
                .unwrap()
                .as_store_bytes(),
            expected
        );
        let mut restored = ValidatorPubkeyCache::<T>::load_from_store(store).unwrap();
        assert_eq!(
            restored.database_records().next().unwrap().as_store_bytes(),
            expected
        );
        assert_eq!(restored.get(0), Some(&XmssPublicKey::empty()));
        assert_eq!(restored.get_bls(0).unwrap(), &key);
        assert_eq!(restored.get_bls_index(&key.compress()), Some(0));
        assert_eq!(restored.get_index(&XmssPublicKey::empty()), Some(0));
        assert!(restored.import_new_pubkeys(&legacy).unwrap().is_empty());
        assert!(restored.import_new_pubkeys(&pq).unwrap().is_empty());
    }

    #[test]
    fn malformed_legacy_curve_key_is_not_admitted_to_the_cache() {
        let store = store();
        let record = DatabasePubkey::from_store_bytes(&[0; 48]).unwrap();
        store
            .do_atomically_with_block_and_blobs_cache(vec![StoreOp::KeyValueOp(
                record.as_kv_store_op(DatabasePubkey::key_for_index(0)),
            )])
            .unwrap();
        assert!(matches!(
            ValidatorPubkeyCache::<T>::load_from_store(store),
            Err(BeaconChainError::InvalidValidatorPubkeyBytes(_))
        ));
    }

    #[test]
    fn duplicate_key_does_not_partially_update_cache() {
        let mut cache = ValidatorPubkeyCache::new(&state_with_keys(2), store()).unwrap();
        let mut state = state_with_keys(4);
        state.validators_mut().get_mut(3).unwrap().pubkey = XmssPublicKey::empty();
        assert!(matches!(
            cache.import_new_pubkeys(&state),
            Err(BeaconChainError::DuplicateValidatorPublicKey)
        ));
        check_cache(&cache, 2);
    }
}
