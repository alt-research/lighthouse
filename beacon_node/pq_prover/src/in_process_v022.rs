//! SDK0.22 / protocol5 backend. Never accepts historical 2404-byte witnesses.
//! Statements use leaf_index=0 only as the old in-memory shape's placeholder;
//! actual signature leaves are authenticated by SDK0.22, without a slot policy.
use crate::{Error, Proof, ProverBackend, Statement, check_packed_claims};
use lean_vm::lean_xmss::{LeanXmssPublicKey, LeanXmssSignature};
use lean_vm::{AggregateClaims, AggregateProof, OutputClaims};
use lean_vm_v022 as lean_vm;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::{
    OnceLock,
    atomic::{AtomicBool, Ordering},
};
use xmss::v022::XmssSignature;

pub const MAX_CHILDREN_PER_AGGREGATE: usize = lean_vm::MAX_RECURSIONS;
static SETUP: OnceLock<(usize, Result<(), String>)> = OnceLock::new();
// A panic may poison leanVM's process-wide internals. Never submit another request afterwards.
static FAILED: AtomicBool = AtomicBool::new(false);

pub struct Sdk022Backend {
    log_inv_rate: usize,
}

impl Sdk022Backend {
    pub fn new(threads: usize, log_inv_rate: u8) -> Result<Self, Error> {
        let log_inv_rate = usize::from(log_inv_rate);
        if !(lean_vm::MIN_LOG_INV_RATE..=lean_vm::MAX_LOG_INV_RATE).contains(&log_inv_rate) {
            return Err(Error::InvalidInput(
                "leanVM inverse rate is out of range".into(),
            ));
        }
        let (configured, result) = SETUP.get_or_init(|| {
            let result = catch_unwind(|| lean_vm::setup(threads))
                .map_err(|_| "thread pool or CPU tier initialization failed".to_owned());
            (threads, result)
        });
        if *configured != threads {
            return Err(Error::Initialization(format!(
                "process already configured with {configured} prover threads, requested {threads}"
            )));
        }
        result
            .as_ref()
            .map_err(|error| Error::Initialization(error.clone()))?;
        Ok(Self { log_inv_rate })
    }

    fn for_verification() -> Result<Self, Error> {
        // A verifier shares the already configured pool. It cannot silently
        // reconfigure the producer's thread count on a historical replay.
        let (_, result) = SETUP.get_or_init(|| {
            (
                0,
                catch_unwind(|| lean_vm::setup(0)).map_err(|_| "SDK0.22 setup failed".to_owned()),
            )
        });
        result
            .as_ref()
            .map_err(|error| Error::Initialization(error.clone()))?;
        Ok(Self { log_inv_rate: 2 })
    }

    pub fn protocol_version(&self) -> u32 {
        lean_vm::PROTOCOL_VERSION
    }

    fn aggregate(
        &self,
        children: &[(AggregateClaims, Vec<u8>)],
        signatures: Vec<(
            LeanXmssPublicKey,
            lean_vm::lean_xmss::Message,
            LeanXmssSignature,
        )>,
        expected: &AggregateClaims,
    ) -> Result<Vec<u8>, Error> {
        guarded(|| {
            let children = children
                .iter()
                .map(|(claims, bytes)| {
                    AggregateProof::from_bytes(bytes)
                        .map(|proof| (claims.clone(), proof))
                        .ok_or(Error::InvalidChild)
                })
                .collect::<Result<Vec<_>, _>>()?;
            let mut measurement = pq_measurement::global().and_then(|_| {
                let messages = expected
                    .lean_xmss
                    .iter()
                    .map(|(_, message)| *message)
                    .collect::<std::collections::BTreeSet<_>>()
                    .into_iter()
                    .collect::<Vec<_>>();
                pq_measurement::proof::Call::start(children.len(), signatures.len(), &messages)
            });
            if let Some(measurement) = &mut measurement {
                measurement.starting();
            }
            let result = lean_vm::aggregate(
                &children,
                signatures,
                vec![],
                None,
                OutputClaims::All,
                self.log_inv_rate,
            );
            if let Some(measurement) = &mut measurement {
                measurement.backend_finished();
            }
            let (claims, proof) = result.map_err(|error| match error {
                lean_vm::AggregateError::ProvingFailed => Error::ProvingFailed(error.to_string()),
                lean_vm::AggregateError::InvalidChild => Error::InvalidChild,
                lean_vm::AggregateError::InvalidInput(_)
                | lean_vm::AggregateError::InvalidSignature => {
                    Error::InvalidInput(error.to_string())
                }
            })?;
            if claims != *expected {
                return Err(Error::ClaimsMismatch {
                    expected: expected.num_signature_claims(),
                    found: claims.num_signature_claims(),
                });
            }
            let bytes = proof.to_bytes();
            if let Some(measurement) = measurement {
                measurement.returned(bytes.len());
            }
            Ok(bytes)
        })
    }
}

