//! Genuine SDK/fence recovery for the operational byte journal. Public fixture
//! bytes are not native payloads or on-chain builder-activation evidence.
use super::*;
use crate::{
    SlashingDatabase,
    xmss_fence_v022::{Binding, FileCounterFence},
};
use fixed_bytes::FixedBytesExtended;
use types::encode_deposit_pubkey;

fn key() -> xmss::v022::XmssSecretKey {
    xmss::v022::XmssSecretKey::from_pruned_seed(&[0xd7; 32], 421..=460).unwrap()
}
fn binding(key: &xmss::v022::XmssSecretKey) -> Binding {
    Binding {
        genesis_validators_root: Hash256::repeat_byte(0x97),
        public_key: key.public_key(),
        first_leaf: 421,
        last_leaf: 460,
    }
}
fn fixture() -> (tempfile::TempDir, Identity, FencedXmssSigner) {
    let directory = tempfile::tempdir().unwrap();
    fs::create_dir(directory.path().join("history")).unwrap();
    fs::create_dir(directory.path().join("independent-fence")).unwrap();
    let key = key();
    let binding = binding(&key);
    let db = SlashingDatabase::create(&directory.path().join("history/complete.sqlite")).unwrap();
    let identity = encode_deposit_pubkey(key.public_key()).unwrap();
    db.register_validator(identity).unwrap();
    db.initialize_unused_xmss_counter_v022(&identity, binding.genesis_validators_root, 421, 460)
        .unwrap();
    let fence = FileCounterFence::create_unused(
        &directory.path().join("independent-fence"),
        binding.clone(),
        &db,
    )
    .unwrap();
    let signer = FencedXmssSigner::open(db, key, binding.genesis_validators_root, fence).unwrap();
    let identity = Identity {
        profile: ConsensusProfile::Dependency8288Pq022Material,
        genesis_validators_root: binding.genesis_validators_root,
        public_key: binding.public_key,
        chain_id: 1337,
        builder_index: 0,
        fork_version: [0x82, 0x88, 0, 4],
    };
    (directory, identity, signer)
}
fn reopen(directory: &Path) -> FencedXmssSigner {
    let key = key();
    let binding = binding(&key);
    let db = SlashingDatabase::open(&directory.join("history/complete.sqlite")).unwrap();
    let fence =
        FileCounterFence::open(&directory.join("independent-fence"), binding.clone()).unwrap();
    FencedXmssSigner::open(db, key, binding.genesis_validators_root, fence).unwrap()
}
fn metadata(slot: u64, value: u64) -> PlanMetadata {
    PlanMetadata {
        kind: PlanKind::Candidate,
        slot: Slot::new(slot),
        parent_block_root: Hash256::repeat_byte(0x31),
        bid_root: Hash256::from_low_u64_be(slot * 100 + value),
        bid_value_gwei: value,
        beacon_block_root: None,
    }
}

