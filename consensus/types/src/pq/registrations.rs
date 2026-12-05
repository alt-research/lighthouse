//! EIP-8483 opaque material registered before the PQ migration.
use crate::{Address, ForkName};
use alloy_primitives::FixedBytes;
use bls::PublicKeyBytes;
use context_deserialize::context_deserialize;
use serde::{Deserialize, Serialize};
use ssz_derive::{Decode, Encode};
use tree_hash_derive::TreeHash;
#[cfg_attr(feature = "arbitrary", derive(arbitrary::Arbitrary))]
#[context_deserialize(ForkName)]
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, Encode, Decode, TreeHash)]
pub struct ValidatorPqRegistration {
    #[serde(with = "serde_utils::quoted_u64")]
    pub validator_index: u64,
    pub pq_data: FixedBytes<64>,
}
#[cfg_attr(feature = "arbitrary", derive(arbitrary::Arbitrary))]
#[context_deserialize(ForkName)]
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, Encode, Decode, TreeHash)]
pub struct BuilderPqRegistration {
    pub builder_pubkey: PublicKeyBytes,
    pub pq_data: FixedBytes<32>,
}
#[cfg_attr(feature = "arbitrary", derive(arbitrary::Arbitrary))]
#[context_deserialize(ForkName)]
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, Encode, Decode, TreeHash)]
pub struct ValidatorPqRegistrationRequest {
    pub source_address: Address,
    pub validator_pubkey: PublicKeyBytes,
    pub pq_data: FixedBytes<64>,
}
#[cfg_attr(feature = "arbitrary", derive(arbitrary::Arbitrary))]
#[context_deserialize(ForkName)]
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, Encode, Decode, TreeHash)]
pub struct BuilderPqRegistrationRequest {
    pub source_address: Address,
    pub builder_pubkey: PublicKeyBytes,
    pub pq_data: FixedBytes<32>,
}

