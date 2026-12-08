//! Explicit mode5/keyed genesis binding for EIP8288 at7188434f. This parser
//! neither reinterprets private stripped proofs nor imports peer-provided claims.
use crate::keccak::keccak256;
use crate::pq8288::{bytes, children, integer, list, number, take, uint};
use std::collections::BTreeSet;
use types::{ConsensusProfile, EthSpec, ExecutionPayloadRef, Hash256};

type TransactionDependencies = (Vec<(Hash256, Hash256)>, Option<Hash256>);

/// Return canonical EIP-order (message,key) records and the signing hash. The
/// header uses the pinned guest's key/message order, not this transaction order.
fn transaction_dependencies(
    raw: &[u8],
    profile: ConsensusProfile,
) -> Result<TransactionDependencies, String> {
    if raw.first() != Some(&6) {
        return Ok((Vec::new(), None));
    }
    let mut rest = raw.get(1..).ok_or("missing Frame envelope")?;
    let envelope = children(take(&mut rest)?, 7)?;
    let [chain, keys, sequence, sender, frames, fees, blobs] = envelope.as_slice() else {
        return Err("mode5 genesis requires seven-field keyed PROOF".into());
    };
    if !rest.is_empty() || sender.list || sender.payload.len() != 20 {
        return Err("Frame trailing bytes/sender width".into());
    }
    integer(*chain, 32)?;
    let keys = children(*keys, 16)?;
    let mut previous: Option<&[u8]> = None;
    for key in &keys {
        integer(*key, 32)?;
        if previous.is_some_and(|p| (p.len(), p) >= (key.payload.len(), key.payload)) {
            return Err("nonce keys must be strictly increasing".into());
        }
        previous = Some(key.payload);
    }
    if number(*sequence)? == u64::MAX && keys.is_empty() {
        return Err("legacy sequence exhausted".into());
    }
    let fees = children(*fees, 2)?;
    if fees.len() != 2 {
        return Err("fee arity".into());
    }
    for fee in fees {
        integer(fee, 32)?;
    }
    for blob in children(*blobs, 4096)? {
        if blob.list || blob.payload.len() != 32 {
            return Err("blob hash width".into());
        }
    }
    let frames = children(*frames, 64)?;
    if frames.is_empty() {
        return Err("empty Frame transaction".into());
    }
    let mut projected = Vec::with_capacity(frames.len());
    let mut dependencies = Vec::new();
    let mut previous_flags = 0u64;
    let mut proofs_finished = false;
    let mut assertion_seen = false;
    for frame in frames {
        let fields = children(frame, 6)?;
        let [mode, flags, target, limits, value, data] = fields.as_slice() else {
            return Err("frame arity".into());
        };
        let mode = number(*mode)?;
        let flags = number(*flags)?;
        if mode > 5
            || flags > 255
            || target.list
            || !matches!(target.payload.len(), 0 | 20)
            || data.list
        {
            return Err(
                "mode5 profile forbids unknown modes, target widths and stripped data".into(),
            );
        }
        integer(*value, 32)?;
        if mode != 2 && !value.payload.is_empty() {
            return Err("non-SENDER value".into());
        }
        let limits = children(*limits, 2)?;
        let [execution, state] = limits.as_slice() else {
            return Err("gas arity".into());
        };
        let execution = number(*execution)?;
        let state = number(*state)?;
        if assertion_seen && mode != 4 {
            return Err("ASSERT suffix interrupted".into());
        }
        assertion_seen |= mode == 4;
        if mode == 3 {
            // Latest EIP-8141 d44d2fd4 reserves all PROOF flags. Our explicit
            // native material genesis composes that revision; earlier private
            // dependency profiles retain their authenticated COMMIT behavior.
            let allowed_flags = if profile.requires_native_il_materials() {
                0
            } else {
                8
            };
            if proofs_finished || flags & !allowed_flags != 0 || state != 0 {
                return Err("PROOF order/flags/state".into());
            }
            let claim = data.payload.get(..64).ok_or("short PROOF claim")?;
            let witness = data.payload.get(64..).ok_or("short PROOF witness")?;
            if claim
                .get(..32)
                .ok_or("short proof key")?
                .iter()
                .all(|b| *b == 0)
                || flags & 8 != 0
                    && claim
                        .get(32..)
                        .ok_or("short proof message")?
                        .iter()
                        .all(|b| *b == 0)
            {
                return Err("zero PROOF key/COMMIT message".into());
            }
            let mut elided = vec![
                bytes(claim),
                uint(u64::try_from(witness.len()).map_err(|_| "proof length overflow")?),
            ];
            if flags & 8 != 0 {
                elided.push(bytes(keccak256(witness).as_slice()));
            }
            projected.push(list(
                fields
                    .iter()
                    .take(5)
                    .map(|f| f.raw.to_vec())
                    .chain(std::iter::once(list(elided))),
            ));
        } else {
            proofs_finished = true;
            if flags & !7 != 0 {
                return Err("reserved non-PROOF flags".into());
            }
            if mode == 5 {
                let count = data.payload.len() / 96;
                if data.payload.len() % 96 != 0
                    || !(1..=256).contains(&count)
                    || !target.payload.is_empty()
                    || flags != 0
                    || state != 0
                    || execution != 3000 * count as u64
                    || previous_flags & 4 != 0
                {
                    return Err("invalid dependency frame fields/atomic membership".into());
                }
                for triple in data.payload.as_chunks::<96>().0 {
                    if !triple
                        .get(..31)
                        .ok_or("scheme padding")?
                        .iter()
                        .all(|b| *b == 0)
                        || triple.get(31) != Some(&0x10)
                    {
                        return Err("reserved dependency scheme or nonzero padding".into());
                    }
                    let message =
                        Hash256::from_slice(triple.get(32..64).ok_or("dependency message")?);
                    let key = Hash256::from_slice(triple.get(64..96).ok_or("dependency key")?);
                    dependencies.push((message, key));
                }
            }
            projected.push(frame.raw.to_vec());
        }
        previous_flags = flags;
    }
    let preimage = list(
        envelope
            .iter()
            .take(4)
            .map(|f| f.raw.to_vec())
            .chain(std::iter::once(list(projected)))
            .chain(envelope.iter().skip(5).map(|f| f.raw.to_vec())),
    );
    let mut typed = vec![6];
    typed.extend(preimage);
    let signature_hash = keccak256(&typed);
    for (message, _) in &mut dependencies {
        if *message == Hash256::ZERO {
            *message = signature_hash;
        }
    }
    dependencies.sort_unstable();
    dependencies.dedup();
    Ok((dependencies, Some(signature_hash)))
}

