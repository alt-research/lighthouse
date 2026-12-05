mod attester_slashing;
mod proposer_slashing;

pub use attester_slashing::{
    AttesterSlashing, AttesterSlashingBase, AttesterSlashingEip8483, AttesterSlashingElectra,
    AttesterSlashingGloas, AttesterSlashingOnDisk, AttesterSlashingPq, AttesterSlashingRef,
    AttesterSlashingRefOnDisk,
};
pub use proposer_slashing::{ProposerSlashing, ProposerSlashingBase, ProposerSlashingPq};
