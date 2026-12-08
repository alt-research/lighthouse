//! Independent native builder process; validator clients never own this key.
#[cfg(test)]
mod engine_tests;
mod plan;
#[cfg(test)]
mod tests;

use super::{Kind, Paths, open_session, value};
use clap::{Arg, ArgAction, ArgMatches, Command};
use environment::Environment;
use eth2::{
    BeaconNodeHttpClient, SensitiveUrl, Timeouts, native_builder::NativeBuilderInputs8288,
    types::BlockId,
};
use eth2_network_config::{Eth2NetworkConfig, GenesisStateSource};
use execution_layer::{
    BlockProposalContentsGloas, ForkchoiceState, GetPayloadResponse, NewPayloadRequest,
    NewPayloadRequestGloas, PayloadAttributes, PayloadStatusV1Status, auth::Auth,
    http::HttpJsonRpc,
};
use plan::Plan;
use slashing_protection::xmss_builder_journal_v022::{
    BuilderJournal, Identity, MAX_LIVE_BUILDER_PLANS, PlanKind,
};
use std::{
    collections::{HashMap, HashSet},
    path::Path,
    sync::Arc,
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use tokio::task::{AbortHandle, JoinSet};
use tree_hash::TreeHash;
use types::*;

pub fn cli() -> Command {
    let mut command = Command::new("pq022-builder")
        .about("Run our independent native SDK022 builder with existing complete history, fence and durable public-plan journal");
    for name in [
        "beacon-node",
        "execution-endpoint",
        "execution-jwt",
        "builder-index",
        "bid-value-gwei",
        "keystore",
        "password-file",
        "material-dir",
        "slashing-protection-db",
        "fence-root",
        "journal-dir",
    ] {
        command = command.arg(
            Arg::new(name)
                .long(name)
                .required(true)
                .action(ArgAction::Set),
        );
    }
    command
}

pub fn run<E: EthSpec>(
    env: Environment<E>,
    network: Eth2NetworkConfig,
    matches: &ArgMatches,
) -> Result<(), String> {
    let handle = env
        .core_context()
        .executor
        .handle()
        .ok_or("shutdown in progress")?;
    handle.block_on(async {
        tokio::select! {
            result = run_async::<E>(network, matches) => result,
            result = shutdown() => result,
        }
    })
}

async fn shutdown() -> Result<(), String> {
    #[cfg(unix)]
    {
        let mut terminate =
            tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
                .map_err(|error| error.to_string())?;
        tokio::select! {
            result = tokio::signal::ctrl_c() => result.map_err(|error| error.to_string()),
            _ = terminate.recv() => Ok(()),
        }
    }
    #[cfg(not(unix))]
    tokio::signal::ctrl_c()
        .await
        .map_err(|error| error.to_string())
}

fn now_ms() -> Result<u128, String> {
    Ok(SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|error| error.to_string())?
        .as_millis())
}
fn slot_time_ms(spec: &ChainSpec, genesis_time: u64, slot: Slot) -> Result<u128, String> {
    u128::from(slot.as_u64())
        .checked_mul(spec.get_slot_duration().as_millis())
        .and_then(|offset| (u128::from(genesis_time) * 1000).checked_add(offset))
        .ok_or_else(|| "native builder slot time overflow".into())
}
fn slot_at_time(spec: &ChainSpec, genesis_time: u64, now: u128) -> Result<Option<Slot>, String> {
    let duration = spec.get_slot_duration().as_millis();
    if duration == 0 {
        return Err("native builder slot duration is zero".into());
    }
    let genesis = u128::from(genesis_time) * 1000;
    if now < genesis {
        return Ok(None);
    }
    Ok(Some(Slot::new(
        u64::try_from((now - genesis) / duration).map_err(|_| "native builder slot overflow")?,
    )))
}
fn local_slot(spec: &ChainSpec, genesis_time: u64) -> Result<Option<Slot>, String> {
    slot_at_time(spec, genesis_time, now_ms()?)
}
fn publication_due_at(
    spec: &ChainSpec,
    genesis_time: u64,
    slot: Slot,
    now: u128,
) -> Result<bool, String> {
    let due = slot_time_ms(spec, genesis_time, slot.saturating_sub(1u64))?
        .checked_add(spec.get_payload_attestation_due().as_millis())
        .ok_or("native builder publication deadline overflow")?;
    Ok(now >= due)
}
fn publication_due(spec: &ChainSpec, genesis_time: u64, slot: Slot) -> Result<bool, String> {
    publication_due_at(spec, genesis_time, slot, now_ms()?)
}

