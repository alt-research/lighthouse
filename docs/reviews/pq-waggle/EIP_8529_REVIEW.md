# Selected WOOF authority and merge boundaries

Authority: all 392 lines of EIP-8529 draft
`kamilsa/EIPs@d8b7046df4a344907247bcc3c0c5fd82834cbf41`, selected by
the December 4 pq-devnet-2 launch note. This review does not treat an open draft
as mainnet activation authority.

| Requirement | Implementation and verification |
| --- | --- |
| One header signature, existing aggregate domain and slot leaf offset 1 | `LighthouseValidatorStore::sign_pq_aggregate` signs only `AggregateHeader`; the existing persistent XMSS leaf guard is retained. `verify_pq_aggregator` verifies this root and scheduled leaf. The old aggregate root is not also signed. |
| Exactly 64 contiguous chunks, ceiling division, no padding, SHA-256 leaves and depth 6 | `compute_proof_chunks`, `compute_proof_chunks_root`, `ProofChunk::build_proof_chunks`; independent Python mainnet/minimal vectors cover lengths 0, 1, 63, 64, 65, 200000 and 1048576. |
| Plain SSZ header, 48-byte object ID, 16-byte metadata, one optional header per piece | `aggregate_header.rs` and `proof_chunk.rs`; Python-generated SSZ/root/signing-root and Snappy vectors. Mainnet maximum signed header/piece lengths independently equal 6683/23276. |
| Size checks before decompression | `max_waggle_message_size`, `max_waggle_protobuf_size` and `decode_piece`; the body cap reserves the unsigned-varint prefix. Exact production-codec maximum/one-byte-excess tests run for both presets; compressed and advertised uncompressed bounds are checked before allocation. Actor tests reject oversized, padded, malformed and oversized-header input. |
| PQ topic replacement with fork-digest routing | `core_topics_to_subscribe`, `WaggleTopic`, `AggregateDisseminationSenders`; tests retain older gossip topics, remove the PQ aggregate gossip subscription and reject wrong epoch/digest routing. |
| Header only with a valid chunk; committee membership and actual XMSS before forwarding | `check_piece`, `verify_header`, `on_header_verdict`, `hold_header`; header rejection, missing-header, mismatched root and out-of-range index controls. The explicit index bound precedes the low-six-bit Merkle helper. |
| Bounded unverified IDs and first valid header per slot/aggregator | `track` and `hold_header`. The latest draft rejects every sender ID change per slot/aggregator. `received_ids` retains the first eligible ID through the window, across reconnect, failed header verification and deletion of a conflicting aggregate. A 128-root attack regression retains other peers' independent progress. |
| Proof authentication before Seen and pool admission | `process_complete` rejects noncanonical chunk boundaries before handing the proof to the processor. The complete aggregate verifier checks the committed root and selected proof backend before updating aggregator/attestation observation. Invalid proofs do not penalize forwarding peers. |
| Monotonic have, disjoint requests, no duplicate peer chunk | `handle_metadata`, `check_piece`, `send_chunk`; actor controls cover withdrawal, conflicting requests, duplicates, invalid metadata with an independently valid chunk, quotas and backpressure. |
| Ledgers survive reconnect through tracking window | `try_inform_new_peer` resets connection-local header/announcement status while retaining sent/received chunks. Reconnection tests reject sending a chunk twice and resend a header with the next unsent chunk. |
| Track through end(slot+2) plus clock disparity | `tracked_slots`, `time_to_next_tracking_window`, `clean_up`; deterministic boundary tests include genesis and fork epochs. |
| Tunable dissemination policy | Selected Waggle source uses 250ms push/100ms request delay. Announce/pull source uses 0/0. Both retain push peers 2, request quota 1, announcements 50ms, timeout 500ms plus 16us/byte. Separate branches preserve the official comparison. |

The Python vector proofs are codec inputs and their zero XMSS signatures are
invalid gossip. They are explicitly labeled as such. An additional actual
TCP/Noise/Yamux/Waggle test transports these independent compressed vectors in
both directions; production admission tests separately use real XMSS and a
Reference concatenation proof, including wrong-leaf/invalid-proof controls.
Their executed results are recorded in STATUS and VALIDATION, not inferred
from compilation.

The Waggle dependency's upstream libp2p/prost-codec git source is patched to the
single retained `fyInALT/rust-libp2p@3bf763f9` graph. This preserves the fork's
partial-reconnect repair and official telemetry integration. A successful
Cargo resolution alone is not independent-client interoperability.

WOOF changes no beacon state/block container. Its baseline PQ merge still has
global pre-PQ key-layout incompatibilities and therefore requires fresh PQ
genesis/datadirs. Independent-client/public finality, scale/soak, aggregate
scheduled-leaf binding in the leanVM SDK, and separate native PROOF/8288
composition remain distinct gates. No legacy fixture or expected root is
rewritten to hide these limitations.
