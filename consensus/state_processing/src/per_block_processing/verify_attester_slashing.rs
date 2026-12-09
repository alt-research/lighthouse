use super::errors::{AttesterSlashingInvalid as Invalid, BlockOperationError};
use super::is_valid_indexed_attestation::is_valid_indexed_attestation_with_backend;
use crate::per_block_processing::VerifySignatures;
use std::collections::BTreeSet;
use types::*;

type Result<T> = std::result::Result<T, BlockOperationError<Invalid>>;

fn error(reason: Invalid) -> BlockOperationError<Invalid> {
    BlockOperationError::invalid(reason)
}

/// Indicates if an `AttesterSlashing` is valid to be included in a block in the current epoch of
/// the given state.
///
/// Returns `Ok(indices)` with `indices` being a non-empty vec of validator indices in ascending
/// order if the `AttesterSlashing` is valid. Otherwise returns `Err(e)` with the reason for
/// invalidity.
pub fn verify_attester_slashing<E: EthSpec>(
    state: &BeaconState<E>,
    attester_slashing: AttesterSlashingRef<'_, E>,
    verify_signatures: VerifySignatures,
    spec: &ChainSpec,
) -> Result<Vec<u64>> {
    verify_attester_slashing_with_backend(state, attester_slashing, verify_signatures, spec, None)
}

/// Node admission must verify opaque proofs with the configured backend.
pub fn verify_attester_slashing_with_backend<E: EthSpec>(
    state: &BeaconState<E>,
    attester_slashing: AttesterSlashingRef<'_, E>,
    verify_signatures: VerifySignatures,
    spec: &ChainSpec,
    backend: Option<&dyn pq_prover::ProverBackend>,
) -> Result<Vec<u64>> {
    let attestation_1 = attester_slashing.attestation_1();
    let attestation_2 = attester_slashing.attestation_2();

    // Spec: is_slashable_attestation_data
    verify!(
        attestation_1.is_double_vote(attestation_2)
            || attestation_1.is_surround_vote(attestation_2),
        Invalid::NotSlashable
    );

    if matches!(attester_slashing, AttesterSlashingRef::Pq022(_)) {
        // Bound both index lists and reject non-slashable pairs before either STARK.
        is_valid_indexed_attestation_with_backend(
            state,
            attestation_1,
            VerifySignatures::False,
            spec,
            backend,
        )
        .map_err(|e| error(Invalid::IndexedAttestation1Invalid(e)))?;
        is_valid_indexed_attestation_with_backend(
            state,
            attestation_2,
            VerifySignatures::False,
            spec,
            backend,
        )
        .map_err(|e| error(Invalid::IndexedAttestation2Invalid(e)))?;
        get_slashable_indices(state, attester_slashing)?;
    }

    is_valid_indexed_attestation_with_backend(
        state,
        attestation_1,
        verify_signatures,
        spec,
        backend,
    )
    .map_err(|e| error(Invalid::IndexedAttestation1Invalid(e)))?;
    is_valid_indexed_attestation_with_backend(
        state,
        attestation_2,
        verify_signatures,
        spec,
        backend,
    )
    .map_err(|e| error(Invalid::IndexedAttestation2Invalid(e)))?;

    get_slashable_indices(state, attester_slashing)
}

/// For a given attester slashing, return the indices able to be slashed in ascending order.
///
/// Returns Ok(indices) if `indices.len() > 0`
pub fn get_slashable_indices<E: EthSpec>(
    state: &BeaconState<E>,
    attester_slashing: AttesterSlashingRef<'_, E>,
) -> Result<Vec<u64>> {
    get_slashable_indices_modular(state, attester_slashing, |_, validator| {
        validator.is_slashable_at(state.current_epoch())
    })
}

