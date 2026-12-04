//! Local selection of the three pq-devnet-2 aggregate dissemination profiles.
//! This setting is not part of a consensus state or its SSZ encoding.

use crate::{AggregateAndProofPq, AggregateHeader, EthSpec, Hash256};
use serde::{Deserialize, Serialize};
use std::{fmt, str::FromStr, time::Duration};
use tree_hash::TreeHash;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum PqAggregateTransport {
    #[default]
    Gossipsub,
    Waggle,
    AnnouncePull,
}

impl PqAggregateTransport {
    pub const fn uses_waggle(self) -> bool {
        !matches!(self, Self::Gossipsub)
    }

    pub const fn push_phase(self) -> Duration {
        match self {
            Self::Waggle => Duration::from_millis(250),
            Self::Gossipsub | Self::AnnouncePull => Duration::ZERO,
        }
    }

    pub const fn request_delay(self) -> Duration {
        match self {
            Self::Waggle => Duration::from_millis(100),
            Self::Gossipsub | Self::AnnouncePull => Duration::ZERO,
        }
    }

    /// The baseline signs the full aggregate; EIP-8529 signs its chunk commitment header.
    pub fn aggregate_root<E: EthSpec>(self, message: &AggregateAndProofPq<E>) -> Hash256 {
        match self {
            Self::Gossipsub => message.tree_hash_root(),
            Self::Waggle | Self::AnnouncePull => {
                AggregateHeader::from_aggregate_and_proof(message).tree_hash_root()
            }
        }
    }
}

impl FromStr for PqAggregateTransport {
    type Err = &'static str;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value {
            "gossipsub" => Ok(Self::Gossipsub),
            "waggle" => Ok(Self::Waggle),
            "announce-pull" => Ok(Self::AnnouncePull),
            _ => Err("expected gossipsub, waggle or announce-pull"),
        }
    }
}

impl fmt::Display for PqAggregateTransport {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::Gossipsub => "gossipsub",
            Self::Waggle => "waggle",
            Self::AnnouncePull => "announce-pull",
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn profiles_have_distinct_policies_and_signing_statements() {
        let message = AggregateAndProofPq::<crate::MinimalEthSpec> {
            aggregator_index: 0,
            aggregate: crate::AttestationPq {
                aggregation_bits: ssz::ProgressiveBitList::with_capacity(8),
                data: Default::default(),
                committee_bits: Default::default(),
            },
            proof: ssz_types::VariableList::new(vec![1; 100]).unwrap(),
        };
        assert_eq!(
            PqAggregateTransport::default(),
            PqAggregateTransport::Gossipsub
        );
        assert!(!PqAggregateTransport::Gossipsub.uses_waggle());
        assert_eq!(
            PqAggregateTransport::Waggle.push_phase(),
            Duration::from_millis(250)
        );
        assert_eq!(
            PqAggregateTransport::Waggle.request_delay(),
            Duration::from_millis(100)
        );
        assert_eq!(
            PqAggregateTransport::AnnouncePull.push_phase(),
            Duration::ZERO
        );
        assert_eq!(
            PqAggregateTransport::AnnouncePull.request_delay(),
            Duration::ZERO
        );
        assert_eq!(
            PqAggregateTransport::Gossipsub.aggregate_root(&message),
            message.tree_hash_root()
        );
        assert_eq!(
            PqAggregateTransport::Waggle.aggregate_root(&message),
            AggregateHeader::from_aggregate_and_proof(&message).tree_hash_root()
        );
        assert_eq!(
            PqAggregateTransport::Waggle.aggregate_root(&message),
            PqAggregateTransport::AnnouncePull.aggregate_root(&message)
        );
        assert_ne!(
            PqAggregateTransport::Gossipsub.aggregate_root(&message),
            PqAggregateTransport::Waggle.aggregate_root(&message)
        );
        for profile in [
            PqAggregateTransport::Gossipsub,
            PqAggregateTransport::Waggle,
            PqAggregateTransport::AnnouncePull,
        ] {
            assert_eq!(
                profile.to_string().parse::<PqAggregateTransport>().unwrap(),
                profile
            );
            assert_eq!(
                serde_json::from_str::<PqAggregateTransport>(
                    &serde_json::to_string(&profile).unwrap()
                )
                .unwrap(),
                profile
            );
        }
        assert!("unknown".parse::<PqAggregateTransport>().is_err());
        assert!(serde_json::from_str::<PqAggregateTransport>("\"unknown\"").is_err());
    }
}
