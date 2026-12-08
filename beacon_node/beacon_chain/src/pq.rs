use crate::chain_config::PqProverConfig;
use pq_prover::{ProverBackend, ReferenceBackend};
use prover_scheduler::ProverScheduler;
use std::sync::Arc;
use types::EthSpec;

pub(crate) mod attestation_preparation;
pub(crate) mod common_measurement;
pub(crate) mod duties;
pub(crate) mod measurement;
pub(crate) mod prover_scheduler;
pub(crate) mod signature_pool;

pub(crate) struct Provers<E: EthSpec> {
    pub(crate) aggregate: Arc<dyn ProverBackend>,
    pub(crate) block: Arc<dyn ProverBackend>,
    pub(crate) scheduler: Arc<ProverScheduler<E>>,
    local_duties: duties::LocalDuties,
}

impl<E: EthSpec> Provers<E> {
    #[cfg(test)]
    pub(crate) fn connect(config: &PqProverConfig) -> Result<Self, String> {
        Self::connect_for_profile(config, types::ConsensusProfile::Historical)
    }

    pub(crate) fn connect_for_profile(
        config: &PqProverConfig,
        profile: types::ConsensusProfile,
    ) -> Result<Self, String> {
        if profile.is_pq022() && matches!(config, PqProverConfig::Reference) {
            return Err("The SDK0.22 genesis profile requires protocol5 STARKs; reference proof encoding is not a consensus-compatible backend".into());
        }
        let current_profile = !profile.is_historical();
        match config {
            PqProverConfig::Reference => Ok(Self {
                aggregate: if current_profile {
                    Arc::new(pq_prover::CurrentReferenceBackend)
                } else {
                    Arc::new(ReferenceBackend)
                },
                block: if current_profile {
                    Arc::new(pq_prover::CurrentReferenceBackend)
                } else {
                    Arc::new(ReferenceBackend)
                },
                scheduler: Arc::default(),
                local_duties: duties::LocalDuties::default(),
            }),
            PqProverConfig::InProcess {
                threads,
                allow_unbound_leaves,
            } => {
                if profile.is_pq022() {
                    let backend = Arc::new(
                        pq_prover::Sdk022Backend::new(*threads, 2)
                            .map_err(|error| format!("Unable to initialize SDK0.22: {error}"))?,
                    );
                    tracing::info!(
                        leanvm_revision = pq_prover::LEANVM_V022_REV,
                        protocol_version = backend.protocol_version(),
                        configured_threads = threads,
                        "Initialized independent SDK0.22 PQ prover"
                    );
                    return Ok(Self {
                        aggregate: backend.clone(),
                        block: backend,
                        scheduler: Arc::default(),
                        local_duties: duties::LocalDuties::default(),
                    });
                }
                if !current_profile
                    && !pq_prover::AGGREGATE_CLAIMS_BIND_LEAF_INDEX
                    && !allow_unbound_leaves
                {
                    return Err(
                        "The pinned leanVM aggregate claims do not bind scheduled XMSS leaf indices. \
                         Only experimental devnets may explicitly select --allow-unbound-pq-aggregate-leaves; \
                         see leanEthereum/leanVM#787 and ethereum/consensus-specs#5829".into()
                    );
                }
                if !current_profile && !pq_prover::AGGREGATE_CLAIMS_BIND_LEAF_INDEX {
                    tracing::warn!(
                        "Experimental PQ SDK exception: aggregate proofs do not attest scheduled XMSS leaves"
                    );
                }
                let backend = Arc::new(
                    (if current_profile {
                        pq_prover::InProcessBackend::new_current(*threads, 2)
                    } else {
                        pq_prover::InProcessBackend::new(*threads, 2)
                    })
                    .map_err(|error| format!("Unable to initialize leanVM: {error}"))?,
                );
                tracing::info!(
                    leanvm_revision = pq_prover::LEANVM_REV,
                    protocol_version = backend.protocol_version(),
                    configured_threads = threads,
                    "Initialized in-process PQ prover"
                );
                Ok(Self {
                    aggregate: backend.clone(),
                    block: backend,
                    scheduler: Arc::default(),
                    local_duties: duties::LocalDuties::default(),
                })
            }
        }
    }
}

#[cfg(test)]
mod leaf_binding_tests {
    use super::*;
    use types::MinimalEthSpec;

    #[test]
    fn sdk022_genesis_refuses_reference_proof_encoding() {
        let result = Provers::<MinimalEthSpec>::connect_for_profile(
            &PqProverConfig::Reference,
            types::ConsensusProfile::Dependency8288Pq022,
        );
        assert!(matches!(result, Err(error) if error.contains("requires protocol5 STARKs")));
        assert!(
            Provers::<MinimalEthSpec>::connect_for_profile(
                &PqProverConfig::Reference,
                types::ConsensusProfile::Dependency8288Genesis
            )
            .is_ok()
        );
    }

    #[test]
    fn unbound_sdk_is_refused_without_explicit_devnet_exception() {
        // Old serialized configurations must not silently authorize the exception.
        let config: PqProverConfig =
            serde_json::from_str(r#"{"InProcess":{"threads":0}}"#).unwrap();
        assert!(matches!(
            config,
            PqProverConfig::InProcess {
                allow_unbound_leaves: false,
                ..
            }
        ));
        let result = Provers::<MinimalEthSpec>::connect(&config);
        assert!(
            matches!(result, Err(error) if error.contains("do not bind scheduled XMSS leaf indices"))
        );
        assert!(Provers::<MinimalEthSpec>::connect(&PqProverConfig::Reference).is_ok());
        let explicit: PqProverConfig =
            serde_json::from_str(r#"{"InProcess":{"threads":0,"allow_unbound_leaves":true}}"#)
                .unwrap();
        assert!(matches!(
            explicit,
            PqProverConfig::InProcess {
                allow_unbound_leaves: true,
                ..
            }
        ));
    }
}