/// Same as `gather_attester_slashing_indices` but allows the caller to specify the criteria
/// for determining whether a given validator should be considered slashable.
pub fn get_slashable_indices_modular<F, E: EthSpec>(
    state: &BeaconState<E>,
    attester_slashing: AttesterSlashingRef<'_, E>,
    is_slashable: F,
) -> Result<Vec<u64>>
where
    F: Fn(u64, &Validator) -> bool,
{
    let attestation_1 = attester_slashing.attestation_1();
    let attestation_2 = attester_slashing.attestation_2();

    let attesting_indices_1 = attestation_1
        .attesting_indices_iter()
        .cloned()
        .collect::<BTreeSet<_>>();

    let attesting_indices_2 = attestation_2
        .attesting_indices_iter()
        .cloned()
        .collect::<BTreeSet<_>>();

    let mut slashable_indices = vec![];

    for index in &attesting_indices_1 & &attesting_indices_2 {
        let validator = state
            .validators()
            .get(index as usize)
            .ok_or_else(|| error(Invalid::UnknownValidator(index)))?;

        if is_slashable(index, validator) {
            slashable_indices.push(index);
        }
    }

    verify!(!slashable_indices.is_empty(), Invalid::NoSlashableIndices);

    Ok(slashable_indices)
}

#[cfg(test)]
mod pq022_cheap_checks {
    use super::*;
    use crate::genesis::{PqGenesisValidator, initialize_pq_genesis};
    use pq_prover::{Error, Proof, ProverBackend, Statement};
    use std::sync::atomic::{AtomicUsize, Ordering};
    use typenum::Unsigned;
    type E = MainnetEthSpec;

