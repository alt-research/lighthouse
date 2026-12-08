//! Native SDK0.22 key-global signing. Historical caches, slot-leaf derivation
//! and history initialization never enter this module's production path.
use super::{Error, LighthouseValidatorStore};
use bls::PublicKeyBytes;
use signing_method::SigningMethod;
use slashing_protection::{
    xmss_fence_v022::{Binding, FileCounterFence},
    xmss_material_v022,
    xmss_signer_v022::{Duty, FencedXmssSigner},
};
use slot_clock::SlotClock;
use std::sync::Arc;
use types::{AttestationData, BeaconBlockHeader, EthSpec, Hash256, Slot};
use validator_store::DutyValidity;

pub(super) enum NativeSigningRequest {
    Block {
        header: BeaconBlockHeader,
        domain: Hash256,
    },
    Attestation {
        data: AttestationData,
        domain: Hash256,
    },
    Duty {
        duty: Duty,
        object_id: Hash256,
        signing_root: Hash256,
    },
}

impl<T: SlotClock + 'static, E: EthSpec> LighthouseValidatorStore<T, E> {
    pub(super) async fn prepare_pq022_key(
        &self,
        pubkey: PublicKeyBytes,
        method: Arc<SigningMethod>,
    ) -> Result<(), Error> {
        let material_dir =
            self.pq_keys.native_material_dir.clone().ok_or_else(|| {
                Error::Middleware("SDK0.22 material directory is required".into())
            })?;
        let fence_dir = self.pq_keys.native_fence_dir.clone().ok_or_else(|| {
            Error::Middleware("independent SDK0.22 fence directory is required".into())
        })?;
        let database = self.slashing_protection.clone();
        let genesis = self.genesis_validators_root;
        let changed = Arc::clone(&self.pq_keys.xmss_keys_changed);
        self.with_local_pq_key(pubkey, method, move |key, local| {
            let identity = local.identity.ok_or_else(|| Error::Middleware("SDK0.22 requires an explicit PQ keystore; historical BLS seed derivation is not a native identity".into()))?;
            let mut session = key.native_signer.lock();
            if session.is_none() {
                let material = xmss_material_v022::load(&material_dir, local.seeds.xmss_seed(), identity.xmss_public_key())
                    .map_err(Error::Middleware)?;
                identity.check_derived_public_key(material.public_key()).map_err(|e| Error::Middleware(format!("native PQ keystore: {e:?}")))?;
                let range = material.leaf_range();
                let binding = Binding { genesis_validators_root: genesis, public_key: material.public_key(), first_leaf: *range.start(), last_leaf: *range.end() };
                let directory = fence_dir.join(format!("{}", material.public_key()));
                let fence = FileCounterFence::open(&directory, binding).map_err(Error::Middleware)?;
                let signer = FencedXmssSigner::open(database, material, genesis, fence)
                    .map_err(|e| Error::Middleware(format!("SDK0.22 complete history/fence refused: {e:?}")))?;
                if key.verified_public_key.set(signer.public_key()).is_err()
                    && key.verified_public_key.get()!=Some(&signer.public_key()) {
                    return Err(Error::Middleware("native key identity conflicts with prior prepared material".into()));
                }
                *session = Some(Arc::new(signer));
            }
            key.mark_xmss_ready(&changed);
            Ok(())
        }).await
    }

    /// Fail startup when any configured native key has missing/incomplete history
    /// or a mismatched/missing/locked fence. Preparation never initializes history.
    pub async fn prepare_native_startup(&self, pubkeys: Vec<PublicKeyBytes>) -> Result<(), String> {
        if !self.spec.consensus_profile.is_pq022() {
            return Err("native startup requires the explicit SDK0.22 genesis profile".into());
        }
        for pubkey in pubkeys {
            let method = self
                .doppelganger_bypassed_signing_method(pubkey)
                .map_err(|e| format!("native signing method unavailable for {pubkey}: {e:?}"))?;
            self.prepare_pq022_key(pubkey, method)
                .await
                .map_err(|e| format!("native signer startup refused for {pubkey}: {e:?}"))?;
        }
        Ok(())
    }

    pub(super) async fn sign_pq022(
        &self,
        pubkey: PublicKeyBytes,
        request: NativeSigningRequest,
        validity: DutyValidity,
    ) -> Result<types::XmssSignatureV022, Error> {
        if !self.spec.consensus_profile.is_pq022() {
            return Err(Error::Middleware(
                "SDK0.22 signer requires its explicit genesis profile".into(),
            ));
        }
        validity.check(&self.slot_clock)?;
        let method = self.doppelganger_checked_signing_method(pubkey)?;
        let clock = self.slot_clock.clone();
        self.with_local_pq_key_at(pubkey, method, Some(validity), move |key, local| {
            let identity = local
                .identity
                .ok_or_else(|| Error::Middleware("native PQ identity required".into()))?;
            let session = key.native_signer.lock().as_ref().cloned().ok_or_else(|| {
                Error::Middleware(
                    "native signer was not prepared with complete retained history/fence".into(),
                )
            })?;
            identity
                .check_derived_public_key(session.public_key())
                .map_err(|e| Error::Middleware(format!("native signer identity: {e:?}")))?;
            validity.check(&clock)?;
            let signature = match request {
                NativeSigningRequest::Block { header, domain } => {
                    session.sign_block(&header, domain)
                }
                NativeSigningRequest::Attestation { data, domain } => {
                    session.sign_attestation(&data, domain)
                }
                NativeSigningRequest::Duty {
                    duty,
                    object_id,
                    signing_root,
                } => session.sign_duty(duty, object_id, signing_root),
            }
            .map_err(|e| Error::Middleware(format!("native fenced signing refused: {e:?}")))?;
            // An expired response is discarded; the committed leaf/fence stays burned.
            validity.check(&clock)?;
            Ok(signature)
        })
        .await
    }
}

/// A duty identity is independent of its signing root, so a conflicting retry
/// cannot reuse a reserved leaf. The purpose tag separates duty families.
pub(super) fn slot_object(slot: Slot) -> Hash256 {
    let mut bytes = [0; 32];
    bytes[..8].copy_from_slice(&slot.as_u64().to_le_bytes());
    bytes[31] = 1;
    Hash256::from(bytes)
}

/// Reorg-aware duty identity: preferences may change when the dependent root changes.
pub(super) fn dependent_slot_object(slot: Slot, dependent_root: Hash256) -> Hash256 {
    let mut input = [0; 64];
    input[..8].copy_from_slice(&slot.as_u64().to_le_bytes());
    input[32..].copy_from_slice(dependent_root.as_slice());
    Hash256::from_slice(ring::digest::digest(&ring::digest::SHA256, &input).as_ref())
}
