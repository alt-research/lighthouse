use super::errors::{BlockOperationError, IndexedAttestationInvalid as Invalid};
use super::signature_sets::{get_bls_pubkey_from_state, indexed_attestation_signature_set};
use crate::VerifySignatures;
use itertools::Itertools;
use typenum::Unsigned;
use types::*;

type Result<T> = std::result::Result<T, BlockOperationError<Invalid>>;

fn error(reason: Invalid) -> BlockOperationError<Invalid> {
    BlockOperationError::invalid(reason)
}

/// Verify an `IndexedAttestation`.
pub fn is_valid_indexed_attestation<E: EthSpec>(
    state: &BeaconState<E>,
    indexed_attestation: IndexedAttestationRef<E>,
    verify_signatures: VerifySignatures,
    spec: &ChainSpec,
) -> Result<()> {
    is_valid_indexed_attestation_with_backend(
        state,
        indexed_attestation,
        verify_signatures,
        spec,
        None,
    )
}

/// Verify with the node's explicitly selected proof encoding. The spec-only entry point
/// above retains the reference backend for immutable consensus-spec vectors.
pub fn is_valid_indexed_attestation_with_backend<E: EthSpec>(
    state: &BeaconState<E>,
    indexed_attestation: IndexedAttestationRef<E>,
    verify_signatures: VerifySignatures,
    spec: &ChainSpec,
    backend: Option<&dyn pq_prover::ProverBackend>,
) -> Result<()> {
    let indices = indexed_attestation.attesting_indices_to_vec();

    // Verify that indices aren't empty
    verify!(!indices.is_empty(), Invalid::IndicesEmpty);

    // [New in Gloas:EIP7688] Gloas attesting indices have no type-level bound, so check the
    // spec's maximum here. Pre-Gloas attestation types already enforce an equal or tighter bound
    // in SSZ.
    let max_indices = if matches!(
        indexed_attestation,
        IndexedAttestationRef::Pq(_)
            | IndexedAttestationRef::PqCurrent(_)
            | IndexedAttestationRef::Pq022(_)
    ) {
        E::MaxValidatorsPerCommittee::to_usize().saturating_mul(E::max_committees_per_slot_pq())
    } else {
        E::MaxValidatorsPerSlot::to_usize()
    };
    verify!(
        indices.len() <= max_indices,
        Invalid::IndicesExceedMaxLength {
            length: indices.len(),
            max: max_indices,
        }
    );

    if matches!(indexed_attestation, IndexedAttestationRef::Pq022(_)) {
        if let Some(index) = indices.iter().find(|index| {
            !usize::try_from(**index).is_ok_and(|index| index < state.validators().len())
        }) {
            return Err(error(Invalid::UnknownValidator(*index)));
        }
    }

    // Check that indices are sorted and unique
    let check_sorted = |list: &[u64]| -> Result<()> {
        list.iter()
            .tuple_windows()
            .enumerate()
            .try_for_each(|(i, (x, y))| {
                if x < y {
                    Ok(())
                } else {
                    Err(error(Invalid::BadValidatorIndicesOrdering(i)))
                }
            })?;
        Ok(())
    };
    check_sorted(&indices)?;

    if let IndexedAttestationRef::Pq(indexed) = indexed_attestation {
        if verify_signatures.is_true() {
            let statement = crate::pq::attestation_statement(state, &indexed.data, &indices, spec)?;
            verify!(
                crate::pq::verify_attestation_proof::<E>(&[statement], &indexed.proof),
                Invalid::BadSignature
            );
        }
    } else if let IndexedAttestationRef::PqCurrent(indexed) = indexed_attestation {
        if verify_signatures.is_true() {
            let statement = crate::pq::attestation_statement(state, &indexed.data, &indices, spec)?;
            verify!(
                match backend {
                    Some(backend) => backend
                        .verify(
                            &[statement],
                            &pq_prover::Proof::from_bytes(indexed.proof.to_vec())
                        )
                        .unwrap_or(false),
                    None => crate::pq::verify_current_attestation_proof::<E>(
                        &[statement],
                        &indexed.proof
                    ),
                },
                Invalid::BadSignature
            );
        }
    } else if let IndexedAttestationRef::Pq022(indexed) = indexed_attestation {
        if verify_signatures.is_true() {
            let statement = crate::pq::attestation_statement(state, &indexed.data, &indices, spec)?;
            let proof = pq_prover::Proof::from_bytes(indexed.proof.to_vec());
            verify!(
                match backend {
                    Some(backend) if backend.uses_sdk022() =>
                        backend.verify(&[statement], &proof).unwrap_or(false),
                    Some(_) => false,
                    None =>
                        pq_prover::verify_statements_v022(&[statement], &proof).unwrap_or(false),
                },
                Invalid::BadSignature
            );
        }
    } else if verify_signatures.is_true() {
        verify!(
            indexed_attestation_signature_set(
                state,
                |i| get_bls_pubkey_from_state(state, i),
                indexed_attestation.signature().map_err(|_| {
                    super::signature_sets::Error::PqUnsupported("IndexedAttestation")
                })?,
                indexed_attestation,
                spec
            )?
            .verify(),
            Invalid::BadSignature
        );
    }

    Ok(())
}
