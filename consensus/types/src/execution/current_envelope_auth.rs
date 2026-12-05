//! Lossless authentication sidecar for the explicitly selected current Heze profile.
//!
//! The shared payload body is prunable. Keep the native requests and signature together,
//! including PQ's legacy registration lists, rather than projecting their signed root.
use crate::*;
use bls::Signature;
use educe::Educe;
use ssz_derive::{Decode, Encode};

#[derive(Debug, Clone, Encode, Decode, Educe)]
#[educe(PartialEq(bound(E: EthSpec)))]
#[ssz(enum_behaviour = "union")]
pub enum CurrentEnvelopeAuth<E: EthSpec> {
    Heze((ExecutionRequestsHezeCurrent<E>, Signature)),
    Eip8483((ExecutionRequestsEip8483Current<E>, Signature)),
    Pq((ExecutionRequestsPqCurrent<E>, XmssSignature)),
}

impl<E: EthSpec> CurrentEnvelopeAuth<E> {
    pub fn matches_summary(&self, summary: &SignedExecutionPayloadEnvelopeSummary<E>) -> bool {
        match self {
            Self::Heze((requests, signature)) => {
                requests.common_requests() == summary.execution_requests
                    && *signature == summary.signature
            }
            Self::Eip8483((requests, signature)) => {
                requests.common_requests() == summary.execution_requests
                    && *signature == summary.signature
            }
            Self::Pq((requests, _)) => {
                requests.common_requests() == summary.execution_requests
                    && summary.signature == Signature::empty()
            }
        }
    }

    pub fn requests(&self) -> ExecutionRequests<E> {
        match self {
            Self::Heze((requests, _)) => ExecutionRequests::HezeCurrent(requests.clone()),
            Self::Eip8483((requests, _)) => ExecutionRequests::Eip8483Current(requests.clone()),
            Self::Pq((requests, _)) => ExecutionRequests::PqCurrent(requests.clone()),
        }
    }

    pub fn fork_name(&self) -> ForkName {
        match self {
            Self::Heze(_) => ForkName::HezeCurrent,
            Self::Eip8483(_) => ForkName::Eip8483Current,
            Self::Pq(_) => ForkName::PqCurrent,
        }
    }

    pub fn restore(
        &self,
        projected: SignedExecutionPayloadEnvelopeGloas<E>,
    ) -> SignedExecutionPayloadEnvelope<E> {
        let message = projected.message;
        match self {
            Self::Heze((requests, signature)) => SignedExecutionPayloadEnvelope::HezeCurrent(
                SignedExecutionPayloadEnvelopeHezeCurrent {
                    message: ExecutionPayloadEnvelopeHezeCurrent {
                        payload: message.payload,
                        execution_requests: requests.clone(),
                        builder_index: message.builder_index,
                        beacon_block_root: message.beacon_block_root,
                        parent_beacon_block_root: message.parent_beacon_block_root,
                    },
                    signature: signature.clone(),
                },
            ),
            Self::Eip8483((requests, signature)) => SignedExecutionPayloadEnvelope::Eip8483Current(
                SignedExecutionPayloadEnvelopeEip8483Current::from_projection(
                    SignedExecutionPayloadEnvelopeGloas {
                        message,
                        signature: signature.clone(),
                    },
                    requests.clone(),
                ),
            ),
            Self::Pq(auth) => SignedExecutionPayloadEnvelope::PqCurrent(
                SignedExecutionPayloadEnvelopePqCurrent::from_projection(
                    SignedExecutionPayloadEnvelopeGloas {
                        message,
                        signature: Signature::empty(),
                    },
                    auth.clone(),
                ),
            ),
        }
    }
}

impl<E: EthSpec> SignedExecutionPayloadEnvelope<E> {
    /// Split a current-profile envelope into shared metadata and its exact native authentication.
    /// Legacy variants are returned intact so a caller cannot silently reinterpret a profile.
    pub fn into_current_projection(
        self,
    ) -> Result<
        (
            SignedExecutionPayloadEnvelopeGloas<E>,
            CurrentEnvelopeAuth<E>,
        ),
        Self,
    > {
        match self {
            Self::HezeCurrent(envelope) => {
                let message = envelope.message;
                let requests = message.execution_requests;
                let projected = SignedExecutionPayloadEnvelopeGloas {
                    message: ExecutionPayloadEnvelopeGloas {
                        payload: message.payload,
                        execution_requests: requests.common_requests(),
                        builder_index: message.builder_index,
                        beacon_block_root: message.beacon_block_root,
                        parent_beacon_block_root: message.parent_beacon_block_root,
                    },
                    signature: envelope.signature.clone(),
                };
                Ok((
                    projected,
                    CurrentEnvelopeAuth::Heze((requests, envelope.signature)),
                ))
            }
            Self::Eip8483Current(envelope) => {
                let signature = envelope.signature.clone();
                let (projected, requests) = envelope.into_projection();
                Ok((
                    projected,
                    CurrentEnvelopeAuth::Eip8483((requests, signature)),
                ))
            }
            Self::PqCurrent(envelope) => {
                let (projected, auth) = envelope.into_projection();
                Ok((projected, CurrentEnvelopeAuth::Pq(auth)))
            }
            legacy => Err(legacy),
        }
    }
}