#[test]
fn journal_commits_before_signing_and_restores_all_shared_builder_duties() {
    let (directory, identity, mut signer) = fixture();
    // The original preregistration already consumed the key's first leaf.
    let prereg = signer
        .sign_duty(
            Duty::BuilderPreregistration,
            Hash256::repeat_byte(1),
            Hash256::repeat_byte(2),
        )
        .unwrap();
    assert_eq!(prereg.leaf_index(), 421);
    let root = directory.path().join("journal");
    let mut journal = BuilderJournal::open(&root, identity.clone(), &mut signer).unwrap();
    let plan = journal
        .put(metadata(10, 1), b"public candidate body fixture")
        .unwrap();
    let bid = journal
        .sign_plan(&plan, Duty::ExecutionPayloadBid, Hash256::repeat_byte(20))
        .unwrap();
    let coverage = journal
        .sign_plan(&plan, Duty::NativeILCoverage8288, Hash256::repeat_byte(21))
        .unwrap();
    assert_eq!((bid.leaf_index(), coverage.leaf_index()), (422, 423));
    assert_ne!(u64::from(bid.leaf_index()), plan.metadata().slot.as_u64());
    assert!(xmss::v022::verify_at(
        &identity.public_key,
        422,
        &Hash256::repeat_byte(20).0,
        &bid
    ));
    assert!(
        journal
            .sign_plan(
                &plan,
                Duty::ExecutionPayloadEnvelope,
                Hash256::repeat_byte(22)
            )
            .is_err()
    );
    assert!(
        journal
            .sign_plan(&plan, Duty::PayloadTimeliness, Hash256::repeat_byte(22))
            .is_err()
    );
    assert!(
        journal
            .sign_plan(&plan, Duty::ExecutionPayloadBid, Hash256::repeat_byte(22))
            .is_err()
    );
    let mut envelope_meta = metadata(10, 1);
    envelope_meta.kind = PlanKind::SelectedEnvelope;
    envelope_meta.beacon_block_root = Some(Hash256::repeat_byte(0x32));
    let envelope_plan = journal
        .put(envelope_meta, b"public selected envelope fixture")
        .unwrap();
    let envelope = journal
        .sign_plan(
            &envelope_plan,
            Duty::ExecutionPayloadEnvelope,
            Hash256::repeat_byte(23),
        )
        .unwrap();
    assert_eq!(envelope.leaf_index(), 424);
    let (candidate_id, envelope_id, checkpoint) = (plan.id(), envelope_plan.id(), journal.root());
    drop(journal);
    drop(signer);
    let mut signer = reopen(directory.path());
    let mut journal = BuilderJournal::open(&root, identity, &mut signer).unwrap();
    assert_eq!(journal.root(), checkpoint);
    let restored = journal.load(candidate_id).unwrap();
    assert_eq!(restored.bytes(), b"public candidate body fixture");
    assert_eq!(
        journal
            .sign_plan(
                &restored,
                Duty::ExecutionPayloadBid,
                Hash256::repeat_byte(20)
            )
            .unwrap(),
        bid
    );
    assert_eq!(
        journal
            .sign_plan(
                &restored,
                Duty::NativeILCoverage8288,
                Hash256::repeat_byte(21)
            )
            .unwrap(),
        coverage
    );
    let restored_envelope = journal.load(envelope_id).unwrap();
    assert_eq!(
        journal
            .sign_plan(
                &restored_envelope,
                Duty::ExecutionPayloadEnvelope,
                Hash256::repeat_byte(23)
            )
            .unwrap(),
        envelope
    );
    let mut conflicting = metadata(10, 1);
    conflicting.bid_root = Hash256::repeat_byte(0x33);
    let conflict = journal
        .put(conflicting, b"different body at the same bid value")
        .unwrap();
    assert!(
        journal
            .sign_plan(
                &conflict,
                Duty::ExecutionPayloadBid,
                Hash256::repeat_byte(24)
            )
            .is_err()
    );
    let next = journal
        .put(metadata(10, 2), b"next value candidate fixture")
        .unwrap();
    assert_eq!(
        journal
            .sign_plan(&next, Duty::ExecutionPayloadBid, Hash256::repeat_byte(25))
            .unwrap()
            .leaf_index(),
        425
    );
}