pub(crate) fn dependency_commitments<E: EthSpec>(
    payload: ExecutionPayloadRef<'_, E>,
    profile: ConsensusProfile,
) -> Result<Option<(Hash256, Hash256)>, String> {
    if !profile.is_dependency8288() {
        return Err("mode5 dependency profile required".into());
    }
    let proof = payload
        .dependency_proof()
        .ok()
        .and_then(Option::as_ref)
        .ok_or("mode5 payload dependency proof unavailable")?;
    if proof.len() > 1_048_576 {
        return Err("dependency proof exceeds1MiB".into());
    }
    let mut native_order = BTreeSet::new();
    for tx in payload.transactions().iter() {
        for (message, key) in transaction_dependencies(tx, profile)?.0 {
            native_order.insert((key, message));
            if native_order.len() > 87381 {
                return Err("dependency bound".into());
            }
        }
    }
    if native_order.is_empty() != proof.is_empty() {
        return Err("empty dependency/proof mismatch".into());
    }
    let mut serialized = Vec::with_capacity(native_order.len().saturating_mul(64));
    for (key, message) in native_order {
        serialized.extend(key.as_slice());
        serialized.extend(message.as_slice());
    }
    Ok(Some((keccak256(&proof[..]), keccak256(&serialized))))
}

#[cfg(test)]
mod tests {
    use super::*;
    use types::{ConsensusProfile, ExecutionPayloadGloas, MainnetEthSpec};

    fn decode(value: &serde_json::Value) -> Vec<u8> {
        hex::decode(value.as_str().unwrap().trim_start_matches("0x")).unwrap()
    }