fn check_identity(input: &NativeBuilderInputs8288, identity: &Identity) -> Result<(), String> {
    if input.consensus_profile != identity.profile
        || input.genesis_validators_root != identity.genesis_validators_root
        || input.fork.current_version != identity.fork_version
        || input.builder_index != identity.builder_index
        || input.builder_pubkey != identity.public_key
    {
        return Err("beacon native builder input differs from local chain/key/index/fork".into());
    }
    Ok(())
}

fn auction_available(
    input: &NativeBuilderInputs8288,
    journal: &BuilderJournal<'_>,
) -> Result<bool, String> {
    let Some(highest) = input.highest_bid.as_ref() else {
        return Ok(true);
    };
    if highest.builder_index == journal.identity().builder_index {
        if !journal
            .plans()
            .any(|(_, metadata)| metadata.bid_root == highest.bid_root)
        {
            return Err("observed own native bid is absent from complete retained builder plans; restore history before signing".into());
        }
        return Ok(highest.value_gwei <= input.bid_value_gwei);
    }
    Ok(highest.value_gwei < input.bid_value_gwei)
}

async fn run_async<E: EthSpec>(
    network: Eth2NetworkConfig,
    matches: &ArgMatches,
) -> Result<(), String> {
    let spec = Arc::new(network.chain_spec::<E>()?);
    spec.validate_consensus_profile()?;
    if !spec.consensus_profile.requires_native_il_materials()
        || spec.fork_name_at_epoch(E::genesis_epoch()) != ForkName::Pq022
        || !matches!(
            network.genesis_state_source,
            GenesisStateSource::IncludedBytes
        )
    {
        return Err(
            "native builder requires the actual local SDK022 material-profile genesis.ssz".into(),
        );
    }
    let genesis = network
        .genesis_state::<E>(None, Duration::from_secs(8))
        .await?
        .ok_or("actual local native genesis required")?;
    let gvr = genesis.genesis_validators_root();
    let genesis_time = genesis.genesis_time();
    let index: u64 = value(matches, "builder-index")?
        .parse()
        .map_err(|_| "invalid builder-index")?;
    let bid_value: u64 = value(matches, "bid-value-gwei")?
        .parse()
        .map_err(|_| "invalid bid-value-gwei")?;
    if index == consts::gloas::BUILDER_INDEX_SELF_BUILD || gvr.is_zero() {
        return Err("registered native builder index and nonzero genesis root required".into());
    }
    let paths = Paths {
        keystore: value(matches, "keystore")?.into(),
        password: value(matches, "password-file")?.into(),
        material: value(matches, "material-dir")?.into(),
        history: value(matches, "slashing-protection-db")?.into(),
        fences: value(matches, "fence-root")?.into(),
    };
    let mut session = open_session(&paths, gvr, spec.deposit_chain_id, Kind::Builder)?;
    let identity = Identity {
        profile: spec.consensus_profile,
        genesis_validators_root: gvr,
        public_key: session.signer.public_key(),
        chain_id: spec.deposit_chain_id,
        builder_index: index,
        fork_version: spec.pq_fork_version,
    };
    let bn = BeaconNodeHttpClient::new(
        value(matches, "beacon-node")?
            .parse::<SensitiveUrl>()
            .map_err(|error| error.to_string())?,
        Timeouts::set_all(Duration::from_secs(8)),
    )
    .with_consensus_profile(spec.consensus_profile);
    let engine = Arc::new(
        HttpJsonRpc::new_with_auth(
            value(matches, "execution-endpoint")?
                .parse::<SensitiveUrl>()
                .map_err(|error| error.to_string())?,
            Auth::new_with_path(value(matches, "execution-jwt")?.into(), None, None)
                .map_err(|error| format!("native Engine JWT: {error:?}"))?,
            None,
        )
        .map_err(|error| format!("native Engine: {error:?}"))?
        .with_consensus_profile(spec.consensus_profile),
    );
    let journal_dir = Path::new(value(matches, "journal-dir")?);
    let kzg = Arc::new(
        kzg::Kzg::new_from_trusted_setup_no_precomp(&network.kzg_trusted_setup)
            .map_err(|error| format!("native builder trusted setup: {error:?}"))?,
    );
    let retained = session
        .signer
        .builder_journal_root()
        .map_err(|error| format!("native builder history: {error:?}"))?
        .is_some();
    // Restore an existing journal before any remote availability/preferences
    // gate. Missing history/plan data must not turn into a fresh signer.
    if retained {
        let mut journal = BuilderJournal::open(journal_dir, identity, &mut session.signer)?;
        validate_retained::<E>(&journal, &spec)?;
        check_network(&bn, &engine, &spec, gvr, genesis_time).await?;
        run_loop::<E>(
            &bn,
            engine,
            kzg,
            spec,
            genesis_time,
            bid_value,
            &mut journal,
        )
        .await
    } else {
        check_network(&bn, &engine, &spec, gvr, genesis_time).await?;
        // Registration index may change before finalization. Do not bind a new
        // journal to that provisional index, or sign a bid for an inactive key.
        loop {
            if let Some(slot) = local_slot(&spec, genesis_time)? {
                match bn
                    .get_native_builder_inputs(slot.saturating_add(1u64), index, bid_value, None)
                    .await
                {
                    Ok(input) => {
                        check_identity(&input, &identity)?;
                        if input.builder_eligible() {
                            break;
                        }
                        tracing::info!(%slot, index, "Waiting for actual finalized native builder activation/collateral");
                    }
                    Err(error) => tracing::debug!(
                        ?error,
                        index,
                        "Native builder registration/preferences not ready"
                    ),
                }
            }
            tokio::time::sleep(Duration::from_secs(1)).await;
        }
        let mut journal = BuilderJournal::open(journal_dir, identity, &mut session.signer)?;
        run_loop::<E>(
            &bn,
            engine,
            kzg,
            spec,
            genesis_time,
            bid_value,
            &mut journal,
        )
        .await
    }
}

