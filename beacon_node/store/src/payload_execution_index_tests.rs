//! These storage tests do not claim to authenticate or execute synthetic payloads.
use super::*;
use bls::Signature;
use fixed_bytes::FixedBytesExtended;

type E = MinimalEthSpec;
type DB = HotColdDB<E, MemoryStore, MemoryStore>;

fn store() -> DB {
    let spec = ForkName::Gloas.make_genesis_spec(ChainSpec::minimal());
    HotColdDB::open_ephemeral(StoreConfig::default(), Arc::new(spec)).unwrap()
}
fn envelope(
    root: Hash256,
    hash: ExecutionBlockHash,
    gas: u64,
) -> SignedExecutionPayloadEnvelopeGloas<E> {
    SignedExecutionPayloadEnvelopeGloas {
        message: ExecutionPayloadEnvelopeGloas {
            payload: ExecutionPayloadGloas {
                block_hash: hash,
                gas_limit: gas,
                ..Default::default()
            },
            execution_requests: Default::default(),
            builder_index: 1,
            beacon_block_root: root,
            parent_beacon_block_root: Hash256::repeat_byte(0x33),
        },
        signature: Signature::empty(),
    }
}

#[test]
fn actual_summary_index_survives_body_pruning_and_refuses_stale_or_malformed_hints() {
    let db = store();
    let root = Hash256::repeat_byte(0x11);
    let hash = ExecutionBlockHash::repeat_byte(0x22);
    db.put_payload_envelope(&root, &envelope(root, hash, 30_000_000))
        .unwrap();
    assert_eq!(
        db.get_execution_payload_gas_limit(hash).unwrap(),
        Some(30_000_000)
    );
    db.do_atomically_with_block_and_blobs_cache(vec![StoreOp::DeletePayload(root)])
        .unwrap();
    assert!(db.get_payload_body(&root).unwrap().is_none());
    assert_eq!(
        db.get_execution_payload_gas_limit(hash).unwrap(),
        Some(30_000_000)
    );
    let other = Hash256::repeat_byte(0x44);
    db.put_payload_envelope(
        &other,
        &envelope(other, ExecutionBlockHash::repeat_byte(0x55), 1),
    )
    .unwrap();
    db.hot_db
        .put_bytes(
            DBColumn::PayloadExecutionIndex,
            hash.0.as_slice(),
            other.as_slice(),
        )
        .unwrap();
    assert_eq!(db.get_execution_payload_gas_limit(hash).unwrap(), None);
    db.hot_db
        .put_bytes(
            DBColumn::PayloadExecutionIndex,
            hash.0.as_slice(),
            &[0xff; 31],
        )
        .unwrap();
    assert_eq!(db.get_execution_payload_gas_limit(hash).unwrap(), None);
    assert_eq!(
        db.recover_execution_payload_gas_limit(hash, root, Hash256::zero())
            .unwrap(),
        Some(30_000_000)
    );
    db.do_atomically_with_block_and_blobs_cache(vec![StoreOp::DeletePayloadWithSummary(root)])
        .unwrap();
    assert_eq!(db.get_execution_payload_gas_limit(hash).unwrap(), None);
    assert_eq!(
        db.recover_execution_payload_gas_limit(hash, root, Hash256::zero())
            .unwrap(),
        None
    );
    // The synthetic zero hash and a mismatched beacon-root projection never
    // become usable execution-hash authorities.
    db.put_payload_envelope(&root, &envelope(root, ExecutionBlockHash::zero(), u64::MAX))
        .unwrap();
    assert_eq!(
        db.get_execution_payload_gas_limit(ExecutionBlockHash::zero())
            .unwrap(),
        None
    );
    db.put_payload_envelope(&root, &envelope(other, hash, u64::MAX))
        .unwrap();
    db.hot_db
        .put_bytes(
            DBColumn::PayloadExecutionIndex,
            hash.0.as_slice(),
            root.as_slice(),
        )
        .unwrap();
    assert_eq!(db.get_execution_payload_gas_limit(hash).unwrap(), None);
    assert_eq!(
        db.recover_execution_payload_gas_limit(hash, root, Hash256::zero())
            .unwrap(),
        None
    );
}

#[test]
fn legacy_index_recovery_is_bounded_and_ignores_empty_block_bid_gas() {
    let db = store();
    let hash = ExecutionBlockHash::repeat_byte(0x22);
    let roots: Vec<_> = (0..=65).map(|i| Hash256::from_low_u64_be(i + 1)).collect();
    for (i, root) in roots.iter().enumerate() {
        let mut block = BeaconBlock::<E>::empty(&db.spec);
        *block.slot_mut() = Slot::new(i as u64);
        *block.parent_root_mut() = if i == 0 {
            Hash256::zero()
        } else {
            roots[i - 1]
        };
        if let BeaconBlock::Gloas(block) = &mut block {
            block.body.signed_execution_payload_bid.message.gas_limit = u64::MAX;
        }
        db.put_block(
            root,
            SignedBeaconBlock::from_block(block, Signature::empty()).unwrap(),
        )
        .unwrap();
    }
    db.put_payload_envelope(&roots[0], &envelope(roots[0], hash, 30_000_000))
        .unwrap();
    db.hot_db
        .key_delete(DBColumn::PayloadExecutionIndex, hash.0.as_slice())
        .unwrap();
    assert_eq!(
        db.recover_execution_payload_gas_limit(hash, roots[65], roots[0])
            .unwrap(),
        None
    );
    assert_eq!(db.get_execution_payload_gas_limit(hash).unwrap(), None);
    assert_eq!(
        db.recover_execution_payload_gas_limit(hash, roots[63], roots[0])
            .unwrap(),
        Some(30_000_000)
    );
    // A retained index resolves arbitrarily long EMPTY runs without walking.
    assert_eq!(
        db.recover_execution_payload_gas_limit(hash, roots[65], roots[0])
            .unwrap(),
        Some(30_000_000)
    );
}

#[test]
fn genesis_anchor_is_explicit_and_a_bid_is_never_a_substitute_for_a_payload() {
    let db = store();
    let root = Hash256::repeat_byte(0x11);
    let hash = ExecutionBlockHash::repeat_byte(0x22);
    let mut block = BeaconBlock::<E>::empty(&db.spec);
    if let BeaconBlock::Gloas(block) = &mut block {
        block
            .body
            .signed_execution_payload_bid
            .message
            .parent_block_hash = hash;
        block.body.signed_execution_payload_bid.message.gas_limit = 30_000_000;
    }
    db.put_block(
        &root,
        SignedBeaconBlock::from_block(block, Signature::empty()).unwrap(),
    )
    .unwrap();
    assert_eq!(
        db.recover_execution_payload_gas_limit(hash, root, root)
            .unwrap(),
        Some(30_000_000)
    );
    assert_eq!(
        db.recover_execution_payload_gas_limit(hash, root, Hash256::repeat_byte(0x44))
            .unwrap(),
        None
    );
    assert_eq!(
        db.recover_execution_payload_gas_limit(ExecutionBlockHash::repeat_byte(0x55), root, root)
            .unwrap(),
        None
    );
    assert_eq!(
        db.recover_execution_payload_gas_limit(ExecutionBlockHash::zero(), root, root)
            .unwrap(),
        None
    );
}
