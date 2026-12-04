# December 4 launch-plan update

The official pq-devnet-2 note changed during the integration. The earlier
retrieved SHA-256 was cfb70cd5d36186729fcbed3804ddf5f6b487b64d35d24413a7472fb9be127b35.
The final recheck is d257d8b7b03d4156272cdb45599d4ec9269b99000fff730ea63320515e80986c.
Source: https://notes.ethereum.org/@ethpandaops/pq-devnet-2 .

December 8 now has three successive networks with the same selected consensus,
key, validator/node-layout and telemetry targets. Baseline gossipsub test results
are not WOOF transport coverage.

| Variant | Selected Lighthouse source | Additional behavior |
| --- | --- | --- |
| pq-devnet-2 | 4c2f21662396fee06302040813aa53812b96e59c | Baseline gossipsub |
| pq-devnet-2-waggle | 54ccb90be1fe8e73de68ab1f0eec5dd5f81b3da2 | WOOF proof chunks over Waggle |
| pq-devnet-2-waggle-announce-pull | 8b92b895b17b2a9f7054a95ce77bb8800692b677 | WOOF with zero push-phase and request delay |

EIP-8529 is open draft PR 12792 at
d8b7046df4a344907247bcc3c0c5fd82834cbf41. All 392 lines were read. Its chunk
commitments/signing, bounds, tracking, validation, single-leaf use, topic
replacement, header ownership, Seen update after proof verification, and
bounded request/announce semantics are the implementation authority.
The selected Waggle crate is dknopik/waggle@b9181c6ae67b6c4d2fc843892feb4d3a1b36b6fd.

The WOOF branch adds approximately 7,961 lines across 32 files. The later variant
changes only PUSH_PHASE from 250 to zero milliseconds and REQUEST_DELAY from
100 to zero milliseconds; these are permitted non-consensus policy choices.
Neither is implemented or qualified by baseline PR #24 at this checkpoint.

## Development sequence

- Preserve the validated yq-based baseline and independent legacy-compatible
  current-PROOF PR #25. Add separate transport worktrees and branches.
- Merge the selected WOOF commits while preserving ETH2030's branch authority,
  failure guards, PTC/self-build recovery, telemetry and libp2p partial-peer repair.
- Unify Waggle's libp2p/prost-codec dependency graph with the retained fork;
  duplicate Swarm/PeerId trait sources are not acceptable.
- Check the complete codec/chunk/SSZ matrix against independent Python vectors,
  including empty/short/max proofs, malformed indexes, inclusion branches,
  noncanonical chunk shapes and compressed/uncompressed size limits.
- Exercise actual header XMSS authentication, scheduled leaf rejection, and full
  proof verification before pool/Seen admission. Sign one header per leaf and
  never also sign the baseline aggregate at that leaf.
- Test forged headers, invalid reconstructed proofs, duplicate/withdrawn metadata,
  per-peer quotas, timeouts, header-before-chunk retention, reorg/fork-topic
  boundaries, disconnects and bounded tracking. Preserve deterministic clocks.
- Validate both dissemination parameter sets with real encrypted peer tests and
  ensure telemetry accounting retains its selected registry identities.
- Run workspace/all-targets checks, both optimized lint presets, focused native
  regressions and fixed-commit artifact builds; publish separate English PRs.
- Keep independent-client finality, public network identity, legacy upgrade
  compatibility and aggregate scheduled-leaf statement binding as separate gates.

The official note now lists Lighthouse image ethpandaops/lighthouse:pq-devnet-2
at 4c2f216 and says leanVM 0.19.0 is compatible with the 0.19.2 target. This does
not change our selected 0.19.2 pin, nor substitute an image listing for execution.

Final EIP recheck: d8b7046d adds rejection when a sender changes AggregateID
within a slot/aggregator. Codec/commitment bytes are unchanged. The WOOF
candidate retains the first eligible sender ID for the tracking window,
including reconnect and aggregate deletion, with dedicated attack controls.
