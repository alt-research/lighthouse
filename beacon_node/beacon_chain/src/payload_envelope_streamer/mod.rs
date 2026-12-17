mod beacon_chain_adapter;
#[cfg(test)]
mod tests;

use std::sync::Arc;

#[cfg_attr(test, double)]
use crate::payload_envelope_streamer::beacon_chain_adapter::EnvelopeStreamerBeaconAdapter;
use execution_layer::ExecutionPayloadBodyV2;
use futures::Stream;
#[cfg(test)]
use mockall_double::double;
use tokio::sync::mpsc::{self, UnboundedSender};
use tokio_stream::wrappers::UnboundedReceiverStream;
use tracing::{debug, error, warn};
use types::{
    ChainSpec, EthSpec, ExecutionBlockHash, ExecutionPayloadRef, ExecutionRequestsPq, ForkName,
    Hash256, SignedExecutionPayloadEnvelope, SignedExecutionPayloadEnvelopeGloas,
    SignedExecutionPayloadEnvelopePq, SignedExecutionPayloadEnvelopeSummary, Slot, XmssSignature,
};

#[cfg(not(test))]
use crate::BeaconChain;
use crate::{BeaconChainError, BeaconChainTypes};

type PayloadEnvelopeResult<E> =
    Result<Option<Arc<SignedExecutionPayloadEnvelope<E>>>, BeaconChainError>;
type PqAuthentication<E> = Box<(ExecutionRequestsPq<E>, XmssSignature)>;

enum EnvelopeAuthentication<E: EthSpec> {
    Gloas,
    Pq(PqAuthentication<E>),
    Eip8483(Box<types::ExecutionRequestsEip8483<E>>),
    Current(Box<types::CurrentEnvelopeAuth<E>>),
}

#[derive(Debug)]
pub enum Error {
    PayloadMissingFromExecutionLayer(ExecutionBlockHash),
    MissingPqAuthentication(Hash256),
    MissingCurrentAuthentication(Hash256),
    InconsistentCurrentSummary(Hash256),
    MissingEip8483Authentication(Hash256),
    InconsistentEip8483Summary(Hash256),
    PayloadBodiesByHashV2Failure(Box<execution_layer::Error>),
    InvalidPayloadBodiesResponse {
        expected: usize,
        received: usize,
    },
    PayloadBodyMissingWithdrawals(ExecutionBlockHash),
    PayloadBodyMissingBlockAccessList(ExecutionBlockHash),
    InvalidDependencyProof(String),
    SummaryBlockRootMismatch {
        requested: Hash256,
        summary: Hash256,
    },
    ComputedPayloadHashMismatch {
        expected: ExecutionBlockHash,
        computed: ExecutionBlockHash,
    },
}

#[derive(Debug, PartialEq)]
pub enum EnvelopeRequestSource {
    ByRoot,
    ByRange,
}

enum LoadedEnvelope<E: EthSpec> {
    Complete(PayloadEnvelopeResult<E>),
    NeedsPayload {
        summary: Box<SignedExecutionPayloadEnvelopeSummary<E>>,
        authentication: EnvelopeAuthentication<E>,
    },
}

pub struct PayloadEnvelopeStreamer<T: BeaconChainTypes> {
    adapter: EnvelopeStreamerBeaconAdapter<T>,
    request_source: EnvelopeRequestSource,
    spec: Arc<ChainSpec>,
}

impl<T: BeaconChainTypes> PayloadEnvelopeStreamer<T> {
    pub(crate) fn new(
        adapter: EnvelopeStreamerBeaconAdapter<T>,
        request_source: EnvelopeRequestSource,
        spec: Arc<ChainSpec>,
    ) -> Arc<Self> {
        Arc::new(Self {
            adapter,
            request_source,
            spec,
        })
    }

