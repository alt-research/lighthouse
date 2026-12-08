//! Current-profile reference proof: every signature verifies at the leaf it carries.

use crate::{
    Error, Proof, ProverBackend, Statement, check_packed_claims, in_process_v022::check_shape_v022,
    statement_witnesses,
};
use std::collections::BTreeMap;
use xmss::v022::{XMSS_SIGNATURE_BYTES_LEN, XmssSignature};

/// The consensus-specs stand-in for a recursive STARK: `prove` and `merge` concatenate their
/// inputs, `verify` checks each signature in turn at its carried leaf.
///
/// Proofs are `1556` bytes per signature and are not interchangeable with any other
/// backend's. Unlike a real proof, a merged proof only verifies against the children's
/// statements concatenated in the order the children were merged.
#[derive(Debug, Clone, Copy, Default)]
pub struct Reference022Backend;

impl ProverBackend for Reference022Backend {
    fn name(&self) -> &'static str {
        "reference"
    }

    /// Concatenates the signatures, after checking each one, so that a bad signature is
    /// reported where a real prover would report it.
    fn uses_sdk022(&self) -> bool {
        true
    }

    fn prove(
        &self,
        _statements: &[Statement],
        _signatures: &[Vec<xmss::XmssSignature>],
    ) -> Result<Proof, Error> {
        Err(Error::InvalidInput(
            "SDK0.22 reference refuses historical witnesses".into(),
        ))
    }

    fn prove_v022(
        &self,
        statements: &[Statement],
        signatures: &[Vec<XmssSignature>],
    ) -> Result<Proof, Error> {
        check_shape_v022(statements, signatures)?;
        let count: usize = signatures.iter().map(Vec::len).sum();
        let mut proof = Vec::with_capacity(count.saturating_mul(XMSS_SIGNATURE_BYTES_LEN));
        for (statement_index, (statement, group)) in statements.iter().zip(signatures).enumerate() {
            for (signature_index, (pubkey, signature)) in
                statement.pubkeys.iter().zip(group).enumerate()
            {
                let valid = xmss::v022::verify(pubkey, &statement.message, signature);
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
        if crate::in_process_v022::check_statements(statements).is_err() {
            return Ok(false);
        }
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
                if !xmss::v022::verify(pubkey, &statement.message, &signature) {
                    return Ok(false);
                }
            }
        }
        Ok(true)
    }
}
