use crate::IndexedAttestationPq022;
use crate::IndexedAttestationPqCurrent;
use context_deserialize::{ContextDeserialize, context_deserialize};
use educe::Educe;
use serde::{Deserialize, Deserializer, Serialize};
use ssz_derive::{Decode, Encode};
use superstruct::superstruct;
use tree_hash_derive::TreeHash;

use crate::{
    attestation::{
        IndexedAttestationBase, IndexedAttestationElectra, IndexedAttestationGloas,
        IndexedAttestationPq, IndexedAttestationRef,
    },
    core::EthSpec,
    fork::ForkName,
};

#[superstruct(
    variants(Base, Electra, Gloas, Pq, PqCurrent, Pq022),
    variant_attributes(
        derive(
            Educe,
            Debug,
            Clone,
            Serialize,
            Deserialize,
            Encode,
            Decode,
            TreeHash,
        ),
        context_deserialize(ForkName),
        educe(PartialEq, Eq, Hash(bound(E: EthSpec))),
        serde(bound = "E: EthSpec"),
        cfg_attr(
            feature = "arbitrary",
            derive(arbitrary::Arbitrary),
            arbitrary(bound = "E: EthSpec")
        ),
    ),
    ref_attributes(derive(Debug))
)]
#[cfg_attr(
    feature = "arbitrary",
    derive(arbitrary::Arbitrary),
    arbitrary(bound = "E: EthSpec")
)]
#[derive(Debug, Clone, Serialize, Encode, Deserialize, TreeHash, Educe)]
#[educe(PartialEq, Eq, Hash(bound(E: EthSpec)))]
#[serde(bound = "E: EthSpec", untagged)]
#[ssz(enum_behaviour = "transparent")]
#[tree_hash(enum_behaviour = "transparent")]
pub struct AttesterSlashing<E: EthSpec> {
    #[superstruct(flatten)]
    pub attestation_1: IndexedAttestation<E>,
    #[superstruct(flatten)]
    pub attestation_2: IndexedAttestation<E>,
}

/// This is a copy of the `AttesterSlashing` enum but with `Encode` and `Decode` derived
/// using the `union` behavior for the purposes of persistence on disk. We use a separate
/// type so that we don't accidentally use this non-spec encoding in consensus objects.
#[derive(Debug, Clone, Encode, Decode, Educe)]
#[educe(PartialEq, Eq, Hash(bound(E: EthSpec)))]
#[ssz(enum_behaviour = "union")]
pub enum AttesterSlashingOnDisk<E: EthSpec> {
    Base(AttesterSlashingBase<E>),
    Electra(AttesterSlashingElectra<E>),
    Gloas(AttesterSlashingGloas<E>),
    Pq(AttesterSlashingPq<E>),
    PqCurrent(AttesterSlashingPqCurrent<E>),
    Pq022(AttesterSlashingPq022<E>),
}

#[derive(Debug, Clone, Encode)]
#[ssz(enum_behaviour = "union")]
pub enum AttesterSlashingRefOnDisk<'a, E: EthSpec> {
    Base(&'a AttesterSlashingBase<E>),
    Electra(&'a AttesterSlashingElectra<E>),
    Gloas(&'a AttesterSlashingGloas<E>),
    Pq(&'a AttesterSlashingPq<E>),
    PqCurrent(&'a AttesterSlashingPqCurrent<E>),
    Pq022(&'a AttesterSlashingPq022<E>),
}

impl<E: EthSpec> From<AttesterSlashing<E>> for AttesterSlashingOnDisk<E> {
    fn from(attester_slashing: AttesterSlashing<E>) -> Self {
        match attester_slashing {
            AttesterSlashing::Base(attester_slashing) => Self::Base(attester_slashing),
            AttesterSlashing::Electra(attester_slashing) => Self::Electra(attester_slashing),
            AttesterSlashing::Gloas(attester_slashing) => Self::Gloas(attester_slashing),
            AttesterSlashing::Pq(attester_slashing) => Self::Pq(attester_slashing),
            AttesterSlashing::PqCurrent(attester_slashing) => Self::PqCurrent(attester_slashing),
            AttesterSlashing::Pq022(attester_slashing) => Self::Pq022(attester_slashing),
        }
    }
}

impl<E: EthSpec> From<AttesterSlashingOnDisk<E>> for AttesterSlashing<E> {
    fn from(attester_slashing: AttesterSlashingOnDisk<E>) -> Self {
        match attester_slashing {
            AttesterSlashingOnDisk::Base(attester_slashing) => Self::Base(attester_slashing),
            AttesterSlashingOnDisk::Electra(attester_slashing) => Self::Electra(attester_slashing),
            AttesterSlashingOnDisk::Gloas(attester_slashing) => Self::Gloas(attester_slashing),
            AttesterSlashingOnDisk::Pq(attester_slashing) => Self::Pq(attester_slashing),
            AttesterSlashingOnDisk::PqCurrent(attester_slashing) => {
                Self::PqCurrent(attester_slashing)
            }
            AttesterSlashingOnDisk::Pq022(attester_slashing) => Self::Pq022(attester_slashing),
        }
    }
}

impl<'a, E: EthSpec> From<AttesterSlashingRefOnDisk<'a, E>> for AttesterSlashingRef<'a, E> {
    fn from(attester_slashing: AttesterSlashingRefOnDisk<'a, E>) -> Self {
        match attester_slashing {
            AttesterSlashingRefOnDisk::Base(attester_slashing) => Self::Base(attester_slashing),
            AttesterSlashingRefOnDisk::Electra(attester_slashing) => {
                Self::Electra(attester_slashing)
            }
            AttesterSlashingRefOnDisk::Gloas(attester_slashing) => Self::Gloas(attester_slashing),
            AttesterSlashingRefOnDisk::Pq(attester_slashing) => Self::Pq(attester_slashing),
            AttesterSlashingRefOnDisk::PqCurrent(attester_slashing) => {
                Self::PqCurrent(attester_slashing)
            }
            AttesterSlashingRefOnDisk::Pq022(attester_slashing) => Self::Pq022(attester_slashing),
        }
    }
}

impl<'a, E: EthSpec> From<AttesterSlashingRef<'a, E>> for AttesterSlashingRefOnDisk<'a, E> {
    fn from(attester_slashing: AttesterSlashingRef<'a, E>) -> Self {
        match attester_slashing {
            AttesterSlashingRef::Base(attester_slashing) => Self::Base(attester_slashing),
            AttesterSlashingRef::Electra(attester_slashing) => Self::Electra(attester_slashing),
            AttesterSlashingRef::Gloas(attester_slashing) => Self::Gloas(attester_slashing),
            AttesterSlashingRef::Pq(attester_slashing) => Self::Pq(attester_slashing),
            AttesterSlashingRef::PqCurrent(attester_slashing) => Self::PqCurrent(attester_slashing),
            AttesterSlashingRef::Pq022(attester_slashing) => Self::Pq022(attester_slashing),
        }
    }
}

impl<'a, E: EthSpec> AttesterSlashingRef<'a, E> {
    pub fn clone_as_attester_slashing(self) -> AttesterSlashing<E> {
        map_attester_slashing_ref!(&'a _, self, |slashing, cons| {
            cons(slashing);
            slashing.clone().into()
        })
    }

    pub fn attestation_1(&self) -> IndexedAttestationRef<'a, E> {
        map_attester_slashing_ref!(&'a _, self, |slashing, cons| {
            cons(slashing);
            IndexedAttestationRef::from(&slashing.attestation_1)
        })
    }

    pub fn attestation_2(&self) -> IndexedAttestationRef<'a, E> {
        map_attester_slashing_ref!(&'a _, self, |slashing, cons| {
            cons(slashing);
            IndexedAttestationRef::from(&slashing.attestation_2)
        })
    }
}

