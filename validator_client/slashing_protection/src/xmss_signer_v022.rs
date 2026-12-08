//! Commit-before-sign adapter for the current PQ key-global leaf counter.
//! Construct on a blocking worker after restoring the complete database and an
//! independently retained high-water fence. The caller supplies the consensus
//! signing domain. New-profile producers must use this adapter, not a slot leaf.

use crate::{
    NotSafe, SlashingDatabase,
    xmss_fence_v022::{Binding, CounterFence},
};
use bls::PublicKeyBytes;
use rusqlite::Transaction;
use types::{AttestationData, BeaconBlockHeader, Hash256, SignedRoot, encode_deposit_pubkey};
use xmss::v022::{XmssSecretKey, XmssSignature};

#[derive(Debug, PartialEq)]
pub enum Error {
    History(NotSafe),
    InvalidKey,
    SigningFailed,
    Fence(String),
}

impl From<NotSafe> for Error {
    fn from(error: NotSafe) -> Self {
        Self::History(error)
    }
}

/// Consensus duties with no additional BLS-style slashability record. Object
/// IDs must identify the duty independently of its signing root (e.g. slot).
/// A second root for the same duty is refused by the shared counter database.
#[derive(Debug, Clone, Copy)]
#[repr(u8)]
pub enum Duty {
    AggregateAndProof = 3,
    PayloadTimeliness = 4,
    ExecutionPayloadBid = 5,
    ExecutionPayloadEnvelope = 6,
    ProposerPreferences = 7,
    InclusionList = 8,
    ValidatorPreregistration = 9,
    BuilderPreregistration = 10,
    VoluntaryExit = 11,
    /// Private independent-genesis builder-selection sidecar, not a consensus domain.
    NativeILCoverage8288 = 12,
}

pub struct XmssSigner<'a> {
    db: &'a SlashingDatabase,
    key: &'a XmssSecretKey,
    identity: PublicKeyBytes,
    genesis: Hash256,
    fence: Option<&'a dyn CounterFence>,
}

pub(crate) fn purpose(tag: u8) -> Hash256 {
    let mut bytes = [0u8; 32];
    // Internal history namespace, not a consensus signing domain.
    const LABEL: &[u8] = b"pq97ce1a2d/xmss022";
    bytes[..LABEL.len()].copy_from_slice(LABEL);
    bytes[31] = tag;
    Hash256::from(bytes)
}

fn block_object(slot: u64) -> Hash256 {
    let mut bytes = [0u8; 32];
    bytes[..8].copy_from_slice(&slot.to_le_bytes());
    bytes[31] = 1;
    Hash256::from(bytes)
}

impl<'a> XmssSigner<'a> {
    pub fn open(
        db: &'a SlashingDatabase,
        key: &'a XmssSecretKey,
        genesis: Hash256,
        minimum_next: u64,
    ) -> Result<Self, Error> {
        let identity = encode_deposit_pubkey(key.public_key()).map_err(|_| Error::InvalidKey)?;
        let range = key.leaf_range();
        db.check_xmss_counter_history_v022(
            &identity,
            genesis,
            *range.start(),
            *range.end(),
            minimum_next,
        )?;
        Ok(Self {
            db,
            key,
            identity,
            genesis,
            fence: None,
        })
    }

    /// Shipping producers use this constructor. The independent signing-session
    /// lock must be held by `fence` until this signer and all concurrent duties stop.
    pub fn open_fenced(
        db: &'a SlashingDatabase,
        key: &'a XmssSecretKey,
        genesis: Hash256,
        fence: &'a dyn CounterFence,
    ) -> Result<Self, Error> {
        let range = key.leaf_range();
        let binding = Binding {
            genesis_validators_root: genesis,
            public_key: key.public_key(),
            first_leaf: *range.start(),
            last_leaf: *range.end(),
        };
        let minimum = fence.minimum_next(&binding).map_err(Error::Fence)?;
        let mut signer = Self::open(db, key, genesis, minimum)?;
        signer.fence = Some(fence);
        Ok(signer)
    }

