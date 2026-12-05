//! Native upgrades for consensus-specs 2f2bf7128c. Each target has a distinct
//! runtime type. Only temporary calculation views reuse historical helpers;
//! their encoding, root and fork selector are never stored as current state.
use types::profiles::heze_pq::{BeaconStateEip8483Wire, BeaconStateHezeWire};
use types::{BeaconState, BeaconStateError, ChainSpec, ConsensusProfile, EthSpec};

fn require_current(spec: &ChainSpec) -> Result<(), BeaconStateError> {
    if spec.consensus_profile == ConsensusProfile::Heze2f2bf712 {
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
    *state = BeaconState::HezeCurrent(wire.into());
    Ok(())
}

pub fn upgrade_to_eip8483<E: EthSpec>(
    state: &mut BeaconState<E>,
    spec: &ChainSpec,
) -> Result<(), BeaconStateError> {
    require_current(spec)?;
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
    *state = BeaconState::PqCurrent(wire.into());
    Ok(())
}
