# Current native PROOF compatibility

This patch targets yq's existing `eth2030` fork without importing the upstream
PQ registry/state-layout changes from draft PR #24. EIP-8141 PROOF revision
c7dc1a493dac3aa607ef9aea36e7bd38aff7c49a has six transaction fields. The existing
Heze parser requires the older seventh signature-list field, so it rejects the
current EL wire format before payload validation can complete.

Accept both layouts, retaining strict fee/hash/outer-field decoding and original
raw transaction trie bytes. Five independent upstream vectors are decoded and
re-encoded by ETH2030 PR #183, with blob hashes and transaction trie roots exported
through go-ethereum's stack trie. Tests retain malformed-wire, old-profile and
non-Heze rejection coverage. This parser does not activate any EL transaction
profile or authorize a proof.

Only the parser, wire fixtures and their reproducible exporter are backported.
The old CL registry/state/database layouts and consensus behavior are retained.
This is separate from the fresh-genesis PQ integration in draft PR #24. It does
not qualify a paired-process native PROOF network or latest EIP-8288 transport.

Validation passes in an independent target directory: all 47 execution-layer
unit tests (including the five parser/versioned-hash cases), the unchanged
captured 384-validator Gloas state/root/proof regression, workspace/all-targets
cargo check, rustfmt and git diff checks. The Go exporter is executed against
ETH2030 runtime sources from PR #183; its output is byte-identical to the fixture.
A separately compiled PQ integration fails that same unchanged legacy capture,
so the independent backport preserves a compatibility property the broad merge
has not yet recovered. Native release/network qualification is not claimed.

Published for review: https://github.com/jiayaoqijia/lighthouse/pull/25 .
Hosted checks are tracked separately from the local results above.