    #[test]
    fn independent_keyed_hash_and_dependency_vectors() {
        let input: serde_json::Value = serde_json::from_str(include_str!(
            "../tests/testdata/dependency8288/vectors.json"
        ))
        .unwrap();
        let vectors = input["vectors"].as_array().unwrap();
        assert_eq!(vectors.len(), 8);
        for vector in vectors {
            let raw = decode(&vector["raw"]);
            let original = raw.clone();
            let (deps, hash) =
                transaction_dependencies(&raw, ConsensusProfile::Dependency8288Genesis).unwrap();
            assert_eq!(hash.unwrap().as_slice(), decode(&vector["signature_hash"]));
            let expected = vector["dependencies"].as_array().unwrap();
            assert_eq!(deps.len(), expected.len());
            let mut native = BTreeSet::new();
            for ((message, key), expected) in deps.iter().zip(expected) {
                assert_eq!(message.as_slice(), decode(&expected["message"]));
                assert_eq!(key.as_slice(), decode(&expected["key"]));
                native.insert((*key, *message));
            }
            let mut bytes = vec![];
            for (key, message) in native {
                bytes.extend(key.as_slice());
                bytes.extend(message.as_slice());
            }
            assert_eq!(
                keccak256(&bytes).as_slice(),
                decode(&vector["native_digest"])
            );
            assert_eq!(raw, original);
            assert!(
                crate::pq8288::transaction_dependencies(&raw).is_err(),
                "new keyed payload was reinterpreted as old private PROOF"
            );
        }
    }

    #[test]
    fn profile_selected_empty_proof_and_hashing() {
        let mut payload = ExecutionPayloadGloas::<MainnetEthSpec>::default();
        let profile = ConsensusProfile::Dependency8288Genesis;
        assert!(dependency_commitments(ExecutionPayloadRef::Gloas(&payload), profile).is_err());
        payload.dependency_proof = Some(Default::default());
        assert_eq!(
            dependency_commitments(ExecutionPayloadRef::Gloas(&payload), profile).unwrap(),
            Some((keccak256(&[]), keccak256(&[])))
        );
        let profile = ConsensusProfile::Dependency8288Genesis;
        assert!(profile.has_dependency_proof_transport());
        assert!(!profile.is_private_pq8288());
        assert_eq!(
            serde_json::to_string(&profile).unwrap(),
            "\"eip8288-7188434f-leanvm022-v1\""
        );
    }

    #[test]
    fn malformed_mode5_and_mixed_private_profiles_are_rejected() {
        let input: serde_json::Value = serde_json::from_str(include_str!(
            "../tests/testdata/dependency8288/vectors.json"
        ))
        .unwrap();
        let original = decode(&input["vectors"][0]["raw"]);
        for name in [
            "padding",
            "reserved",
            "target-zero-address",
            "execution",
            "state",
            "flags",
            "empty",
            "partial",
            "atomic-terminator",
        ] {
            let mut rest = original.get(1..).unwrap();
            let fields = children(take(&mut rest).unwrap(), 7).unwrap();
            let mut envelope = fields.iter().map(|f| f.raw.to_vec()).collect::<Vec<_>>();
            let mut framed = fields.get(4).unwrap().payload;
            let first = take(&mut framed).unwrap();
            let parts = children(first, 6).unwrap();
            let mut frame = parts.iter().map(|f| f.raw.to_vec()).collect::<Vec<_>>();
            let mut data = parts.get(5).unwrap().payload.to_vec();
            match name {
                "padding" => {
                    data[0] = 1;
                    frame[5] = bytes(&data)
                }
                "reserved" => {
                    data[31] = 0x11;
                    frame[5] = bytes(&data)
                }
                "target-zero-address" => frame[2] = bytes(&[0; 20]),
                "execution" => frame[3] = list([uint(2999), uint(0)]),
                "state" => frame[3] = list([uint(3000), uint(1)]),
                "flags" => frame[1] = uint(4),
                "empty" => frame[5] = bytes(&[]),
                "partial" => frame[5] = bytes(&data[..95]),
                "atomic-terminator" => {}
                _ => unreachable!(),
            }
            let mut frames = vec![];
            if name == "atomic-terminator" {
                frames.push(list([
                    uint(0),
                    uint(4),
                    bytes(&[]),
                    list([uint(100), uint(0)]),
                    uint(0),
                    bytes(&[]),
                ]));
            }
            frames.push(list(frame));
            frames.push(framed.to_vec());
            envelope[4] = list(frames);
            let mut wire = vec![6];
            wire.extend(list(envelope));
            assert!(
                transaction_dependencies(&wire, ConsensusProfile::Dependency8288Genesis).is_err(),
                "{name}"
            );
        }
        let private:serde_json::Value=serde_json::from_str(include_str!("../../../consensus/state_processing/tests/fixtures/pq8288-genesis-private/codec-vectors.json")).unwrap();
        for case in private["cases"].as_object().unwrap().values() {
            assert!(
                transaction_dependencies(
                    &decode(&case["stripped"]),
                    ConsensusProfile::Dependency8288Genesis
                )
                .is_err()
            );
        }
    }

