//! Lossless authentication sidecar for the explicitly selected current Heze profile.
//!
//! The shared payload body is prunable. Keep the native requests and signature together,
//! including PQ's legacy registration lists, rather than projecting their signed root.
use crate::*;
use bls::Signature;
use educe::Educe;
use ssz::Decode;
use ssz_derive::Encode;

#[derive(Debug, Clone, Encode, Educe)]
#[educe(PartialEq(bound(E: EthSpec)))]
#[ssz(enum_behaviour = "union")]
pub enum CurrentEnvelopeAuth<E: EthSpec> {
    Heze((ExecutionRequestsHezeCurrent<E>, Signature)),
    Eip8483((ExecutionRequestsEip8483Current<E>, Signature)),
    Pq(Box<(ExecutionRequestsPqCurrent<E>, XmssSignature)>),
    // Retain private proof availability independently of the prunable body.
    // Earlier union selectors and stored summary/body formats stay unchanged.
    Pq8288(
        Box<(
            ExecutionRequestsPqCurrent<E>,
            XmssSignature,
            DependencyProof8288,
        )>,
    ),
    // Append-only selectors: SDK0.22 signatures must not decode as SDK0.19.
    Pq022(Box<(ExecutionRequestsPq022<E>, XmssSignatureV022)>),
    Pq022Dependency(
        Box<(
            ExecutionRequestsPq022<E>,
            XmssSignatureV022,
            DependencyProof8288,
        )>,
    ),
}

