//! eth2030-8288-p0-v6. Reconstruct the header commitments from the payload,
//! never from sidecar claims. The EL independently executes and verifies v6.
use crate::keccak::keccak256;
use crate::pq8288::{bytes, children, integer, list, number, take, uint};
use std::collections::BTreeSet;
use types::{EthSpec, ExecutionPayloadRef, Hash256};

type Row = [u8; 90];

fn verifier(address: &[u8], id: u8) -> bool {
    address
        .split_at_checked(18)
        .is_some_and(|(prefix, suffix)| prefix == [0; 18] && suffix == [0x81, id])
}

fn transaction(raw: &[u8], union: &mut BTreeSet<Row>) -> Result<Option<Hash256>, String> {
    let Some(mut rest) = raw.strip_prefix(&[6]) else {
        return Ok(None);
    };
    let envelope = children(take(&mut rest)?, 7)?;
    let [chain, keys, nonce, sender, frames, fees, blobs] = envelope.as_slice() else {
        return Err("P0 envelope arity".into());
    };
    integer(*chain, 32)?;
    if !rest.is_empty()
        || !children(*keys, 0)?.is_empty()
        || number(*nonce)? == u64::MAX
        || sender.list
        || sender.payload.len() != 20
    {
        return Err("invalid P0 header or reserved keys".into());
    }
    let fees = children(*fees, 2)?;
    if fees.len() != 2 {
        return Err("P0 fee arity".into());
    }
    for fee in fees {
        integer(fee, 32)?;
    }
    for blob in children(*blobs, 6)? {
        if blob.list || blob.payload.len() != 32 {
            return Err("P0 blob".into());
        }
    }
    let mut projected = Vec::new();
    let mut rows = Vec::new();
    let mut phase = 0;
    for frame in children(*frames, 64)? {
        let fields = children(frame, 6)?;
        let [mode, flags, target, limits, value, data] = fields.as_slice() else {
            return Err("P0 frame arity".into());
        };
        let mode = number(*mode)?;
        let flags = number(*flags)?;
        integer(*value, 32)?;
        if target.list
            || !matches!(target.payload.len(), 0 | 20)
            || data.list
            || (mode != 2 && !value.payload.is_empty())
            || flags > 7
        {
            return Err("P0 frame fields".into());
        }
        let limits = children(*limits, 2)?;
        let [execution, state] = limits.as_slice() else {
            return Err("P0 gas arity".into());
        };
        let gas = number(*execution)?;
        let state = number(*state)?;
        match mode {
            3 if phase == 0 && flags == 0 && state == 0 => {
                let [k @ 32..=64, m @ 32..=64, ..] = data.payload else {
                    return Err("P0 claim widths".into());
                };
                let end = 2usize.saturating_add(usize::from(*k));
                let (claim, witness) = data
                    .payload
                    .split_at_checked(end.saturating_add(usize::from(*m)))
                    .ok_or("short P0 proof")?;
                let addr = if target.payload.is_empty() {
                    sender.payload
                } else {
                    target.payload
                };
                if claim.get(2..end).ok_or("P0 key")?.iter().all(|x| *x == 0)
                    || verifier(addr, 0xa3)
                        && ((*k, *m, witness.len()) != (36, 32, 5646) || gas < 21300)
                    || verifier(addr, 0xa1)
                        && ((*k, *m, witness.len()) != (32, 32, 65) || gas < 3100)
                {
                    return Err("P0 protocol proof".into());
                }
                let elided = list([
                    bytes(claim),
                    uint(u64::try_from(witness.len()).map_err(|_| "P0 proof length")?),
                ]);
                projected.push(list(
                    fields
                        .iter()
                        .take(5)
                        .map(|f| f.raw.to_vec())
                        .chain([elided]),
                ));
                continue;
            }
            5 if phase <= 1 && flags == 0 && state == 0 && target.payload.is_empty() => {
                phase = 1;
                let (entries, tail) = data.payload.as_chunks::<90>();
                if !tail.is_empty()
                    || !(1..=256).contains(&entries.len())
                    || gas != 3000u64.saturating_mul(entries.len() as u64)
                {
                    return Err("P0 dependency budget".into());
                }
                for row in entries {
                    if !verifier(row.get(..20).ok_or("address")?, 0xa3)
                        || row.get(20..22) != Some(&[36, 32][..])
                        || row.get(22..58).ok_or("key")?.iter().all(|x| *x == 0)
                    {
                        return Err("invalid P0 row".into());
                    }
                    rows.push(*row);
                }
            }
            0..=2 => phase = 2,
            _ => return Err("invalid P0 prefix or mode".into()),
        }
        projected.push(frame.raw.to_vec());
    }
    if projected.is_empty() {
        return Err("empty P0 frames".into());
    }
    let mut preimage = vec![6];
    preimage.extend(list(
        envelope
            .iter()
            .take(4)
            .map(|i| i.raw.to_vec())
            .chain([list(projected)])
            .chain(envelope.iter().skip(5).map(|i| i.raw.to_vec())),
    ));
    let hash = keccak256(&preimage);
    for mut row in rows {
        let message = row.get_mut(58..).ok_or("message")?;
        if message.iter().all(|x| *x == 0) {
            message.copy_from_slice(hash.as_slice());
        }
        union.insert(row);
    }
    Ok(Some(hash))
}