    /// Load the envelope summary and its locally retained payload from the database.
    ///
    /// A summary whose payload has been pruned is returned as `NeedsPayload` for reconstruction
    /// from the execution layer.
    fn load_envelope(
        &self,
        beacon_block_root: &Hash256,
        split_slot: Slot,
        split_block_root: Hash256,
    ) -> LoadedEnvelope<T::EthSpec> {
        let summary = match self.adapter.get_payload_envelope_summary(beacon_block_root) {
            Ok(Some(summary)) => summary,
            Ok(None) => return LoadedEnvelope::Complete(Ok(None)),
            Err(error) => {
                return LoadedEnvelope::Complete(Err(BeaconChainError::DBError(error)));
            }
        };

        if summary.beacon_block_root != *beacon_block_root {
            return LoadedEnvelope::Complete(Err(Error::SummaryBlockRootMismatch {
                requested: *beacon_block_root,
                summary: summary.beacon_block_root,
            }
            .into()));
        }

        // Stored pre-split summaries already follow canonical payload status, except at the
        // split block which can span skipped slots. By-root may intentionally serve a side chain.
        if self.request_source == EnvelopeRequestSource::ByRange
            && (summary.slot() >= split_slot || *beacon_block_root == split_block_root)
        {
            match self.adapter.block_has_canonical_payload(beacon_block_root) {
                Ok(true) => {}
                Ok(false) => return LoadedEnvelope::Complete(Ok(None)),
                Err(error) => return LoadedEnvelope::Complete(Err(error)),
            }
        }

        let authentication = match self.spec.fork_name_at_slot::<T::EthSpec>(summary.slot()) {
            fork @ (ForkName::HezeCurrent | ForkName::Eip8483Current | ForkName::PqCurrent) => {
                match self
                    .adapter
                    .get_current_payload_envelope_auth(beacon_block_root)
                {
                    Ok(Some(auth))
                        if auth.fork_name() == fork && auth.matches_summary(&summary) =>
                    {
                        EnvelopeAuthentication::Current(Box::new(auth))
                    }
                    Ok(_) => {
                        return LoadedEnvelope::Complete(Err(Error::MissingCurrentAuthentication(
                            *beacon_block_root,
                        )
                        .into()));
                    }
                    Err(error) => {
                        return LoadedEnvelope::Complete(Err(BeaconChainError::DBError(error)));
                    }
                }
            }
            fork @ ForkName::Pq022 => {
                match self
                    .adapter
                    .get_current_payload_envelope_auth(beacon_block_root)
                {
                    Ok(Some(auth))
                        if auth.fork_name() == fork && auth.matches_summary(&summary) =>
                    {
                        EnvelopeAuthentication::Current(Box::new(auth))
                    }
                    Ok(_) => {
                        return LoadedEnvelope::Complete(Err(Error::MissingCurrentAuthentication(
                            *beacon_block_root,
                        )
                        .into()));
                    }
                    Err(error) => {
                        return LoadedEnvelope::Complete(Err(BeaconChainError::DBError(error)));
                    }
                }
            }
            ForkName::Pq => match self.adapter.get_pq_payload_envelope_auth(beacon_block_root) {
                Ok(Some(auth)) => EnvelopeAuthentication::Pq(Box::new(auth)),
                Ok(None) => {
                    return LoadedEnvelope::Complete(Err(Error::MissingPqAuthentication(
                        *beacon_block_root,
                    )
                    .into()));
                }
                Err(error) => {
                    return LoadedEnvelope::Complete(Err(BeaconChainError::DBError(error)));
                }
            },
            ForkName::Eip8483 => match self
                .adapter
                .get_eip8483_payload_envelope_summary(beacon_block_root)
            {
                Ok(Some(native)) => {
                    if native.common_summary() != summary {
                        return LoadedEnvelope::Complete(Err(Error::InconsistentEip8483Summary(
                            *beacon_block_root,
                        )
                        .into()));
                    }
                    EnvelopeAuthentication::Eip8483(Box::new(native.execution_requests))
                }
                Ok(None) => {
                    return LoadedEnvelope::Complete(Err(Error::MissingEip8483Authentication(
                        *beacon_block_root,
                    )
                    .into()));
                }
                Err(error) => {
                    return LoadedEnvelope::Complete(Err(BeaconChainError::DBError(error)));
                }
            },
            _ => EnvelopeAuthentication::Gloas,
        };

        if self.spec.consensus_profile == types::ConsensusProfile::Public8288 {
            return match self.adapter.get_public_envelope(beacon_block_root) {
                Ok(Some(envelope)) => LoadedEnvelope::Complete(Ok(Some(Arc::new(
                    SignedExecutionPayloadEnvelope::Gloas(envelope),
                )))),
                Ok(None) => LoadedEnvelope::NeedsPayload {
                    summary: Box::new(summary),
                    authentication,
                },
                Err(error) => LoadedEnvelope::Complete(Err(BeaconChainError::DBError(error))),
            };
        }
        match self.adapter.get_payload_body(beacon_block_root) {
            Ok(Some(payload_body)) => LoadedEnvelope::Complete(Ok(Some(Arc::new(
                native_envelope(summary.into_envelope(payload_body), authentication),
            )))),
            Ok(None) => LoadedEnvelope::NeedsPayload {
                summary: Box::new(summary),
                authentication,
            },
            Err(error) => LoadedEnvelope::Complete(Err(BeaconChainError::DBError(error))),
        }
    }