    fn reserve_and_sign<F, S>(
        &self,
        purpose: Hash256,
        object_id: Hash256,
        signing_root: Hash256,
        check: F,
        sign: S,
    ) -> Result<XmssSignature, Error>
    where
        F: FnOnce(&SlashingDatabase, &Transaction) -> Result<(), NotSafe>,
        S: FnOnce(u32) -> Result<XmssSignature, Error>,
    {
        // This returns only after both duty checks and the leaf reservation
        // commit. A crash/native failure below must never roll this back.
        let (leaf, _) = self.db.reserve_xmss_counter_v022(
            &self.identity,
            self.genesis,
            purpose,
            object_id,
            signing_root,
            check,
        )?;
        if let Some(fence) = self.fence {
            let range = self.key.leaf_range();
            let binding = Binding {
                genesis_validators_root: self.genesis,
                public_key: self.key.public_key(),
                first_leaf: *range.start(),
                last_leaf: *range.end(),
            };
            // SQL has committed. Failure here burns the reservation and forbids
            // reaching the SDK. Persist even reservations whose signing will fail.
            fence
                .advance(&binding, u64::from(leaf) + 1)
                .map_err(Error::Fence)?;
        }
        let signature = sign(leaf)?;
        if !xmss::v022::verify_at(&self.key.public_key(), leaf, &signing_root.0, &signature) {
            return Err(Error::SigningFailed);
        }
        Ok(signature)
    }

    pub fn sign_block(
        &self,
        header: &BeaconBlockHeader,
        domain: Hash256,
    ) -> Result<XmssSignature, Error> {
        let root = header.signing_root(domain);
        self.reserve_and_sign(
            purpose(1),
            block_object(header.slot.as_u64()),
            root,
            |db, txn| {
                db.check_and_insert_block_signing_root_txn(
                    &self.identity,
                    header.slot,
                    root.into(),
                    txn,
                )?;
                Ok(())
            },
            |leaf| self.sign(root, leaf),
        )
    }

    pub fn sign_attestation(
        &self,
        data: &AttestationData,
        domain: Hash256,
    ) -> Result<XmssSignature, Error> {
        let root = data.signing_root(domain);
        let mut object = [0u8; 32];
        object[..8].copy_from_slice(&data.source.epoch.as_u64().to_le_bytes());
        object[8..16].copy_from_slice(&data.target.epoch.as_u64().to_le_bytes());
        object[31] = 1;
        self.reserve_and_sign(
            purpose(2),
            Hash256::from(object),
            root,
            |db, txn| {
                db.check_and_insert_attestation_signing_root_txn(
                    &self.identity,
                    data.source.epoch,
                    data.target.epoch,
                    root.into(),
                    txn,
                )?;
                Ok(())
            },
            |leaf| self.sign(root, leaf),
        )
    }

    /// The producer derives `root` using its exact typed consensus container
    /// and active domain. It must supply the same object ID when retrying.
    pub fn sign_duty(
        &self,
        duty: Duty,
        object_id: Hash256,
        root: Hash256,
    ) -> Result<XmssSignature, Error> {
        self.reserve_and_sign(
            purpose(duty as u8),
            object_id,
            root,
            |_, _| Ok(()),
            |leaf| self.sign(root, leaf),
        )
    }

    fn sign(&self, root: Hash256, leaf: u32) -> Result<XmssSignature, Error> {
        self.key
            .sign(&root.0, leaf)
            .map_err(|_| Error::SigningFailed)
    }
}

/// An owned production session validates complete history once at open, and
/// retains the independent lifetime lock across all duties. Reservations still
/// check the live SQL high-water counter in every transaction. This avoids
/// repeatedly scanning the full signing history on each duty.
pub struct FencedXmssSigner {
    db: SlashingDatabase,
    key: XmssSecretKey,
    genesis: Hash256,
    identity: PublicKeyBytes,
    fence: crate::xmss_fence_v022::FileCounterFence,
}

impl FencedXmssSigner {
    pub fn open(
        db: SlashingDatabase,
        key: XmssSecretKey,
        genesis: Hash256,
        fence: crate::xmss_fence_v022::FileCounterFence,
    ) -> Result<Self, Error> {
        let identity = {
            let checked = XmssSigner::open_fenced(&db, &key, genesis, &fence)?;
            checked.identity
        };
        Ok(Self {
            db,
            key,
            genesis,
            identity,
            fence,
        })
    }