fn guarded<T>(operation: impl FnOnce() -> Result<T, Error>) -> Result<T, Error> {
    if FAILED.load(Ordering::Acquire) {
        return Err(Error::BackendPanicked);
    }
    catch_unwind(AssertUnwindSafe(operation)).unwrap_or_else(|_| {
        FAILED.store(true, Ordering::Release);
        Err(Error::BackendPanicked)
    })
}

impl ProverBackend for Sdk022Backend {
    fn name(&self) -> &'static str {
        "leanvm022-in-process"
    }

    fn uses_sdk022(&self) -> bool {
        true
    }

    fn prove(
        &self,
        _statements: &[Statement],
        _signatures: &[Vec<xmss::XmssSignature>],
    ) -> Result<Proof, Error> {
        Err(Error::InvalidInput(
            "SDK0.22 refuses historical witnesses".into(),
        ))
    }

    fn prove_v022(
        &self,
        statements: &[Statement],
        signatures: &[Vec<XmssSignature>],
    ) -> Result<Proof, Error> {
        check_shape_v022(statements, signatures)?;
        let expected = statements_to_claims(statements);
        if expected.lean_xmss.is_empty() {
            return Ok(Proof::default());
        }
        let signatures = statements
            .iter()
            .zip(signatures)
            .flat_map(|(statement, group)| {
                statement.pubkeys.iter().zip(group).map(|(key, signature)| {
                    (
                        LeanXmssPublicKey::from_bytes(key.as_bytes()),
                        statement.message,
                        LeanXmssSignature::from_bytes(signature.as_bytes()),
                    )
                })
            })
            .collect();
        self.aggregate(&[], signatures, &expected)
            .map(Proof::from_bytes)
    }

    fn merge(&self, children: &[(Vec<Statement>, Proof)]) -> Result<Proof, Error> {
        let mut level = Vec::with_capacity(children.len());
        for (statements, proof) in children {
            check_statements(statements)?;
            if !self.verify(statements, proof)? {
                return Err(Error::InvalidChild);
            }
            let claims = statements_to_claims(statements);
            match (claims.lean_xmss.is_empty(), proof.is_empty()) {
                (true, true) => {}
                (false, false) => level.push((claims, proof.as_bytes().to_vec())),
                _ => {
                    return Err(Error::InvalidInput(
                        "child claims and proof emptiness differ".into(),
                    ));
                }
            }
        }
        while level.len() > 1 {
            let mut next = Vec::with_capacity(level.len().div_ceil(MAX_CHILDREN_PER_AGGREGATE));
            for chunk in level.chunks(MAX_CHILDREN_PER_AGGREGATE) {
                if let [only] = chunk {
                    next.push(only.clone());
                    continue;
                }
                let expected = union(chunk);
                let proof = self.aggregate(chunk, vec![], &expected)?;
                next.push((expected, proof));
                if level.len() > MAX_CHILDREN_PER_AGGREGATE {
                    pq_measurement::proof::intermediate_ready();
                }
            }
            level = next;
        }
        Ok(level
            .pop()
            .map(|(_, bytes)| Proof::from_bytes(bytes))
            .unwrap_or_default())
    }

    fn merge_for_statements(
        &self,
        children: &[(Vec<Statement>, Proof)],
        output: &[Statement],
        max_proof_bytes: usize,
    ) -> Result<Proof, Error> {
        check_packed_claims(children, output)?;
        let proof = self.merge(children)?;
        if proof.len() > max_proof_bytes {
            return Err(Error::InvalidInput(
                "packed proof exceeds its byte bound".into(),
            ));
        }
        Ok(proof)
    }

    fn verify(&self, statements: &[Statement], proof: &Proof) -> Result<bool, Error> {
        if check_statements(statements).is_err() {
            return Ok(false);
        }
        let claims = statements_to_claims(statements);
        if claims.lean_xmss.is_empty() || proof.is_empty() {
            return Ok(claims.lean_xmss.is_empty() && proof.is_empty());
        }
        guarded(|| {
            Ok(AggregateProof::from_bytes(proof.as_bytes())
                .is_some_and(|proof| proof.verify(&claims)))
        })
    }
}