fn validate_retained<E: EthSpec>(
    journal: &BuilderJournal<'_>,
    spec: &ChainSpec,
) -> Result<(), String> {
    for (id, _) in journal.plans() {
        Plan::<E>::restore(&journal.load(id)?, journal, spec)?;
    }
    Ok(())
}

async fn check_network(
    bn: &BeaconNodeHttpClient,
    engine: &HttpJsonRpc,
    spec: &ChainSpec,
    gvr: Hash256,
    genesis_time: u64,
) -> Result<(), String> {
    let remote = bn
        .get_beacon_genesis()
        .await
        .map_err(|error| format!("native beacon genesis: {error:?}"))?
        .data;
    check_genesis_binding(&remote, spec, gvr, genesis_time)?;
    let capabilities = engine
        .get_engine_capabilities(Some(Duration::ZERO))
        .await
        .map_err(|error| format!("native Engine capabilities: {error:?}"))?;
    if !(capabilities.get_payload_v8
        && capabilities.forkchoice_updated_v5
        && capabilities.new_payload_pq_il_v2
        && capabilities.get_inclusion_list_pq_v1
        && capabilities.verify_inclusion_list_pq_v1)
    {
        return Err("native builder requires getPayloadV8/FCUv5/newPayloadPqIlV2 and native IL methods; no legacy fallback".into());
    }
    Ok(())
}