    async fn load_envelopes(
        self: &Arc<Self>,
        block_roots: &[Hash256],
    ) -> Result<Vec<(Hash256, Arc<PayloadEnvelopeResult<T::EthSpec>>)>, BeaconChainError> {
        let streamer = self.clone();
        let block_roots = block_roots.to_vec();
        let (split_slot, split_block_root) = streamer.adapter.get_split();
        // Loading from the DB is slow -> spawn a blocking task
        let loaded_envelopes = self
            .adapter
            .executor()
            .spawn_blocking_handle(
                move || {
                    block_roots
                        .into_iter()
                        .map(|root| {
                            (
                                root,
                                streamer.load_envelope(&root, split_slot, split_block_root),
                            )
                        })
                        .collect::<Vec<_>>()
                },
                "load_execution_payload_envelopes",
            )
            .ok_or(BeaconChainError::RuntimeShutdown)?
            .await
            .map_err(BeaconChainError::TokioJoin)?;

        let payload_requests = loaded_envelopes
            .iter()
            .filter_map(|(_, loaded)| match loaded {
                LoadedEnvelope::NeedsPayload { summary, .. } => Some(summary.block_hash()),
                LoadedEnvelope::Complete(_) => None,
            })
            .collect::<Vec<_>>();

        let mut payload_bodies = match self.fetch_payload_bodies(payload_requests).await {
            Ok(payload_bodies) => Ok(payload_bodies.into_iter()),
            Err(error) => Err(Arc::new(Err(error))),
        };

        Ok(loaded_envelopes
            .into_iter()
            .map(|(root, loaded)| {
                let result = match loaded {
                    LoadedEnvelope::Complete(result) => Arc::new(result),
                    LoadedEnvelope::NeedsPayload {
                        summary,
                        authentication,
                    } => match &mut payload_bodies {
                        Ok(payload_bodies) => Arc::new(match payload_bodies.next().flatten() {
                            Some(payload_body) => reconstruct_envelope_from_body(
                                *summary,
                                payload_body,
                                authentication,
                                self.spec.consensus_profile,
                            ),
                            None => Err(Error::PayloadMissingFromExecutionLayer(
                                summary.block_hash(),
                            )
                            .into()),
                        }),
                        Err(error) => error.clone(),
                    },
                };
                (root, result)
            })
            .collect())
    }

    /// Fetch Gloas payload bodies using `engine_getPayloadBodiesByHashV2`.
    ///
    /// The returned vector has the same length and order as `block_hashes`. An unknown body is
    /// represented by `None`.
    async fn fetch_payload_bodies(
        &self,
        block_hashes: Vec<ExecutionBlockHash>,
    ) -> Result<Vec<Option<ExecutionPayloadBodyV2<T::EthSpec>>>, BeaconChainError> {
        let mut payload_bodies = Vec::with_capacity(block_hashes.len());
        for chunk in block_hashes.chunks(MAX_PAYLOAD_BODIES_PER_REQUEST) {
            let chunk_payload_bodies = self
                .adapter
                .get_payload_bodies_by_hash_v2(chunk.to_vec())
                .await?;
            if chunk_payload_bodies.len() != chunk.len() {
                return Err(Error::InvalidPayloadBodiesResponse {
                    expected: chunk.len(),
                    received: chunk_payload_bodies.len(),
                }
                .into());
            }
            payload_bodies.extend(chunk_payload_bodies);
        }
        Ok(payload_bodies)
    }

    async fn stream_payload_envelopes(
        self: Arc<Self>,
        beacon_block_roots: Vec<Hash256>,
        sender: UnboundedSender<(Hash256, Arc<PayloadEnvelopeResult<T::EthSpec>>)>,
    ) {
        let results = match self.load_envelopes(&beacon_block_roots).await {
            Ok(results) => results,
            Err(e) => {
                warn!(error = ?e, "Failed to load payload envelopes");
                send_errors(&beacon_block_roots, sender, e).await;
                return;
            }
        };

        for (root, result) in results {
            if sender.send((root, result)).is_err() {
                break;
            }
        }
    }

    pub fn launch_stream(
        self: Arc<Self>,
        block_roots: Vec<Hash256>,
    ) -> impl Stream<Item = (Hash256, Arc<PayloadEnvelopeResult<T::EthSpec>>)> {
        let (envelope_tx, envelope_rx) = mpsc::unbounded_channel();
        debug!(
            envelopes = block_roots.len(),
            "Launching a PayloadEnvelopeStreamer"
        );
        let executor = self.adapter.executor().clone();
        executor.spawn(
            self.stream_payload_envelopes(block_roots, envelope_tx),
            "get_payload_envelopes_sender",
        );
        UnboundedReceiverStream::new(envelope_rx)
    }
}

