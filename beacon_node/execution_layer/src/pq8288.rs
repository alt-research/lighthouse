//! Private genesis 8288 commitment derivation, pinned to 87000095/mode-3 PROOF.
//! The CL derives claims from included transaction bytes. EL verification remains
//! mandatory; claims returned beside an aggregate are never trusted here.
use crate::keccak::keccak256;
use alloy_rlp::{Encodable, Header};
use std::collections::BTreeSet;
use types::{EthSpec, ExecutionPayloadRef, Hash256};

#[derive(Clone, Copy)]
pub(super) struct Item<'a> {
    pub(super) raw: &'a [u8],
    pub(super) payload: &'a [u8],
    pub(super) list: bool,
}

pub(super) fn take<'a>(input: &mut &'a [u8]) -> Result<Item<'a>, String> {
    let original = *input;
    let header = Header::decode(input).map_err(|e| format!("noncanonical RLP: {e}"))?;
    let prefix = original.len().saturating_sub(input.len());
    let payload = input.get(..header.payload_length).ok_or("truncated RLP")?;
    let raw = original
        .get(..prefix.saturating_add(header.payload_length))
        .ok_or("truncated RLP item")?;
    *input = input
        .get(header.payload_length..)
        .ok_or("truncated RLP tail")?;
    Ok(Item {
        raw,
        payload,
        list: header.list,
    })
}
pub(super) fn children<'a>(item: Item<'a>, maximum: usize) -> Result<Vec<Item<'a>>, String> {
    if !item.list {
        return Err("expected RLP list".into());
    }
    let mut rest = item.payload;
    let mut output = Vec::new();
    while !rest.is_empty() {
        if output.len() == maximum {
            return Err("RLP item bound exceeded".into());
        }
        output.push(take(&mut rest)?);
    }
    Ok(output)
}
pub(super) fn integer(item: Item<'_>, maximum: usize) -> Result<(), String> {
    if item.list || item.payload.len() > maximum || item.payload.first() == Some(&0) {
        return Err("noncanonical/bounded integer".into());
    }
    Ok(())
}
pub(super) fn number(item: Item<'_>) -> Result<u64, String> {
    integer(item, 8)?;
    Ok(item.payload.iter().fold(0u64, |value, byte| {
        value.saturating_mul(256).saturating_add(u64::from(*byte))
    }))
}
pub(super) fn list(items: impl IntoIterator<Item = impl AsRef<[u8]>>) -> Vec<u8> {
    let payload: Vec<u8> = items
        .into_iter()
        .flat_map(|item| item.as_ref().to_vec())
        .collect();
    let mut encoded = Vec::new();
    Header {
        list: true,
        payload_length: payload.len(),
    }
    .encode(&mut encoded);
    encoded.extend_from_slice(&payload);
    encoded
}
pub(super) fn bytes(value: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    value.encode(&mut out);
    out
}
pub(super) fn uint(value: u64) -> Vec<u8> {
    let mut out = Vec::new();
    value.encode(&mut out);
    out
}