// Both pinned EIP-8483 revisions use these exact admission/cleanup rules.
// Their state layouts and request-list bounds remain separately typed.
macro_rules! registration_state {
    ($state:ident) => {
        impl<E: crate::EthSpec> crate::$state<E> {
            /// EIP-8483 registration admission. Invalid execution requests are ignored.
            /// The BLS key is compared in full, independently of lookup-cache identities.
            pub fn process_validator_pq_registration_request(
                &mut self,
                request: &ValidatorPqRegistrationRequest,
                spec: &crate::ChainSpec,
            ) -> Result<(), crate::BeaconStateError> {
                let Some(index) = self
                    .validators
                    .iter()
                    .position(|v| v.bls_pubkey() == &request.validator_pubkey)
                else {
                    return Ok(());
                };
                let validator = self
                    .validators
                    .get(index)
                    .ok_or(crate::BeaconStateError::UnknownValidator(index))?;
                if validator.exit_epoch != spec.far_future_epoch
                    || !validator.has_compounding_withdrawal_credential(spec)
                    || validator.withdrawal_credentials.as_slice().get(12..)
                        != Some(request.source_address.as_slice())
                {
                    return Ok(());
                }
                // This check precedes overwrite, including the requester's existing record.
                // A repeated XMSS key cannot change only its VRF root.
                if self.validator_pq_registrations.iter().any(|r| {
                    r.pq_data.as_slice().first_chunk::<32>()
                        == request.pq_data.as_slice().first_chunk::<32>()
                }) {
                    return Ok(());
                }
                let existing = self
                    .validator_pq_registrations
                    .iter()
                    .position(|r| r.validator_index == index as u64);
                if let Some(existing) = existing {
                    self.validator_pq_registrations
                        .get_mut(existing)
                        .ok_or(crate::BeaconStateError::InvalidPqRegistration)?
                        .pq_data = request.pq_data;
                } else {
                    self.validator_pq_registrations
                        .push(ValidatorPqRegistration {
                            validator_index: index as u64,
                            pq_data: request.pq_data,
                        })?;
                }
                Ok(())
            }

            pub fn process_builder_pq_registration_request(
                &mut self,
                request: &BuilderPqRegistrationRequest,
                spec: &crate::ChainSpec,
            ) -> Result<(), crate::BeaconStateError> {
                let Some(builder) = self
                    .builders
                    .iter()
                    .find(|b| b.bls_pubkey() == &request.builder_pubkey)
                else {
                    return Ok(());
                };
                if builder.withdrawable_epoch != spec.far_future_epoch
                    || builder.execution_address != request.source_address
                {
                    return Ok(());
                }
                if self
                    .builder_pq_registrations
                    .iter()
                    .any(|r| r.pq_data == request.pq_data)
                {
                    return Ok(());
                }
                let existing = self
                    .builder_pq_registrations
                    .iter()
                    .position(|r| r.builder_pubkey == request.builder_pubkey);
                if let Some(existing) = existing {
                    self.builder_pq_registrations
                        .get_mut(existing)
                        .ok_or(crate::BeaconStateError::InvalidPqRegistration)?
                        .pq_data = request.pq_data;
                } else {
                    self.builder_pq_registrations.push(BuilderPqRegistration {
                        builder_pubkey: request.builder_pubkey,
                        pq_data: request.pq_data,
                    })?;
                }
                Ok(())
            }

            pub fn remove_validator_pq_registration(
                &mut self,
                index: u64,
            ) -> Result<(), crate::BeaconStateError> {
                self.validator_pq_registrations = milhouse::ProgressiveList::try_from_iter(
                    self.validator_pq_registrations
                        .iter()
                        .filter(|r| r.validator_index != index)
                        .cloned(),
                )?;
                Ok(())
            }

            pub fn remove_builder_pq_registration(
                &mut self,
                key: &PublicKeyBytes,
            ) -> Result<(), crate::BeaconStateError> {
                self.builder_pq_registrations = milhouse::ProgressiveList::try_from_iter(
                    self.builder_pq_registrations
                        .iter()
                        .filter(|r| &r.builder_pubkey != key)
                        .cloned(),
                )?;
                Ok(())
            }
        }
    };
}
registration_state!(BeaconStateEip8483);
registration_state!(BeaconStateEip8483Current);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        BeaconStateEip8483, Builder, ChainSpec, EthSpec, Hash256, LegacyBuilder, LegacyValidator,
        MinimalEthSpec, Validator, test_utils::test_arbitrary_instance,
    };
    use milhouse::ProgressiveList;
    use ssz::{Decode, Encode};

    fn setup() -> (
        BeaconStateEip8483<MinimalEthSpec>,
        ChainSpec,
        PublicKeyBytes,
        Address,
    ) {
        let spec = MinimalEthSpec::default_spec();
        let key = PublicKeyBytes::deserialize(&[17; 48]).unwrap();
        let address = Address::from([18; 20]);
        let mut credentials = [0; 32];
        credentials[0] = spec.compounding_withdrawal_prefix_byte;
        credentials[12..].copy_from_slice(address.as_slice());
        let mut validator: Validator = test_arbitrary_instance();
        validator.withdrawal_credentials = Hash256::from(credentials);
        validator.exit_epoch = spec.far_future_epoch;
        let mut builder: Builder = test_arbitrary_instance();
        builder.withdrawable_epoch = spec.far_future_epoch;
        builder.execution_address = address;
        let mut state: BeaconStateEip8483<MinimalEthSpec> = test_arbitrary_instance();
        state.validators =
            ProgressiveList::try_from_iter([LegacyValidator::new(key, validator)]).unwrap();
        state.builders =
            ProgressiveList::try_from_iter([LegacyBuilder::new(key, builder)]).unwrap();
        state.validator_pq_registrations = ProgressiveList::empty();
        state.builder_pq_registrations = ProgressiveList::empty();
        (state, spec, key, address)
    }

    #[test]
    fn request_wire_records_retain_complete_bls_keys() {
        let validator = ValidatorPqRegistrationRequest {
            source_address: Address::from([1; 20]),
            validator_pubkey: PublicKeyBytes::deserialize(&[2; 48]).unwrap(),
            pq_data: FixedBytes::from([3; 64]),
        };
        let builder = BuilderPqRegistrationRequest {
            source_address: validator.source_address,
            builder_pubkey: validator.validator_pubkey,
            pq_data: FixedBytes::from([4; 32]),
        };
        assert_eq!(validator.as_ssz_bytes().len(), 132);
        assert_eq!(builder.as_ssz_bytes().len(), 100);
        assert_eq!(
            ValidatorPqRegistrationRequest::from_ssz_bytes(&validator.as_ssz_bytes()).unwrap(),
            validator
        );
        assert_eq!(
            BuilderPqRegistrationRequest::from_ssz_bytes(&builder.as_ssz_bytes()).unwrap(),
            builder
        );
    }

    #[test]
    fn validator_admission_authorization_and_unique_key_before_overwrite() {
        let (mut state, spec, key, address) = setup();
        let mut request = ValidatorPqRegistrationRequest {
            source_address: address,
            validator_pubkey: key,
            pq_data: FixedBytes::from([3; 64]),
        };
        for prefix in [0, 1] {
            state
                .validators
                .get_mut(0)
                .unwrap()
                .withdrawal_credentials
                .0[0] = prefix;
            state
                .process_validator_pq_registration_request(&request, &spec)
                .unwrap();
            assert!(state.validator_pq_registrations.is_empty());
        }
        state
            .validators
            .get_mut(0)
            .unwrap()
            .withdrawal_credentials
            .0[0] = spec.compounding_withdrawal_prefix_byte;
        request.source_address = Address::ZERO;
        state
            .process_validator_pq_registration_request(&request, &spec)
            .unwrap();
        assert!(state.validator_pq_registrations.is_empty());
        request.source_address = address;
        state
            .process_validator_pq_registration_request(&request, &spec)
            .unwrap();
        assert_eq!(
            state.validator_pq_registrations.get(0).unwrap().pq_data,
            request.pq_data
        );
        request.pq_data.0[63] = 9;
        state
            .process_validator_pq_registration_request(&request, &spec)
            .unwrap();
        assert_eq!(
            state.validator_pq_registrations.get(0).unwrap().pq_data,
            FixedBytes::from([3; 64])
        );
        request.pq_data.0[0] = 9;
        state
            .process_validator_pq_registration_request(&request, &spec)
            .unwrap();
        assert_eq!(state.validator_pq_registrations.len(), 1);
        assert_eq!(
            state.validator_pq_registrations.get(0).unwrap().pq_data,
            request.pq_data
        );
        state.validators.get_mut(0).unwrap().exit_epoch = crate::Epoch::new(1);
        request.pq_data = FixedBytes::from([5; 64]);
        state
            .process_validator_pq_registration_request(&request, &spec)
            .unwrap();
        assert_ne!(
            state.validator_pq_registrations.get(0).unwrap().pq_data,
            request.pq_data
        );
        state.remove_validator_pq_registration(0).unwrap();
        assert!(state.validator_pq_registrations.is_empty());
    }

    #[test]
    fn builder_registration_is_keyed_by_full_bls_identity_and_cleans_up() {
        let (mut state, spec, key, address) = setup();
        let mut request = BuilderPqRegistrationRequest {
            source_address: Address::ZERO,
            builder_pubkey: key,
            pq_data: FixedBytes::from([3; 32]),
        };
        state
            .process_builder_pq_registration_request(&request, &spec)
            .unwrap();
        assert!(state.builder_pq_registrations.is_empty());
        request.source_address = address;
        state
            .process_builder_pq_registration_request(&request, &spec)
            .unwrap();
        assert_eq!(
            state
                .builder_pq_registrations
                .get(0)
                .unwrap()
                .builder_pubkey,
            key
        );
        request.pq_data = FixedBytes::from([4; 32]);
        state
            .process_builder_pq_registration_request(&request, &spec)
            .unwrap();
        assert_eq!(state.builder_pq_registrations.len(), 1);
        assert_eq!(
            state.builder_pq_registrations.get(0).unwrap().pq_data,
            request.pq_data
        );
        state.builders.get_mut(0).unwrap().withdrawable_epoch = crate::Epoch::new(1);
        request.pq_data = FixedBytes::from([5; 32]);
        state
            .process_builder_pq_registration_request(&request, &spec)
            .unwrap();
        assert_ne!(
            state.builder_pq_registrations.get(0).unwrap().pq_data,
            request.pq_data
        );
        state.remove_builder_pq_registration(&key).unwrap();
        assert!(state.builder_pq_registrations.is_empty());
    }
}
