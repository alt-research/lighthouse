//! Authenticated SDK0.22 public-tree accelerator. It grants no signing-history
//! readiness: every production signer must separately restore its counter DB
//! and independently retained fence. No legacy cache fallback or regeneration.

use ring::hmac;
use serde::{Deserialize, Serialize};
use std::{
    fs::{self, File},
    io::{Read, Write},
    path::{Path, PathBuf},
};
use types::XmssPublicKey;
use xmss::v022::{MAX_CACHE_BYTES, SDK_REVISION, XmssSecretKey};

const MAGIC: &[u8; 8] = b"LHXM22\0\x01";
const PROFILE: &str = "sdk022-key-range-cache-v1";
const MAX_DESCRIPTOR: usize = 4096;
const TAG_BYTES: usize = 32;
const MAX_BYTES: usize = MAGIC.len() + 4 + MAX_DESCRIPTOR + MAX_CACHE_BYTES + TAG_BYTES;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Descriptor {
    profile: String,
    sdk_revision: String,
    public_key: XmssPublicKey,
    first_leaf: u32,
    last_leaf: u32,
}

fn cache_path(directory: &Path, public_key: XmssPublicKey) -> PathBuf {
    directory.join(format!("{public_key}.sdk022"))
}

fn mac_key(seed: &[u8; 32]) -> hmac::Key {
    let key = hmac::sign(
        &hmac::Key::new(hmac::HMAC_SHA256, seed),
        b"Lighthouse SDK0.22 key-range cache v1",
    );
    hmac::Key::new(hmac::HMAC_SHA256, key.as_ref())
}

pub fn write_new(
    directory: &Path,
    seed: &[u8; 32],
    key: &XmssSecretKey,
) -> Result<PathBuf, String> {
    let range = key.leaf_range();
    let descriptor = Descriptor {
        profile: PROFILE.into(),
        sdk_revision: SDK_REVISION.into(),
        public_key: key.public_key(),
        first_leaf: *range.start(),
        last_leaf: *range.end(),
    };
    let descriptor = serde_json::to_vec(&descriptor).map_err(|e| e.to_string())?;
    let cache = key.cache_to_bytes().map_err(|e| format!("{e:?}"))?;
    if XmssSecretKey::from_cache_bytes(seed, key.public_key(), range, &cache).is_none() {
        return Err("SDK0.22 cache does not belong to this seed/key/range".into());
    }
    let mut data = Vec::with_capacity(MAGIC.len() + 4 + descriptor.len() + cache.len() + TAG_BYTES);
    data.extend_from_slice(MAGIC);
    data.extend_from_slice(&(descriptor.len() as u32).to_le_bytes());
    data.extend_from_slice(&descriptor);
    data.extend_from_slice(&cache);
    let tag = hmac::sign(&mac_key(seed), &data);
    data.extend_from_slice(tag.as_ref());
    let mut temporary = tempfile::NamedTempFile::new_in(directory).map_err(|e| e.to_string())?;
    temporary.write_all(&data).map_err(|e| e.to_string())?;
    temporary.as_file().sync_all().map_err(|e| e.to_string())?;
    let path = cache_path(directory, key.public_key());
    temporary
        .persist_noclobber(&path)
        .map_err(|e| e.to_string())?;
    File::open(directory)
        .and_then(|directory| directory.sync_all())
        .map_err(|e| e.to_string())?;
    Ok(path)
}

