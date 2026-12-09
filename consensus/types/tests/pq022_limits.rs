use ssz::{Decode, Encode, ProgressiveBitList};
use ssz_types::typenum::Unsigned;
use tree_hash::TreeHash;
use types::*;

fn check_bits<E: EthSpec>() {
    let limit = E::MaxValidatorsPerSlotPq::to_usize();
    assert_eq!(
        limit,
        E::MaxValidatorsPerCommittee::to_usize() * E::MaxCommitteesPerSlotPq::to_usize()
    );
    for length in [0, 1, 7, 8, 255, 256, 257, limit] {
        let mut old = ProgressiveBitList::with_capacity(length);
        if length > 0 {
            old.set(0, true).unwrap();
            old.set(length - 1, true).unwrap();
        }
        let bounded = PqAggregationBits::<E>::from_progressive(old.clone()).unwrap();
        assert_eq!(bounded.as_ssz_bytes(), old.as_ssz_bytes());
        assert_eq!(bounded.tree_hash_root(), old.tree_hash_root());
        assert_eq!(
            serde_json::to_value(&bounded).unwrap(),
            serde_json::to_value(&old).unwrap()
        );
        assert_eq!(
            PqAggregationBits::<E>::from_ssz_bytes(&old.as_ssz_bytes()).unwrap(),
            bounded
        );
        let native = AttestationPq022::<E> {
            aggregation_bits: bounded,
            data: Default::default(),
            committee_bits: Default::default(),
        };
        let historical = AttestationPq::<E> {
            aggregation_bits: old,
            data: native.data.clone(),
            committee_bits: native.committee_bits.clone(),
        };
        assert_eq!(native.as_ssz_bytes(), historical.as_ssz_bytes());
        assert_eq!(native.tree_hash_root(), historical.tree_hash_root());
        let signed = SignedAggregateAndProofPq022::<E> {
            message: AggregateAndProofPq022 {
                aggregator_index: 0,
                aggregate: native,
                proof: Default::default(),
            },
            signature: XmssSignatureV022::empty(),
        };
        assert_eq!(
            SignedAggregateAndProofPq022::<E>::from_ssz_bytes(&signed.as_ssz_bytes()).unwrap(),
            signed
        );
    }
    let oversized = ProgressiveBitList::with_capacity(limit + 1);
    assert!(PqAggregationBits::<E>::with_capacity(limit + 1).is_err());
    assert!(PqAggregationBits::<E>::from_progressive(oversized.clone()).is_err());
    assert!(PqAggregationBits::<E>::from_ssz_bytes(&oversized.as_ssz_bytes()).is_err());
    assert!(
        serde_json::from_value::<PqAggregationBits<E>>(serde_json::to_value(&oversized).unwrap())
            .is_err()
    );
    // Encode through the historical unbounded representation to exercise the
    // actual enclosing native decoder, rather than constructing an illegal type.
    let old = AttestationPq::<E> {
        aggregation_bits: oversized.clone(),
        data: Default::default(),
        committee_bits: Default::default(),
    };
    assert!(AttestationPq022::<E>::from_ssz_bytes(&old.as_ssz_bytes()).is_err());
    let old_signed = SignedAggregateAndProofPq::<E> {
        message: AggregateAndProofPq {
            aggregator_index: 0,
            aggregate: old,
            proof: Default::default(),
        },
        signature: XmssSignature::empty(),
    };
    // Its unsigned message has the same field encoding, independently of the
    // enclosing historical2404-byte authentication type.
    assert!(
        AggregateAndProofPq022::<E>::from_ssz_bytes(&old_signed.message.as_ssz_bytes()).is_err()
    );
    let spec = ForkName::Pq022.make_genesis_spec(E::default_spec());
    let mut block = BeaconBlockPq022::<E>::empty(&spec);
    block
        .body
        .attestations
        .push(AttestationPq022 {
            aggregation_bits: Default::default(),
            data: Default::default(),
            committee_bits: Default::default(),
        })
        .unwrap();
    let mut json = serde_json::to_value(block).unwrap();
    json["body"]["attestations"][0]["aggregation_bits"] = serde_json::to_value(oversized).unwrap();
    assert!(serde_json::from_value::<BeaconBlockPq022<E>>(json).is_err());
}

fn indexed_wire(length: usize) -> Vec<u8> {
    let fixed = 4u32 + 128 + 4;
    let mut bytes = fixed.to_le_bytes().to_vec();
    bytes.extend_from_slice(&[0; 128]);
    bytes.extend_from_slice(&(fixed + (length as u32) * 8).to_le_bytes());
    for index in 0..length as u64 {
        bytes.extend_from_slice(&index.to_le_bytes());
    }
    bytes
}

fn check_indices<E: EthSpec>() {
    let limit = E::MaxValidatorsPerSlotPq::to_usize();
    let accepted = indexed_wire(limit);
    let indexed = IndexedAttestationPq022::<E>::from_ssz_bytes(&accepted).unwrap();
    assert_eq!(indexed.attesting_indices.len(), limit);
    assert_eq!(indexed.as_ssz_bytes(), accepted);
    let json = serde_json::to_value(&indexed).unwrap();
    assert!(serde_json::from_value::<IndexedAttestationPq022<E>>(json.clone()).is_ok());
    let mut invalid_json = json;
    invalid_json["attesting_indices"]
        .as_array_mut()
        .unwrap()
        .push(serde_json::json!(limit.to_string()));
    assert!(serde_json::from_value::<IndexedAttestationPq022<E>>(invalid_json).is_err());
    assert!(
        ssz_types::ProgressiveVariableList::<u64, E::MaxValidatorsPerSlotPq>::new(vec![
            0;
            limit + 1
        ])
        .is_err()
    );
    let oversized = indexed_wire(limit + 1);
    assert!(IndexedAttestationPq022::<E>::from_ssz_bytes(&oversized).is_err());
    let small = indexed_wire(1);
    for (first, second) in [(&oversized, &small), (&small, &oversized)] {
        let mut encoded = 8u32.to_le_bytes().to_vec();
        encoded.extend_from_slice(&(8u32 + first.len() as u32).to_le_bytes());
        encoded.extend_from_slice(first);
        encoded.extend_from_slice(second);
        assert!(AttesterSlashingPq022::<E>::from_ssz_bytes(&encoded).is_err());
    }
    // Historical mainnet's larger bound remains unchanged.
    if limit < E::MaxValidatorsPerSlot::to_usize() {
        assert!(IndexedAttestationPqCurrent::<E>::from_ssz_bytes(&oversized).is_ok());
    }
}

#[test]
fn native_mainnet_limits_reject_at_decode_and_preserve_progressive_roots() {
    check_bits::<MainnetEthSpec>();
    check_indices::<MainnetEthSpec>();
}
#[test]
fn native_minimal_limits_reject_at_decode_and_preserve_progressive_roots() {
    check_bits::<MinimalEthSpec>();
    check_indices::<MinimalEthSpec>();
}
