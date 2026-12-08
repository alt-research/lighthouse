//! Public candidate/envelope recovery data, tied to the complete signing DB.
//! This is an operational journal, not a consensus schema or validation seal.
//! The caller must validate typed native plans before requesting signatures.
//! An immutable plan and manifest are fsynced and checkpointed before signing.
use crate::xmss_signer_v022::{Duty, FencedXmssSigner};
use ring::{
    digest,
    rand::{SecureRandom, SystemRandom},
};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, HashSet},
    fs::{self, File, OpenOptions},
    io::{Read, Write},
    path::{Path, PathBuf},
    sync::Arc,
};
use types::{ConsensusProfile, Hash256, Slot, XmssPublicKey};

pub const MAX_LIVE_BUILDER_PLANS: usize = 32;
pub const MAX_BUILDER_PLAN_BYTES: usize = 64 * 1024 * 1024;
pub const MAX_TOTAL_BUILDER_PLAN_BYTES: u64 = 256 * 1024 * 1024;
const MAX_MANIFEST_BYTES: usize = 64 * 1024;
const MAX_DIRECTORY_ENTRIES: usize = 512;
const VERSION: &str = "eth2030-native8288-builder-journal-v1";

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Identity {
    pub profile: ConsensusProfile,
    pub genesis_validators_root: Hash256,
    pub public_key: XmssPublicKey,
    pub chain_id: u64,
    pub builder_index: u64,
    pub fork_version: [u8; 4],
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PlanKind {
    Candidate,
    SelectedEnvelope,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PlanMetadata {
    pub kind: PlanKind,
    pub slot: Slot,
    pub parent_block_root: Hash256,
    pub bid_root: Hash256,
    pub bid_value_gwei: u64,
    pub beacon_block_root: Option<Hash256>,
}
impl PlanMetadata {
    fn validate(&self) -> Result<(), String> {
        if self.slot == Slot::new(0)
            || self.parent_block_root.is_zero()
            || self.bid_root.is_zero()
            || match self.kind {
                PlanKind::Candidate => self.beacon_block_root.is_some(),
                PlanKind::SelectedEnvelope => {
                    self.beacon_block_root.is_none_or(|root| root.is_zero())
                }
            }
        {
            return Err("invalid builder journal plan metadata".into());
        }
        Ok(())
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct PlanRecord {
    metadata: PlanMetadata,
    body_root: Hash256,
    bytes: u64,
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Manifest {
    version: String,
    identity: Identity,
    finalized_slot: Slot,
    plans: BTreeMap<Hash256, PlanRecord>,
}

/// A locally committed byte plan, not an EL/consensus validation token.
pub struct CommittedPlan {
    id: Hash256,
    record: PlanRecord,
    bytes: Arc<[u8]>,
}
impl CommittedPlan {
    pub fn id(&self) -> Hash256 {
        self.id
    }
    pub fn metadata(&self) -> &PlanMetadata {
        &self.record.metadata
    }
    pub fn bytes(&self) -> &[u8] {
        &self.bytes
    }
}

/// Borrow the existing fenced signer exclusively for the whole journal session.
/// No new key, signing DB or independent fence is initialized here.
pub struct BuilderJournal<'a> {
    signer: &'a mut FencedXmssSigner,
    directory: PathBuf,
    manifest: Manifest,
    root: Hash256,
}

fn hash(domain: &[u8], parts: &[&[u8]]) -> Hash256 {
    let mut context = digest::Context::new(&digest::SHA256);
    context.update(domain);
    for part in parts {
        context.update(part);
    }
    Hash256::from_slice(context.finish().as_ref())
}
fn hex(value: &[u8]) -> String {
    value.iter().map(|byte| format!("{byte:02x}")).collect()
}
fn real_directory(path: &Path) -> Result<(), String> {
    if !path.exists() {
        let mut builder = fs::DirBuilder::new();
        builder.recursive(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt;
            builder.mode(0o700);
        }
        builder.create(path).map_err(|error| error.to_string())?;
    }
    if !fs::symlink_metadata(path)
        .map_err(|error| error.to_string())?
        .file_type()
        .is_dir()
    {
        return Err("builder journal requires real directories".into());
    }
    Ok(())
}
fn read_bounded(path: &Path, limit: usize) -> Result<Vec<u8>, String> {
    let metadata = fs::symlink_metadata(path)
        .map_err(|error| format!("builder journal missing data: {error}"))?;
    if !metadata.file_type().is_file() || metadata.len() > limit as u64 {
        return Err("builder journal file type/length mismatch".into());
    }
    let mut bytes = Vec::new();
    File::open(path)
        .map_err(|error| error.to_string())?
        .take(limit as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|error| error.to_string())?;
    if bytes.len() > limit {
        return Err("builder journal read limit".into());
    }
    Ok(bytes)
}
fn write_immutable(directory: &Path, name: &str, bytes: &[u8], limit: usize) -> Result<(), String> {
    if bytes.len() > limit {
        return Err("builder journal write limit".into());
    }
    let path = directory.join(name);
    if fs::symlink_metadata(&path).is_ok() {
        if read_bounded(&path, limit)? != bytes {
            return Err("builder journal immutable file differs".into());
        }
        // A prior attempt may have linked the complete file and then failed
        // its directory fsync. Retrying must still finish both durability steps.
        File::open(&path)
            .and_then(|file| file.sync_all())
            .map_err(|error| error.to_string())?;
        return File::open(directory)
            .and_then(|file| file.sync_all())
            .map_err(|error| error.to_string());
    }
    let mut nonce = [0; 16];
    SystemRandom::new()
        .fill(&mut nonce)
        .map_err(|_| "builder journal temporary name entropy")?;
    let temporary = directory.join(format!(".partial-{}", hex(&nonce)));
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file = options
        .open(&temporary)
        .map_err(|error| error.to_string())?;
    file.write_all(bytes)
        .and_then(|()| file.sync_all())
        .map_err(|error| error.to_string())?;
    // Link an already-fsynced file without replacing another writer's inode.
    match fs::hard_link(&temporary, &path) {
        Ok(()) => {}
        Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {
            if read_bounded(&path, limit)? != bytes {
                return Err("builder journal immutable collision".into());
            }
        }
        Err(error) => return Err(error.to_string()),
    }
    File::open(&path)
        .and_then(|file| file.sync_all())
        .map_err(|error| error.to_string())?;
    fs::remove_file(temporary).map_err(|error| error.to_string())?;
    File::open(directory)
        .and_then(|file| file.sync_all())
        .map_err(|error| error.to_string())
}
fn manifest_name(root: Hash256) -> String {
    format!("manifest-{}.json", hex(root.as_slice()))
}
fn body_name(root: Hash256) -> String {
    format!("payload-{}.bin", hex(root.as_slice()))
}
fn plan_id(identity: &Identity, record: &PlanRecord) -> Result<Hash256, String> {
    Ok(hash(
        b"eth2030 native builder plan id v1",
        &[
            &serde_json::to_vec(identity).map_err(|error| error.to_string())?,
            &serde_json::to_vec(record).map_err(|error| error.to_string())?,
        ],
    ))
}

impl<'a> BuilderJournal<'a> {
    pub fn open(
        root: &Path,
        identity: Identity,
        signer: &'a mut FencedXmssSigner,
    ) -> Result<Self, String> {
        if !identity.profile.requires_native_il_materials()
            || identity.chain_id == 0
            || identity.genesis_validators_root != signer.genesis_validators_root()
            || identity.public_key != signer.public_key()
            || identity.builder_index == types::consts::gloas::BUILDER_INDEX_SELF_BUILD
            || identity.fork_version == [0; 4]
        {
            return Err("builder journal signer/chain/profile binding differs".into());
        }
        real_directory(root)?;
        let chain_directory = root.join(hex(identity.genesis_validators_root.as_slice()));
        real_directory(&chain_directory)?;
        let directory = chain_directory.join(hex(identity.public_key.as_bytes()));
        real_directory(&directory)?;
        let current = signer
            .builder_journal_root()
            .map_err(|error| format!("builder journal history: {error:?}"))?;
        let (manifest, root) = if let Some(root) = current {
            let bytes = read_bounded(&directory.join(manifest_name(root)), MAX_MANIFEST_BYTES)?;
            if hash(b"eth2030 native builder manifest v1", &[&bytes]) != root {
                return Err("builder journal manifest hash differs from complete history".into());
            }
            let manifest: Manifest =
                serde_json::from_slice(&bytes).map_err(|error| error.to_string())?;
            if manifest.version != VERSION || manifest.identity != identity {
                return Err("builder journal manifest identity/version mismatch".into());
            }
            (manifest, root)
        } else {
            let manifest = Manifest {
                version: VERSION.into(),
                identity,
                finalized_slot: Slot::new(0),
                plans: BTreeMap::new(),
            };
            let bytes = serde_json::to_vec(&manifest).map_err(|error| error.to_string())?;
            let root = hash(b"eth2030 native builder manifest v1", &[&bytes]);
            write_immutable(&directory, &manifest_name(root), &bytes, MAX_MANIFEST_BYTES)?;
            signer
                .commit_builder_journal_root(None, root)
                .map_err(|error| {
                    format!("builder journal cannot initialize over used history: {error:?}")
                })?;
            (manifest, root)
        };
        let journal = Self {
            signer,
            directory,
            manifest,
            root,
        };
        journal.validate_manifest()?;
        // Verify every referenced body before touching unreferenced cache files.
        for id in journal.manifest.plans.keys() {
            let plan = journal.load(*id)?;
            File::open(journal.directory.join(body_name(plan.record.body_root)))
                .and_then(|file| file.sync_all())
                .map_err(|error| error.to_string())?;
        }
        journal.collect_unreferenced()?;
        Ok(journal)
    }

    fn validate_manifest(&self) -> Result<(), String> {
        if self.manifest.plans.len() > MAX_LIVE_BUILDER_PLANS {
            return Err("builder journal live plan limit".into());
        }
        let mut total = 0u64;
        for (id, record) in &self.manifest.plans {
            record.metadata.validate()?;
            if record.bytes == 0
                || record.bytes > MAX_BUILDER_PLAN_BYTES as u64
                || record.metadata.slot <= self.manifest.finalized_slot
                || *id != plan_id(&self.manifest.identity, record)?
            {
                return Err("builder journal plan descriptor mismatch".into());
            }
            total = total
                .checked_add(record.bytes)
                .ok_or("builder journal byte overflow")?;
        }
        if total > MAX_TOTAL_BUILDER_PLAN_BYTES {
            return Err("builder journal live byte limit".into());
        }
        Ok(())
    }
    fn check_checkpoint(&self) -> Result<(), String> {
        if self
            .signer
            .builder_journal_root()
            .map_err(|error| format!("builder journal history: {error:?}"))?
            != Some(self.root)
        {
            return Err("builder journal checkpoint changed".into());
        }
        Ok(())
    }
    pub fn root(&self) -> Hash256 {
        self.root
    }
    pub fn identity(&self) -> &Identity {
        &self.manifest.identity
    }
    pub fn plans(&self) -> impl Iterator<Item = (Hash256, &PlanMetadata)> {
        self.manifest
            .plans
            .iter()
            .map(|(id, record)| (*id, &record.metadata))
    }
    /// Logical retained bytes, including separate selected-envelope records.
    /// Used to reserve reveal capacity before accepting another candidate.
    pub fn live_plan_bytes(&self) -> u64 {
        self.manifest
            .plans
            .values()
            .map(|record| record.bytes)
            .sum()
    }
    pub fn load(&self, id: Hash256) -> Result<CommittedPlan, String> {
        self.check_checkpoint()?;
        let record = self
            .manifest
            .plans
            .get(&id)
            .ok_or("builder plan is not in committed manifest")?;
        let bytes = read_bounded(
            &self.directory.join(body_name(record.body_root)),
            MAX_BUILDER_PLAN_BYTES,
        )?;
        if bytes.len() as u64 != record.bytes
            || hash(b"eth2030 native builder body v1", &[&bytes]) != record.body_root
        {
            return Err("builder journal body hash/length mismatch".into());
        }
        Ok(CommittedPlan {
            id,
            record: record.clone(),
            bytes: bytes.into(),
        })
    }
    fn commit(&mut self, next: Manifest) -> Result<(), String> {
        self.check_checkpoint()?;
        let bytes = serde_json::to_vec(&next).map_err(|error| error.to_string())?;
        let root = hash(b"eth2030 native builder manifest v1", &[&bytes]);
        write_immutable(
            &self.directory,
            &manifest_name(root),
            &bytes,
            MAX_MANIFEST_BYTES,
        )?;
        self.signer
            .commit_builder_journal_root(Some(self.root), root)
            .map_err(|error| format!("builder journal checkpoint refused: {error:?}"))?;
        self.manifest = next;
        self.root = root;
        self.collect_unreferenced()
    }
    pub fn put(&mut self, metadata: PlanMetadata, bytes: &[u8]) -> Result<CommittedPlan, String> {
        metadata.validate()?;
        if bytes.is_empty()
            || bytes.len() > MAX_BUILDER_PLAN_BYTES
            || metadata.slot <= self.manifest.finalized_slot
        {
            return Err("builder journal plan bytes/slot limit".into());
        }
        let record = PlanRecord {
            metadata,
            body_root: hash(b"eth2030 native builder body v1", &[bytes]),
            bytes: bytes.len() as u64,
        };
        let id = plan_id(&self.manifest.identity, &record)?;
        if self.manifest.plans.contains_key(&id) {
            return self.load(id);
        }
        if self.manifest.plans.len() >= MAX_LIVE_BUILDER_PLANS
            || self
                .manifest
                .plans
                .values()
                .try_fold(record.bytes, |sum, r| sum.checked_add(r.bytes))
                .is_none_or(|total| total > MAX_TOTAL_BUILDER_PLAN_BYTES)
        {
            return Err("builder journal live cache full".into());
        }
        self.check_checkpoint()?;
        write_immutable(
            &self.directory,
            &body_name(record.body_root),
            bytes,
            MAX_BUILDER_PLAN_BYTES,
        )?;
        let mut next = self.manifest.clone();
        next.plans.insert(id, record);
        self.commit(next)?;
        self.load(id)
    }
    /// Only a locally validated actual finalized checkpoint may drive this
    /// operation. It never prunes SQL signing history or the independent fence.
    pub fn prune_finalized(&mut self, finalized: Slot) -> Result<(), String> {
        if finalized < self.manifest.finalized_slot {
            return Err("builder journal finality regressed".into());
        }
        if finalized == self.manifest.finalized_slot {
            return self.check_checkpoint();
        }
        let mut next = self.manifest.clone();
        next.finalized_slot = finalized;
        next.plans
            .retain(|_, record| record.metadata.slot > finalized);
        self.commit(next)
    }
    /// Derive identities independently of signing roots. A new bid at the same
    /// slot/parent needs a new value; changing an already journaled claim/root
    /// cannot reuse its reserved leaf. Exact restored retries reuse the leaf.
    pub fn sign_plan(
        &self,
        plan: &CommittedPlan,
        duty: Duty,
        signing_root: Hash256,
    ) -> Result<types::XmssSignatureV022, String> {
        self.check_checkpoint()?;
        if self.manifest.plans.get(&plan.id) != Some(&plan.record) {
            return Err("builder signing plan is not retained".into());
        }
        let metadata = &plan.record.metadata;
        let object = match (metadata.kind, duty) {
            (PlanKind::Candidate, Duty::ExecutionPayloadBid) => hash(
                b"eth2030 native builder bid object v1",
                &[
                    &metadata.slot.as_u64().to_le_bytes(),
                    metadata.parent_block_root.as_slice(),
                    &self.manifest.identity.builder_index.to_le_bytes(),
                    &metadata.bid_value_gwei.to_le_bytes(),
                ],
            ),
            (PlanKind::Candidate, Duty::NativeILCoverage8288) => metadata.bid_root,
            (PlanKind::SelectedEnvelope, Duty::ExecutionPayloadEnvelope) => metadata
                .beacon_block_root
                .ok_or("selected envelope block root missing")?,
            _ => return Err("builder journal plan cannot sign this duty".into()),
        };
        self.signer
            .sign_duty(duty, object, signing_root)
            .map_err(|error| format!("builder durable signing refused: {error:?}"))
    }
    fn collect_unreferenced(&self) -> Result<(), String> {
        self.check_checkpoint()?;
        let keep: HashSet<_> = self
            .manifest
            .plans
            .values()
            .map(|record| body_name(record.body_root))
            .chain(std::iter::once(manifest_name(self.root)))
            .collect();
        let entries = fs::read_dir(&self.directory)
            .map_err(|error| error.to_string())?
            .take(MAX_DIRECTORY_ENTRIES + 1)
            .collect::<Result<Vec<_>, _>>()
            .map_err(|error| error.to_string())?;
        if entries.len() > MAX_DIRECTORY_ENTRIES {
            return Err("builder journal directory entry limit".into());
        }
        for entry in entries {
            let Some(name) = entry.file_name().to_str().map(str::to_owned) else {
                continue;
            };
            let owned = [
                ("payload-", ".bin", 64),
                ("manifest-", ".json", 64),
                (".partial-", "", 32),
            ]
            .iter()
            .any(|(prefix, suffix, width)| {
                name.strip_prefix(prefix)
                    .and_then(|rest| rest.strip_suffix(suffix))
                    .is_some_and(|part| {
                        part.len() == *width
                            && part
                                .bytes()
                                .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
                    })
            });
            if owned && !keep.contains(&name) {
                if !entry
                    .file_type()
                    .map_err(|error| error.to_string())?
                    .is_file()
                {
                    return Err("builder journal cache file is not regular".into());
                }
                fs::remove_file(entry.path()).map_err(|error| error.to_string())?;
            }
        }
        File::open(&self.directory)
            .and_then(|file| file.sync_all())
            .map_err(|error| error.to_string())
    }
}

#[cfg(test)]
mod tests;
