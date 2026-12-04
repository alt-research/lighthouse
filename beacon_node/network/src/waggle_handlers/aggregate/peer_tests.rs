//! Actual TCP/Noise/Yamux/Waggle transport of independent Python codec vectors.
//! The empty XMSS signatures and synthetic proofs do not qualify gossip admission.
use super::*;
use ethereum_hashing::hash_fixed;
use libp2p::{Multiaddr, PeerId, SwarmBuilder, noise, swarm::SwarmEvent, tcp, yamux};
use types::MainnetEthSpec;
use waggle::{
    behaviour::{Behaviour, Event},
    config::Config,
};

const TOPIC: &[u8] = b"/eth2/01020304/beacon_aggregate_and_proof/ssz_snappy";

struct Peer {
    id: PeerId,
    address: Multiaddr,
    dial: async_channel::Sender<Multiaddr>,
    events: async_channel::Receiver<Event>,
    topic: async_channel::Receiver<TopicEvent>,
    task: tokio::task::JoinHandle<()>,
}

impl Drop for Peer {
    fn drop(&mut self) {
        self.task.abort();
    }
}

impl Peer {
    async fn new<E: EthSpec>() -> Self {
        let mut swarm = SwarmBuilder::with_new_identity()
            .with_tokio()
            .with_tcp(
                tcp::Config::default(),
                noise::Config::new,
                yamux::Config::default,
            )
            .unwrap()
            .with_behaviour(|_| {
                let framed_limit = snap::raw::max_compress_len(AggregatePiece::<E>::max_ssz_len())
                    .saturating_add(1024);
                let prefix_len = (usize::BITS - framed_limit.leading_zeros()).div_ceil(7) as usize;
                Behaviour::new(Config::default().set_max_protobuf_size(framed_limit - prefix_len))
            })
            .unwrap()
            .with_swarm_config(|config| {
                config.with_idle_connection_timeout(Duration::from_secs(30))
            })
            .build();
        let id = *swarm.local_peer_id();
        let topic = swarm.behaviour_mut().subscribe(TOPIC.to_vec()).unwrap();
        swarm
            .listen_on("/ip4/127.0.0.1/tcp/0".parse().unwrap())
            .unwrap();
        let address = loop {
            if let SwarmEvent::NewListenAddr { address, .. } = swarm.select_next_some().await {
                break address;
            }
        };
        let (dial, dial_rx) = async_channel::unbounded();
        let (events_tx, events) = async_channel::unbounded();
        let task = tokio::spawn(async move {
            loop {
                tokio::select! {
                    address = dial_rx.recv() => match address {
                        Ok(address) => swarm.dial(address).unwrap(),
                        Err(_) => break,
                    },
                    event = swarm.select_next_some() => {
                        if let SwarmEvent::Behaviour(event) = event {
                            events_tx.send(event).await.unwrap();
                        }
                    }
                }
            }
        });
        Self {
            id,
            address,
            dial,
            events,
            topic,
            task,
        }
    }

    async fn subscribed(&self, expected: PeerId) -> PieceSender {
        match self.events.recv().await.unwrap() {
            Event::Subscribed {
                peer_id,
                topic_id,
                sender,
                ..
            } => {
                assert_eq!(peer_id, expected);
                assert_eq!(topic_id, TOPIC);
                sender
            }
            other => panic!("unexpected subscription event: {other:?}"),
        }
    }

    async fn opened(&self, expected: PeerId) {
        assert!(
            matches!(self.topic.recv().await.unwrap(), TopicEvent::Opened { peer_id, .. } if peer_id == expected)
        );
    }
}

