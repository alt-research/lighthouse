//! Private complete-IL transport; no native bid/block consensus schema changes.
//! This binds structural scope only. Native signature and EL proof validation
//! must both finish before a package can consume seen budgets or enter a store.
use crate::{
    MAX_NATIVE_IL_MATERIAL_BYTES, MAX_NATIVE_IL_TRANSACTION_BYTES, NativeInclusionMaterial8288,
    SignedInclusionListPq022,
};
use serde::{Deserialize, Serialize};
use ssz::{Decode, DecodeError, Encode, SszEncoder};

pub const MAX_NATIVE_SIGNED_IL_BYTES: usize = 42_572;
pub const MAX_NATIVE_IL_PACKAGE_BYTES: usize =
    8 + MAX_NATIVE_SIGNED_IL_BYTES + MAX_NATIVE_IL_MATERIAL_BYTES;
pub const MAX_NATIVE_IL_PACKAGE_JSON_BYTES: usize = 2 * MAX_NATIVE_IL_PACKAGE_BYTES + 65_536;

/// Unsigned producer response. The VC checks its complete scope before using
/// its existing durable IL signing duty; material bytes never use another leaf.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NativeInclusionCandidate8288 {
    pub inclusion_list: crate::InclusionList,
    pub material: NativeInclusionMaterial8288,
}
impl NativeInclusionCandidate8288 {
    pub fn validate_scope(&self) -> Result<(), String> {
        validate_statement(&self.inclusion_list, &self.material)
    }
}