fn check_genesis_binding(
    remote: &eth2::types::GenesisData,
    spec: &ChainSpec,
    gvr: Hash256,
    genesis_time: u64,
) -> Result<(), String> {
    // Standard Beacon API metadata names GENESIS_FORK_VERSION, including when
    // PQ is already active at genesis. Current native fork checks are made
    // independently against the builder input's actual state/fork context.
    if remote.genesis_validators_root != gvr
        || remote.genesis_time != genesis_time
        || remote.genesis_fork_version != spec.genesis_fork_version
    {
        return Err("native builder beacon genesis differs from actual local genesis.ssz".into());
    }
    Ok(())
}

type BuildKey = (Slot, Hash256);
fn take_current_job(
    pending: &mut HashMap<BuildKey, AbortHandle>,
    key: BuildKey,
    id: tokio::task::Id,
) -> bool {
    if pending.get(&key).is_some_and(|task| task.id() == id) {
        pending.remove(&key);
        true
    } else {
        false
    }
}
// Blocking validation can outlive cancellation of its async build job. The
// permit lives inside that closure, so repeated reorg/timeout cancellation
// cannot detach an unbounded number of CPU jobs or retained input snapshots.
static VALIDATION_WORKERS: std::sync::LazyLock<Arc<tokio::sync::Semaphore>> =
    std::sync::LazyLock::new(|| Arc::new(tokio::sync::Semaphore::new(2)));

async fn build<E: EthSpec>(
    engine: Arc<HttpJsonRpc>,
    kzg: Arc<kzg::Kzg>,
    spec: Arc<ChainSpec>,
    input: NativeBuilderInputs8288,
) -> Result<Plan<E>, String> {
    let mut attributes = PayloadAttributes::new(
        input.timestamp,
        input.prev_randao,
        input.builder_execution_address,
        Some(input.withdrawals.clone()),
        Some(input.parent_block_root),
        Some(input.slot.as_u64()),
        Some(input.target_gas_limit),
        Some(input.inclusion_list_transactions.clone()),
    );
    let PayloadAttributes::V5(attributes_v5) = &mut attributes else {
        return Err("native builder V5 attributes required".into());
    };
    attributes_v5.dependency_inclusion_materials = Some(input.inclusion_list_materials.to_vec());
    let result = engine
        .forkchoice_updated(
            ForkchoiceState {
                head_block_hash: input.parent_block_hash,
                safe_block_hash: input.safe_block_hash,
                finalized_block_hash: input.finalized_block_hash,
            },
            Some(attributes),
            None,
        )
        .await
        .map_err(|error| format!("native build FCU: {error:?}"))?;
    if result.payload_status.status != PayloadStatusV1Status::Valid {
        return Err(format!(
            "native build parent is not VALID: {:?}",
            result.payload_status
        ));
    }
    let id = result.payload_id.ok_or("native build missing payload ID")?;
    // Keep this exact ID while the proof job runs. A getPayload retry must not
    // issue another FCU and restart the expensive job.
    let response = loop {
        match engine.get_payload::<E>(ForkName::Pq022, id).await {
            Ok(response) => break response,
            Err(error) => {
                tracing::debug!(?error, slot = %input.slot, "Native payload proof job not ready");
                tokio::time::sleep(Duration::from_millis(500)).await;
            }
        }
    };
    let GetPayloadResponse::Pq022(response) = response else {
        return Err("native builder received a legacy Engine payload".into());
    };
    let work = VALIDATION_WORKERS
        .clone()
        .acquire_owned()
        .await
        .map_err(|_| "native builder validation workers closed")?;
    let (plan, input) = tokio::task::spawn_blocking(move || {
        let _work = work;
        let plan = Plan::<E>::from_engine(
            &input,
            BlockProposalContentsGloas::try_from(response)
                .map_err(|error| format!("native payload contents: {error:?}"))?,
            &spec,
        )?;
        plan.verify_blob_data(&kzg)?;
        Ok::<_, String>((plan, input))
    })
    .await
    .map_err(|error| format!("native builder payload validation task: {error:?}"))??;
    let status = engine
        .new_payload(NewPayloadRequest::Gloas(NewPayloadRequestGloas {
            execution_payload: &plan.payload,
            execution_requests: ExecutionRequestsRef::Pq022(&plan.requests),
            parent_beacon_block_root: plan.bid.parent_block_root,
            versioned_hashes: plan
                .bid
                .blob_kzg_commitments
                .iter()
                .map(
                    state_processing::per_block_processing::deneb::kzg_commitment_to_versioned_hash,
                )
                .collect(),
            native_inclusion_list_transactions: Some(input.inclusion_list_transactions),
            native_inclusion_list_materials: Some(input.inclusion_list_materials.to_vec()),
        }))
        .await
        .map_err(|error| format!("native built payload validation: {error:?}"))?;
    if status.status != PayloadStatusV1Status::Valid
        || status.latest_valid_hash != Some(plan.payload.block_hash)
        || status.inclusion_list_satisfied != Some(true)
    {
        return Err(format!(
            "native built payload lacks exact VALID/IL-satisfied verdict: {status:?}"
        ));
    }
    Ok(plan)
}