#[tokio::test]
async fn independent_python_pieces_cross_tcp_noise_waggle_both_directions() {
    tokio::time::timeout(Duration::from_secs(20), async {
        let a = Peer::new::<MainnetEthSpec>().await;
        let b = Peer::new::<MainnetEthSpec>().await;
        a.dial.send(b.address.clone()).await.unwrap();
        let (a_to_b, b_to_a) = tokio::join!(a.subscribed(b.id), b.subscribed(a.id));
        tokio::join!(a.opened(b.id), b.opened(a.id));
        let vectors: serde_json::Value = serde_json::from_str(include_str!(
            "../../../../../consensus/types/testdata/woof-8529-d8b7046d.json"
        ))
        .unwrap();
        let headers = vectors["presets"][0]["headers"].as_array().unwrap();
        for vector in headers {
            let bytes = |key: &str| -> Bytes {
                hex::decode(vector[key].as_str().unwrap().strip_prefix("0x").unwrap())
                    .unwrap()
                    .into()
            };
            let object = ObjectPieces {
                object_id: bytes("aggregate_id_ssz"),
                metadata: Some(bytes("metadata_ssz")),
                pieces: Some(bytes("piece_snappy")),
            };
            for (sender, receiver, expected_peer) in [(&a_to_b, &b, a.id), (&b_to_a, &a, b.id)] {
                sender.send(object.clone()).await.unwrap();
                let TopicEvent::Pieces {
                    peer_id, pieces, ..
                } = receiver.topic.recv().await.unwrap()
                else {
                    panic!("expected encrypted object pieces");
                };
                assert_eq!(peer_id, expected_peer);
                assert_eq!(pieces.object_id, object.object_id);
                assert_eq!(pieces.metadata, object.metadata);
                let message = Message::<MainnetEthSpec>::try_from(pieces).unwrap();
                let piece = message.piece.unwrap();
                let header = piece.signed_header.unwrap();
                assert_eq!(message.id, AggregateId::from_header(&header.message));
                assert!(
                    piece
                        .chunk
                        .verify_inclusion_proof(header.message.proof_chunks_root)
                );
                let decoded = snap::raw::Decoder::new()
                    .decompress_vec(object.pieces.as_ref().unwrap())
                    .unwrap();
                assert_eq!(
                    decoded.len(),
                    vector["piece_length"].as_u64().unwrap() as usize
                );
                assert_eq!(
                    format!("0x{}", hex::encode(hash_fixed(&decoded))),
                    vector["piece_ssz_sha256"].as_str().unwrap()
                );
            }
        }
    })
    .await
    .expect("encrypted WOOF exchange timed out");
}

/// Deliver every chunk over an authenticated transport before the caller performs
/// real header/proof admission. The proof backend is selected by that caller.
#[cfg(all(feature = "spec-minimal", not(debug_assertions)))]
pub(crate) async fn roundtrip_aggregate<E: EthSpec>(
    aggregate: &SignedAggregateAndProofPq<E>,
) -> SignedAggregateAndProofPq<E> {
    tokio::time::timeout(Duration::from_secs(20), async {
        let a = Peer::new::<E>().await;
        let b = Peer::new::<E>().await;
        a.dial.send(b.address.clone()).await.unwrap();
        let (sender, _reverse) = tokio::join!(a.subscribed(b.id), b.subscribed(a.id));
        tokio::join!(a.opened(b.id), b.opened(a.id));
        let header = SignedAggregateHeader::from_signed_aggregate_and_proof(aggregate);
        let id = AggregateId::from_header(&header.message);
        let (chunks, root) = ProofChunk::build_proof_chunks(&aggregate.message.proof).unwrap();
        assert_eq!(root, header.message.proof_chunks_root);
        let mut received_header = None;
        let mut received_chunks = Vec::new();
        for (index, chunk) in chunks.iter().enumerate() {
            sender
                .send(object_pieces(
                    id,
                    None,
                    Some(
                        encode_piece((index == 0).then_some(&header), chunk)
                            .unwrap()
                            .into(),
                    ),
                ))
                .await
                .unwrap();
            let TopicEvent::Pieces {
                peer_id, pieces, ..
            } = b.topic.recv().await.unwrap()
            else {
                panic!("expected proof chunk over Noise");
            };
            assert_eq!(peer_id, a.id);
            let message = Message::<E>::try_from(pieces).unwrap();
            assert_eq!(message.id, id);
            let piece = message.piece.unwrap();
            if let Some(header) = piece.signed_header {
                assert!(received_header.replace(header).is_none());
            }
            let header = received_header.as_ref().unwrap();
            assert_eq!(piece.chunk.index as usize, index);
            assert!(
                piece
                    .chunk
                    .verify_inclusion_proof(header.message.proof_chunks_root)
            );
            received_chunks.push(piece.chunk);
        }
        let proof =
            proof_from_chunks::<E>(received_chunks.iter().map(|chunk| &chunk.chunk)).unwrap();
        let delivered = (*received_header.unwrap())
            .clone()
            .into_signed_aggregate_and_proof(proof);
        assert_eq!(&delivered, aggregate);
        delivered
    })
    .await
    .expect("authenticated aggregate delivery timed out")
}