fn validate_statement(
    list: &crate::InclusionList,
    material: &NativeInclusionMaterial8288,
) -> Result<(), String> {
    if list.transactions.len() > MAX_NATIVE_IL_TRANSACTION_BYTES {
        return Err("native IL package transaction count".into());
    }
    let mut size = 0usize;
    for wire in list.transactions.iter() {
        size = size
            .checked_add(wire.len())
            .ok_or("native IL package transaction overflow")?;
        if wire.is_empty() || size > MAX_NATIVE_IL_TRANSACTION_BYTES {
            return Err("native IL package transaction bytes".into());
        }
    }
    if !material.matches_inclusion_list(list)? {
        return Err("native IL package differs from complete signed transaction statement".into());
    }
    Ok(())
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NativeInclusionPackage8288 {
    pub signed_inclusion_list: SignedInclusionListPq022,
    pub material: NativeInclusionMaterial8288,
}
impl NativeInclusionPackage8288 {
    pub fn new(
        signed_inclusion_list: SignedInclusionListPq022,
        material: NativeInclusionMaterial8288,
    ) -> Result<Self, String> {
        let package = Self {
            signed_inclusion_list,
            material,
        };
        package.validate_scope()?;
        Ok(package)
    }
    pub fn validate_scope(&self) -> Result<(), String> {
        validate_statement(&self.signed_inclusion_list.message, &self.material)?;
        if self.signed_inclusion_list.ssz_bytes_len() > MAX_NATIVE_SIGNED_IL_BYTES {
            return Err("native IL package signed wire budget".into());
        }
        Ok(())
    }
}
impl Encode for NativeInclusionPackage8288 {
    fn is_ssz_fixed_len() -> bool {
        false
    }
    fn ssz_fixed_len() -> usize {
        4
    }
    fn ssz_bytes_len(&self) -> usize {
        8usize
            .saturating_add(self.signed_inclusion_list.ssz_bytes_len())
            .saturating_add(self.material.ssz_bytes_len())
    }
    fn ssz_append(&self, bytes: &mut Vec<u8>) {
        let mut encoder = SszEncoder::container(bytes, 8);
        encoder.append(&self.signed_inclusion_list);
        encoder.append(&self.material);
        encoder.finalize();
    }
}
impl Decode for NativeInclusionPackage8288 {
    fn is_ssz_fixed_len() -> bool {
        false
    }
    fn ssz_fixed_len() -> usize {
        4
    }
    fn from_ssz_bytes(bytes: &[u8]) -> Result<Self, DecodeError> {
        if bytes.len() > MAX_NATIVE_IL_PACKAGE_BYTES {
            return Err(DecodeError::BytesInvalid(
                "native IL package byte budget".into(),
            ));
        }
        let offset = |start: usize| -> Result<usize, DecodeError> {
            let slice = bytes
                .get(start..start.saturating_add(4))
                .ok_or_else(|| DecodeError::BytesInvalid("native IL package offsets".into()))?;
            let word: [u8; 4] = slice
                .try_into()
                .map_err(|_| DecodeError::BytesInvalid("native IL package offset width".into()))?;
            Ok(u32::from_le_bytes(word) as usize)
        };
        let first = offset(0)?;
        let second = offset(4)?;
        if first != 8
            || second < first
            || second > bytes.len()
            || second.saturating_sub(first) > MAX_NATIVE_SIGNED_IL_BYTES
        {
            return Err(DecodeError::BytesInvalid(
                "native IL package signed offset/budget".into(),
            ));
        }
        let signed = SignedInclusionListPq022::from_ssz_bytes(
            bytes
                .get(first..second)
                .ok_or_else(|| DecodeError::BytesInvalid("native IL signed slice".into()))?,
        )?;
        let material = NativeInclusionMaterial8288::from_ssz_bytes(
            bytes
                .get(second..)
                .ok_or_else(|| DecodeError::BytesInvalid("native IL material slice".into()))?,
        )?;
        Self::new(signed, material).map_err(DecodeError::BytesInvalid)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn package() -> NativeInclusionPackage8288 {
        // Structural independent EL codec vector, not a valid cryptographic proof.
        let vectors: serde_json::Value = serde_json::from_str(include_str!(
            "../../tests/fixtures/native-il-material/codec.json"
        ))
        .unwrap();
        let material: NativeInclusionMaterial8288 =
            serde_json::from_value(vectors[1]["material"].clone()).unwrap();
        let signed = SignedInclusionListPq022 {
            message: crate::InclusionList {
                transactions: material.decode().unwrap().transactions,
                ..Default::default()
            },
            signature: crate::XmssSignatureV022::empty(),
        };
        NativeInclusionPackage8288::new(signed, material).unwrap()
    }
    #[test]
    fn native_il_package_preserves_signature_original_scope_and_explicit_material_wire() {
        let package = package();
        let wire = package.as_ssz_bytes();
        let nested =
            ssz_types::VariableList::<NativeInclusionPackage8288, typenum::U16>::new(vec![
                package.clone(),
            ])
            .unwrap();
        assert_eq!(
            ssz_types::VariableList::<NativeInclusionPackage8288, typenum::U16>::from_ssz_bytes(
                &nested.as_ssz_bytes()
            )
            .unwrap(),
            nested
        );

        assert_eq!(
            NativeInclusionPackage8288::from_ssz_bytes(&wire).unwrap(),
            package
        );
        assert_eq!(
            serde_json::from_value::<NativeInclusionPackage8288>(
                serde_json::to_value(&package).unwrap()
            )
            .unwrap(),
            package
        );
        let mut subset = package.clone();
        subset.signed_inclusion_list.message.transactions = crate::ProgressiveTransactions::empty();
        assert!(subset.validate_scope().is_err());
        assert!(NativeInclusionPackage8288::from_ssz_bytes(&subset.as_ssz_bytes()).is_err());
    }
    #[test]
    fn native_il_package_checks_signed_part_before_unbounded_progressive_decode() {
        let package = package();
        let wire = package.as_ssz_bytes();
        for raw in [vec![], vec![0; 7], vec![0; MAX_NATIVE_IL_PACKAGE_BYTES + 1]] {
            assert!(NativeInclusionPackage8288::from_ssz_bytes(&raw).is_err());
        }
        for (offset, value) in [
            (0, 0_u32),
            (4, u32::MAX),
            (4, 7),
            (4, (8 + MAX_NATIVE_SIGNED_IL_BYTES + 1) as u32),
        ] {
            let mut bad = wire.clone();
            bad[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
            assert!(NativeInclusionPackage8288::from_ssz_bytes(&bad).is_err());
        }
    }
}
