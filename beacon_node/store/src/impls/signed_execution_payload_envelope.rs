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