impl<E: EthSpec> AttesterSlashing<E> {
    pub fn attestation_1(&self) -> IndexedAttestationRef<'_, E> {
        self.to_ref().attestation_1()
    }

    pub fn attestation_2(&self) -> IndexedAttestationRef<'_, E> {
        self.to_ref().attestation_2()
    }
}

impl<E: EthSpec> crate::ForkVersionDecode for AttesterSlashing<E> {
    fn from_ssz_bytes_by_fork(bytes: &[u8], fork: ForkName) -> Result<Self, ssz::DecodeError> {
        use ssz::Decode;
        if fork == ForkName::Pq022 {
            AttesterSlashingPq022::from_ssz_bytes(bytes).map(Self::Pq022)
        } else if fork == ForkName::PqCurrent {
            AttesterSlashingPqCurrent::from_ssz_bytes(bytes).map(Self::PqCurrent)
        } else if fork == ForkName::Pq {
            AttesterSlashingPq::from_ssz_bytes(bytes).map(Self::Pq)
        } else if fork.gloas_enabled() {
            AttesterSlashingGloas::from_ssz_bytes(bytes).map(Self::Gloas)
        } else if fork.electra_enabled() {
            AttesterSlashingElectra::from_ssz_bytes(bytes).map(Self::Electra)
        } else {
            AttesterSlashingBase::from_ssz_bytes(bytes).map(Self::Base)
        }
    }
}

impl<'de, E: EthSpec> ContextDeserialize<'de, ForkName> for AttesterSlashing<E> {
    fn context_deserialize<D>(deserializer: D, context: ForkName) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        // Match `Pq` exactly: `Heze` orders after `Pq` but uses the Gloas variant.
        if context == ForkName::Pq022 {
            return AttesterSlashingPq022::<E>::deserialize(deserializer)
                .map_err(serde::de::Error::custom)
                .map(AttesterSlashing::Pq022);
        }
        if context == ForkName::PqCurrent {
            return AttesterSlashingPqCurrent::<E>::deserialize(deserializer)
                .map_err(serde::de::Error::custom)
                .map(AttesterSlashing::PqCurrent);
        }
        if context == ForkName::Pq {
            AttesterSlashingPq::<E>::deserialize(deserializer)
                .map_err(serde::de::Error::custom)
                .map(AttesterSlashing::Pq)
        } else if context.gloas_enabled() {
            AttesterSlashingGloas::<E>::deserialize(deserializer)
                .map_err(serde::de::Error::custom)
                .map(AttesterSlashing::Gloas)
        } else if context.electra_enabled() {
            AttesterSlashingElectra::<E>::deserialize(deserializer)
                .map_err(serde::de::Error::custom)
                .map(AttesterSlashing::Electra)
        } else {
            AttesterSlashingBase::<E>::deserialize(deserializer)
                .map_err(serde::de::Error::custom)
                .map(AttesterSlashing::Base)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::*;
    mod base {
        use super::*;
        ssz_and_tree_hash_tests!(AttesterSlashingBase<Spec>);
    }
    mod electra {
        use super::*;
        ssz_and_tree_hash_tests!(AttesterSlashingElectra<Spec>);
    }
    mod gloas {
        use super::*;
        ssz_and_tree_hash_tests!(AttesterSlashingGloas<Spec>);
    }
    mod pq {
        use super::*;
        ssz_and_tree_hash_tests!(AttesterSlashingPq<Spec>);
    }
}