pub(super) fn transaction_dependencies(raw: &[u8]) -> Result<Vec<(Hash256, Hash256)>, String> {
    if raw.first() != Some(&6) {
        return Ok(Vec::new());
    }
    let mut rest = raw.get(1..).ok_or("missing frame transaction")?;
    let envelope = children(take(&mut rest)?, 6)?;
    if !rest.is_empty() || envelope.len() != 6 {
        return Err("private PROOF requires canonical six-field envelope".into());
    }
    let [chain, nonce, sender, frames, fees, blobs] = envelope.as_slice() else {
        return Err("frame envelope arity".into());
    };
    integer(*chain, 32)?;
    integer(*nonce, 8)?;
    if sender.list || sender.payload.len() != 20 {
        return Err("frame sender width".into());
    }
    let fees = children(*fees, 2)?;
    if fees.len() != 2 {
        return Err("frame fee arity".into());
    }
    for fee in fees {
        integer(fee, 32)?;
    }
    for hash in children(*blobs, 4096)? {
        if hash.list || hash.payload.len() != 32 {
            return Err("blob hash width".into());
        }
    }
    let frames = children(*frames, 64)?;
    if frames.is_empty() {
        return Err("empty frame transaction".into());
    }
    let mut projected = Vec::with_capacity(frames.len());
    let mut stripped = Vec::new();
    for frame in frames {
        let fields = children(frame, 6)?;
        let [mode, flags, target, limits, value, data] = fields.as_slice() else {
            return Err("frame arity".into());
        };
        let mode = number(*mode)?;
        let flags = number(*flags)?;
        if mode > 3 || flags > 255 || target.list || !matches!(target.payload.len(), 0 | 20) {
            return Err("frame mode/flags/target".into());
        }
        integer(*value, 32)?;
        let limits = children(*limits, 2)?;
        let [execution, state] = limits.as_slice() else {
            return Err("frame gas arity".into());
        };
        let execution = number(*execution)?;
        let state = number(*state)?;
        if mode != 3 {
            if data.list {
                return Err("non-PROOF frame has stripped list".into());
            }
            projected.push(frame.raw.to_vec());
            continue;
        }
        if flags & !8 != 0 {
            return Err("unsupported latest PROOF flags".into());
        }
        let (claim, proof_length, committed) = if data.list {
            let pair = children(*data, 2)?;
            let [claim, length] = pair.as_slice() else {
                return Err("stripped data arity".into());
            };
            let proof_length = number(*length)?;
            if claim.list
                || claim.payload.len() != 64
                || proof_length != 7740
                || flags != 0
                || target.payload.len() != 20
                || !target
                    .payload
                    .get(..18)
                    .is_some_and(|prefix| prefix.iter().all(|byte| *byte == 0))
                || target.payload.get(18..) != Some(&[0x81, 0xa3])
                || execution < 13300
                || state != 0
                || !value.payload.is_empty()
            {
                return Err("ineligible stripped proof frame".into());
            }
            stripped.push(claim.payload);
            (claim.payload, proof_length, None)
        } else {
            let claim = data.payload.get(..64).ok_or("short proof claim")?;
            let proof = data.payload.get(64..).ok_or("short proof bytes")?;
            (
                claim,
                u64::try_from(proof.len()).map_err(|_| "proof length overflow")?,
                if flags & 8 != 0 {
                    Some(keccak256(proof))
                } else {
                    None
                },
            )
        };
        if claim
            .get(..32)
            .ok_or("short proof key")?
            .iter()
            .all(|b| *b == 0)
        {
            return Err("zero proof key".into());
        }
        if flags & 8 != 0
            && claim
                .get(32..)
                .ok_or("short proof message")?
                .iter()
                .all(|b| *b == 0)
        {
            return Err("COMMIT requires explicit message".into());
        }
        let mut elided = vec![bytes(claim), uint(proof_length)];
        if let Some(hash) = committed {
            elided.push(bytes(hash.as_slice()));
        }
        let mut projected_fields = fields
            .iter()
            .take(5)
            .map(|field| field.raw.to_vec())
            .collect::<Vec<_>>();
        projected_fields.push(list(elided));
        projected.push(list(projected_fields));
    }
    let signature_preimage = list([
        chain.raw.to_vec(),
        nonce.raw.to_vec(),
        sender.raw.to_vec(),
        list(projected),
        envelope.get(4).ok_or("missing fees")?.raw.to_vec(),
        blobs.raw.to_vec(),
    ]);
    let mut typed = vec![6];
    typed.extend_from_slice(&signature_preimage);
    let signature_hash = keccak256(&typed);
    stripped
        .into_iter()
        .map(|claim| {
            let key = Hash256::from_slice(claim.get(..32).ok_or("short key")?);
            let encoded = Hash256::from_slice(claim.get(32..).ok_or("short message")?);
            Ok((
                if encoded == Hash256::ZERO {
                    signature_hash
                } else {
                    encoded
                },
                key,
            ))
        })
        .collect()
}

pub(crate) fn dependency_commitments<E: EthSpec>(
    payload: ExecutionPayloadRef<'_, E>,
) -> Result<Option<(Hash256, Hash256)>, String> {
    let Some(proof) = payload.dependency_proof().ok().and_then(Option::as_ref) else {
        return Ok(None);
    };
    if proof.len() > 1_048_576 {
        return Err("proof exceeds 1 MiB".into());
    }
    let mut dependencies = BTreeSet::new();
    for transaction in payload.transactions().iter() {
        for claim in transaction_dependencies(transaction)? {
            dependencies.insert(claim);
            if dependencies.len() > 87381 {
                return Err("too many distinct dependencies".into());
            }
        }
    }
    let mut serialized = Vec::with_capacity(dependencies.len().saturating_mul(64));
    for (message, key) in dependencies {
        serialized.extend_from_slice(message.as_slice());
        serialized.extend_from_slice(key.as_slice());
    }
    Ok(Some((keccak256(&proof[..]), keccak256(&serialized))))
}