async fn publish<E: EthSpec>(
    bn: &BeaconNodeHttpClient,
    journal: &BuilderJournal<'_>,
    id: Hash256,
    spec: &ChainSpec,
    genesis_time: u64,
) -> Result<(), String> {
    let token = journal.load(id)?;
    let plan = Plan::<E>::restore(&token, journal, spec)?;
    check_publication_window(spec, genesis_time, plan.bid.slot)?;
    let signed = plan.signed_bid(journal, &token, spec)?;
    // Coverage is independently authenticated and bound to the whole unsigned
    // bid. It does not replace the beacon node's complete material/EL checks.
    let coverage = plan.signed_coverage(journal, &token)?;
    bn.post_native_il_coverage_8288(&coverage)
        .await
        .map_err(|error| format!("native coverage publication: {error:?}"))?;
    check_publication_window(spec, genesis_time, plan.bid.slot)?;
    bn.post_beacon_execution_payload_bids_ssz(
        &SignedExecutionPayloadBid::Pq022(signed),
        ForkName::Pq022,
    )
    .await
    .map_err(|error| format!("native bid publication: {error:?}"))?;
    tracing::info!(slot = %plan.bid.slot, root = ?plan.bid.tree_hash_root(), "Published durable native builder bid and coverage");
    Ok(())
}

fn check_publication_window(spec: &ChainSpec, genesis_time: u64, slot: Slot) -> Result<(), String> {
    if !publication_allowed_at(spec, genesis_time, slot, now_ms()?)? {
        return Err(
            "native builder publication is outside current/next slot and previous PTC deadline"
                .into(),
        );
    }
    Ok(())
}
fn publication_allowed_at(
    spec: &ChainSpec,
    genesis_time: u64,
    slot: Slot,
    now: u128,
) -> Result<bool, String> {
    let Some(current) = slot_at_time(spec, genesis_time, now)? else {
        return Ok(false);
    };
    Ok(slot != Slot::new(0)
        && (slot == current || slot == current.saturating_add(1u64))
        && publication_due_at(spec, genesis_time, slot, now)?)
}