pub(crate) fn commitments<E: EthSpec>(
    payload: ExecutionPayloadRef<'_, E>,
) -> Result<Option<(Hash256, Hash256)>, String> {
    let proof = payload
        .dependency_proof()
        .ok()
        .and_then(Option::as_ref)
        .ok_or("missing P0 dependency proof")?;
    let mut union = BTreeSet::new();
    for raw in payload.transactions().iter() {
        transaction(raw, &mut union)?;
    }
    if proof.len() > 1_048_576 || proof.is_empty() != union.is_empty() {
        return Err("P0 proof size or presence".into());
    }
    let rows: Vec<Row> = union.into_iter().collect();
    Ok(Some((keccak256(proof), keccak256(rows.as_flattened()))))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;
    use types::{ExecutionPayloadGloas, MinimalEthSpec};

    #[test]
    fn public8288_locked_vectors_and_presence() {
        let v: Value =
            serde_json::from_str(include_str!("../tests/testdata/public8288/vectors.json"))
                .unwrap();
        let mut payload = ExecutionPayloadGloas::<MinimalEthSpec>::default();
        assert!(commitments(ExecutionPayloadRef::Gloas(&payload)).is_err());
        payload.dependency_proof = Some(Default::default());
        assert_eq!(
            commitments(ExecutionPayloadRef::Gloas(&payload)).unwrap(),
            Some((keccak256(&[]), keccak256(&[])))
        );
        for case in v["cases"].as_array().unwrap() {
            let raw = hex::decode(case["wire"].as_str().unwrap()).unwrap();
            let mut rows = BTreeSet::new();
            let h = transaction(&raw, &mut rows).unwrap().unwrap();
            assert_eq!(hex::encode(h), &case["hash40"].as_str().unwrap()[..64]);
            let expected: BTreeSet<_> = case["deps"]
                .as_array()
                .unwrap()
                .iter()
                .map(|x| x.as_str().unwrap().to_owned())
                .collect();
            assert_eq!(
                rows.iter().map(hex::encode).collect::<BTreeSet<_>>(),
                expected
            );
            payload
                .transactions
                .push(ssz_types::ProgressiveVariableList::new(raw).unwrap())
                .unwrap();
        }
        assert!(commitments(ExecutionPayloadRef::Gloas(&payload)).is_err());
        payload.dependency_proof = Some(
            types::DependencyProof8288::new(
                include_bytes!("../tests/testdata/public8288/v6.proof").to_vec(),
            )
            .unwrap(),
        );
        let (proof, rows) = commitments(ExecutionPayloadRef::Gloas(&payload))
            .unwrap()
            .unwrap();
        assert_eq!(hex::encode(proof), v["dependency_proof_hash"]);
        assert_eq!(hex::encode(rows), v["block_deps_hash"]);
    }

    #[test]
    fn public8288_malformed() {
        let v: Value =
            serde_json::from_str(include_str!("../tests/testdata/public8288/invalid.json"))
                .unwrap();
        for (name, raw) in v.as_object().unwrap() {
            let raw = hex::decode(raw.as_str().unwrap()).unwrap();
            assert!(transaction(&raw, &mut BTreeSet::new()).is_err(), "{name}");
        }
    }
}
