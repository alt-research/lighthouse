//! EIP-8483 edba685d7f registration PoP. The contract binds the BLS key,
//! XMSS key and uint256 chain ID; role and VRF root are deliberately absent.
//! Signing callers must reserve leaf zero in permanent history first.

use crate::{XmssPublicKey, XmssSignature, verify};
use alloy_primitives::keccak256;

pub const REGISTRATION_LEAF: u32 = 0;

pub fn message(chain_id: &[u8; 32], bls_pubkey: &[u8; 48], xmss: &XmssPublicKey) -> [u8; 32] {
    let domain = keccak256(b"leanXMSS registration proof of possession v1");
    let mut input = Vec::with_capacity(144);
    input.extend_from_slice(domain.as_slice());
    input.extend_from_slice(chain_id);
    input.extend_from_slice(bls_pubkey);
    input.extend_from_slice(xmss.as_bytes());
    keccak256(input).0
}

pub fn verify_pop(
    chain_id: &[u8; 32],
    bls_pubkey: &[u8; 48],
    xmss: &XmssPublicKey,
    signature: &XmssSignature,
) -> bool {
    verify(
        xmss,
        REGISTRATION_LEAF,
        &message(chain_id, bls_pubkey, xmss),
        signature,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::XmssSecretKey;

    #[test]
    fn binds_exact_chain_bls_xmss_and_leaf_zero() {
        // One fresh public test key signs exactly one message at leaf zero.
        let key = XmssSecretKey::from_seed(&[0x84; 32]);
        let public_key = key.public_key();
        let chain_id = [0x37; 32];
        let bls = [0x48; 48];
        let msg = message(&chain_id, &bls, &public_key);
        let signature = key.sign(&msg, REGISTRATION_LEAF).unwrap();
        assert!(verify_pop(&chain_id, &bls, &public_key, &signature));
        assert!(!verify_pop(&[0x38; 32], &bls, &public_key, &signature));
        assert!(!verify_pop(&chain_id, &[0x49; 48], &public_key, &signature));
        let other_key = XmssSecretKey::from_seed(&[0x85; 32]);
        assert!(!verify_pop(
            &chain_id,
            &bls,
            &other_key.public_key(),
            &signature
        ));
        // A different leaf signs the same message; no one-time key is reused.
        let nonzero_leaf = key.sign(&msg, 1).unwrap();
        assert!(crate::verify(&public_key, 1, &msg, &nonzero_leaf));
        assert!(!verify_pop(&chain_id, &bls, &public_key, &nonzero_leaf));
    }
}

#[cfg(test)]
mod frozen_contract_fixture {
    use super::*;

    #[test]
    fn shared_real_evm_fixture_matches_sdk_and_domain() {
        let fixture: serde_json::Value = serde_json::from_str(include_str!(
            "../test_vectors/registration-pop-edba685d.json"
        ))
        .unwrap();
        let bytes = |name: &str| hex::decode(fixture[name].as_str().unwrap()).unwrap();
        let chain: [u8; 32] = bytes("chain_id").try_into().unwrap();
        let bls: [u8; 48] = bytes("bls_pubkey").try_into().unwrap();
        let key = XmssPublicKey::from_bytes(&bytes("xmss_pubkey")).unwrap();
        let signature = XmssSignature::from_bytes(&bytes("signature")).unwrap();
        assert_eq!(message(&chain, &bls, &key).as_slice(), bytes("message"));
        // Fake builds must never bless a real EVM fixture using fake crypto.
        assert_eq!(
            verify_pop(&chain, &bls, &key, &signature),
            !crate::FAKE_CRYPTO
        );
        let other_leaf = XmssSignature::from_bytes(&bytes("nonzero_leaf_signature")).unwrap();
        assert_eq!(
            crate::verify(&key, 1, &message(&chain, &bls, &key), &other_leaf),
            !crate::FAKE_CRYPTO
        );
        assert!(!verify_pop(&chain, &bls, &key, &other_leaf));
    }
}