async fn reveal<E: EthSpec>(
    bn: &BeaconNodeHttpClient,
    spec: &ChainSpec,
    journal: &mut BuilderJournal<'_>,
    revealed: &mut HashMap<Hash256, Slot>,
) -> Result<(), String> {
    let candidates: Vec<_> = journal
        .plans()
        .filter(|(_, meta)| meta.kind == PlanKind::Candidate)
        .map(|(id, meta)| (id, meta.clone()))
        .collect();
    for (id, metadata) in candidates {
        let header = match bn
            .get_beacon_headers_block_id(BlockId::Slot(metadata.slot))
            .await
        {
            Ok(Some(header)) => header,
            Ok(None) => continue,
            Err(error) => {
                tracing::debug!(?error, slot = %metadata.slot, "Native selected header unavailable");
                continue;
            }
        };
        let root = header.data.root;
        if !header.data.canonical
            || header.execution_optimistic != Some(false)
            || header.data.header.message.slot != metadata.slot
            || revealed.contains_key(&root)
        {
            continue;
        }
        let response = match bn.get_beacon_blocks::<E>(BlockId::Root(root)).await {
            Ok(Some(response)) => response,
            Ok(None) => continue,
            Err(error) => {
                tracing::debug!(?error, ?root, "Native selected block unavailable");
                continue;
            }
        };
        let SignedBeaconBlock::Pq022(block) = response.data() else {
            continue;
        };
        if response.metadata().execution_optimistic != Some(false)
            || block.message.tree_hash_root() != root
            || block.message.parent_root != metadata.parent_block_root
            || block.message.slot != metadata.slot
            || block
                .message
                .body
                .signed_execution_payload_bid
                .message
                .tree_hash_root()
                != metadata.bid_root
        {
            continue;
        }
        let token = journal.load(id)?;
        let plan = Plan::<E>::restore(&token, journal, spec)?;
        // The proposer must have included our exact *signed* bid. An unsigned
        // root match or a payload hash alone cannot authorize an envelope.
        if block.message.body.signed_execution_payload_bid
            != plan.signed_bid(journal, &token, spec)?
        {
            continue;
        }
        let selected = plan.commit(journal, Some(root))?;
        let contents = plan.signed_envelope(journal, &selected, spec)?;
        if let Err(error) = bn
            .post_beacon_execution_payload_envelope_pq022(&contents)
            .await
        {
            tracing::debug!(?error, ?root, "Native selected envelope retry retained");
            continue;
        }
        revealed.insert(root, metadata.slot);
        tracing::info!(slot = %metadata.slot, ?root, "Published builder-owned selected native envelope");
    }
    Ok(())
}

