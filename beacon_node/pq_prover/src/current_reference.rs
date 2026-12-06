//! Current-profile reference proof: every signature verifies at the leaf it carries.

use crate::{
    Error, Proof, ProverBackend, Statement, check_packed_claims, check_shape_current,
    statement_witnesses,
};
use std::collections::BTreeMap;
use xmss::{XMSS_SIGNATURE_BYTES_LEN, XmssSignature};

/// The consensus-specs stand-in for a recursive STARK: `prove` and `merge` concatenate their
/// inputs, `verify` checks each signature in turn at its carried leaf.
///
/// Proofs are `2404` bytes per signature and are not interchangeable with any other
/// backend's. Unlike a real proof, a merged proof only verifies against the children's
/// statements concatenated in the order the children were merged.
#[derive(Debug, Clone, Copy, Default)]
pub struct CurrentReferenceBackend;

impl ProverBackend for CurrentReferenceBackend {
    fn name(&self) -> &'static str {
        "reference"
    }

    /// Concatenates the signatures, after checking each one, so that a bad signature is
    /// reported where a real prover would report it.
    fn prove(
        &self,
        statements: &[Statement],
        signatures: &[Vec<XmssSignature>],
    ) -> Result<Proof, Error> {
        check_shape_current(statements, signatures)?;
        let count: usize = signatures.iter().map(Vec::len).sum();
        let mut proof = Vec::with_capacity(count.saturating_mul(XMSS_SIGNATURE_BYTES_LEN));
        for (statement_index, (statement, group)) in statements.iter().zip(signatures).enumerate() {
            for (signature_index, (pubkey, signature)) in
                statement.pubkeys.iter().zip(group).enumerate()
            {
                let valid = xmss::verify(
                    pubkey,
                    signature.leaf_index(),
                    &statement.message,
                    signature,
                );
                if !valid {
                    return Err(Error::InvalidSignature {
                        statement: statement_index,
                        signature: signature_index,
                    });
                }
                proof.extend_from_slice(signature.as_bytes());
            }
        }
        Ok(Proof::from_bytes(proof))
    }

    fn merge(&self, children: &[(Vec<Statement>, Proof)]) -> Result<Proof, Error> {
        let mut merged = Vec::with_capacity(children.iter().map(|(_, proof)| proof.len()).sum());
        for (_, proof) in children {
            merged.extend_from_slice(proof.as_bytes());
        }
        Ok(Proof::from_bytes(merged))
    }

    fn merge_for_statements(
        &self,
        children: &[(Vec<Statement>, Proof)],
        output: &[Statement],
        max_proof_bytes: usize,
    ) -> Result<Proof, Error> {
        check_packed_claims(children, output)?;
        let size = statement_witnesses(output)
            .count()
            .checked_mul(XMSS_SIGNATURE_BYTES_LEN)
            .filter(|size| *size <= max_proof_bytes)
            .ok_or_else(|| {
                Error::InvalidInput("packed reference proof exceeds its byte bound".into())
            })?;
        let mut witnesses = BTreeMap::new();
        for (statements, proof) in children {
            let (chunks, remainder) = proof.as_bytes().as_chunks::<XMSS_SIGNATURE_BYTES_LEN>();
            if !remainder.is_empty() || chunks.len() != statement_witnesses(statements).count() {
                return Err(Error::InvalidInput(
                    "invalid packed reference child length".into(),
                ));
            }
            for (key, bytes) in statement_witnesses(statements).zip(chunks) {
                witnesses.entry(key).or_insert(bytes);
            }
        }
        let mut packed = Vec::with_capacity(size);
        for key in statement_witnesses(output) {
            let witness = witnesses
                .get(&key)
                .ok_or_else(|| Error::InvalidInput("missing reference witness".into()))?;
            packed.extend_from_slice(witness.as_slice());
        }
        Ok(Proof::from_bytes(packed))
    }

    fn verify(&self, statements: &[Statement], proof: &Proof) -> Result<bool, Error> {
        let count: usize = statements
            .iter()
            .map(|statement| statement.pubkeys.len())
            .sum();
        if count.checked_mul(XMSS_SIGNATURE_BYTES_LEN) != Some(proof.len()) {
            return Ok(false);
        }
        let (signatures, _) = proof.as_bytes().as_chunks::<XMSS_SIGNATURE_BYTES_LEN>();
        let mut signatures = signatures.iter();
        for statement in statements {
            for pubkey in &statement.pubkeys {
                let Some(signature) = signatures.next().copied().map(XmssSignature::from) else {
                    return Ok(false);
                };
                if !xmss::verify(
                    pubkey,
                    signature.leaf_index(),
                    &statement.message,
                    &signature,
                ) {
                    return Ok(false);
                }
            }
        }
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ReferenceBackend;
    use xmss::XmssSecretKey;

    #[test]
    fn current_reference_accepts_carried_leaves_and_historical_reference_stays_bound() {
        let key = XmssSecretKey::from_seed(&[0x93; 32]);
        let statement = Statement {
            pubkeys: vec![key.public_key()],
            leaf_index: 0,
            message: [0x94; 32],
        };
        // One message is signed at a fresh nonzero leaf. The hint deliberately differs.
        let signature = key.sign(&statement.message, 17).unwrap();
        let groups = vec![vec![signature]];
        assert!(
            ReferenceBackend
                .prove(std::slice::from_ref(&statement), &groups)
                .is_err()
        );
        let proof = CurrentReferenceBackend
            .prove(std::slice::from_ref(&statement), &groups)
            .unwrap();
        assert!(
            CurrentReferenceBackend
                .verify(std::slice::from_ref(&statement), &proof)
                .unwrap()
        );
        assert!(
            !ReferenceBackend
                .verify(std::slice::from_ref(&statement), &proof)
                .unwrap()
        );
        let mut wrong = statement.clone();
        wrong.message[0] ^= 1;
        assert!(!CurrentReferenceBackend.verify(&[wrong], &proof).unwrap());
        let packed = CurrentReferenceBackend
            .merge_for_statements(
                &[(vec![statement.clone()], proof.clone())],
                std::slice::from_ref(&statement),
                2404,
            )
            .unwrap();
        assert_eq!(packed, proof);
        let mut corrupted = proof.as_bytes().to_vec();
        corrupted[0] ^= 1;
        assert!(
            !CurrentReferenceBackend
                .verify(&[statement], &Proof::from_bytes(corrupted))
                .unwrap()
        );
    }
}