pub(crate) fn append_commitments(
    encoded_header: &[u8],
    proof: Hash256,
    dependencies: Hash256,
) -> Result<Vec<u8>, String> {
    let mut rest = encoded_header;
    let header = take(&mut rest)?;
    if !header.list || !rest.is_empty() {
        return Err("invalid base execution header".into());
    }
    let mut payload = header.payload.to_vec();
    payload.extend_from_slice(&bytes(proof.as_slice()));
    payload.extend_from_slice(&bytes(dependencies.as_slice()));
    let mut out = Vec::new();
    Header {
        list: true,
        payload_length: payload.len(),
    }
    .encode(&mut out);
    out.extend_from_slice(&payload);
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn vectors() -> serde_json::Value {
        serde_json::from_str(include_str!("../../../consensus/state_processing/tests/fixtures/pq8288-genesis-private/codec-vectors.json")).unwrap()
    }
    fn decode(value: &serde_json::Value) -> Vec<u8> {
        hex::decode(value.as_str().unwrap().trim_start_matches("0x")).unwrap()
    }

    #[test]
    fn private_8288_dependency_derivation_matches_independent_python_rlp_keccak() {
        for case in vectors()["cases"].as_object().unwrap().values() {
            let full = decode(&case["complete"]);
            let stripped = decode(&case["stripped"]);
            assert!(transaction_dependencies(&full).unwrap().is_empty());
            let dependencies = transaction_dependencies(&stripped).unwrap();
            assert_eq!(dependencies.len(), 1);
            let (message, key) = dependencies[0];
            assert_eq!(message.as_slice(), decode(&case["resolved_message"]));
            assert_eq!(key.as_slice(), decode(&case["key"]));
            let serialized = [message.as_slice(), key.as_slice()].concat();
            assert_eq!(
                keccak256(&serialized).as_slice(),
                decode(&case["deps_hash"])
            );
        }
    }

    fn mutate_stripped(index: usize, field: Vec<u8>) -> Vec<u8> {
        let original = decode(&vectors()["cases"]["canonical-message"]["stripped"]);
        let mut rest = original.strip_prefix(&[6]).unwrap();
        let mut envelope = children(take(&mut rest).unwrap(), 6)
            .unwrap()
            .iter()
            .map(|item| item.raw.to_vec())
            .collect::<Vec<_>>();
        let mut encoded_frames = envelope[3].as_slice();
        let mut frames = children(take(&mut encoded_frames).unwrap(), 64)
            .unwrap()
            .iter()
            .map(|item| item.raw.to_vec())
            .collect::<Vec<_>>();
        let mut encoded_frame = frames[0].as_slice();
        let mut fields = children(take(&mut encoded_frame).unwrap(), 6)
            .unwrap()
            .iter()
            .map(|item| item.raw.to_vec())
            .collect::<Vec<_>>();
        fields[index] = field;
        frames[0] = list(fields);
        envelope[3] = list(frames);
        [vec![6], list(envelope)].concat()
    }

    #[test]
    fn private_8288_rejects_ineligible_strips_before_header_hash_derivation() {
        let claim = [vec![0x21; 32], vec![0; 32]].concat();
        for (index, value) in [
            (0, uint(1)),
            (1, uint(8)),
            (1, uint(16)),
            (2, bytes(&[0; 20])),
            (3, list([uint(13299), uint(0)])),
            (3, list([uint(13300), uint(1)])),
            (4, uint(1)),
            (5, list([bytes(&claim), uint(7739)])),
            (5, list([bytes(&[0; 64]), uint(7740)])),
            (5, list([bytes(&claim), uint(7740), uint(0)])),
        ] {
            assert!(transaction_dependencies(&mutate_stripped(index, value)).is_err());
        }
        let mut valid = decode(&vectors()["cases"]["canonical-message"]["stripped"]);
        valid.push(0);
        assert!(transaction_dependencies(&valid).is_err());
    }

    #[test]
    fn private_8288_appended_header_matches_independent_python_rlp_hash() {
        let fixture: serde_json::Value = serde_json::from_str(include_str!("../../../consensus/state_processing/tests/fixtures/pq8288-genesis-private/header-vectors.json")).unwrap();
        let baseline = decode(&fixture["old_header_rlp"]);
        assert_eq!(
            keccak256(&baseline).as_slice(),
            decode(&fixture["old_header_hash"])
        );
        let proof = Hash256::from_slice(&decode(&fixture["dependency_proof_hash"]));
        let deps = Hash256::from_slice(&decode(&fixture["block_deps_hash"]));
        let extended = append_commitments(&baseline, proof, deps).unwrap();
        assert_eq!(extended, decode(&fixture["header_rlp"]));
        assert_eq!(
            keccak256(&extended).as_slice(),
            decode(&fixture["header_hash"])
        );
    }
}