    fn borrowed(&self) -> XmssSigner<'_> {
        XmssSigner {
            db: &self.db,
            key: &self.key,
            identity: self.identity,
            genesis: self.genesis,
            fence: Some(&self.fence),
        }
    }

    pub fn public_key(&self) -> types::XmssPublicKey {
        self.key.public_key()
    }
    pub fn genesis_validators_root(&self) -> Hash256 {
        self.genesis
    }
    pub fn leaf_range(&self) -> std::ops::RangeInclusive<u32> {
        self.key.leaf_range()
    }
    /// Local durable candidate manifests are committed before signing. Their
    /// identity moves with the complete SQL history; it does not consume an
    /// XMSS leaf or create a consensus statement.
    pub fn builder_journal_root(&self) -> Result<Option<Hash256>, Error> {
        self.db
            .xmss_builder_journal_root_v022(&self.identity, self.genesis)
            .map_err(Error::History)
    }
    pub fn commit_builder_journal_root(
        &self,
        previous: Option<Hash256>,
        next: Hash256,
    ) -> Result<(), Error> {
        self.db
            .commit_xmss_builder_journal_root_v022(&self.identity, self.genesis, previous, next)
            .map_err(Error::History)
    }
    pub fn sign_block(
        &self,
        header: &BeaconBlockHeader,
        domain: Hash256,
    ) -> Result<XmssSignature, Error> {
        self.borrowed().sign_block(header, domain)
    }
    pub fn sign_attestation(
        &self,
        data: &AttestationData,
        domain: Hash256,
    ) -> Result<XmssSignature, Error> {
        self.borrowed().sign_attestation(data, domain)
    }
    pub fn sign_duty(
        &self,
        duty: Duty,
        object_id: Hash256,
        root: Hash256,
    ) -> Result<XmssSignature, Error> {
        self.borrowed().sign_duty(duty, object_id, root)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicBool, Ordering};
    use types::{Checkpoint, Epoch, Slot};

    fn setup() -> (tempfile::TempDir, SlashingDatabase, XmssSecretKey) {
        let directory = tempfile::tempdir().unwrap();
        let db = SlashingDatabase::create(&directory.path().join("counter")).unwrap();
        let key = XmssSecretKey::from_pruned_seed(&[0x79; 32], 42..=60).unwrap();
        let identity = encode_deposit_pubkey(key.public_key()).unwrap();
        db.register_validator(identity).unwrap();
        db.initialize_unused_xmss_counter_v022(&identity, Hash256::with_last_byte(7), 42, 60)
            .unwrap();
        (directory, db, key)
    }

    #[test]
    fn native_il_coverage_shares_builder_counter_and_complete_recovery() {
        use crate::xmss_fence_v022::{CounterFence, FileCounterFence};
        let (directory, db, key) = setup();
        let genesis = Hash256::with_last_byte(7);
        let binding = Binding {
            genesis_validators_root: genesis,
            public_key: key.public_key(),
            first_leaf: 42,
            last_leaf: 60,
        };
        let path = directory.path().join("builder-fence");
        std::fs::create_dir(&path).unwrap();
        let fence = FileCounterFence::create_unused(&path, binding.clone(), &db).unwrap();
        let session = FencedXmssSigner::open(db, key, genesis, fence).unwrap();
        // Counter/history qualification with a real SDK key. ERC8519 wallet
        // provisioning and on-chain builder activation are separate gates.
        let bid_root = Hash256::repeat_byte(11);
        let roots = [
            Hash256::repeat_byte(20),
            Hash256::repeat_byte(21),
            Hash256::repeat_byte(22),
            Hash256::repeat_byte(23),
        ];
        let duties = [
            Duty::BuilderPreregistration,
            Duty::ExecutionPayloadBid,
            Duty::NativeILCoverage8288,
            Duty::ExecutionPayloadEnvelope,
        ];
        let signatures = duties
            .iter()
            .zip(roots)
            .enumerate()
            .map(|(index, (duty, root))| {
                let signature = session.sign_duty(*duty, bid_root, root).unwrap();
                assert_eq!(signature.leaf_index(), 42 + index as u32);
                assert!(xmss::v022::verify(&binding.public_key, &root.0, &signature));
                signature
            })
            .collect::<Vec<_>>();
        assert_eq!(session.fence.minimum_next(&binding).unwrap(), 46);
        assert!(
            session
                .sign_duty(
                    Duty::NativeILCoverage8288,
                    bid_root,
                    Hash256::repeat_byte(99)
                )
                .is_err()
        );
        assert_eq!(session.fence.minimum_next(&binding).unwrap(), 46);
        drop(session);
        let db = SlashingDatabase::open(&directory.path().join("counter")).unwrap();
        let fence = FileCounterFence::open(&path, binding.clone()).unwrap();
        let key = XmssSecretKey::from_pruned_seed(&[0x79; 32], 42..=60).unwrap();
        let restored = FencedXmssSigner::open(db, key, genesis, fence).unwrap();
        for ((duty, root), signature) in duties.iter().zip(roots).zip(signatures) {
            assert_eq!(
                restored.sign_duty(*duty, bid_root, root).unwrap(),
                signature
            );
        }
        assert_eq!(restored.fence.minimum_next(&binding).unwrap(), 46);
        assert_eq!(
            restored
                .sign_duty(
                    Duty::NativeILCoverage8288,
                    Hash256::repeat_byte(12),
                    Hash256::repeat_byte(24)
                )
                .unwrap()
                .leaf_index(),
            46
        );
    }

    #[test]
    fn owned_fenced_session_shares_one_real_counter_across_concurrent_duties() {
        use crate::xmss_fence_v022::{CounterFence, FileCounterFence};
        let (directory, db, key) = setup();
        let genesis = Hash256::with_last_byte(7);
        let binding = Binding {
            genesis_validators_root: genesis,
            public_key: key.public_key(),
            first_leaf: 42,
            last_leaf: 60,
        };
        let path = directory.path().join("owned-fence");
        std::fs::create_dir(&path).unwrap();
        let fence = FileCounterFence::create_unused(&path, binding.clone(), &db).unwrap();
        let session = FencedXmssSigner::open(db, key, genesis, fence).unwrap();
        let signatures = std::thread::scope(|scope| {
            (0..8)
                .map(|index| {
                    let session = &session;
                    scope.spawn(move || {
                        session
                            .sign_duty(
                                Duty::ExecutionPayloadEnvelope,
                                block_object(index),
                                Hash256::with_last_byte(index as u8 + 20),
                            )
                            .unwrap()
                    })
                })
                .collect::<Vec<_>>()
                .into_iter()
                .map(|handle| handle.join().unwrap())
                .collect::<Vec<_>>()
        });
        let mut leaves = signatures
            .iter()
            .map(XmssSignature::leaf_index)
            .collect::<Vec<_>>();
        leaves.sort_unstable();
        assert_eq!(leaves, (42..50).collect::<Vec<_>>());
        assert_eq!(session.fence.minimum_next(&binding).unwrap(), 50);
        assert!(FileCounterFence::open(&path, binding.clone()).is_err());
        let retry = session
            .sign_duty(
                Duty::ExecutionPayloadEnvelope,
                block_object(0),
                Hash256::with_last_byte(20),
            )
            .unwrap();
        assert!(signatures.contains(&retry));
        assert_eq!(session.fence.minimum_next(&binding).unwrap(), 50);
        assert!(
            session
                .sign_duty(
                    Duty::ExecutionPayloadEnvelope,
                    block_object(0),
                    Hash256::with_last_byte(21)
                )
                .is_err()
        );
    }

    #[test]
    fn independent_fence_commits_after_sql_and_before_any_sdk_call() {
        use crate::xmss_fence_v022::{CounterFence, FileCounterFence};
        let (directory, db, key) = setup();
        let genesis = Hash256::with_last_byte(7);
        let binding = Binding {
            genesis_validators_root: genesis,
            public_key: key.public_key(),
            first_leaf: 42,
            last_leaf: 60,
        };
        let path = directory.path().join("independent");
        std::fs::create_dir(&path).unwrap();
        let fence = FileCounterFence::create_unused(&path, binding.clone(), &db).unwrap();
        let signer = XmssSigner::open_fenced(&db, &key, genesis, &fence).unwrap();
        let result = signer.reserve_and_sign(
            purpose(3),
            block_object(1),
            Hash256::with_last_byte(9),
            |_, _| Ok(()),
            |leaf| {
                assert_eq!(leaf, 42);
                assert_eq!(fence.minimum_next(&binding).unwrap(), 43);
                assert_eq!(
                    db.check_xmss_counter_history_v022(&signer.identity, genesis, 42, 60, 43)
                        .unwrap(),
                    43
                );
                Err(Error::SigningFailed)
            },
        );
        assert_eq!(result, Err(Error::SigningFailed));
        let signature = signer
            .sign_duty(
                Duty::ExecutionPayloadEnvelope,
                block_object(2),
                Hash256::with_last_byte(10),
            )
            .unwrap();
        assert_eq!(signature.leaf_index(), 43);
        assert_eq!(fence.minimum_next(&binding).unwrap(), 44);
    }

    #[test]
    fn fence_write_failure_burns_reservation_without_reaching_crypto() {
        struct FailedFence;
        impl CounterFence for FailedFence {
            fn minimum_next(&self, _: &Binding) -> Result<u64, String> {
                Ok(42)
            }
            fn advance(&self, _: &Binding, _: u64) -> Result<(), String> {
                Err("disk failure".into())
            }
        }
        let (_directory, db, key) = setup();
        let genesis = Hash256::with_last_byte(7);
        let signer = XmssSigner::open_fenced(&db, &key, genesis, &FailedFence).unwrap();
        let called = AtomicBool::new(false);
        let result = signer.reserve_and_sign(
            purpose(3),
            block_object(1),
            Hash256::with_last_byte(9),
            |_, _| Ok(()),
            |_| {
                called.store(true, Ordering::SeqCst);
                Err(Error::SigningFailed)
            },
        );
        assert!(matches!(result, Err(Error::Fence(_))));
        assert!(!called.load(Ordering::SeqCst));
        assert_eq!(
            db.check_xmss_counter_history_v022(&signer.identity, genesis, 42, 60, 43)
                .unwrap(),
            43
        );
    }

    #[test]
    fn real_counter_signer_commits_before_crypto_and_burns_failed_reservations() {
        let (_directory, db, key) = setup();
        let genesis = Hash256::with_last_byte(7);
        let signer = XmssSigner::open(&db, &key, genesis, 42).unwrap();
        let root = Hash256::with_last_byte(9);
        let sign = |leaf| {
            // The exclusive pool has one connection. Starting a new history
            // transaction proves the reservation transaction was released and
            // committed before invoking native crypto. A second independent
            // pool is deliberately forbidden by the existing SQLite lock.
            assert_eq!(
                db.check_xmss_counter_history_v022(&signer.identity, genesis, 42, 60, 43)
                    .unwrap(),
                43
            );
            assert_eq!(leaf, 42);
            Err(Error::SigningFailed)
        };
        assert_eq!(
            signer.reserve_and_sign(purpose(3), block_object(1), root, |_, _| Ok(()), sign),
            Err(Error::SigningFailed)
        );
        let retried = signer
            .sign_duty(Duty::AggregateAndProof, block_object(1), root)
            .unwrap();
        assert_eq!(retried.leaf_index(), 42);
        assert!(xmss::v022::verify(&key.public_key(), &root.0, &retried));
        let next = signer
            .sign_duty(Duty::ExecutionPayloadBid, block_object(1), root)
            .unwrap();
        assert_eq!(next.leaf_index(), 43);
        let reached_crypto = AtomicBool::new(false);
        assert!(matches!(
            signer.reserve_and_sign(
                purpose(3),
                block_object(1),
                Hash256::with_last_byte(10),
                |_, _| Ok(()),
                |_| {
                    reached_crypto.store(true, Ordering::SeqCst);
                    Err(Error::SigningFailed)
                }
            ),
            Err(Error::History(NotSafe::ConflictingXmssCounterRequest(_)))
        ));
        assert!(!reached_crypto.load(Ordering::SeqCst));
    }

    #[test]
    fn real_counter_signer_block_and_attestation_slashability_and_shared_counter() {
        let (_directory, db, key) = setup();
        let genesis = Hash256::with_last_byte(7);
        let signer = XmssSigner::open(&db, &key, genesis, 42).unwrap();
        let domain = Hash256::with_last_byte(80);
        let header = BeaconBlockHeader {
            slot: Slot::new(4),
            ..BeaconBlockHeader::empty()
        };
        let block = signer.sign_block(&header, domain).unwrap();
        assert_eq!(block.leaf_index(), 42);
        assert_eq!(signer.sign_block(&header, domain).unwrap(), block);
        let changed = BeaconBlockHeader {
            body_root: Hash256::with_last_byte(2),
            ..header
        };
        assert!(matches!(
            signer.sign_block(&changed, domain),
            Err(Error::History(NotSafe::InvalidBlock(_)))
        ));
        let data = AttestationData {
            slot: Slot::new(5),
            index: 0,
            beacon_block_root: Hash256::with_last_byte(3),
            source: Checkpoint {
                epoch: Epoch::new(1),
                root: Hash256::with_last_byte(4),
            },
            target: Checkpoint {
                epoch: Epoch::new(2),
                root: Hash256::with_last_byte(5),
            },
        };
        let attestation = signer.sign_attestation(&data, domain).unwrap();
        assert_eq!(attestation.leaf_index(), 43);
        assert_eq!(signer.sign_attestation(&data, domain).unwrap(), attestation);
        let changed = AttestationData {
            beacon_block_root: Hash256::with_last_byte(6),
            ..data
        };
        assert!(matches!(
            signer.sign_attestation(&changed, domain),
            Err(Error::History(NotSafe::InvalidAttestation(_)))
        ));
        let next = signer
            .sign_duty(
                Duty::InclusionList,
                block_object(8),
                Hash256::with_last_byte(12),
            )
            .unwrap();
        assert_eq!(next.leaf_index(), 44);
        assert_eq!(
            db.check_xmss_counter_history_v022(&signer.identity, genesis, 42, 60, 45)
                .unwrap(),
            45
        );
    }

    #[test]
    fn real_counter_signer_restore_requires_complete_history_range_and_external_fence() {
        let (directory, db, key) = setup();
        let genesis = Hash256::with_last_byte(7);
        let signer = XmssSigner::open(&db, &key, genesis, 42).unwrap();
        let signature = signer
            .sign_duty(
                Duty::ValidatorPreregistration,
                block_object(0),
                Hash256::with_last_byte(9),
            )
            .unwrap();
        assert_eq!(signature.leaf_index(), 42);
        drop(db);
        let reopened = SlashingDatabase::open(&directory.path().join("counter")).unwrap();
        assert!(XmssSigner::open(&reopened, &key, genesis, 44).is_err());
        let restored = XmssSigner::open(&reopened, &key, genesis, 43).unwrap();
        assert_eq!(
            restored
                .sign_duty(
                    Duty::ValidatorPreregistration,
                    block_object(0),
                    Hash256::with_last_byte(9)
                )
                .unwrap(),
            signature
        );
        assert!(XmssSigner::open(&reopened, &key, Hash256::with_last_byte(8), 43).is_err());
        let other_key = XmssSecretKey::from_pruned_seed(&[0x79; 32], 42..=61).unwrap();
        assert!(XmssSigner::open(&reopened, &other_key, genesis, 43).is_err());
    }

    #[test]
    fn real_counter_signer_serializes_concurrent_duties_and_refuses_exhaustion() {
        let (_directory, db, key) = setup();
        let genesis = Hash256::with_last_byte(7);
        let signer = XmssSigner::open(&db, &key, genesis, 42).unwrap();
        let leaves = std::thread::scope(|scope| {
            let handles: Vec<_> = (0..8)
                .map(|index| {
                    let signer = &signer;
                    scope.spawn(move || {
                        signer
                            .sign_duty(
                                Duty::ExecutionPayloadEnvelope,
                                block_object(index),
                                Hash256::with_last_byte(index as u8 + 30),
                            )
                            .unwrap()
                            .leaf_index()
                    })
                })
                .collect();
            handles
                .into_iter()
                .map(|handle| handle.join().unwrap())
                .collect::<Vec<_>>()
        });
        let mut sorted = leaves;
        sorted.sort_unstable();
        assert_eq!(sorted, (42..50).collect::<Vec<_>>());
        for index in 50..=60 {
            let signature = signer
                .sign_duty(
                    Duty::BuilderPreregistration,
                    block_object(index),
                    Hash256::with_last_byte(index as u8),
                )
                .unwrap();
            assert_eq!(signature.leaf_index(), index as u32);
        }
        let reached_crypto = AtomicBool::new(false);
        assert!(matches!(
            signer.reserve_and_sign(
                purpose(3),
                block_object(100),
                Hash256::with_last_byte(100),
                |_, _| Ok(()),
                |_| {
                    reached_crypto.store(true, Ordering::SeqCst);
                    Err(Error::SigningFailed)
                }
            ),
            Err(Error::History(NotSafe::XmssCounterExhausted(_)))
        ));
        assert!(!reached_crypto.load(Ordering::SeqCst));
        assert_eq!(
            db.check_xmss_counter_history_v022(&signer.identity, genesis, 42, 60, 61)
                .unwrap(),
            61
        );
    }
}
