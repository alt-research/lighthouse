//! Private transport of the complete EIP8288 IL statement. Structural parsing
//! grants no cryptographic, committee, branch, timing or mandatory-set authority.
//! Native consensus bid/block SSZ schemas are deliberately unchanged.
use crate::{DependencyProof8288, Hash256, InclusionList, ProgressiveTransactions};
use alloy_rlp::{Header, RlpEncodable};
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use ssz::{Decode, DecodeError, Encode};
use ssz_types::ProgressiveVariableList;
use std::sync::Arc;

pub const MAX_NATIVE_IL_TRANSACTION_BYTES: usize = 8192;
pub const MAX_NATIVE_IL_MATERIAL_BYTES: usize = 1_048_576 + 2 * 8192 + 64;
pub const MAX_NATIVE_IL_MATERIALS: usize = 16;

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct NativeInclusionMaterial8288(Arc<[u8]>);

#[derive(Debug, Clone, PartialEq)]
pub struct DecodedNativeInclusionMaterial8288 {
    pub transactions: ProgressiveTransactions,
    pub dependencies_hash: Hash256,
    pub dependency_proof: DependencyProof8288,
}

#[derive(RlpEncodable)]
struct Wire<'a> {
    transactions: Vec<&'a [u8]>,
    dependencies_hash: Hash256,
    dependency_proof: &'a [u8],
}

// Borrow first. No vector/proof allocation may precede all structural budgets.
fn item<'a>(input: &mut &'a [u8], list: bool) -> Result<&'a [u8], String> {
    let header = Header::decode(input).map_err(|e| format!("native IL RLP: {e}"))?;
    if header.list != list || header.payload_length > input.len() {
        return Err("native IL RLP kind/length".into());
    }
    let (payload, rest) = input.split_at(header.payload_length);
    *input = rest;
    Ok(payload)
}

fn decode(raw: &[u8]) -> Result<DecodedNativeInclusionMaterial8288, String> {
    if raw.len() > MAX_NATIVE_IL_MATERIAL_BYTES {
        return Err("native IL material byte budget".into());
    }
    let mut outer = raw;
    let mut fields = item(&mut outer, true)?;
    if !outer.is_empty() {
        return Err("native IL trailing RLP".into());
    }
    let mut transactions = item(&mut fields, true)?;
    let hash = item(&mut fields, false)?;
    let proof = item(&mut fields, false)?;
    if !fields.is_empty() || hash.len() != 32 || proof.len() > 1_048_576 {
        return Err("native IL fields/hash/proof budget".into());
    }
    let mut borrowed = Vec::new();
    let mut total = 0usize;
    while !transactions.is_empty() {
        if borrowed.len() >= MAX_NATIVE_IL_TRANSACTION_BYTES {
            return Err("native IL transaction count".into());
        }
        let wire = item(&mut transactions, false)?;
        total = total
            .checked_add(wire.len())
            .ok_or("native IL transaction size overflow")?;
        if wire.is_empty() || total > MAX_NATIVE_IL_TRANSACTION_BYTES {
            return Err("native IL transaction byte budget".into());
        }
        borrowed.push(wire);
    }
    let hash = Hash256::from_slice(hash);
    let canonical = alloy_rlp::encode(Wire {
        transactions: borrowed.clone(),
        dependencies_hash: hash,
        dependency_proof: proof,
    });
    if canonical != raw {
        return Err("native IL noncanonical RLP".into());
    }
    let transactions = borrowed
        .into_iter()
        .map(|wire| {
            ProgressiveVariableList::new(wire.to_vec())
                .map_err(|e| format!("native IL transaction: {e:?}"))
        })
        .collect::<Result<Vec<_>, _>>()?;
    Ok(DecodedNativeInclusionMaterial8288 {
        transactions: ProgressiveTransactions::new(transactions)
            .map_err(|e| format!("native IL transactions: {e:?}"))?,
        dependencies_hash: hash,
        dependency_proof: DependencyProof8288::new(proof.to_vec())
            .map_err(|e| format!("native IL proof: {e:?}"))?,
    })
}