    #[test]
    fn latest8141_original_hash_vectors_survive_native_composition() {
        let vectors: serde_json::Value = serde_json::from_str(include_str!(
            "../tests/testdata/latest8141/transaction-hash-vectors.json"
        ))
        .unwrap();
        assert_eq!(vectors.as_array().unwrap().len(), 5);
        for vector in vectors.as_array().unwrap() {
            let raw = decode(&vector["rawTransaction"]);
            let original = raw.clone();
            for profile in [
                ConsensusProfile::Dependency8288Genesis,
                ConsensusProfile::Dependency8288Pq022,
                ConsensusProfile::Dependency8288Pq022Material,
            ] {
                let (dependencies, signature_hash) =
                    transaction_dependencies(&raw, profile).unwrap();
                assert!(dependencies.is_empty());
                assert_eq!(
                    signature_hash.unwrap().as_slice(),
                    decode(&vector["sigHash"])
                );
            }
            assert_eq!(raw, original);
        }
    }

    #[test]
    fn native_header_rejects_reserved_proof_flags_without_breaking_old_commit() {
        let input: serde_json::Value = serde_json::from_str(include_str!(
            "../tests/testdata/dependency8288/vectors.json"
        ))
        .unwrap();
        let raw = decode(&input["vectors"][5]["raw"]);
        let mut rest = raw.get(1..).unwrap();
        let fields = children(take(&mut rest).unwrap(), 7).unwrap();
        let mut envelope = fields
            .iter()
            .map(|field| field.raw.to_vec())
            .collect::<Vec<_>>();
        let mut remaining = fields[4].payload;
        let proof = children(take(&mut remaining).unwrap(), 6).unwrap();
        let mut frame = proof
            .iter()
            .map(|field| field.raw.to_vec())
            .collect::<Vec<_>>();
        let mut claim = proof[5].payload.to_vec();
        claim[32] = 1; // Historical COMMIT requires an explicit nonzero message.
        frame[5] = bytes(&claim);
        for flags in [0, 8, 16, 255] {
            frame[1] = uint(flags);
            envelope[4] = list([list(frame.clone()), remaining.to_vec()]);
            let mut wire = vec![6];
            wire.extend(list(envelope.clone()));
            let native = ConsensusProfile::Dependency8288Pq022Material;
            let old = ConsensusProfile::Dependency8288Genesis;
            assert_eq!(transaction_dependencies(&wire, native).is_ok(), flags == 0);
            assert_eq!(
                transaction_dependencies(&wire, old).is_ok(),
                flags == 0 || flags == 8
            );
            // Opaque proof bytes exercise header parsing only. They never
            // establish an EL/SDK verification or transaction-admission verdict.
            let payload = ExecutionPayloadGloas::<MainnetEthSpec> {
                transactions: vec![wire.try_into().unwrap()].try_into().unwrap(),
                dependency_proof: Some(vec![1].try_into().unwrap()),
                ..Default::default()
            };
            assert_eq!(
                crate::calculate_execution_block_hash_with_profile(
                    ExecutionPayloadRef::Gloas(&payload),
                    None,
                    None,
                    native
                )
                .is_ok(),
                flags == 0
            );
            assert_eq!(
                dependency_commitments(ExecutionPayloadRef::Gloas(&payload), old).is_ok(),
                flags == 0 || flags == 8
            );
        }
    }
}