fn union(children: &[(AggregateClaims, Vec<u8>)]) -> AggregateClaims {
    let mut lean_xmss: Vec<_> = children
        .iter()
        .flat_map(|(claims, _)| claims.lean_xmss.iter().copied())
        .collect();
    lean_xmss.sort_unstable();
    lean_xmss.dedup();
    AggregateClaims {
        lean_xmss,
        lean_sphincs: vec![],
        da_commitment: None,
    }
}

const _: () = assert!(lean_vm::PROTOCOL_VERSION == 5);
const _: () = assert!(lean_vm::lean_xmss::SIG_SIZE == 1556);

/// Real SDK verification for standalone state transitions and cold replay.
/// It never uses the signature-concatenating reference backend.
pub fn verify_statements_v022(statements: &[Statement], proof: &Proof) -> Result<bool, Error> {
    // Empty blocks require no SDK setup and cannot carry a nonempty proof.
    if statements.is_empty() {
        return Ok(proof.is_empty());
    }
    Sdk022Backend::for_verification()?.verify(statements, proof)
}

pub(crate) fn check_statements(statements: &[Statement]) -> Result<(), Error> {
    if statements
        .iter()
        .any(|s| s.leaf_index != 0 || s.pubkeys.is_empty())
    {
        return Err(Error::InvalidInput(
            "SDK0.22 statements require nonempty keys and the unscheduled placeholder".into(),
        ));
    }
    Ok(())
}

pub(crate) fn check_shape_v022(
    statements: &[Statement],
    signatures: &[Vec<XmssSignature>],
) -> Result<(), Error> {
    check_statements(statements)?;
    if statements.len() != signatures.len() {
        return Err(Error::InvalidInput(
            "SDK0.22 statement/signature group count differs".into(),
        ));
    }
    for (i, (statement, group)) in statements.iter().zip(signatures).enumerate() {
        if statement.pubkeys.len() != group.len() {
            return Err(Error::InvalidInput(
                "SDK0.22 public key/signature count differs".into(),
            ));
        }
        for (j, (key, signature)) in statement.pubkeys.iter().zip(group).enumerate() {
            if !xmss::v022::verify(key, &statement.message, signature) {
                return Err(Error::InvalidSignature {
                    statement: i,
                    signature: j,
                });
            }
        }
    }
    Ok(())
}