async fn run_loop<E: EthSpec>(
    bn: &BeaconNodeHttpClient,
    engine: Arc<HttpJsonRpc>,
    kzg: Arc<kzg::Kzg>,
    spec: Arc<ChainSpec>,
    genesis_time: u64,
    bid_value: u64,
    journal: &mut BuilderJournal<'_>,
) -> Result<(), String> {
    let mut jobs = JoinSet::new();
    let mut pending: HashMap<BuildKey, AbortHandle> = HashMap::new();
    let mut ready: Vec<Plan<E>> = Vec::new();
    let mut published = HashSet::new();
    let mut revealed = HashMap::new();
    let mut interval = tokio::time::interval(Duration::from_secs(1));
    interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    loop {
        tokio::select! {
            result = jobs.join_next_with_id(), if !jobs.is_empty() => {
                match result {
                    Some(Ok((id, (key, result)))) if take_current_job(&mut pending, key, id) => {
                        match result {
                            Ok(plan) => ready.push(plan),
                            Err(error) => tracing::debug!(%error, slot = %key.0, "Native builder job unavailable"),
                        }
                    }
                    Some(Err(error)) => {
                        pending.retain(|_, task| task.id() != error.id());
                        tracing::debug!(?error, "Native builder task stopped");
                    }
                    _ => (), // A retired job cannot replace/untrack its successor.
                }
            }
            _ = interval.tick() => {
                let Some(current) = local_slot(&spec, genesis_time)? else { continue; };
                let final_header = bn.get_beacon_headers_block_id(BlockId::Finalized).await;
                if let Ok(Some(header)) = final_header
                    && header.finalized == Some(true) && header.data.canonical
                    && header.execution_optimistic == Some(false)
                    && header.data.header.message.tree_hash_root() == header.data.root
                {
                    let finalized = header.data.header.message.slot;
                    journal.prune_finalized(finalized)?;
                    revealed.retain(|_, slot| *slot > finalized);
                    published.retain(|id| journal.plans().any(|(active, _)| active == *id));
                }
                reveal::<E>(bn, &spec, journal, &mut revealed).await?;
                pending.retain(|(slot, _), task| {
                    if *slot < current || *slot > current.saturating_add(1u64) { task.abort(); false } else { true }
                });
                ready.retain(|plan| plan.bid.slot >= current && plan.bid.slot <= current.saturating_add(1u64));
                for slot in [current, current.saturating_add(1u64)] {
                    if slot == Slot::new(0) { continue; }
                    let input = match bn.get_native_builder_inputs(slot, journal.identity().builder_index, bid_value, None).await {
                        Ok(input) => input,
                        Err(error) => { tracing::debug!(?error, %slot, "Native builder inputs unavailable"); continue; }
                    };
                    check_identity(&input, journal.identity())?;
                    ready.retain(|plan| plan.bid.slot != slot || plan.bid.parent_block_root == input.parent_block_root);
                    pending.retain(|(pending_slot, parent), task| {
                        if *pending_slot == slot && *parent != input.parent_block_root {
                            task.abort(); false
                        } else { true }
                    });
                    if !input.builder_eligible() { continue; }
                    if !auction_available(&input, journal)? { continue; }
                    let key = (slot, input.parent_block_root);
                    let existing = journal.plans().find(|(_, m)| m.kind == PlanKind::Candidate
                        && m.slot == slot && m.parent_block_root == input.parent_block_root).map(|(id, _)| id);
                    if let Some(id) = existing {
                        if !published.contains(&id) && publication_due(&spec, genesis_time, slot)? {
                            let token = journal.load(id)?;
                            let plan = Plan::<E>::restore(&token, journal, &spec)?;
                            if plan.matches_inputs(&input) {
                                match publish::<E>(bn, journal, id, &spec, genesis_time).await {
                                    Ok(()) => { published.insert(id); },
                                    Err(error) => tracing::debug!(%error, "Native builder exact publication retry retained"),
                                }
                            }
                        }
                        continue;
                    }
                    if let Some(position) = ready.iter().position(|plan| plan.bid.slot == slot && plan.bid.parent_block_root == input.parent_block_root) {
                        if ready[position].matches_inputs(&input) {
                            if publication_due(&spec, genesis_time, slot)? {
                                let plan = ready.remove(position);
                                if !plan.candidate_capacity(journal)? {
                                    tracing::warn!(%slot, "Native builder candidate cache full; preserving selected-envelope reserve and all history");
                                    continue;
                                }
                                let token = plan.commit(journal, None)?;
                                match publish::<E>(bn, journal, token.id(), &spec, genesis_time).await {
                                    Ok(()) => { published.insert(token.id()); },
                                    Err(error) => tracing::debug!(%error, "Native builder publication retry retained"),
                                }
                            }
                            continue;
                        }
                        ready.remove(position);
                    }
                    // Keep half the journal record budget available for actual
                    // selected envelopes. Backpressure never deletes old plans,
                    // signing history or a fence to manufacture more capacity.
                    if pending.contains_key(&key) || pending.len() >= 2 || ready.len() >= 2
                        || journal.plans().count() >= MAX_LIVE_BUILDER_PLANS / 2 { continue; }
                    let engine = engine.clone(); let spec = spec.clone(); let kzg = kzg.clone();
                    let next = slot.as_u64().checked_add(1).ok_or("native build end slot overflow")?;
                    let end = slot_time_ms(&spec, genesis_time, Slot::new(next))?;
                    let now = now_ms()?;
                    let remaining = Duration::from_millis(u64::try_from(end.saturating_sub(now)).map_err(|_| "native build deadline overflow")?);
                    let task = jobs.spawn(async move {
                        let result = tokio::time::timeout(remaining, build::<E>(engine, kzg, spec, input)).await
                            .map_err(|_| "native builder slot expired before proof completion".to_string()).and_then(|result| result);
                        (key, result)
                    });
                    pending.insert(key, task);
                }
            }
        }
    }
}
