use hashlink::lru_cache::LruCache;
use parking_lot::RwLock;
use types::{ExecPayload, ExecutionBlockHash, Hash256};

use crate::{BeaconChain, BeaconChainError, BeaconChainTypes};

/// At one payload per slot, this holds 32 mainnet epochs. Empty blocks do not use entries.
const PAYLOAD_GAS_LIMIT_CACHE_CAPACITY: usize = 1_024;

/// Gas limits from execution payloads observed during gossip validation, import, or startup.
pub struct ObservedExecutionPayloads {
    gas_limits: RwLock<LruCache<ExecutionBlockHash, PayloadGasLimit>>,
}

struct PayloadGasLimit {
    gas_limit: u64,
    seen: bool,
}

impl Default for ObservedExecutionPayloads {
    fn default() -> Self {
        Self {
            gas_limits: RwLock::new(LruCache::new(PAYLOAD_GAS_LIMIT_CACHE_CAPACITY)),
        }
    }
}

impl ObservedExecutionPayloads {
    pub fn get_gas_limit(&self, block_hash: ExecutionBlockHash) -> Option<u64> {
        self.gas_limits
            .read()
            .peek(&block_hash)
            .filter(|payload| payload.seen)
            .map(|payload| payload.gas_limit)
    }

    /// A parent payload's gas limit is usable after import even when gossip has
    /// not observed it. Import must not populate the gossip observation map.
    pub fn get_parent_gas_limit(&self, block_hash: ExecutionBlockHash) -> Option<u64> {
        self.gas_limits
            .read()
            .peek(&block_hash)
            .map(|payload| payload.gas_limit)
    }

    pub(crate) fn insert(&self, block_hash: ExecutionBlockHash, gas_limit: u64) {
        self.insert_payload(block_hash, gas_limit, true);
    }

    pub(crate) fn insert_imported(&self, block_hash: ExecutionBlockHash, gas_limit: u64) {
        self.insert_payload(block_hash, gas_limit, false);
    }

    fn insert_payload(&self, block_hash: ExecutionBlockHash, gas_limit: u64, seen: bool) {
        let mut gas_limits = self.gas_limits.write();
        if let Some(payload) = gas_limits.get_mut(&block_hash) {
            payload.seen |= seen;
        } else {
            gas_limits.insert(block_hash, PayloadGasLimit { gas_limit, seen });
        }
    }
}

impl<T: BeaconChainTypes> BeaconChain<T> {
    /// Restore only actual imported payload data (or the configured genesis
    /// anchor). This never marks a new gossip observation or trusts a bid.
    pub(crate) fn known_parent_execution_gas_limit(
        &self,
        hash: ExecutionBlockHash,
        parent_root: Hash256,
    ) -> Result<Option<u64>, BeaconChainError> {
        if hash == ExecutionBlockHash::zero() {
            return Ok(None);
        }
        if let Some(gas) = self.observed_execution_payloads.get_parent_gas_limit(hash) {
            return Ok(Some(gas));
        }
        let gas = self.store.recover_execution_payload_gas_limit(
            hash,
            parent_root,
            self.genesis_block_root,
        )?;
        if let Some(gas) = gas {
            self.observed_execution_payloads.insert_imported(hash, gas);
        }
        Ok(gas)
    }