#[test]
fn journal_restore_refuses_missing_corrupt_or_wrong_scope_without_resetting_history() {
    let (directory, identity, mut signer) = fixture();
    let root = directory.path().join("journal");
    let body = b"complete retained public candidate fixture";
    let mut journal = BuilderJournal::open(&root, identity.clone(), &mut signer).unwrap();
    let plan = journal.put(metadata(10, 1), body).unwrap();
    let signature = journal
        .sign_plan(&plan, Duty::ExecutionPayloadBid, Hash256::repeat_byte(20))
        .unwrap();
    let checkpoint = journal.root();
    let body_path = journal.directory.join(body_name(plan.record.body_root));
    let manifest_path = journal.directory.join(manifest_name(checkpoint));
    drop(journal);
    for field in 0..4 {
        let mut changed = identity.clone();
        match field {
            0 => changed.chain_id += 1,
            1 => changed.builder_index += 1,
            2 => changed.fork_version[3] += 1,
            _ => changed.genesis_validators_root = Hash256::repeat_byte(0x96),
        }
        assert!(BuilderJournal::open(&root, changed, &mut signer).is_err());
        assert_eq!(signer.builder_journal_root().unwrap(), Some(checkpoint));
    }
    fs::write(&body_path, b"tampered").unwrap();
    assert!(BuilderJournal::open(&root, identity.clone(), &mut signer).is_err());
    assert_eq!(signer.builder_journal_root().unwrap(), Some(checkpoint));
    OpenOptions::new()
        .write(true)
        .open(&body_path)
        .unwrap()
        .set_len(MAX_BUILDER_PLAN_BYTES as u64 + 1)
        .unwrap();
    assert!(BuilderJournal::open(&root, identity.clone(), &mut signer).is_err());
    fs::write(&body_path, body).unwrap();
    let manifest = fs::read(&manifest_path).unwrap();
    fs::remove_file(&manifest_path).unwrap();
    assert!(BuilderJournal::open(&root, identity.clone(), &mut signer).is_err());
    assert_eq!(signer.builder_journal_root().unwrap(), Some(checkpoint));
    fs::write(&manifest_path, manifest).unwrap();
    let restored = BuilderJournal::open(&root, identity, &mut signer).unwrap();
    assert_eq!(
        restored
            .sign_plan(
                &restored.load(plan.id()).unwrap(),
                Duty::ExecutionPayloadBid,
                Hash256::repeat_byte(20)
            )
            .unwrap(),
        signature
    );
}

#[test]
fn journal_bounds_live_plans_and_prunes_only_after_monotonic_finalized_checkpoint() {
    let (directory, identity, mut signer) = fixture();
    let root = directory.path().join("journal");
    let mut journal = BuilderJournal::open(&root, identity, &mut signer).unwrap();
    let mut first = None;
    for slot in 1..=MAX_LIVE_BUILDER_PLANS as u64 {
        let plan = journal
            .put(
                metadata(slot, 1),
                format!("public candidate {slot}").as_bytes(),
            )
            .unwrap();
        if slot == 1 {
            first = Some(plan);
        }
    }
    let checkpoint = journal.root();
    assert!(journal.put(metadata(33, 1), b"over capacity").is_err());
    assert_eq!(journal.root(), checkpoint);
    journal.prune_finalized(Slot::new(16)).unwrap();
    assert_eq!(journal.plans().count(), 16);
    assert!(
        journal
            .sign_plan(
                &first.unwrap(),
                Duty::ExecutionPayloadBid,
                Hash256::repeat_byte(20)
            )
            .is_err()
    );
    assert!(journal.prune_finalized(Slot::new(15)).is_err());
    assert!(journal.put(metadata(1, 2), b"old finalized slot").is_err());
    let plan = journal
        .put(metadata(33, 1), b"new retained candidate")
        .unwrap();
    // Many checkpoints and finalization consumed no signing leaves.
    assert_eq!(
        journal
            .sign_plan(&plan, Duty::ExecutionPayloadBid, Hash256::repeat_byte(21))
            .unwrap()
            .leaf_index(),
        421
    );
    let count = fs::read_dir(&journal.directory).unwrap().count();
    assert_eq!(count, journal.plans().count() + 1); // active bodies + current manifest
    journal.prune_finalized(Slot::new(33)).unwrap();
    assert_eq!(journal.plans().count(), 0);
    let next = journal
        .put(metadata(34, 1), b"post-finalized candidate")
        .unwrap();
    assert_eq!(
        journal
            .sign_plan(&next, Duty::ExecutionPayloadBid, Hash256::repeat_byte(22))
            .unwrap()
            .leaf_index(),
        422
    );
}