/// Create a `PayloadEnvelopeStreamer` from a `BeaconChain` and launch a stream.
#[cfg(not(test))]
pub fn launch_payload_envelope_stream<T: BeaconChainTypes>(
    chain: Arc<BeaconChain<T>>,
    block_roots: Vec<Hash256>,
    request_source: EnvelopeRequestSource,
) -> impl Stream<Item = (Hash256, Arc<PayloadEnvelopeResult<T::EthSpec>>)> {
    let spec = Arc::clone(&chain.spec);
    let adapter = beacon_chain_adapter::EnvelopeStreamerBeaconAdapter::new(chain);
    PayloadEnvelopeStreamer::new(adapter, request_source, spec).launch_stream(block_roots)
}

/// The Engine API only guarantees support for 32 hashes per payload-body request.
const MAX_PAYLOAD_BODIES_PER_REQUEST: usize = 32;

fn reconstruct_envelope_from_body<E: EthSpec>(
    summary: SignedExecutionPayloadEnvelopeSummary<E>,
    payload_body: ExecutionPayloadBodyV2<E>,
    authentication: EnvelopeAuthentication<E>,
    profile: types::ConsensusProfile,
) -> PayloadEnvelopeResult<E> {
    let expected_payload_hash = summary.block_hash();
    let withdrawals = payload_body
        .withdrawals
        .ok_or(Error::PayloadBodyMissingWithdrawals(expected_payload_hash))?;
    let block_access_list =
        payload_body
            .block_access_list
            .ok_or(Error::PayloadBodyMissingBlockAccessList(
                expected_payload_hash,
            ))?;
    let dependency_proof = payload_body.dependency_proof;
    let mut projected = summary.into_envelope_from_payload_body(
        payload_body.transactions,
        withdrawals,
        block_access_list,
    );
    if profile == types::ConsensusProfile::Public8288 {
        projected.message.payload.dependency_proof = dependency_proof.clone();
    }
    let envelope = native_envelope(projected, authentication);
    if dependency_proof
        .as_ref()
        .is_some_and(|proof| envelope.payload().dependency_proof.as_ref() != Some(proof))
    {
        return Err(Error::InvalidDependencyProof(
            "retained authentication/proof response mismatch".into(),
        )
        .into());
    }
    let (computed_payload_hash, _) = execution_layer::calculate_execution_block_hash_with_profile(
        ExecutionPayloadRef::Gloas(envelope.payload()),
        Some(envelope.parent_beacon_block_root()),
        Some(envelope.execution_requests()),
        profile,
    )
    .map_err(|error| Error::InvalidDependencyProof(format!("{error:?}")))?;
    if expected_payload_hash != computed_payload_hash {
        return Err(Error::ComputedPayloadHashMismatch {
            expected: expected_payload_hash,
            computed: computed_payload_hash,
        }
        .into());
    }

    Ok(Some(Arc::new(envelope)))
}

fn native_envelope<E: EthSpec>(
    envelope: SignedExecutionPayloadEnvelopeGloas<E>,
    authentication: EnvelopeAuthentication<E>,
) -> SignedExecutionPayloadEnvelope<E> {
    match authentication {
        EnvelopeAuthentication::Pq(auth) => SignedExecutionPayloadEnvelope::Pq(
            SignedExecutionPayloadEnvelopePq::from_projection(envelope, *auth),
        ),
        EnvelopeAuthentication::Eip8483(requests) => SignedExecutionPayloadEnvelope::Eip8483(
            types::SignedExecutionPayloadEnvelopeEip8483::from_projection(envelope, *requests),
        ),
        EnvelopeAuthentication::Current(auth) => auth.restore(envelope),
        EnvelopeAuthentication::Gloas => SignedExecutionPayloadEnvelope::Gloas(envelope),
    }
}

impl From<Error> for BeaconChainError {
    fn from(error: Error) -> Self {
        BeaconChainError::EnvelopeStreamerError(error)
    }
}

async fn send_errors<E: EthSpec>(
    block_roots: &[Hash256],
    sender: UnboundedSender<(Hash256, Arc<PayloadEnvelopeResult<E>>)>,
    beacon_chain_error: BeaconChainError,
) {
    let result = Arc::new(Err(beacon_chain_error));
    for beacon_block_root in block_roots {
        if sender.send((*beacon_block_root, result.clone())).is_err() {
            error!("EnvelopeStreamer channel closed unexpectedly");
            break;
        }
    }
}