impl NativeInclusionMaterial8288 {
    pub fn from_rlp_bytes(raw: Vec<u8>) -> Result<Self, String> {
        decode(&raw)?;
        Ok(Self(raw.into()))
    }
    pub fn from_parts(
        transactions: &ProgressiveTransactions,
        dependencies_hash: Hash256,
        dependency_proof: &DependencyProof8288,
    ) -> Result<Self, String> {
        let mut total = 0usize;
        if transactions.len() > MAX_NATIVE_IL_TRANSACTION_BYTES {
            return Err("native IL transaction count".into());
        }
        for wire in transactions.iter() {
            total = total
                .checked_add(wire.len())
                .ok_or("native IL transaction size overflow")?;
            if wire.is_empty() || total > MAX_NATIVE_IL_TRANSACTION_BYTES {
                return Err("native IL transaction byte budget".into());
            }
        }
        Self::from_rlp_bytes(alloy_rlp::encode(Wire {
            transactions: transactions.iter().map(|wire| wire.as_slice()).collect(),
            dependencies_hash,
            dependency_proof: &dependency_proof[..],
        }))
    }
    pub fn as_rlp_bytes(&self) -> &[u8] {
        &self.0
    }
    pub fn decode(&self) -> Result<DecodedNativeInclusionMaterial8288, String> {
        decode(&self.0)
    }
    // Full original order and duplicates must match the signed IL, not just the
    // subset an attacker advertises or a block superset with the same claims.
    pub fn matches_inclusion_list(&self, list: &InclusionList) -> Result<bool, String> {
        Ok(self.decode()?.transactions == list.transactions)
    }
}

