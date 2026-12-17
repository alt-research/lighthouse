use ssz::{Decode, Encode};
use types::{EthSpec, SignedExecutionPayloadEnvelopeSummary};

use crate::{DBColumn, Error, StoreItem};

impl<E: EthSpec> StoreItem for SignedExecutionPayloadEnvelopeSummary<E> {
    fn db_column() -> DBColumn {
        DBColumn::PayloadSummary
    }

    fn as_store_bytes(&self) -> Vec<u8> {
        self.as_ssz_bytes()
    }

    fn from_store_bytes(bytes: &[u8]) -> Result<Self, Error> {
        Ok(Self::from_ssz_bytes(bytes)?)
    }
}

impl<E: EthSpec> StoreItem for types::SignedExecutionPayloadEnvelopeSummaryEip8483<E> {
    fn db_column() -> DBColumn {
        DBColumn::Eip8483PayloadSummary
    }
    fn as_store_bytes(&self) -> Vec<u8> {
        self.as_ssz_bytes()
    }
    fn from_store_bytes(bytes: &[u8]) -> Result<Self, Error> {
        Ok(Self::from_ssz_bytes(bytes)?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{HotColdDB, MemoryStore, StoreConfig};
    use std::sync::Arc;
    use types::{
        Address, EthSpec, ExecutionPayloadEnvelopeEip8483, ForkName, Hash256, MinimalEthSpec,
        SignedExecutionPayloadEnvelopeEip8483, SignedExecutionPayloadEnvelopeSummaryEip8483,
    };

    #[test]
    fn public8288_body_preserves_explicit_empty_and_nonempty_proof() {
        use crate::StoreOp;
        type E = MinimalEthSpec;
        let mut spec = ForkName::Gloas.make_genesis_spec(E::default_spec());
        spec.consensus_profile = types::ConsensusProfile::Public8288;
        let db = HotColdDB::<E, MemoryStore, MemoryStore>::open_ephemeral(
            StoreConfig::default(),
            Arc::new(spec),
        )
        .unwrap();
        for bytes in [vec![], vec![1, 2, 3]] {
            let root = Hash256::repeat_byte(7);
            let mut message = types::ExecutionPayloadEnvelopeGloas::<E>::empty();
            message.beacon_block_root = root;
            message.payload.dependency_proof =
                Some(types::DependencyProof8288::new(bytes).unwrap());
            let envelope = Arc::new(types::SignedExecutionPayloadEnvelopeGloas {
                message,
                signature: bls::Signature::empty(),
            });
            db.do_atomically_with_block_and_blobs_cache(vec![StoreOp::PutPayloadEnvelope(
                root,
                envelope.clone(),
            )])
            .unwrap();
            assert_eq!(
                db.get_signed_payload_envelope(&root)
                    .unwrap()
                    .unwrap()
                    .as_ssz_bytes(),
                envelope.as_ssz_bytes()
            );
            db.do_atomically_with_block_and_blobs_cache(vec![StoreOp::DeletePayload(root)])
                .unwrap();
            assert!(db.get_signed_payload_envelope(&root).unwrap().is_none());
        }
    }

    #[test]
    fn current_authentication_survives_body_pruning_and_is_deleted_with_its_summary() {
        use crate::{KeyValueStore, KeyValueStoreOp, StoreOp};
        use ssz::Decode;
        type E = types::MinimalEthSpec;
        let spec = Arc::new(types::ForkName::Eip8483Current.make_genesis_spec(E::default_spec()));
        let db =
            HotColdDB::<E, MemoryStore, MemoryStore>::open_ephemeral(StoreConfig::default(), spec)
                .unwrap();
        let requests = types::ExecutionRequestsEip8483Current::<E>::from_ssz_bytes(
            &std::fs::read(std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(
                "../../consensus/types/tests/fixtures/eip8483-caps-2f2bf7128c/builders-17.ssz",
            ))
            .unwrap(),
        )
        .unwrap();
        let mut message = types::ExecutionPayloadEnvelopeEip8483Current::empty();
        message.execution_requests = requests;
        let native = types::SignedExecutionPayloadEnvelope::Eip8483Current(
            types::SignedExecutionPayloadEnvelopeEip8483Current {
                message,
                signature: bls::Signature::empty(),
            },
        );
        let original = native.as_ssz_bytes();
        let (projected, auth) = native.into_current_projection().unwrap();
        let root = types::Hash256::repeat_byte(0xa5);
        db.do_atomically_with_block_and_blobs_cache(vec![
            StoreOp::PutPayloadEnvelope(root, Arc::new(projected.clone())),
            StoreOp::KeyValueOp(KeyValueStoreOp::PutKeyValue(
                DBColumn::CurrentPayloadAuth,
                root.as_slice().to_vec(),
                auth.as_ssz_bytes(),
            )),
        ])
        .unwrap();
        let restored = db
            .get_current_payload_envelope_auth(&root)
            .unwrap()
            .unwrap();
        assert!(
            restored.matches_summary(&types::SignedExecutionPayloadEnvelopeSummary::from(
                &projected
            ))
        );
        assert_eq!(restored.restore(projected.clone()).as_ssz_bytes(), original);
        assert!(db.has_current_profile_history().unwrap());
        db.do_atomically_with_block_and_blobs_cache(vec![StoreOp::DeletePayload(root)])
            .unwrap();
        assert!(db.get_payload_body(&root).unwrap().is_none());
        assert_eq!(
            db.get_current_payload_envelope_auth(&root)
                .unwrap()
                .unwrap()
                .as_ssz_bytes(),
            auth.as_ssz_bytes()
        );
        assert!(db.get_payload_envelope_summary(&root).unwrap().is_some());
        db.do_atomically_with_block_and_blobs_cache(vec![StoreOp::DeletePayloadWithSummary(root)])
            .unwrap();
        assert!(
            db.hot_db
                .get_bytes(DBColumn::CurrentPayloadAuth, root.as_slice())
                .unwrap()
                .is_none()
        );
        assert!(db.get_payload_envelope_summary(&root).unwrap().is_none());
    }

    #[test]
    fn distinct_summary_column_retains_exact_registrations_and_legacy_bytes() {
        type E = MinimalEthSpec;
        let spec = Arc::new(ForkName::Eip8483.make_genesis_spec(E::default_spec()));
        let db =
            HotColdDB::<E, MemoryStore, MemoryStore>::open_ephemeral(StoreConfig::default(), spec)
                .unwrap();
        let mut native = SignedExecutionPayloadEnvelopeEip8483 {
            message: ExecutionPayloadEnvelopeEip8483::<E>::empty(),
            signature: bls::Signature::empty(),
        };
        native.message.execution_requests.builder_pq_registrations =
            ssz_types::ProgressiveVariableList::new(vec![types::BuilderPqRegistrationRequest {
                source_address: Address::repeat_byte(1),
                builder_pubkey: bls::PublicKeyBytes::deserialize(&[2; 48]).unwrap(),
                pq_data: Default::default(),
            }])
            .unwrap();
        let summary = SignedExecutionPayloadEnvelopeSummaryEip8483::from(&native);
        let common = summary.common_summary();
        let legacy_bytes = common.as_store_bytes();
        let root = Hash256::repeat_byte(7);
        assert_ne!(
            SignedExecutionPayloadEnvelopeSummaryEip8483::<E>::db_column(),
            SignedExecutionPayloadEnvelopeSummary::<E>::db_column()
        );
        db.put_item(&root, &common).unwrap();
        db.put_item(&root, &summary).unwrap();
        let reloaded = db
            .get_eip8483_payload_envelope_summary(&root)
            .unwrap()
            .unwrap();
        assert_eq!(reloaded.as_store_bytes(), summary.as_store_bytes());
        assert_eq!(
            reloaded.execution_requests.as_ssz_bytes(),
            native.message.execution_requests.as_ssz_bytes()
        );
        assert_eq!(
            db.get_payload_envelope_summary(&root)
                .unwrap()
                .unwrap()
                .as_store_bytes(),
            legacy_bytes
        );
    }
}
