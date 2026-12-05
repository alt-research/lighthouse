//! Public, deterministic cross-client fixture. Never use this seed for a key.
//! One binding is signed once; the same PoP is valid for either contract role.
use xmss::{FAKE_CRYPTO, XmssSecretKey, registration};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    if FAKE_CRYPTO {
        return Err("registration fixture requires real leanXMSS".into());
    }
    let key = XmssSecretKey::from_seed(&[0x86; 32]);
    let pk = key.public_key();
    let bls = eth2_interop_keypairs::keypair(0).pk.serialize();
    let mut chain = [0; 32];
    let chain_suffix = chain.get_mut(24..).ok_or("chain suffix")?;
    chain_suffix.copy_from_slice(&1337u64.to_be_bytes());
    let message = registration::message(&chain, &bls, &pk);
    let signature = key.sign(&message, registration::REGISTRATION_LEAF)?;
    if !registration::verify_pop(&chain, &bls, &pk, &signature) {
        return Err("real SDK rejected registration fixture".into());
    }
    println!(
        "{}",
        serde_json::to_string_pretty(&serde_json::json!({
            "source": "ethereum/EIPs@edba685d7f9a99910c0b5bb5d8c99ffd58e9f56d",
            "sdk": "leanVM@17cb5cc6/bindings-0.19.2",
            "public_test_seed": hex::encode([0x86; 32]),
            "chain_id": hex::encode(chain),
            "bls_pubkey": hex::encode(bls),
            "xmss_pubkey": hex::encode(pk.as_bytes()),
            "message": hex::encode(message),
            "signature": hex::encode(signature.as_bytes()),
        "nonzero_leaf_signature": hex::encode(key.sign(&message, 1)?.as_bytes())
        }))?
    );
    Ok(())
}