// Box changes only the in-memory representation. Keep the stored union's
// original selectors and delegate each unchanged payload to the SSZ decoder.
impl<E: EthSpec> Decode for CurrentEnvelopeAuth<E> {
    fn is_ssz_fixed_len() -> bool {
        false
    }
    fn from_ssz_bytes(bytes: &[u8]) -> Result<Self, ssz::DecodeError> {
        let (&selector, payload) =
            bytes
                .split_first()
                .ok_or(ssz::DecodeError::InvalidByteLength {
                    len: 0,
                    expected: 1,
                })?;
        match selector {
            0 => <(ExecutionRequestsHezeCurrent<E>, Signature)>::from_ssz_bytes(payload)
                .map(Self::Heze),
            1 => <(ExecutionRequestsEip8483Current<E>, Signature)>::from_ssz_bytes(payload)
                .map(Self::Eip8483),
            2 => <(ExecutionRequestsPqCurrent<E>, XmssSignature)>::from_ssz_bytes(payload)
                .map(|auth| Self::Pq(Box::new(auth))),
            3 => <(
                ExecutionRequestsPqCurrent<E>,
                XmssSignature,
                DependencyProof8288,
            )>::from_ssz_bytes(payload)
            .map(|auth| Self::Pq8288(Box::new(auth))),
            4 => <(ExecutionRequestsPq022<E>, XmssSignatureV022)>::from_ssz_bytes(payload)
                .map(|auth| Self::Pq022(Box::new(auth))),
            5 => <(
                ExecutionRequestsPq022<E>,
                XmssSignatureV022,
                DependencyProof8288,
            )>::from_ssz_bytes(payload)
            .map(|auth| Self::Pq022Dependency(Box::new(auth))),
            value => Err(ssz::DecodeError::UnionSelectorInvalid(value)),
        }
    }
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
            Self::Pq8288(auth) => {
                auth.0.common_requests() == summary.execution_requests
                    && summary.signature == Signature::empty()
            }
            Self::Pq022Dependency(auth) => {
                auth.0.common_requests() == summary.execution_requests
                    && summary.signature == Signature::empty()
            }
            Self::Pq(auth) => {
                auth.0.common_requests() == summary.execution_requests
                    && summary.signature == Signature::empty()
            }
            Self::Pq022(auth) => {
                auth.0.common_requests() == summary.execution_requests
                    && summary.signature == Signature::empty()
            }
        }
    }

    pub fn requests(&self) -> ExecutionRequests<E> {
        match self {
            Self::Heze((requests, _)) => ExecutionRequests::HezeCurrent(requests.clone()),
            Self::Eip8483((requests, _)) => ExecutionRequests::Eip8483Current(requests.clone()),
            Self::Pq(auth) => ExecutionRequests::PqCurrent(auth.0.clone()),
            Self::Pq022(auth) => ExecutionRequests::Pq022(auth.0.clone()),
            Self::Pq8288(auth) => ExecutionRequests::PqCurrent(auth.0.clone()),
            Self::Pq022Dependency(auth) => ExecutionRequests::Pq022(auth.0.clone()),
        }
    }

    pub fn fork_name(&self) -> ForkName {
        match self {
            Self::Heze(_) => ForkName::HezeCurrent,
            Self::Eip8483(_) => ForkName::Eip8483Current,
            Self::Pq(_) | Self::Pq8288(_) => ForkName::PqCurrent,
            Self::Pq022(_) | Self::Pq022Dependency(_) => ForkName::Pq022,
        }
    }

    pub fn restore(
        &self,
        projected: SignedExecutionPayloadEnvelopeGloas<E>,
    ) -> SignedExecutionPayloadEnvelope<E> {
        let mut message = projected.message;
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
            Self::Pq8288(auth) => {
                message.payload.dependency_proof = Some(auth.2.clone());
                SignedExecutionPayloadEnvelope::PqCurrent(
                    SignedExecutionPayloadEnvelopePqCurrent::from_projection(
                        SignedExecutionPayloadEnvelopeGloas {
                            message,
                            signature: Signature::empty(),
                        },
                        (auth.0.clone(), auth.1.clone()),
                    ),
                )
            }
            Self::Pq022Dependency(auth) => {
                message.payload.dependency_proof = Some(auth.2.clone());
                SignedExecutionPayloadEnvelope::Pq022(
                    SignedExecutionPayloadEnvelopePq022::from_projection(
                        SignedExecutionPayloadEnvelopeGloas {
                            message,
                            signature: Signature::empty(),
                        },
                        (auth.0.clone(), auth.1.clone()),
                    ),
                )
            }
            Self::Pq(auth) => SignedExecutionPayloadEnvelope::PqCurrent(
                SignedExecutionPayloadEnvelopePqCurrent::from_projection(
                    SignedExecutionPayloadEnvelopeGloas {
                        message,
                        signature: Signature::empty(),
                    },
                    auth.as_ref().clone(),
                ),
            ),
            Self::Pq022(auth) => SignedExecutionPayloadEnvelope::Pq022(
                SignedExecutionPayloadEnvelopePq022::from_projection(
                    SignedExecutionPayloadEnvelopeGloas {
                        message,
                        signature: Signature::empty(),
                    },
                    auth.as_ref().clone(),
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
        Box<Self>,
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
                let authentication = match &projected.message.payload.dependency_proof {
                    Some(proof) => {
                        CurrentEnvelopeAuth::Pq8288(Box::new((auth.0, auth.1, proof.clone())))
                    }
                    None => CurrentEnvelopeAuth::Pq(Box::new(auth)),
                };
                Ok((projected, authentication))
            }
            Self::Pq022(envelope) => {
                let (projected, auth) = envelope.into_projection();
                let authentication = match &projected.message.payload.dependency_proof {
                    Some(proof) => CurrentEnvelopeAuth::Pq022Dependency(Box::new((
                        auth.0,
                        auth.1,
                        proof.clone(),
                    ))),
                    None => CurrentEnvelopeAuth::Pq022(Box::new(auth)),
                };
                Ok((projected, authentication))
            }
            legacy => Err(Box::new(legacy)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ssz::{Decode, Encode};

    #[test]
    fn boxed_pq_auth_preserves_the_original_union_wire_bytes() {
        type E = MinimalEthSpec;
        let original = (
            ExecutionRequestsPqCurrent::<E>::default(),
            XmssSignature::empty(),
        );
        let auth = CurrentEnvelopeAuth::Pq(Box::new(original.clone()));
        let mut bytes = vec![2];
        bytes.extend_from_slice(&original.as_ssz_bytes());
        assert_eq!(auth.as_ssz_bytes(), bytes);
        assert_eq!(
            CurrentEnvelopeAuth::<E>::from_ssz_bytes(&bytes).unwrap(),
            auth
        );
        let heze = (
            ExecutionRequestsHezeCurrent::<E>::default(),
            Signature::empty(),
        );
        let eip = (
            ExecutionRequestsEip8483Current::<E>::default(),
            Signature::empty(),
        );
        for (tag, payload, auth) in [
            (0, heze.as_ssz_bytes(), CurrentEnvelopeAuth::Heze(heze)),
            (1, eip.as_ssz_bytes(), CurrentEnvelopeAuth::Eip8483(eip)),
        ] {
            let bytes = [vec![tag], payload].concat();
            assert_eq!(auth.as_ssz_bytes(), bytes);
            assert_eq!(
                CurrentEnvelopeAuth::<E>::from_ssz_bytes(&bytes).unwrap(),
                auth
            );
        }
        assert!(CurrentEnvelopeAuth::<E>::from_ssz_bytes(&[]).is_err());
        assert!(CurrentEnvelopeAuth::<E>::from_ssz_bytes(&[3]).is_err());
        bytes[1..5].copy_from_slice(&u32::MAX.to_le_bytes());
        assert!(CurrentEnvelopeAuth::<E>::from_ssz_bytes(&bytes).is_err());
    }
}