    /// Seed the cache from the head when its payload is directly available.
    pub(crate) fn initialize_observed_execution_payloads(&self) -> Result<(), BeaconChainError> {
        if !self.spec.is_gloas_scheduled() {
            return Ok(());
        }

        let head = self.canonical_head.cached_head();
        let block = head.snapshot.beacon_block.message();

        if !block.fork_name_unchecked().gloas_enabled() {
            if let Ok(payload) = block.body().execution_payload()
                && payload.block_hash() != ExecutionBlockHash::zero()
            {
                self.observed_execution_payloads
                    .insert(payload.block_hash(), payload.gas_limit());
            }
        } else if block.slot() == self.spec.genesis_slot {
            let bid = block
                .body()
                .signed_execution_payload_bid()
                .map_err(BeaconChainError::BeaconStateError)?
                .message();
            self.observed_execution_payloads
                .insert(bid.parent_block_hash(), bid.gas_limit());
        } else if let Some(envelope) = head.snapshot.execution_envelope.as_ref() {
            let payload_header = &envelope.payload_header;
            self.observed_execution_payloads
                .insert(payload_header.block_hash, payload_header.gas_limit);
        }

        // EMPTY heads carry the last actual execution hash in the bid's
        // parent, potentially far behind the head. New stores resolve it in
        // O(1); legacy stores perform only the bounded branch recovery above.
        if self.spec.consensus_profile.requires_native_il_materials()
            && let Ok(bid) = block.body().signed_execution_payload_bid()
        {
            self.known_parent_execution_gas_limit(
                bid.message().parent_block_hash(),
                head.head_block_root(),
            )?;
        }

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use fixed_bytes::FixedBytesExtended;
    use types::{ExecutionBlockHash, Hash256};

    use super::{ObservedExecutionPayloads, PAYLOAD_GAS_LIMIT_CACHE_CAPACITY};

    #[test]
    fn imported_parent_gas_does_not_consume_a_gossip_observation() {
        let payloads = ObservedExecutionPayloads::default();
        let hash = execution_block_hash(7);
        payloads.insert_imported(hash, 30_000_000);
        assert_eq!(payloads.get_parent_gas_limit(hash), Some(30_000_000));
        assert_eq!(payloads.get_gas_limit(hash), None);
        payloads.insert(hash, 30_000_000);
        assert_eq!(payloads.get_gas_limit(hash), Some(30_000_000));
        payloads.insert_imported(hash, 1);
        assert_eq!(payloads.get_parent_gas_limit(hash), Some(30_000_000));
        assert_eq!(payloads.get_gas_limit(hash), Some(30_000_000));
    }

    #[test]
    fn evicts_oldest_payload_when_full() {
        let payloads = ObservedExecutionPayloads::default();
        let oldest = execution_block_hash(0);

        for value in 0..=PAYLOAD_GAS_LIMIT_CACHE_CAPACITY as u64 {
            payloads.insert(execution_block_hash(value), value);
        }

        assert_eq!(
            payloads.gas_limits.read().len(),
            PAYLOAD_GAS_LIMIT_CACHE_CAPACITY
        );
        assert_eq!(payloads.get_gas_limit(oldest), None);
        assert_eq!(
            payloads.get_gas_limit(execution_block_hash(
                PAYLOAD_GAS_LIMIT_CACHE_CAPACITY as u64
            )),
            Some(PAYLOAD_GAS_LIMIT_CACHE_CAPACITY as u64)
        );
    }

    #[test]
    fn keeps_first_gas_limit_for_execution_block_hash() {
        let payloads = ObservedExecutionPayloads::default();
        let block_hash = execution_block_hash(1);

        payloads.insert(block_hash, 30_000_000);
        payloads.insert(block_hash, 36_000_000);

        assert_eq!(payloads.get_gas_limit(block_hash), Some(30_000_000));
    }

    fn execution_block_hash(value: u64) -> ExecutionBlockHash {
        ExecutionBlockHash::from_root(Hash256::from_low_u64_be(value))
    }

    #[tokio::test]
    async fn native_imported_parent_is_known_without_forging_seen_or_builder_activation() {
        use crate::inclusion_list_verification::native_package::tests::setup_with_genesis_mutator;
        use crate::payload_bid_verification::PayloadBidError;
        use std::sync::Arc;
        use types::{
            Address, Builder, Domain, Epoch, EthSpec, ExecutionPayloadBidGloas, MinimalEthSpec,
            ProposerPreferences, SignedExecutionPayloadBid, SignedExecutionPayloadBidPq022,
            SignedProposerPreferencesPq022, SignedRoot, Slot, XmssPublicKey, XmssSignatureV022,
            consts::gloas::PAYLOAD_BUILDER_VERSION,
        };
        type E = MinimalEthSpec;
        let (harness, keys, _) = setup_with_genesis_mutator(true, |state| {
            state
                .builders_mut()
                .unwrap()
                .push(Builder {
                    pubkey: XmssPublicKey::from([0x71; 32]),
                    version: PAYLOAD_BUILDER_VERSION,
                    execution_address: Address::ZERO,
                    balance: 32_000_000_000,
                    deposit_epoch: Epoch::new(0),
                    withdrawable_epoch: Epoch::new(u64::MAX),
                })
                .unwrap();
        });
        let chain = &harness.chain;
        let root = harness.head_block_root();
        let slot = Slot::new(1);
        let state = chain.native_parent_proposal_state(root, slot).unwrap();
        let proposer = state.get_beacon_proposer_index(slot, &chain.spec).unwrap();
        let dependency = state
            .proposer_shuffling_decision_root_at_epoch(state.current_epoch(), root, &chain.spec)
            .unwrap();
        let message = ProposerPreferences {
            proposal_slot: slot,
            validator_index: proposer as u64,
            dependent_root: dependency,
            fee_recipient: Address::ZERO,
            target_gas_limit: 30_000_000,
        };
        let domain = chain.spec.get_domain(
            slot.epoch(E::slots_per_epoch()),
            Domain::ProposerPreferences,
            &state.fork(),
            chain.genesis_validators_root,
        );
        chain
            .verify_pq022_proposer_preferences_for_gossip(Arc::new(
                SignedProposerPreferencesPq022 {
                    signature: keys[proposer]
                        .sign(&message.signing_root(domain).0, 121)
                        .unwrap(),
                    message,
                },
            ))
            .unwrap();
        let hash = state
            .latest_execution_payload_bid()
            .unwrap()
            .parent_block_hash();
        let gas = chain
            .observed_execution_payloads
            .get_parent_gas_limit(hash)
            .unwrap();
        let mut bid = SignedExecutionPayloadBidPq022 {
            message: ExecutionPayloadBidGloas::<E> {
                slot,
                parent_block_root: root,
                parent_block_hash: hash,
                block_hash: ExecutionBlockHash::repeat_byte(0x34),
                builder_index: 0,
                value: 1,
                gas_limit: gas.saturating_sub((gas / 1024).max(1) - 1).max(30_000_000),
                prev_randao: *state.get_randao_mix(state.current_epoch()).unwrap(),
                ..Default::default()
            },
            signature: XmssSignatureV022::empty(),
        };
        let verify = |bid| {
            chain.verify_payload_bid_for_gossip(Arc::new(SignedExecutionPayloadBid::Pq022(bid)))
        };
        chain.observed_execution_payloads.gas_limits.write().clear();
        assert!(matches!(
            verify(bid.clone()),
            Err(PayloadBidError::ParentExecutionPayloadUnknown { .. })
        ));
        chain.observed_execution_payloads.insert_imported(hash, gas);
        assert_eq!(chain.observed_execution_payloads.get_gas_limit(hash), None);
        assert!(matches!(
            verify(bid.clone()),
            Err(PayloadBidError::InvalidBuilder { builder_index: 0 })
        ));
        bid.message.gas_limit = 50_000_000;
        assert!(matches!(verify(bid), Err(PayloadBidError::InvalidGasLimit)));
        assert_eq!(chain.observed_execution_payloads.get_gas_limit(hash), None);
        assert_eq!(state.finalized_checkpoint().epoch, Epoch::new(0));
    }
}