impl Serialize for NativeInclusionMaterial8288 {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&format!("0x{}", hex::encode(&self.0)))
    }
}
impl<'de> Deserialize<'de> for NativeInclusionMaterial8288 {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let encoded = String::deserialize(deserializer)?;
        let hex = encoded
            .strip_prefix("0x")
            .ok_or_else(|| serde::de::Error::custom("native IL requires 0x DATA"))?;
        if hex.len() > 2 * MAX_NATIVE_IL_MATERIAL_BYTES {
            return Err(serde::de::Error::custom("native IL DATA byte budget"));
        }
        Self::from_rlp_bytes(hex::decode(hex).map_err(serde::de::Error::custom)?)
            .map_err(serde::de::Error::custom)
    }
}
impl Encode for NativeInclusionMaterial8288 {
    fn is_ssz_fixed_len() -> bool {
        false
    }
    fn ssz_fixed_len() -> usize {
        4
    }
    fn ssz_bytes_len(&self) -> usize {
        self.0.len()
    }
    fn ssz_append(&self, bytes: &mut Vec<u8>) {
        bytes.extend_from_slice(&self.0);
    }
}
impl Decode for NativeInclusionMaterial8288 {
    fn is_ssz_fixed_len() -> bool {
        false
    }
    fn ssz_fixed_len() -> usize {
        4
    }
    fn from_ssz_bytes(bytes: &[u8]) -> Result<Self, DecodeError> {
        if bytes.len() > MAX_NATIVE_IL_MATERIAL_BYTES {
            return Err(DecodeError::BytesInvalid(
                "native IL material byte budget".into(),
            ));
        }
        Self::from_rlp_bytes(bytes.to_vec()).map_err(DecodeError::BytesInvalid)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn native_il_material_codec_matches_independent_el_rlp_and_exact_original_scope() {
        let vectors: serde_json::Value = serde_json::from_str(include_str!(
            "../../tests/fixtures/native-il-material/codec.json"
        ))
        .unwrap();
        for vector in vectors.as_array().unwrap() {
            let material: NativeInclusionMaterial8288 =
                serde_json::from_value(vector["material"].clone()).unwrap();
            let decoded = material.decode().unwrap();
            assert_eq!(
                format!("{:#x}", decoded.dependencies_hash),
                vector["deps_hash"]
            );
            assert_eq!(
                format!("0x{}", hex::encode(&decoded.dependency_proof[..])),
                vector["proof"]
            );
            let expected: Vec<String> =
                serde_json::from_value(vector["transactions"].clone()).unwrap();
            assert_eq!(
                decoded
                    .transactions
                    .iter()
                    .map(|wire| format!("0x{}", hex::encode(wire.as_slice())))
                    .collect::<Vec<_>>(),
                expected
            );
            assert_eq!(
                NativeInclusionMaterial8288::from_parts(
                    &decoded.transactions,
                    decoded.dependencies_hash,
                    &decoded.dependency_proof
                )
                .unwrap(),
                material
            );
            assert_eq!(
                NativeInclusionMaterial8288::from_ssz_bytes(&material.as_ssz_bytes()).unwrap(),
                material
            );
            let mut list = InclusionList {
                transactions: decoded.transactions,
                ..Default::default()
            };
            assert!(material.matches_inclusion_list(&list).unwrap());
            if !list.transactions.is_empty() {
                list.transactions = ProgressiveTransactions::empty();
                assert!(!material.matches_inclusion_list(&list).unwrap());
            }
        }
    }
    #[test]
    fn native_il_material_preflight_rejects_malformed_and_oversize_without_authority() {
        let valid = NativeInclusionMaterial8288::from_parts(
            &ProgressiveTransactions::empty(),
            Hash256::ZERO,
            &DependencyProof8288::empty(),
        )
        .unwrap();
        let mut trailing = valid.as_rlp_bytes().to_vec();
        trailing.push(0);
        let bad_hash = alloy_rlp::encode(vec![vec![0_u8]]);
        for raw in [
            vec![],
            vec![0xc0],
            trailing,
            bad_hash,
            vec![0; MAX_NATIVE_IL_MATERIAL_BYTES + 1],
        ] {
            assert!(NativeInclusionMaterial8288::from_rlp_bytes(raw).is_err());
        }
        for data in [
            "AA==".to_string(),
            "0x0".to_string(),
            format!("0x{}", "00".repeat(MAX_NATIVE_IL_MATERIAL_BYTES + 1)),
        ] {
            assert!(
                serde_json::from_value::<NativeInclusionMaterial8288>(serde_json::json!(data))
                    .is_err()
            );
        }
        let proof = DependencyProof8288::empty();
        for wire in [vec![], vec![1; 8193]] {
            let txs =
                ProgressiveTransactions::new(vec![ProgressiveVariableList::new(wire).unwrap()])
                    .unwrap();
            assert!(NativeInclusionMaterial8288::from_parts(&txs, Hash256::ZERO, &proof).is_err());
        }
    }
    #[test]
    fn native_il_material_borrowed_preflight_checks_exact_fields_count_and_budgets() {
        let zero = Hash256::ZERO;
        let overproof = vec![0_u8; 1_048_577];
        let tiny = [1_u8];
        for wire in [
            alloy_rlp::encode(Wire {
                transactions: vec![tiny.as_slice(); 8193],
                dependencies_hash: zero,
                dependency_proof: &[],
            }),
            alloy_rlp::encode(Wire {
                transactions: vec![],
                dependencies_hash: zero,
                dependency_proof: &overproof,
            }),
        ] {
            assert!(NativeInclusionMaterial8288::from_rlp_bytes(wire).is_err());
        }
        for suffix in ["c0", "8080"] {
            let payload = format!("c0a0{}{}", "00".repeat(32), suffix);
            let mut raw = vec![0xc0 + u8::try_from(payload.len() / 2).unwrap()];
            raw.extend(hex::decode(payload).unwrap());
            assert!(NativeInclusionMaterial8288::from_rlp_bytes(raw).is_err());
        }
        for wire in ["c3c00180", "f803c00180", "c481c00180"] {
            assert!(
                NativeInclusionMaterial8288::from_rlp_bytes(hex::decode(wire).unwrap()).is_err()
            );
        }
        let full = vec![1_u8; 8192];
        let proof = vec![0_u8; 1_048_576];
        let raw = alloy_rlp::encode(Wire {
            transactions: vec![full.as_slice()],
            dependencies_hash: zero,
            dependency_proof: &proof,
        });
        let maximum = NativeInclusionMaterial8288::from_rlp_bytes(raw).unwrap();
        assert_eq!(maximum.decode().unwrap().dependency_proof.len(), 1_048_576);
    }
}
