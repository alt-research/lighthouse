//! Native upgrades for consensus-specs 2f2bf7128c. Each target has a distinct
//! runtime type. Only temporary calculation views reuse historical helpers;
//! their encoding, root and fork selector are never stored as current state.
use types::profiles::heze_pq::{BeaconStateEip8483Wire, BeaconStateHezeWire};
use types::{BeaconState, BeaconStateError, ChainSpec, ConsensusProfile, EthSpec};

fn require_current(spec: &ChainSpec) -> Result<(), BeaconStateError> {
    if !spec.consensus_profile.is_historical() {
        Ok(())
    } else {
        Err(BeaconStateError::IncorrectStateVariant)
    }
}

pub fn upgrade_to_heze<E: EthSpec>(
    state: &mut BeaconState<E>,
    spec: &ChainSpec,
) -> Result<(), BeaconStateError> {
    require_current(spec)?;
    let wire = super::heze_pq_profile::upgrade_to_heze(state.as_gloas()?, spec.heze_fork_version);
    if spec.consensus_profile.is_integrated_heze() {
        // Both field transformations are one fork. Preserve the original Gloas
        // predecessor version and bid commitment, not an intermediate Heze fork.
        let previous_version = wire.fork.previous_version;
        let mut registered =
            super::heze_pq_profile::upgrade_to_eip8483(&wire, spec.heze_fork_version);
        registered.fork.previous_version = previous_version;
        *state = BeaconState::Eip8483Current(registered.into());
    } else {
        *state = BeaconState::HezeCurrent(wire.into());
    }
    Ok(())
}

pub fn upgrade_to_eip8483<E: EthSpec>(
    state: &mut BeaconState<E>,
    spec: &ChainSpec,
) -> Result<(), BeaconStateError> {
    if spec.consensus_profile != ConsensusProfile::Heze2f2bf712 {
        return Err(BeaconStateError::IncorrectStateVariant);
    }
    let pre = BeaconStateHezeWire::from(state.as_hezecurrent()?);
    let wire = super::heze_pq_profile::upgrade_to_eip8483(&pre, spec.eip8483_fork_version);
    *state = BeaconState::Eip8483Current(wire.into());
    Ok(())
}

pub fn upgrade_to_pq<E: EthSpec>(
    state: &mut BeaconState<E>,
    spec: &ChainSpec,
) -> Result<(), BeaconStateError> {
    require_current(spec)?;
    let pre = BeaconStateEip8483Wire::from(state.as_eip8483current()?);
    let wire = super::heze_pq_profile::upgrade_to_pq(&pre, spec)?;
    let current: types::BeaconStatePqCurrent<E> = wire.into();
    *state = if spec.consensus_profile.is_pq022() {
        BeaconState::Pq022(current.into_pq022_genesis(spec)?)
    } else {
        BeaconState::PqCurrent(current)
    };
    Ok(())
}