fn statements_to_claims(statements: &[Statement]) -> AggregateClaims {
    let mut pairs: Vec<_> = statements
        .iter()
        .flat_map(|statement| {
            statement
                .pubkeys
                .iter()
                .map(|key| (key.to_bytes(), statement.message))
        })
        .collect();
    pairs.sort_unstable();
    pairs.dedup();
    AggregateClaims {
        lean_xmss: pairs
            .into_iter()
            .map(|(key, message)| (LeanXmssPublicKey::from_bytes(&key), message))
            .collect(),
        lean_sphincs: vec![],
        da_commitment: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use xmss::v022::XmssSecretKey;

    #[test]
    fn real_sdk022_proves_carried_leaves_merges_and_rejects_wrong_families() {
        let backend = Sdk022Backend::new(0, 2).unwrap();
        assert_eq!(backend.protocol_version(), 5);
        let key = XmssSecretKey::from_pruned_seed(&[0xe3; 32], 1234..=1235).unwrap();
        let mut children = Vec::new();
        for (leaf, message) in [(1234, [0x91; 32]), (1235, [0x92; 32])] {
            let statement = Statement {
                pubkeys: vec![key.public_key()],
                leaf_index: 0,
                message,
            };
            // These public unit-test keys are disposable. Production must use
            // the durable counter adapter, never this low-level signer.
            let signature = key.sign(&message, leaf).unwrap();
            assert_eq!(signature.leaf_index(), leaf);
            let proof = backend
                .prove_v022(std::slice::from_ref(&statement), &[vec![signature.clone()]])
                .unwrap();
            assert!(
                backend
                    .verify(std::slice::from_ref(&statement), &proof)
                    .unwrap()
            );
            assert!(verify_statements_v022(std::slice::from_ref(&statement), &proof).unwrap());
            let reference = crate::Reference022Backend;
            let reference_proof = reference
                .prove_v022(std::slice::from_ref(&statement), &[vec![signature.clone()]])
                .unwrap();
            assert!(
                reference
                    .verify(std::slice::from_ref(&statement), &reference_proof)
                    .unwrap()
            );
            assert!(
                !backend
                    .verify(std::slice::from_ref(&statement), &reference_proof)
                    .unwrap()
            );
            assert!(
                !reference
                    .verify(std::slice::from_ref(&statement), &proof)
                    .unwrap()
            );
            assert!(
                !crate::CurrentReferenceBackend
                    .verify(std::slice::from_ref(&statement), &reference_proof)
                    .unwrap()
            );
            assert!(
                !crate::InProcessBackend::new_current(0, 2)
                    .unwrap()
                    .verify(std::slice::from_ref(&statement), &proof)
                    .unwrap()
            );
            let mut wrong_message = statement.clone();
            wrong_message.message[0] ^= 1;
            assert!(
                !backend
                    .verify(std::slice::from_ref(&wrong_message), &proof)
                    .unwrap()
            );
            assert!(
                backend
                    .prove_v022(&[wrong_message], &[vec![signature.clone()]])
                    .is_err()
            );
            let mut wrong_key = statement.clone();
            wrong_key.pubkeys[0] = [0xff; 32].into();
            assert!(!backend.verify(&[wrong_key], &proof).unwrap());
            let mut scheduled = statement.clone();
            scheduled.leaf_index = u64::from(leaf);
            assert!(
                backend
                    .prove_v022(&[scheduled.clone()], &[vec![signature]])
                    .is_err()
            );
            assert!(!backend.verify(&[scheduled], &proof).unwrap());
            assert!(
                backend
                    .prove(
                        std::slice::from_ref(&statement),
                        &[vec![xmss::XmssSignature::empty()]]
                    )
                    .is_err()
            );
            assert!(
                backend
                    .prove_v022(std::slice::from_ref(&statement), &[])
                    .is_err()
            );
            assert!(
                backend
                    .prove_v022(std::slice::from_ref(&statement), &[vec![]])
                    .is_err()
            );
            children.push((vec![statement], proof));
        }
        let statements: Vec<_> = children.iter().flat_map(|(s, _)| s.clone()).collect();
        let merged = backend
            .merge_for_statements(&children, &statements, 1_000_000)
            .unwrap();
        assert!(backend.verify(&statements, &merged).unwrap());
        assert!(!backend.verify(&statements[..1], &merged).unwrap());
        assert!(
            backend
                .merge_for_statements(&children, &statements[..1], 1_000_000)
                .is_err()
        );
        assert!(
            backend
                .merge_for_statements(&children, &statements, 1)
                .is_err()
        );
        let bad_child = vec![(statements.clone(), Proof::from_bytes(vec![0xff; 1556]))];
        assert!(backend.merge(&bad_child).is_err());
        assert!(!backend.verify(&statements, &Proof::default()).unwrap());
        assert!(backend.verify(&[], &Proof::default()).unwrap());
        assert!(!backend.verify(&[], &merged).unwrap());
        assert!(!verify_statements_v022(&[], &merged).unwrap());
        assert!(verify_statements_v022(&[], &Proof::default()).unwrap());
        assert!(backend.prove_v022(&[], &[]).unwrap().is_empty());
        assert!(backend.merge(&[]).unwrap().is_empty());
        // Verifying a retained block cannot change an established thread pool.
        assert!(Sdk022Backend::new(1, 2).is_err());
    }
}
