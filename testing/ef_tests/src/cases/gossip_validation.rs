use super::*;
use crate::bls_setting::BlsSetting;
use crate::decode::{ssz_decode_file, ssz_decode_file_with, yaml_decode_file};
use crate::type_name::TypeName;
use ::fork_choice::InvalidationOperation;
use beacon_chain::block_verification_types::LookupBlock;
use beacon_chain::payload_envelope_verification::EnvelopeSource;
use beacon_chain::slot_clock::{SlotClock, TestingSlotClock};
use beacon_chain::test_utils::{BeaconChainHarness, EphemeralHarnessType};
use beacon_chain::{BlockError, NotifyExecutionLayer};
use execution_layer::{PayloadStatusV1, PayloadStatusV1Status};
use lighthouse_network::{Client, MessageAcceptance, MessageId, PeerId};
use network::{NetworkBeaconProcessor, NetworkMessage, ReprocessAllowance};
use serde::Deserialize;
use std::collections::{HashMap, HashSet};
use std::future::Future;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use types::{
    AttesterSlashing, BeaconBlock, BeaconState, BlockImportSource, ChainSpec, Checkpoint, EthSpec,
    ExecPayload, ForkName, ForkVersionDecode, Hash256, ProposerSlashingBase, ProposerSlashingPq,
    SignedAggregateAndProof, SignedAggregateAndProofElectra, SignedBeaconBlock,
    SignedBlsToExecutionChange, SignedContributionAndProof, SignedVoluntaryExit, SingleAttestation,
    Slot, SubnetId, SyncCommitteeMessage, SyncSubnetId,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
enum ExpectedOutcome {
    Valid,
    Ignore,
    Reject,
}

impl PartialEq<MessageAcceptance> for ExpectedOutcome {
    fn eq(&self, other: &MessageAcceptance) -> bool {
        matches!(
            (self, other),
            (Self::Valid, MessageAcceptance::Accept)
                | (Self::Ignore, MessageAcceptance::Ignore)
                | (Self::Reject, MessageAcceptance::Reject)
        )
    }
}

#[derive(Debug, Clone, Deserialize)]
struct Meta {
    topic: Topic,
    #[serde(default)]
    blocks: Vec<SetupBlock>,
    #[serde(default)]
    finalized_checkpoint: Option<FinalizedCheckpoint>,
    #[serde(default)]
    messages: Vec<MessageMeta>,
    #[serde(default)]
    bls_setting: Option<BlsSetting>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct SetupBlock {
    block: String,
    #[serde(default)]
    failed: bool,
    #[serde(default)]
    payload: Option<String>,
    #[serde(default)]
    pending: bool,
    #[serde(default)]
    payload_status: Option<PayloadStatus>,
    #[serde(default)]
    late: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
enum PayloadStatus {
    Valid,
    NotValidated,
    Invalidated,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(untagged, deny_unknown_fields)]
enum FinalizedCheckpoint {
    Root { epoch: u64, root: Hash256 },
    Block { epoch: u64, block: String },
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct MessageMeta {
    message: String,
    expected: ExpectedOutcome,
    #[serde(default)]
    reason: Option<String>,
    #[serde(default)]
    subnet_id: Option<u64>,
    #[serde(default)]
    current_time_ms: Option<u64>,
    #[serde(default)]
    group_id: Option<String>,
    #[serde(default)]
    column_index: Option<u64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Topic {
    ProposerSlashing,
    AttesterSlashing,
    BeaconBlock,
    VoluntaryExit,
    BeaconAttestation,
    BeaconAggregateAndProof,
    BlsToExecutionChange,
    #[serde(alias = "sync_committee_message")]
    SyncCommittee,
    SyncCommitteeContributionAndProof,
    ExecutionPayloadBid,
    ExecutionPayload,
    ProposerPreferences,
    PayloadAttestationMessage,
    DataColumnSidecar,
    PartialDataColumnSidecar,
}

#[derive(Debug)]
pub struct GossipValidation<E: EthSpec> {
    path: PathBuf,
    meta: Meta,
    state: BeaconState<E>,
    strict_snapshot: bool,
}

impl<E: EthSpec> LoadCase for GossipValidation<E> {
    fn load_from_dir(path: &Path, fork_name: ForkName) -> Result<Self, Error> {
        let meta: Meta = yaml_decode_file(&path.join("meta.yaml"))?;
        // The vector's fork selects the pre-state schema, independently of a
        // deliberately future activation epoch in its rule configuration.
        let state = ssz_decode_file_with(&path.join("state.ssz_snappy"), |bytes| {
            BeaconState::from_ssz_bytes_by_fork(bytes, fork_name)
        })?;

        Ok(Self {
            path: path.to_path_buf(),
            meta,
            state,
            strict_snapshot: false,
        })
    }
}

impl<E: EthSpec + TypeName> Case for GossipValidation<E> {
    fn prepare_for_snapshot(&mut self) {
        self.strict_snapshot = true;
    }
    fn description(&self) -> String {
        self.path
            .iter()
            .next_back()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_default()
    }

    fn result(&self, _case_index: usize, fork_name: ForkName) -> Result<(), Error> {
        if !self.strict_snapshot && self.has_known_harness_limitation() {
            return Err(Error::SkippedKnownFailure);
        }

        if let Some(bls_setting) = self.meta.bls_setting {
            bls_setting.check()?;
        }

        let spec = Self::testing_spec(&self.path, fork_name)?;
        let tester = GossipTester::new(self, spec)?;

        for message_meta in &self.meta.messages {
            let actual = match tester.validate_message(
                &self.path,
                &self.meta.topic,
                message_meta,
                fork_name,
            ) {
                Ok(actual) => actual,
                Err(Error::FailedToParseTest(error))
                    if error.contains("Unable to parse SSZ")
                        && error.contains("exceeds maximum") =>
                {
                    MessageAcceptance::Reject
                }
                Err(error) => return Err(error),
            };

            if message_meta.expected != actual {
                if fork_name != ForkName::Pq
                    && message_meta.message.starts_with("proposer_preferences_")
                {
                    let preferences: types::SignedProposerPreferencesGloas = ssz_decode_file(
                        &self
                            .path
                            .join(format!("{}.ssz_snappy", message_meta.message)),
                    )?;
                    return Err(Error::NotEqual(format!(
                        "{}: expected {:?}, got {:?}; native preference detail {:?}",
                        self.path.display(),
                        message_meta.expected,
                        actual,
                        tester
                            .harness
                            .chain
                            .verify_proposer_preferences_for_gossip(Arc::new(preferences))
                    )));
                }
                return Err(Error::NotEqual(format!(
                    "{}: expected {:?}, got {:?}{}",
                    self.path.display(),
                    message_meta.expected,
                    actual,
                    message_meta
                        .reason
                        .as_ref()
                        .map(|r| format!(" ({r})"))
                        .unwrap_or_default()
                )));
            }
        }

        Ok(())
    }
}

struct GossipTester<E: EthSpec> {
    harness: BeaconChainHarness<EphemeralHarnessType<E>>,
    network_beacon_processor: Arc<NetworkBeaconProcessor<EphemeralHarnessType<E>>>,
    network_rx: Mutex<tokio::sync::mpsc::UnboundedReceiver<NetworkMessage<E>>>,
    spec: ChainSpec,
    genesis_time: u64,
    current_time_ms: u64,
    fork_name: ForkName,
}

impl<E: EthSpec> GossipTester<E> {
    fn new(case: &GossipValidation<E>, spec: ChainSpec) -> Result<Self, Error> {
        let genesis_time = case.state.genesis_time();
        let blocks = case.load_beacon_blocks(&spec)?;
        let current_time_ms = case.current_time_ms(&blocks, &spec)?;
        let validation_spec = spec.clone();
        let mut structural_spec = spec;
        if case.state.fork_name_unchecked().gloas_enabled()
            && !structural_spec
                .fork_name_at_slot::<E>(case.state.slot())
                .gloas_enabled()
        {
            structural_spec.gloas_fork_epoch = Some(types::Epoch::new(0));
        }
        let spec = Arc::new(structural_spec);

        let (harness, initial_block_index) =
            Self::build_harness(case, spec.clone(), &blocks, genesis_time, current_time_ms)?;
        let (network_beacon_processor, network_rx) =
            NetworkBeaconProcessor::null_from_harness_with_network_receiver(&harness);

        let tester = Self {
            harness,
            network_beacon_processor: Arc::new(network_beacon_processor),
            network_rx: Mutex::new(network_rx),
            spec: validation_spec,
            genesis_time,
            current_time_ms,
            fork_name: case.state.fork_name_unchecked(),
        };

        tester.set_time_ms(current_time_ms)?;
        tester.import_setup_blocks(case, &blocks, initial_block_index)?;
        tester.set_finalized_checkpoint(case.finalized_checkpoint(&blocks)?);
        // helpers/gloas/bid.py::activate_builders explicitly overrides the
        // head state's checkpoint as well as the store's. The metadata must
        // initialize both parts of that synthetic precondition, not only FC.
        if case.meta.finalized_checkpoint.is_some() && case.meta.topic == Topic::ExecutionPayloadBid
        {
            let checkpoint = case.finalized_checkpoint(&blocks)?.ok_or_else(|| {
                Error::FailedToParseTest("missing explicit finality override".into())
            })?;
            tester
                .harness
                .chain
                .canonical_head
                .testing_set_head_state_finalized_checkpoint(checkpoint);
            let mut roots = HashSet::new();
            roots.insert(
                tester
                    .harness
                    .chain
                    .canonical_head
                    .cached_head()
                    .head_block_root(),
            );
            for message in &case.meta.messages {
                if message.message.starts_with("execution_payload_bid_") {
                    let path = case.path.join(format!("{}.ssz_snappy", message.message));
                    let root = if tester.fork_name == ForkName::Pq {
                        ssz_decode_file::<types::SignedExecutionPayloadBidPq<E>>(&path)?
                            .message
                            .parent_block_root
                    } else {
                        ssz_decode_file::<types::SignedExecutionPayloadBidGloas<E>>(&path)?
                            .message
                            .parent_block_root
                    };
                    roots.insert(root);
                }
            }
            for root in roots {
                if let Some(block) = blocks.values().find(|block| block.canonical_root() == root)
                    && let Some(mut state) = tester
                        .harness
                        .chain
                        .store
                        .get_state(&block.state_root(), Some(block.slot()), true)
                        .map_err(|e| Error::InternalError(format!("fixture head state: {e:?}")))?
                {
                    *state.finalized_checkpoint_mut() = checkpoint;
                    state.apply_pending_mutations().map_err(|e| {
                        Error::InternalError(format!("fixture checkpoint mutation: {e:?}"))
                    })?;
                    tester
                        .harness
                        .chain
                        .store
                        .state_cache
                        .lock()
                        .delete_block_states(&root);
                    tester
                        .harness
                        .chain
                        .store
                        .state_cache
                        .lock()
                        .delete_state(&block.state_root());
                    tester
                        .harness
                        .chain
                        .store
                        .put_state(&block.state_root(), &state)
                        .map_err(|e| {
                            Error::InternalError(format!("fixture finality override: {e:?}"))
                        })?;
                }
            }
        }

        Ok(tester)
    }

    fn build_harness(
        case: &GossipValidation<E>,
        spec: Arc<ChainSpec>,
        blocks: &HashMap<String, SignedBeaconBlock<E>>,
        genesis_time: u64,
        current_time_ms: u64,
    ) -> Result<(BeaconChainHarness<EphemeralHarnessType<E>>, Option<usize>), Error> {
        // Timing-ignore fixtures advance the supplied state beyond their setup block. Anchor the
        // advanced state, then import the historical block through the normal path below.
        let initial_block_index =
            (!case.meta.blocks.is_empty() && !case.is_advanced_timing_ignore()).then_some(0);
        let spec_synthetic_anchor = match initial_block_index {
            Some(index) => case.has_spec_synthetic_anchor(index, blocks)?,
            None => false,
        };

        let harness_builder = || {
            BeaconChainHarness::<EphemeralHarnessType<E>>::builder(E::default())
                .spec(spec.clone())
                .chain_config(beacon_chain::ChainConfig {
                    enable_partial_columns: case.meta.topic == Topic::PartialDataColumnSidecar,
                    // PQ reference fixtures use the spec proof representation.
                    // Message payload hashes still undergo ordinary CL validation;
                    // abstract setup-store RPC payloads have a separate EF-only entry.
                    pq_prover: (case.state.fork_name_unchecked() == ForkName::Pq)
                        .then_some(beacon_chain::chain_config::PqProverConfig::Reference),
                    ..Default::default()
                })
                .keypairs(vec![])
                .mock_execution_layer()
                .recalculate_fork_times_with_genesis(genesis_time)
                // Default to valid EL responses. Setup blocks with `payload_status` override this
                // during import.
                .mock_execution_layer_all_payloads_valid()
        };

        let harness = if let Some(initial_block_index) = initial_block_index
            && !spec_synthetic_anchor
        {
            let initial_setup_block = &case.meta.blocks[initial_block_index];
            // The first setup block's post-state is `state.ssz_snappy`. Other setup blocks are
            // imported below through Lighthouse's normal block import path.
            let initial_block = blocks
                .get(&initial_setup_block.block)
                .ok_or_else(|| Error::FailedToParseTest("missing initial setup block".into()))?
                .clone();
            let finalized_checkpoint = case
                .finalized_checkpoint(blocks)?
                .filter(|checkpoint| checkpoint.root == initial_block.canonical_root());
            harness_builder()
                .initial_state_ephemeral_store(
                    case.state.clone(),
                    initial_block,
                    finalized_checkpoint,
                )
                .build()
        } else if spec_synthetic_anchor || case.meta.topic.requires_synthetic_anchor() {
            let (state, block) = synthetic_anchor(case.state.clone(), &spec)?;
            let slot_clock = TestingSlotClock::new(
                spec.genesis_slot,
                Duration::from_secs(genesis_time),
                spec.get_slot_duration(),
            );
            let state_time_ms = slot_time_ms(state.slot(), &spec)?;
            let build_time = Duration::from_secs(genesis_time)
                .checked_add(Duration::from_millis(current_time_ms.max(state_time_ms)))
                .ok_or_else(|| Error::FailedToParseTest("build time overflow".into()))?;
            slot_clock.set_current_time(build_time);
            harness_builder()
                .testing_slot_clock(slot_clock)
                .initial_state_ephemeral_store(state, block, None)
                .build()
        } else {
            harness_builder()
                .genesis_state_ephemeral_store(case.state.clone())
                .build()
        };

        Ok((harness, initial_block_index))
    }

    fn set_setup_timeliness(&self, root: Hash256, timely: bool) -> Result<(), Error> {
        // Reference arrival-time facts are independent of the message clock.
        // Production timing rules remain unchanged.
        let mut fork_choice = self.harness.chain.canonical_head.fork_choice_write_lock();
        let proto = fork_choice.proto_array_mut().core_proto_array_mut();
        let index = *proto
            .indices
            .get(&root)
            .ok_or_else(|| Error::InternalError("setup block missing from fork choice".into()))?;
        let node = proto
            .nodes
            .get_mut(index)
            .ok_or_else(|| Error::InternalError("setup block has no proto node".into()))?;
        if let Ok(node) = node.as_v29_mut() {
            node.block_timeliness_attestation_threshold = timely;
            node.block_timeliness_ptc_threshold = timely;
        }
        Ok(())
    }

    fn set_finalized_checkpoint(&self, checkpoint: Option<Checkpoint>) {
        let Some(checkpoint) = checkpoint else {
            return;
        };
        let mut fork_choice = self.harness.chain.canonical_head.fork_choice_write_lock();
        if fork_choice.finalized_checkpoint() != checkpoint {
            fork_choice.testing_set_finalized_checkpoint(checkpoint);
        }
    }

    fn import_setup_blocks(
        &self,
        case: &GossipValidation<E>,
        blocks: &HashMap<String, SignedBeaconBlock<E>>,
        initial_block_index: Option<usize>,
    ) -> Result<(), Error> {
        for (index, setup_block) in case.meta.blocks.iter().enumerate() {
            if setup_block.failed {
                let block = blocks
                    .get(&setup_block.block)
                    .ok_or_else(|| Error::FailedToParseTest("missing failed block".into()))?;
                let root = block.canonical_root();
                let outcome = self.block_on_dangerous(self.harness.chain.process_block(
                    root,
                    LookupBlock::new(root, Arc::new(block.clone())),
                    NotifyExecutionLayer::Yes,
                    BlockImportSource::Lookup,
                    || Ok(()),
                ))?;
                match outcome {
                    Err(BlockError::StateRootMismatch { .. }) => {}
                    Ok(_)
                        if matches!(
                            case.meta.topic,
                            Topic::BeaconAttestation | Topic::BeaconAggregateAndProof
                        ) =>
                    {
                        // Inherited helpers/gossip.py deliberately remove a valid
                        // block's abstract store state. This is an explicit
                        // synthetic known-failed context, not a claim the native
                        // block failed consensus. The wrong-state-root Gloas
                        // fixtures above separately prove real failure capture.
                        self.harness
                            .chain
                            .canonical_head
                            .testing_mark_consensus_failed(root);
                    }
                    other => {
                        return Err(Error::InternalError(format!(
                            "failed setup native outcome: {other:?}"
                        )));
                    }
                }
                continue;
            }
            if setup_block.pending {
                let block = blocks
                    .get(&setup_block.block)
                    .ok_or_else(|| Error::FailedToParseTest("missing pending block".into()))?;
                self.harness.chain.pending_payload_cache.insert_block(
                    block.canonical_root(),
                    Arc::new(block.clone()),
                    BlockImportSource::Lookup,
                );
                continue;
            }
            if initial_block_index == Some(index) {
                if let Some(payload) = &setup_block.payload {
                    self.import_setup_payload(&case.path, payload, setup_block.payload_status)?;
                }
                continue;
            }
            let block = blocks.get(&setup_block.block).ok_or_else(|| {
                Error::FailedToParseTest(format!("unknown block file {}", setup_block.block))
            })?;
            self.import_setup_block(block.clone(), setup_block.payload_status)?;
            // Advanced timing-ignore cases anchor a later state. Their historical
            // setup block may already be finalized and absent from proto-array.
            // It cannot supply a timeliness fact for bid/head validation.
            if !case.is_advanced_timing_ignore() {
                self.set_setup_timeliness(block.canonical_root(), !setup_block.late)?;
            }
            self.block_on_dangerous(self.harness.chain.recompute_head_at_current_slot())?;
            if let Some(payload) = &setup_block.payload {
                self.import_setup_payload(&case.path, payload, setup_block.payload_status)?;
            }
        }

        Ok(())
    }

    fn validate_message(
        &self,
        path: &Path,
        topic: &Topic,
        message_meta: &MessageMeta,
        fork_name: ForkName,
    ) -> Result<MessageAcceptance, Error> {
        let message_id = MessageId::new(message_meta.message.as_bytes());
        let peer_id = PeerId::random();
        if *topic == Topic::PartialDataColumnSidecar {
            let group: types::PartialDataColumnGroupId = ssz_decode_file(&path.join(format!(
                    "{}.ssz_snappy",
                    message_meta
                        .group_id
                        .as_ref()
                        .ok_or_else(|| Error::FailedToParseTest(
                            "missing partial group id".into()
                        ))?
                )))?;
            let sidecar: types::PartialDataColumnSidecarGloas<E> =
                ssz_decode_file(&path.join(format!("{}.ssz_snappy", message_meta.message)))?;
            let index = message_meta
                .column_index
                .ok_or_else(|| Error::FailedToParseTest("missing partial column index".into()))?;
            let column = types::PartialDataColumnGloas::<E> {
                block_root: group.beacon_block_root,
                slot: group.slot,
                index,
                sidecar,
            };
            let subnet = types::DataColumnSubnetId::from_column_index(index, &self.harness.spec);
            let gossip = lighthouse_network::types::GossipTopic::new(
                lighthouse_network::types::GossipKind::DataColumnSidecar(subnet),
                lighthouse_network::types::GossipEncoding::default(),
                [0; 4],
            );
            let seen = self.set_message_time(message_meta)?;
            self.block_on_dangerous(
                self.network_beacon_processor
                    .process_gossip_partial_data_column_sidecar(
                        peer_id,
                        Box::new(column.into()),
                        seen,
                        gossip,
                    ),
            )?;
            let mut receiver = self
                .network_rx
                .lock()
                .map_err(|_| Error::InternalError("network receiver lock".into()))?;
            let mut acceptance = MessageAcceptance::Ignore;
            while let Ok(message) = receiver.try_recv() {
                match message {
                    NetworkMessage::PartialValidationFailure {
                        propagation_source, ..
                    } if propagation_source == peer_id => return Ok(MessageAcceptance::Reject),
                    NetworkMessage::PublishPartialColumns { messages } if !messages.is_empty() => {
                        acceptance = MessageAcceptance::Accept
                    }
                    _ => {}
                }
            }
            return Ok(acceptance);
        }

        // These two fixtures deliberately construct an already-Gloas chain
        // before a future configured activation (activate_at_genesis=True).
        // Use the actual native preference validator with its original rule
        // config; record this synthetic component scope separately from normal
        // network admission. Any unexpected native error remains a failure.
        if fork_name != ForkName::Pq
            && self.spec.gloas_fork_epoch != self.harness.spec.gloas_fork_epoch
            && *topic == Topic::ProposerPreferences
        {
            use beacon_chain::proposer_preferences_verification::{
                ProposerPreferencesError,
                gossip_verified_proposer_preferences::testing_verify_preferences_consistency,
            };
            let preferences: types::SignedProposerPreferencesGloas =
                ssz_decode_file(&path.join(format!("{}.ssz_snappy", message_meta.message)))?;
            match testing_verify_preferences_consistency::<E>(
                &preferences.message,
                &self.harness.chain.slot_clock,
                &self.spec,
            ) {
                Err(ProposerPreferencesError::ProposalEpochPreGloas { .. }) => {
                    return Ok(MessageAcceptance::Ignore);
                }
                Err(e) => {
                    return Err(Error::InternalError(format!(
                        "synthetic preference timing: {e:?}"
                    )));
                }
                Ok(()) => {}
            }
            return match self
                .harness
                .chain
                .verify_proposer_preferences_for_gossip(Arc::new(preferences))
            {
                Ok(_) => Ok(MessageAcceptance::Accept),
                Err(ProposerPreferencesError::ProposalEpochPreGloas { .. }) => {
                    Ok(MessageAcceptance::Ignore)
                }
                Err(e) => Err(Error::InternalError(format!(
                    "synthetic future-activation preference: {e:?}"
                ))),
            };
        }

        // Setup messages may use another Gloas gossip topic in the same ordered trace.
        let topic = if message_meta.message.starts_with("proposer_preferences_") {
            &Topic::ProposerPreferences
        } else if message_meta
            .message
            .starts_with("execution_payload_envelope_")
        {
            &Topic::ExecutionPayload
        } else if message_meta.message.starts_with("execution_payload_bid_") {
            &Topic::ExecutionPayloadBid
        } else if message_meta
            .message
            .starts_with("payload_attestation_message_")
        {
            &Topic::PayloadAttestationMessage
        } else {
            topic
        };
        match topic {
            Topic::ExecutionPayloadBid if fork_name == ForkName::Pq => {
                let signed: types::SignedExecutionPayloadBidPq<E> =
                    ssz_decode_file(&path.join(format!("{}.ssz_snappy", message_meta.message)))?;
                self.set_message_time(message_meta)?;
                self.network_beacon_processor
                    .process_gossip_execution_payload_bid(
                        message_id.clone(),
                        peer_id,
                        Arc::new(types::SignedExecutionPayloadBid::Pq(signed)),
                    );
            }
            Topic::ExecutionPayloadBid => {
                let signed: types::SignedExecutionPayloadBidGloas<E> =
                    ssz_decode_file(&path.join(format!("{}.ssz_snappy", message_meta.message)))?;
                self.set_message_time(message_meta)?;
                self.network_beacon_processor
                    .process_gossip_execution_payload_bid(
                        message_id.clone(),
                        peer_id,
                        Arc::new(types::SignedExecutionPayloadBid::Gloas(signed)),
                    );
            }
            Topic::ExecutionPayload if fork_name == ForkName::Pq => {
                let signed: types::SignedExecutionPayloadEnvelopePq<E> =
                    ssz_decode_file(&path.join(format!("{}.ssz_snappy", message_meta.message)))?;
                self.set_message_time(message_meta)?;
                self.block_on_dangerous(
                    self.network_beacon_processor
                        .clone()
                        .process_gossip_execution_payload_pq(
                            message_id.clone(),
                            peer_id,
                            Arc::new(signed),
                            None,
                        ),
                )?;
            }
            Topic::ExecutionPayload => {
                let signed: types::SignedExecutionPayloadEnvelopeGloas<E> =
                    ssz_decode_file(&path.join(format!("{}.ssz_snappy", message_meta.message)))?;
                let seen = self.set_message_time(message_meta)?;
                self.block_on_dangerous(
                    self.network_beacon_processor
                        .clone()
                        .process_gossip_execution_payload_envelope(
                            message_id.clone(),
                            peer_id,
                            Arc::new(signed),
                            seen,
                            None,
                        ),
                )?;
            }
            Topic::ProposerPreferences if fork_name == ForkName::Pq => {
                let signed: types::SignedProposerPreferencesPq =
                    ssz_decode_file(&path.join(format!("{}.ssz_snappy", message_meta.message)))?;
                self.set_message_time(message_meta)?;
                self.network_beacon_processor
                    .process_gossip_proposer_preferences_pq(
                        message_id.clone(),
                        peer_id,
                        Arc::new(signed),
                    );
            }
            Topic::ProposerPreferences => {
                let signed: types::SignedProposerPreferencesGloas =
                    ssz_decode_file(&path.join(format!("{}.ssz_snappy", message_meta.message)))?;
                self.set_message_time(message_meta)?;
                self.network_beacon_processor
                    .process_gossip_proposer_preferences(
                        message_id.clone(),
                        peer_id,
                        Arc::new(signed),
                    );
            }
            Topic::PayloadAttestationMessage if fork_name == ForkName::Pq => {
                let signed: types::PayloadAttestationMessagePq =
                    ssz_decode_file(&path.join(format!("{}.ssz_snappy", message_meta.message)))?;
                self.set_message_time(message_meta)?;
                self.network_beacon_processor
                    .process_gossip_payload_attestation_pq(message_id.clone(), peer_id, &signed);
            }
            Topic::PayloadAttestationMessage => {
                let signed: types::PayloadAttestationMessageGloas =
                    ssz_decode_file(&path.join(format!("{}.ssz_snappy", message_meta.message)))?;
                self.set_message_time(message_meta)?;
                self.network_beacon_processor
                    .process_gossip_payload_attestation(
                        message_id.clone(),
                        peer_id,
                        Box::new(signed),
                        ReprocessAllowance::None,
                    );
            }
            Topic::PartialDataColumnSidecar => unreachable!("partial admission returned above"),
            Topic::DataColumnSidecar => {
                let sidecar: types::DataColumnSidecarGloas<E> =
                    ssz_decode_file(&path.join(format!("{}.ssz_snappy", message_meta.message)))?;
                let seen = self.set_message_time(message_meta)?;
                let subnet = types::DataColumnSubnetId::new(
                    message_meta
                        .subnet_id
                        .ok_or_else(|| Error::FailedToParseTest("missing column subnet".into()))?,
                );
                self.block_on_dangerous(
                    self.network_beacon_processor
                        .clone()
                        .process_gossip_data_column_sidecar(
                            message_id.clone(),
                            peer_id,
                            subnet,
                            Arc::new(types::DataColumnSidecar::Gloas(sidecar)),
                            seen,
                            false,
                        ),
                )?;
            }
            Topic::ProposerSlashing => {
                self.process_proposer_slashing(path, message_meta, message_id.clone(), peer_id)?
            }
            Topic::AttesterSlashing => self.process_attester_slashing(
                path,
                message_meta,
                fork_name,
                message_id.clone(),
                peer_id,
            )?,
            Topic::BeaconBlock => {
                if let Err(error) =
                    self.process_beacon_block(path, message_meta, message_id.clone(), peer_id)
                {
                    return match error {
                        // Wire decoding precedes gossip validation, so an oversized SSZ list is
                        // rejected before a BeaconBlock can reach the processor.
                        Error::FailedToParseTest(detail)
                            if detail.starts_with("Unable to parse SSZ at ") =>
                        {
                            Ok(MessageAcceptance::Reject)
                        }
                        error => Err(error),
                    };
                }
            }
            Topic::VoluntaryExit => {
                self.process_voluntary_exit(path, message_meta, message_id.clone(), peer_id)?
            }
            Topic::BeaconAttestation => {
                self.process_beacon_attestation(path, message_meta, message_id.clone(), peer_id)?
            }
            Topic::BeaconAggregateAndProof => self.process_beacon_aggregate_and_proof(
                path,
                message_meta,
                message_id.clone(),
                peer_id,
            )?,
            Topic::BlsToExecutionChange => {
                if let Err(error) = self.process_bls_to_execution_change(
                    path,
                    message_meta,
                    message_id.clone(),
                    peer_id,
                ) {
                    return match error {
                        // The network service rejects SSZ decode failures before gossip processing.
                        Error::InvalidBLSInput(_) => Ok(MessageAcceptance::Reject),
                        error => Err(error),
                    };
                }
            }
            Topic::SyncCommittee => self.process_sync_committee_message(
                path,
                message_meta,
                message_id.clone(),
                peer_id,
            )?,
            Topic::SyncCommitteeContributionAndProof => self
                .process_sync_committee_contribution_and_proof(
                    path,
                    message_meta,
                    message_id.clone(),
                    peer_id,
                )?,
        }

        self.validation_result(&message_id, &peer_id)
    }

    fn import_setup_payload(
        &self,
        path: &Path,
        name: &str,
        status: Option<PayloadStatus>,
    ) -> Result<(), Error> {
        let envelope = ssz_decode_file_with(&path.join(format!("{name}.ssz_snappy")), |bytes| {
            types::SignedExecutionPayloadEnvelope::<E>::from_ssz_bytes_by_fork(
                bytes,
                self.fork_name,
            )
        })?;
        let block_root = envelope.beacon_block_root();
        let head_hash = envelope.payload().block_hash;
        self.set_time_ms(self.current_time_ms)?;
        // Setup payloads arrive via a non-gossip source in the independent
        // reference. Use the same verification/import calls as lookup sync so
        // the fixture does not accidentally prepopulate the gossip seen cache.
        if let Some(mock) = self.harness.mock_execution_layer.as_ref() {
            if status == Some(PayloadStatus::NotValidated)
                || status == Some(PayloadStatus::Invalidated)
            {
                mock.server.all_payloads_syncing(true);
                mock.server.set_payload_statuses(
                    head_hash,
                    PayloadStatusV1 {
                        status: PayloadStatusV1Status::Syncing,
                        latest_valid_hash: None,
                        validation_error: None,
                        inclusion_list_satisfied: None,
                    },
                );
            } else {
                mock.server.all_payloads_valid();
            }
        }
        let result = self.block_on_dangerous(async {
            let envelope = match envelope {
                types::SignedExecutionPayloadEnvelope::Gloas(envelope) => envelope,
                envelope @ (types::SignedExecutionPayloadEnvelope::HezeCurrent(_)
                | types::SignedExecutionPayloadEnvelope::Eip8483Current(_)
                | types::SignedExecutionPayloadEnvelope::PqCurrent(_)
                | types::SignedExecutionPayloadEnvelope::Pq022(_)) => {
                    let verified = self
                        .harness
                        .chain
                        .verify_current_envelope_for_rpc(Arc::new(envelope))
                        .await
                        .map_err(|error| {
                            Error::InternalError(format!(
                                "current-profile setup payload {name} verification: {error:?}"
                            ))
                        })?;
                    return self
                        .harness
                        .chain
                        .process_verified_current_envelope(verified)
                        .await
                        .map(|_| ())
                        .map_err(|error| {
                            Error::InternalError(format!(
                                "current-profile setup payload {name} import: {error:?}"
                            ))
                        });
                }
                types::SignedExecutionPayloadEnvelope::Eip8483(envelope) => {
                    let verified = self
                        .harness
                        .chain
                        .verify_eip8483_envelope_for_rpc(Arc::new(envelope))
                        .await
                        .map_err(|error| {
                            Error::InternalError(format!(
                                "EIP-8483 setup payload {name} verification: {error:?}"
                            ))
                        })?;
                    return self
                        .harness
                        .chain
                        .process_verified_eip8483_envelope(verified)
                        .await
                        .map(|_| ())
                        .map_err(|error| {
                            Error::InternalError(format!(
                                "EIP-8483 setup payload {name} import: {error:?}"
                            ))
                        });
                }
                types::SignedExecutionPayloadEnvelope::Pq(envelope) => {
                    let verified = self
                        .harness
                        .chain
                        .testing_verify_pq_reference_setup_envelope(Arc::new(envelope))
                        .await
                        .map_err(|error| {
                            Error::InternalError(format!(
                                "PQ setup payload {name} verification: {error:?}"
                            ))
                        })?;
                    return self
                        .harness
                        .chain
                        .process_verified_pq_envelope(verified)
                        .await
                        .map(|_| ())
                        .map_err(|error| {
                            Error::InternalError(format!(
                                "PQ setup payload {name} import: {error:?}"
                            ))
                        });
                }
            };
            let verified = self
                .harness
                .chain
                .verify_envelope_for_gossip(Arc::new(envelope), EnvelopeSource::Rpc)
                .await
                .map_err(|e| {
                    Error::InternalError(format!("setup payload {name} verification: {e:?}"))
                })?;
            self.harness
                .chain
                .process_execution_payload_envelope(
                    block_root,
                    verified,
                    NotifyExecutionLayer::Yes,
                    BlockImportSource::Lookup,
                    || Ok(()),
                )
                .await
                .map(|_| ())
                .map_err(|e| Error::InternalError(format!("setup payload {name} import: {e:?}")))
        })?;
        self.configure_payload_status_for_default();
        result?;
        if status == Some(PayloadStatus::Invalidated) {
            self.block_on_dangerous(self.harness.chain.process_invalid_execution_payload(
                &InvalidationOperation::InvalidateOne { head_hash },
            ))?
            .map_err(|e| {
                Error::InternalError(format!("setup payload {name} invalidation: {e:?}"))
            })?;
        }
        self.block_on_dangerous(self.harness.chain.recompute_head_at_current_slot())?;
        Ok(())
    }

    fn process_proposer_slashing(
        &self,
        path: &Path,
        message_meta: &MessageMeta,
        message_id: MessageId,
        peer_id: PeerId,
    ) -> Result<(), Error> {
        if self
            .spec
            .fork_name_at_slot::<E>(
                self.harness
                    .chain
                    .slot()
                    .map_err(|e| Error::InternalError(format!("slot: {e:?}")))?,
            )
            .pq_enabled()
        {
            let slashing: ProposerSlashingPq =
                ssz_decode_file(&path.join(format!("{}.ssz_snappy", message_meta.message)))?;
            self.network_beacon_processor
                .process_gossip_pq_proposer_slashing(message_id, peer_id, slashing);
            return Ok(());
        }
        let slashing: ProposerSlashingBase =
            ssz_decode_file(&path.join(format!("{}.ssz_snappy", message_meta.message)))?;

        self.network_beacon_processor
            .process_gossip_proposer_slashing(message_id, peer_id, slashing);
        Ok(())
    }

    fn process_attester_slashing(
        &self,
        path: &Path,
        message_meta: &MessageMeta,
        fork_name: ForkName,
        message_id: MessageId,
        peer_id: PeerId,
    ) -> Result<(), Error> {
        let ssz_path = path.join(format!("{}.ssz_snappy", message_meta.message));
        let slashing: AttesterSlashing<E> = if fork_name.pq_enabled() {
            ssz_decode_file(&ssz_path).map(AttesterSlashing::Pq)?
        } else if fork_name.gloas_enabled() {
            ssz_decode_file(&ssz_path).map(AttesterSlashing::Gloas)?
        } else if fork_name.electra_enabled() {
            ssz_decode_file(&ssz_path).map(AttesterSlashing::Electra)?
        } else {
            ssz_decode_file(&ssz_path).map(AttesterSlashing::Base)?
        };

        self.network_beacon_processor
            .process_gossip_attester_slashing(message_id, peer_id, slashing);
        Ok(())
    }

    fn process_beacon_block(
        &self,
        path: &Path,
        message_meta: &MessageMeta,
        message_id: MessageId,
        peer_id: PeerId,
    ) -> Result<(), Error> {
        let block = Arc::new(load_beacon_block(path, &message_meta.message, &self.spec)?);
        let time_ms = self.message_time_ms(message_meta);
        let seen_duration = self.set_time_ms(time_ms)?;

        let process_fn = Box::pin(self.network_beacon_processor.clone().process_gossip_block(
            message_id,
            peer_id,
            Client::default(),
            block,
            self.network_beacon_processor.duplicate_cache.clone(),
            self.network_beacon_processor.invalid_block_storage.clone(),
            seen_duration,
        ));

        self.block_on_dangerous(process_fn)?;
        Ok(())
    }

    fn process_voluntary_exit(
        &self,
        path: &Path,
        message_meta: &MessageMeta,
        message_id: MessageId,
        peer_id: PeerId,
    ) -> Result<(), Error> {
        let voluntary_exit: SignedVoluntaryExit =
            ssz_decode_file(&path.join(format!("{}.ssz_snappy", message_meta.message)))?;
        self.set_message_time(message_meta)?;

        self.network_beacon_processor.process_gossip_voluntary_exit(
            message_id,
            peer_id,
            voluntary_exit,
        );
        Ok(())
    }

    fn process_beacon_attestation(
        &self,
        path: &Path,
        message_meta: &MessageMeta,
        message_id: MessageId,
        peer_id: PeerId,
    ) -> Result<(), Error> {
        let ssz_path = path.join(format!("{}.ssz_snappy", message_meta.message));
        let attestation = if self.spec.pq_fork_epoch == Some(types::Epoch::new(0)) {
            SingleAttestation::Pq(ssz_decode_file(&ssz_path)?)
        } else {
            SingleAttestation::Electra(ssz_decode_file(&ssz_path)?)
        };
        let subnet_id = SubnetId::new(message_meta.subnet_id.ok_or_else(|| {
            Error::FailedToParseTest("missing beacon_attestation subnet_id".into())
        })?);
        let seen_timestamp = self.set_message_time(message_meta)?;

        self.network_beacon_processor
            .clone()
            .process_gossip_attestation(
                message_id,
                peer_id,
                Box::new(attestation),
                subnet_id,
                true,
                ReprocessAllowance::None,
                seen_timestamp,
                None,
            );
        Ok(())
    }

    fn process_beacon_aggregate_and_proof(
        &self,
        path: &Path,
        message_meta: &MessageMeta,
        message_id: MessageId,
        peer_id: PeerId,
    ) -> Result<(), Error> {
        let ssz_path = path.join(format!("{}.ssz_snappy", message_meta.message));
        let aggregate = if self.spec.pq_fork_epoch == Some(types::Epoch::new(0)) {
            ssz_decode_file(&ssz_path).map(SignedAggregateAndProof::Pq)?
        } else if self
            .spec
            .gloas_fork_epoch
            .is_some_and(|epoch| epoch <= self.harness.chain.epoch().unwrap_or_default())
        {
            ssz_decode_file::<types::SignedAggregateAndProofGloas<E>>(&ssz_path)
                .map(SignedAggregateAndProof::Gloas)?
        } else {
            ssz_decode_file::<SignedAggregateAndProofElectra<E>>(&ssz_path)
                .map(SignedAggregateAndProof::Electra)?
        };
        let seen_timestamp = self.set_message_time(message_meta)?;

        self.network_beacon_processor
            .clone()
            .process_gossip_aggregate(
                message_id,
                peer_id,
                Box::new(aggregate),
                ReprocessAllowance::None,
                seen_timestamp,
                None,
            );
        Ok(())
    }

    fn process_bls_to_execution_change(
        &self,
        path: &Path,
        message_meta: &MessageMeta,
        message_id: MessageId,
        peer_id: PeerId,
    ) -> Result<(), Error> {
        let bls_to_execution_change: SignedBlsToExecutionChange =
            ssz_decode_file(&path.join(format!("{}.ssz_snappy", message_meta.message)))?;
        self.set_message_time(message_meta)?;

        self.network_beacon_processor
            .process_gossip_bls_to_execution_change(message_id, peer_id, bls_to_execution_change);
        Ok(())
    }

    fn process_sync_committee_message(
        &self,
        path: &Path,
        message_meta: &MessageMeta,
        message_id: MessageId,
        peer_id: PeerId,
    ) -> Result<(), Error> {
        let sync_message: SyncCommitteeMessage =
            ssz_decode_file(&path.join(format!("{}.ssz_snappy", message_meta.message)))?;
        let subnet_id =
            SyncSubnetId::new(message_meta.subnet_id.ok_or_else(|| {
                Error::FailedToParseTest("missing sync_committee subnet_id".into())
            })?);
        let seen_timestamp = self.set_message_time(message_meta)?;

        self.network_beacon_processor
            .process_gossip_sync_committee_signature(
                message_id,
                peer_id,
                sync_message,
                subnet_id,
                seen_timestamp,
            );
        Ok(())
    }

    fn process_sync_committee_contribution_and_proof(
        &self,
        path: &Path,
        message_meta: &MessageMeta,
        message_id: MessageId,
        peer_id: PeerId,
    ) -> Result<(), Error> {
        let contribution: SignedContributionAndProof<E> =
            ssz_decode_file(&path.join(format!("{}.ssz_snappy", message_meta.message)))?;
        let seen_timestamp = self.set_message_time(message_meta)?;

        self.network_beacon_processor
            .process_sync_committee_contribution(message_id, peer_id, contribution, seen_timestamp);
        Ok(())
    }

    fn set_message_time(&self, message_meta: &MessageMeta) -> Result<Duration, Error> {
        let time_ms = self.message_time_ms(message_meta);
        self.set_time_ms(time_ms)
    }

    fn message_time_ms(&self, message_meta: &MessageMeta) -> u64 {
        message_meta.current_time_ms.unwrap_or(self.current_time_ms)
    }

    fn validation_result(
        &self,
        message_id: &MessageId,
        peer_id: &PeerId,
    ) -> Result<MessageAcceptance, Error> {
        let mut network_rx = self
            .network_rx
            .lock()
            .map_err(|_| Error::InternalError("network receiver lock poisoned".into()))?;
        while let Ok(network_message) = network_rx.try_recv() {
            if let NetworkMessage::ValidationResult {
                propagation_source,
                message_id: received_message_id,
                validation_result,
            } = network_message
                && &received_message_id == message_id
                && &propagation_source == peer_id
            {
                return Ok(validation_result);
            }
        }

        Err(Error::InternalError(
            "gossip processing did not emit a validation result".into(),
        ))
    }

    fn import_setup_block(
        &self,
        block: SignedBeaconBlock<E>,
        payload_status: Option<PayloadStatus>,
    ) -> Result<(), Error> {
        let block_root = block.canonical_root();
        // Configure the mock EL for this setup block only, then restore the default before
        // validating gossip messages.
        self.configure_payload_status(&block, payload_status);
        let result = self.block_on_dangerous(self.network_beacon_processor.chain.process_block(
            block_root,
            LookupBlock::new(block_root, Arc::new(block.clone())),
            NotifyExecutionLayer::Yes,
            BlockImportSource::Lookup,
            || Ok(()),
        ))?;
        self.configure_payload_status_for_default();

        match result {
            Ok(_) => {
                if payload_status == Some(PayloadStatus::Invalidated)
                    && !block.fork_name_unchecked().gloas_enabled()
                {
                    // The block has been imported optimistically. Mark its payload invalid in fork
                    // choice so descendants observe an invalid execution parent.
                    let head_hash = block
                        .message()
                        .execution_payload()
                        .map_err(|e| {
                            Error::InternalError(format!(
                                "setup block {block_root:?} has no execution payload: {e:?}"
                            ))
                        })?
                        .block_hash();
                    self.block_on_dangerous(self.harness.chain.process_invalid_execution_payload(
                        &InvalidationOperation::InvalidateOne { head_hash },
                    ))?
                    .map_err(|e| {
                        Error::InternalError(format!(
                            "setup block {block_root:?} invalidation failed: {e:?}"
                        ))
                    })?;
                }
                Ok(())
            }
            Err(BlockError::DuplicateFullyImported(_))
            | Err(BlockError::DuplicateImportStatusUnknown(_))
            | Err(BlockError::GenesisBlock) => Ok(()),
            Err(e) => Err(Error::InternalError(format!(
                "setup block {block_root:?} import failed: {e:?}"
            ))),
        }
    }

    fn configure_payload_status(
        &self,
        block: &SignedBeaconBlock<E>,
        status: Option<PayloadStatus>,
    ) {
        let Some(mock_execution_layer) = self.harness.mock_execution_layer.as_ref() else {
            return;
        };
        match status {
            Some(PayloadStatus::NotValidated) | Some(PayloadStatus::Invalidated) => {
                mock_execution_layer.server.all_payloads_syncing(true);
            }
            Some(PayloadStatus::Valid) | None => {
                mock_execution_layer.server.all_payloads_valid();
            }
        }

        if status == Some(PayloadStatus::Valid)
            && let Ok(payload) = block.message().execution_payload()
        {
            let block_hash = payload.block_hash();
            mock_execution_layer.server.set_payload_statuses(
                block_hash,
                PayloadStatusV1 {
                    status: PayloadStatusV1Status::Valid,
                    latest_valid_hash: Some(block_hash),
                    validation_error: None,
                    inclusion_list_satisfied: None,
                },
            );
        }
    }

    fn configure_payload_status_for_default(&self) {
        if let Some(mock_execution_layer) = self.harness.mock_execution_layer.as_ref() {
            mock_execution_layer.server.all_payloads_valid();
        }
    }

    fn set_time_ms(&self, time_ms: u64) -> Result<Duration, Error> {
        let current_time = Duration::from_secs(self.genesis_time)
            .checked_add(Duration::from_millis(time_ms))
            .ok_or_else(|| Error::FailedToParseTest("message time overflow".into()))?;
        self.harness.chain.slot_clock.set_current_time(current_time);
        let slot = self
            .harness
            .chain
            .slot()
            .map_err(|e| Error::InternalError(format!("unable to read slot clock: {e:?}")))?;
        self.harness
            .chain
            .canonical_head
            .fork_choice_write_lock()
            .update_time(slot)
            .map_err(|e| {
                Error::InternalError(format!("unable to update fork choice time: {e:?}"))
            })?;
        Ok(current_time)
    }

    fn block_on_dangerous<F: Future>(&self, future: F) -> Result<F::Output, Error> {
        self.harness
            .chain
            .task_executor
            .clone()
            .block_on_dangerous(future, "gossip_validation")
            .ok_or_else(|| Error::InternalError("runtime shutdown".into()))
    }
}

impl Topic {
    fn requires_synthetic_anchor(self) -> bool {
        matches!(
            self,
            Self::VoluntaryExit
                | Self::BeaconAttestation
                | Self::BeaconAggregateAndProof
                | Self::BlsToExecutionChange
                | Self::SyncCommittee
                | Self::SyncCommitteeContributionAndProof
        )
    }
}

impl<E: EthSpec> GossipValidation<E> {
    fn testing_spec(path: &Path, fork_name: ForkName) -> Result<ChainSpec, Error> {
        let mut spec = testing_spec::<E>(fork_name);
        let config_path = path.join("config.yaml");
        if !config_path.exists() {
            return Ok(spec);
        }

        let case_config: types::Config = yaml_decode_file(&config_path)?;
        spec = case_config
            .apply_to_chain_spec::<E>(&spec)
            .ok_or_else(|| Error::FailedToParseTest("snapshot config preset mismatch".into()))?;
        Ok(spec)
    }

    fn has_known_harness_limitation(&self) -> bool {
        const IGNORED_BEACON_BLOCK_CASES: &[&str] = &[
            // These vectors record a consensus-failed setup block so descendants can be classified
            // using the known-invalid parent. Lighthouse does not insert consensus-invalid blocks
            // into fork choice, so these preconditions cannot be constructed through the
            // production import path.
            "gossip_beacon_block__ignore_parent_consensus_failed_execution_known",
            "gossip_beacon_block__reject_parent_consensus_failed_execution_not_verified",
            "gossip_beacon_block__reject_parent_failed_validation",
        ];
        const UNSUPPORTED_TIMING_BOUNDARY_CASES: &[&str] = &[
            "accepts_at_slot_start",
            "accepts_first_slot_when_epoch_window_closes",
            "accepts_first_slot_when_epoch_window_opens",
            "accepts_last_slot_at_slot_start",
            "accepts_last_slot_one_millisecond_before_slot_start",
            "accepts_last_slot_when_epoch_window_closes",
            "accepts_one_millisecond_before_slot_start",
        ];
        let Some(case_name) = self.path.file_name().and_then(|name| name.to_str()) else {
            return false;
        };

        match self.meta.topic {
            Topic::BeaconBlock => IGNORED_BEACON_BLOCK_CASES.contains(&case_name),
            Topic::BeaconAttestation | Topic::BeaconAggregateAndProof => {
                // These vectors require fixture history that the production-backed harness cannot
                // construct: a retained consensus-invalid block, an unknown finalized root, or a
                // known but unfinalized slot-zero block.
                self.meta.blocks.iter().any(|block| block.failed)
                    || matches!(
                        self.meta.finalized_checkpoint,
                        Some(FinalizedCheckpoint::Root { .. })
                    )
                    || UNSUPPORTED_TIMING_BOUNDARY_CASES
                        .iter()
                        .any(|suffix| case_name.ends_with(suffix))
            }
            _ => false,
        }
    }

    /// The tests advance the state to the anchor block's slot without applying the block, so the
    /// state's `latest_block_header` still points to an earlier block.
    fn has_spec_synthetic_anchor(
        &self,
        index: usize,
        blocks: &HashMap<String, SignedBeaconBlock<E>>,
    ) -> Result<bool, Error> {
        let Some(block) = self
            .meta
            .blocks
            .get(index)
            .and_then(|setup_block| blocks.get(&setup_block.block))
        else {
            return Ok(false);
        };
        let mut state = self.state.clone();
        let state_root = state
            .update_tree_hash_cache()
            .map_err(|error| Error::InternalError(format!("unable to hash state: {error:?}")))?;
        Ok(block.slot() == state.slot()
            && block.canonical_root() != state.get_latest_block_root(state_root))
    }

    fn is_advanced_timing_ignore(&self) -> bool {
        let Some(case_name) = self.path.file_name().and_then(|name| name.to_str()) else {
            return false;
        };
        matches!(
            self.meta.topic,
            Topic::BeaconAttestation | Topic::BeaconAggregateAndProof
        ) && [
            "ignores_first_slot_after_epoch_window_closes",
            "ignores_first_slot_before_epoch_window_opens",
            "ignores_last_slot_after_epoch_window_closes",
        ]
        .iter()
        .any(|suffix| case_name.ends_with(suffix))
    }

    /// The start of the latest slot of the state and the setup blocks.
    fn current_time_ms(
        &self,
        blocks: &HashMap<String, SignedBeaconBlock<E>>,
        spec: &ChainSpec,
    ) -> Result<u64, Error> {
        let slot = self
            .meta
            .blocks
            .iter()
            .filter_map(|setup_block| blocks.get(&setup_block.block))
            .map(|block| block.slot())
            .fold(self.state.slot(), Slot::max);
        slot_time_ms(slot, spec)
    }

    fn finalized_checkpoint(
        &self,
        blocks: &HashMap<String, SignedBeaconBlock<E>>,
    ) -> Result<Option<Checkpoint>, Error> {
        if let Some(checkpoint) = &self.meta.finalized_checkpoint {
            return checkpoint.checkpoint(blocks).map(Some);
        }

        let checkpoint = self.state.finalized_checkpoint();
        // The initial state uses a zero-root finalized checkpoint. Lighthouse production fork
        // choice represents that genesis anchor by the real genesis block root, so let the anchor
        // helper use its production default for this placeholder case.
        Ok((checkpoint.epoch.as_u64() != 0 || !checkpoint.root.is_zero()).then_some(checkpoint))
    }

    fn load_beacon_blocks(
        &self,
        _spec: &ChainSpec,
    ) -> Result<HashMap<String, SignedBeaconBlock<E>>, Error> {
        let mut block_names = HashSet::new();
        block_names.extend(self.meta.blocks.iter().map(|block| block.block.clone()));
        // Message blocks must be decoded at admission, where an over-limit
        // SSZ message is rejected. Preloading them turns that correct rejection
        // into a fixture setup error before the production decoder is called.
        if let Some(FinalizedCheckpoint::Block { block, .. }) = &self.meta.finalized_checkpoint {
            block_names.insert(block.clone());
        }

        block_names
            .into_iter()
            .map(|name| {
                let block =
                    ssz_decode_file_with(&self.path.join(format!("{name}.ssz_snappy")), |bytes| {
                        SignedBeaconBlock::from_ssz_bytes_by_fork(
                            bytes,
                            self.state.fork_name_unchecked(),
                        )
                    })?;
                Ok((name, block))
            })
            .collect()
    }
}

fn slot_time_ms(slot: Slot, spec: &ChainSpec) -> Result<u64, Error> {
    let slots_since_genesis = slot
        .as_u64()
        .checked_sub(spec.genesis_slot.as_u64())
        .ok_or_else(|| Error::FailedToParseTest("state is before genesis slot".into()))?;
    let slot_duration_ms = u64::try_from(spec.get_slot_duration().as_millis()).map_err(|_| {
        Error::FailedToParseTest("slot duration does not fit in milliseconds".into())
    })?;
    slots_since_genesis
        .checked_mul(slot_duration_ms)
        .ok_or_else(|| Error::FailedToParseTest("current time overflow".into()))
}

impl FinalizedCheckpoint {
    fn checkpoint<E: EthSpec>(
        &self,
        blocks: &HashMap<String, SignedBeaconBlock<E>>,
    ) -> Result<Checkpoint, Error> {
        match self {
            FinalizedCheckpoint::Root { epoch, root } => Ok(Checkpoint {
                epoch: (*epoch).into(),
                root: *root,
            }),
            FinalizedCheckpoint::Block { epoch, block } => {
                let block = blocks.get(block).ok_or_else(|| {
                    Error::FailedToParseTest(format!("unknown finalized checkpoint block {block}"))
                })?;
                Ok(Checkpoint {
                    epoch: (*epoch).into(),
                    root: block.canonical_root(),
                })
            }
        }
    }
}

fn load_beacon_block<E: EthSpec>(
    path: &Path,
    name: &str,
    spec: &ChainSpec,
) -> Result<SignedBeaconBlock<E>, Error> {
    ssz_decode_file_with(&path.join(format!("{name}.ssz_snappy")), |bytes| {
        SignedBeaconBlock::from_ssz_bytes(bytes, spec)
    })
}

fn synthetic_anchor<E: EthSpec>(
    mut state: BeaconState<E>,
    spec: &ChainSpec,
) -> Result<(BeaconState<E>, SignedBeaconBlock<E>), Error> {
    let mut block = BeaconBlock::empty(spec);
    *block.slot_mut() = state.slot();
    *block.proposer_index_mut() = state.latest_block_header().proposer_index;

    let header = state.latest_block_header_mut();
    header.slot = block.slot();
    header.proposer_index = block.proposer_index();
    header.parent_root = block.parent_root();
    header.state_root = Hash256::ZERO;
    header.body_root = block.body_root();

    *block.state_root_mut() = state
        .update_tree_hash_cache()
        .map_err(|error| Error::InternalError(format!("unable to hash anchor state: {error:?}")))?;

    Ok((state, SignedBeaconBlock::with_empty_signature(block)))
}