pub fn load(
    directory: &Path,
    seed: &[u8; 32],
    expected: XmssPublicKey,
) -> Result<XmssSecretKey, String> {
    let path = cache_path(directory, expected);
    let metadata = fs::symlink_metadata(&path)
        .map_err(|e| format!("retained SDK0.22 material required: {e}"))?;
    if !metadata.is_file() || metadata.len() > MAX_BYTES as u64 {
        return Err("invalid SDK0.22 material file type or bound".into());
    }
    let mut data = Vec::with_capacity(metadata.len() as usize);
    File::open(&path)
        .and_then(|file| file.take(MAX_BYTES as u64 + 1).read_to_end(&mut data))
        .map_err(|e| e.to_string())?;
    if data.len() > MAX_BYTES
        || data.len() < MAGIC.len() + 4 + TAG_BYTES
        || &data[..MAGIC.len()] != MAGIC
    {
        return Err("invalid SDK0.22 material framing".into());
    }
    let (authenticated, tag) = data.split_at(data.len() - TAG_BYTES);
    hmac::verify(&mac_key(seed), authenticated, tag)
        .map_err(|_| "SDK0.22 material seed/authentication mismatch".to_string())?;
    let length = u32::from_le_bytes([
        authenticated[8],
        authenticated[9],
        authenticated[10],
        authenticated[11],
    ]) as usize;
    if length > MAX_DESCRIPTOR || length > authenticated.len() - 12 {
        return Err("invalid SDK0.22 material descriptor length".into());
    }
    let (descriptor, cache) = authenticated[12..].split_at(length);
    let descriptor: Descriptor = serde_json::from_slice(descriptor)
        .map_err(|e| format!("invalid SDK0.22 material descriptor: {e}"))?;
    if descriptor.profile != PROFILE
        || descriptor.sdk_revision != SDK_REVISION
        || descriptor.public_key != expected
        || descriptor.first_leaf > descriptor.last_leaf
        || expected.as_bytes() == &[0; 32]
    {
        return Err("SDK0.22 material identity/profile/range mismatch".into());
    }
    XmssSecretKey::from_cache_bytes(
        seed,
        expected,
        descriptor.first_leaf..=descriptor.last_leaf,
        cache,
    )
    .ok_or_else(|| "SDK0.22 cache failed native key/range validation".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_material_authenticates_exact_seed_key_range_and_refuses_overwrite() {
        let directory = tempfile::tempdir().unwrap();
        let seed = [0xc1; 32];
        let key = XmssSecretKey::from_pruned_seed(&seed, 42..=60).unwrap();
        let path = write_new(directory.path(), &seed, &key).unwrap();
        let restored = load(directory.path(), &seed, key.public_key()).unwrap();
        assert_eq!(restored.public_key(), key.public_key());
        assert_eq!(restored.leaf_range(), 42..=60);
        assert!(load(directory.path(), &[0xc2; 32], key.public_key()).is_err());
        let wrong_key = XmssSecretKey::from_pruned_seed(&seed, 42..=61).unwrap();
        assert!(load(directory.path(), &seed, wrong_key.public_key()).is_err());
        assert!(write_new(directory.path(), &seed, &key).is_err());
        assert!(write_new(directory.path(), &[0xc2; 32], &key).is_err());
        let original = fs::read(&path).unwrap();
        for position in [0, 8, 12, original.len() / 2, original.len() - 1] {
            let mut bad = original.clone();
            bad[position] ^= 1;
            fs::write(&path, bad).unwrap();
            assert!(load(directory.path(), &seed, key.public_key()).is_err());
        }
        fs::write(&path, &original).unwrap();
        assert!(load(directory.path(), &seed, key.public_key()).is_ok());
    }

    #[test]
    fn authenticated_descriptor_cannot_change_profile_sdk_identity_or_leaf_range() {
        let directory = tempfile::tempdir().unwrap();
        let seed = [0xc6; 32];
        let key = XmssSecretKey::from_pruned_seed(&seed, 71..=79).unwrap();
        let path = write_new(directory.path(), &seed, &key).unwrap();
        let original = fs::read(&path).unwrap();
        let length = u32::from_le_bytes(original[8..12].try_into().unwrap()) as usize;
        let descriptor: serde_json::Value =
            serde_json::from_slice(&original[12..12 + length]).unwrap();
        let cache = &original[12 + length..original.len() - TAG_BYTES];
        for (field, value) in [
            ("profile", serde_json::json!("historical-cache")),
            ("sdk_revision", serde_json::json!("17cb5cc6")),
            (
                "public_key",
                serde_json::json!(types::XmssPublicKey::from([0; 32])),
            ),
            ("first_leaf", serde_json::json!(72)),
            ("last_leaf", serde_json::json!(78)),
            ("last_leaf", serde_json::json!(1u64 << 32)),
        ] {
            let mut changed = descriptor.clone();
            changed[field] = value;
            let encoded = serde_json::to_vec(&changed).unwrap();
            let mut data = MAGIC.to_vec();
            data.extend_from_slice(&(encoded.len() as u32).to_le_bytes());
            data.extend_from_slice(&encoded);
            data.extend_from_slice(cache);
            let tag = hmac::sign(&mac_key(&seed), &data);
            data.extend_from_slice(tag.as_ref());
            fs::write(&path, data).unwrap();
            assert!(
                load(directory.path(), &seed, key.public_key()).is_err(),
                "{field} must remain bound after a valid MAC"
            );
        }
        fs::write(path, original).unwrap();
        assert!(load(directory.path(), &seed, key.public_key()).is_ok());
    }

    #[test]
    fn missing_malformed_or_historical_material_never_generates_a_key() {
        let directory = tempfile::tempdir().unwrap();
        let seed = [0xc3; 32];
        let key = XmssSecretKey::from_pruned_seed(&seed, 7..=10).unwrap();
        assert!(load(directory.path(), &seed, key.public_key()).is_err());
        assert_eq!(fs::read_dir(directory.path()).unwrap().count(), 0);
        let path = cache_path(directory.path(), key.public_key());
        for raw in [
            vec![],
            b"LHXMSS\0\x02historical-cache".to_vec(),
            vec![0; 31],
        ] {
            fs::write(&path, raw).unwrap();
            assert!(load(directory.path(), &seed, key.public_key()).is_err());
        }
        let file = File::create(&path).unwrap();
        file.set_len(MAX_BYTES as u64 + 1).unwrap();
        assert!(load(directory.path(), &seed, key.public_key()).is_err());
    }

    #[test]
    fn actual_sdk_last_u32_leaf_survives_material_restore_and_verifies() {
        let directory = tempfile::tempdir().unwrap();
        let seed = [0xc4; 32];
        let key = XmssSecretKey::from_pruned_seed(&seed, u32::MAX - 1..=u32::MAX).unwrap();
        write_new(directory.path(), &seed, &key).unwrap();
        let restored = load(directory.path(), &seed, key.public_key()).unwrap();
        let message = [0xc5; 32];
        let signature = restored.sign(&message, u32::MAX).unwrap();
        assert_eq!(signature.leaf_index(), u32::MAX);
        assert!(xmss::v022::verify_at(
            &key.public_key(),
            u32::MAX,
            &message,
            &signature
        ));
    }
}