    #[derive(Default)]
    struct Probe(AtomicUsize);
    impl ProverBackend for Probe {
        fn name(&self) -> &'static str {
            "count-verification-only"
        }
        fn uses_sdk022(&self) -> bool {
            true
        }
        fn prove(
            &self,
            _: &[Statement],
            _: &[Vec<XmssSignature>],
        ) -> std::result::Result<Proof, Error> {
            Err(Error::InvalidInput(
                "no signing in input validation tests".into(),
            ))
        }
        fn merge(&self, _: &[(Vec<Statement>, Proof)]) -> std::result::Result<Proof, Error> {
            Err(Error::InvalidInput(
                "no merging in input validation tests".into(),
            ))
        }
        fn verify(&self, _: &[Statement], _: &Proof) -> std::result::Result<bool, Error> {
            self.0.fetch_add(1, Ordering::SeqCst);
            Ok(false)
        }
    }

    fn state() -> (BeaconState<E>, ChainSpec) {
        let mut spec = ForkName::Pq022.make_genesis_spec(E::default_spec());
        spec.x_committee_counts = vec![1];
        let validators = (1..=64)
            .map(|i| PqGenesisValidator {
                pubkey: [i; 32].into(),
                vrf_root: Hash256::repeat_byte(i + 8),
                withdrawal_credentials: Hash256::repeat_byte(2),
                balance: 32_000_000_000,
            })
            .collect();
        let state = initialize_pq_genesis(
            Hash256::repeat_byte(42),
            1_800_000_000,
            validators,
            None,
            &spec,
        )
        .unwrap();
        (state, spec)
    }

    fn slashing(first: Vec<u64>, second: Vec<u64>) -> AttesterSlashing<E> {
        let indexed = |indices: Vec<u64>, root| IndexedAttestationPq022 {
            attesting_indices: indices.try_into().unwrap(),
            data: AttestationData {
                beacon_block_root: Hash256::repeat_byte(root),
                // Latest consensus accepts carried leaves even at this target.
                target: Checkpoint {
                    epoch: Epoch::new(u64::MAX),
                    root: Hash256::ZERO,
                },
                ..AttestationData::default()
            },
            proof: Default::default(),
        };
        AttesterSlashing::Pq022(AttesterSlashingPq022 {
            attestation_1: indexed(first, 1),
            attestation_2: indexed(second, 2),
        })
    }

    #[test]
    fn pq022_bounds_both_lists_and_slashability_before_any_stark() {
        let (state, spec) = state();
        let max =
            <E as EthSpec>::MaxValidatorsPerCommittee::to_usize() * E::max_committees_per_slot_pq();
        for (a, b) in [
            (vec![0], vec![0, 99]),
            (vec![0, 99], vec![0]),
            (vec![0], vec![]),
            (vec![], vec![0]),
            (vec![0], vec![0, 0]),
            (vec![0, 1], vec![1, 0]),
            (vec![0], (0..=max as u64).collect()),
            (vec![0], vec![1]),
        ] {
            let backend = Probe::default();
            if a.len() > max || b.len() > max {
                // Latest PQ moves this rejection into the type boundary. Keep
                // this original case and its no-proof-call assertion.
                assert!(
                    ssz_types::ProgressiveVariableList::<
                        u64,
                        <E as EthSpec>::MaxValidatorsPerSlotPq,
                    >::new(a).is_err()
                    || ssz_types::ProgressiveVariableList::<
                        u64,
                        <E as EthSpec>::MaxValidatorsPerSlotPq,
                    >::new(b).is_err()
                );
            } else {
                let slashing = slashing(a, b);
                assert!(
                    verify_attester_slashing_with_backend(
                        &state,
                        slashing.to_ref(),
                        VerifySignatures::True,
                        &spec,
                        Some(&backend)
                    )
                    .is_err()
                );
            }
            assert_eq!(backend.0.load(Ordering::SeqCst), 0);
        }
        let mut identical = slashing(vec![0], vec![0]);
        let AttesterSlashing::Pq022(inner) = &mut identical else {
            unreachable!()
        };
        inner.attestation_2.data = inner.attestation_1.data.clone();
        let backend = Probe::default();
        assert!(
            verify_attester_slashing_with_backend(
                &state,
                identical.to_ref(),
                VerifySignatures::True,
                &spec,
                Some(&backend)
            )
            .is_err()
        );
        assert_eq!(backend.0.load(Ordering::SeqCst), 0);
        let valid_shape = slashing(vec![0], vec![0]);
        assert!(
            verify_attester_slashing_with_backend(
                &state,
                valid_shape.to_ref(),
                VerifySignatures::True,
                &spec,
                Some(&backend)
            )
            .is_err()
        );
        assert_eq!(
            backend.0.load(Ordering::SeqCst),
            1,
            "valid shape reaches the real proof gate at u64::MAX target epoch"
        );
    }
    #[test]
    fn pq022_empty_block_requires_empty_proof_on_all_transition_paths() {
        let (state, spec) = state();
        for verification in [VerifySignatures::True, VerifySignatures::False] {
            for valid in [true, false] {
                let mut state = state.clone();
                let mut body = BeaconBlockPq022::<E>::empty(&spec).body;
                if !valid {
                    body.proof = vec![1].try_into().unwrap();
                }
                let mut context = crate::ConsensusContext::new(state.slot());
                let result = crate::per_block_processing::process_operations(
                    &mut state,
                    BeaconBlockBodyRef::Pq022(&body),
                    verification,
                    None,
                    &mut context,
                    &spec,
                );
                if valid {
                    result.unwrap();
                } else {
                    assert_eq!(result, Err(crate::per_block_processing::errors::BlockProcessingError::InvalidAttestationProof));
                }
            }
        }
    }
    #[test]
    fn pq022_minimal_wire_bound_is_enforced_before_proof_verification() {
        use ssz::Decode;
        const FIXED: u32 = 4 + 128 + 4;
        for (length, accepted) in [(8192u32, true), (8193u32, false)] {
            let mut bytes = FIXED.to_le_bytes().to_vec();
            bytes.extend_from_slice(&[0; 128]);
            bytes.extend_from_slice(&(FIXED + length * 8).to_le_bytes());
            for index in 0..u64::from(length) {
                bytes.extend_from_slice(&index.to_le_bytes());
            }
            assert_eq!(
                IndexedAttestationPq022::<MinimalEthSpec>::from_ssz_bytes(&bytes).is_ok(),
                accepted
            );
        }
    }
}
