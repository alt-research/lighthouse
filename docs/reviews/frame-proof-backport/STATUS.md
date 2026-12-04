# PROOF bridge validation after target integration

The merge target is now `eth2030@a8fce1fe9478820bd0cb97b8b007f01fdeab350a`,
which merged PQ integration #24. It already contains the six/seven-field
PROOF parser, independent wire fixtures and the PQ-specific fork handling.
Synchronizing #25 preserves the target parser and complete Cargo.lock byte
for byte. No runtime source, consensus container, dependency or fixture is
changed relative to this target.

The remaining PR scope is historical validation records and this target
synchronization. The duplicate Go exporter is removed in favor of the
byte-identical canonical script at
`scripts/local_testnet/pq-devnet-2/export-frame-vectors.go` already in the target.
No Heze-only parser or pre-PQ lockfile is restored over the integrated target.

The pre-PQ legacy capture and 38 successful hosted checks below apply to
historical head `59dfb2c0305013c8f671df361daf84a2504ef4a1` on `e021d1bb`.
They do not qualify the new PQ target, whose global registry-layout,
Lockbud/compiler, SDK statement-binding and deployed-finality gates remain
open as recorded in `../pq-devnet-2/STATUS.md`. The historical validation
report remains unchanged so its exact sources, inputs and logs stay auditable.

Current validation at merge source 740712d58 passes: locked workspace/all-targets
compilation, all 48 execution-layer unit tests (zero failed/ignored), formatting,
unchanged dependency bans/sources policy and byte-identical regeneration of all
five wire/trie fixture cases through the canonical exporter. Full tree comparison
confirms that only tracking/review documents differ from target a8fce1fe9.
GitHub reports this source MERGEABLE; its UNSTABLE check state is separate from
merge conflicts. MERGE_VALIDATION.json retains the exact source/log hashes and
hosted mergeability receipt. No old-state or deployed-network pass is claimed.

## Historical independent pre-PQ backport

### Original native PROOF compatibility scope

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

### Historical dependency security and encrypted interoperability

The hosted audit exposed RUSTSEC-2026-0620 and RUSTSEC-2026-0626. Pin
curve25519-dalek 5.1.0 and snow 0.10.2 within their existing dependency
constraints; the obsolete second curve version disappears. Cargo audit passes
with the existing Makefile ignore only, with no new advisory exceptions.

Post-update checks pass: 47 EL tests, the original Gloas capture, all-targets
workspace check, 24 release network tests (one separately executed optional
peer test), an actual pinned Lodestar TCP/Noise/Yamux exchange with reconnect
and malformed-message scoring, and real KZG validation of the exact delivered
bytes in both directions. The first debug parallel campaign timed out in three
cases; each targeted rerun and the full serial campaign pass. The first KZG
consumer invocation used an empty output directory; the invocation against
the retained peer artifacts passes. These setup/time-budget failures are kept
in the evidence rather than counted as successful tests.

This is existing Gloas partial-data interoperability, not a WOOF/PQ independent
client finality claim. Standalone node deployment is not exercised.

### Historical encoding macro dependency-policy follow-up

Hosted check-code passed audit, both lint presets and compilation, then failed
the existing Syn 1 ban through data-encoding-macro-internal. Its declared
parser range is >=1,<4. Select existing Syn 2.0.119 for that one lockfile edge;
deny.toml is unchanged. Cargo deny bans/sources and locked workspace/all-target
check pass. After the change, all 47 EL cases, the unchanged legacy capture,
the actual pinned Lodestar encrypted peer and the real delivered-byte KZG
consumer pass again. The prior full 24-case network campaign remains tied
to its earlier Noise-patched graph; these latest checks are separately hashed.
