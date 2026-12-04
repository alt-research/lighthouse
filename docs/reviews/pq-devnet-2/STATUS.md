# PQ integration status

December 4, 2026 (Asia/Shanghai). The user confirmed
`jiayaoqijia/lighthouse:eth2030` as the target fork. Its current head remains
`e021d1bb17c16579432aa402441c82ed375a93ef`; the selected upstream PQ head remains
`4c2f21662396fee06302040813aa53812b96e59c`.

All 22 textual conflict regions are resolved. The candidate retains the fork's
branch-relative Gloas proposal-state, invalid execution verdict, availability,
Heze/IL RPC, PTC fallback, self-build cache-provider, strict snapshot and signer
JSON behavior while adopting upstream PQ concrete types, duties and telemetry.
Locked libp2p integration `3bf763f9978627d96ef45f9902cd1fcaec103879` preserves
partial-peer repair and PQ accounting; its 195 gossip and four metrics tests pass.

`cargo +stable check --workspace` and `cargo +stable check --workspace --all-targets`
pass on stable Rust 1.100.1. Formatting passes. These are compilation results,
not executed consensus or network results. Functional tests remain in progress.
The selected minimal reference artifact is Actions run 46771372083, artifact
15568646516, consensus revision `66f143ec87da07452e3059b0954584014043125e`,
SHA-256 `5d931248a7bb5de2084d0a75eefc2a0435b1ea5914364d4bd8707244569f7dde`.
It was downloaded and verified into an isolated directory; installed legacy
fixtures and expected roots are unchanged.

Compatibility is not established: upstream globally replaces legacy Validator
and Builder layouts, so this candidate must use a dedicated PQ-from-genesis
network and fresh datadirs. Legacy BLS-key access fails closed rather than
misinterpreting XMSS commitments. Captured legacy authentication and SSZ-root
regressions are retained, not relabeled as successful PQ coverage. Broader
legacy branch adoption needs fork-specific registry/state types and database
qualification.

The official target does not select PQ DC, PQ DA or the additional native EL
PROOF/aggregation composition. leanVM #787 and consensus-specs #5829 remain open
about scheduled-leaf binding in aggregate statements. No image, enclave,
independent-client finality or public launch is qualified by these compile checks.

The native Frame bridge now handles the selected six-field c7 envelope, keeps
the old seven-field form and retains raw transaction trie bytes. Five selected
Rust versioned-hash tests pass using independent EL-exported upstream vectors;
FRAME_BRIDGE.md records reproduction and scope.

The first real-crypto reference run at merge checkpoint `13e221ddd` accounts for
920 passing cases, 160 failing cases, 17 load errors, 176 crypto-mode skips and
20 known skips across the selected state/network handlers. It is not green.
Fifteen load errors are pre-fork registry-layout incompatibility. PQ-specific
gossip decoding and explicit reference-prover setup have now been adapted;
their rerun is pending. Runtime cryptography is not disabled by that test-harness
configuration. All-targets workspace check still passes after these changes.

The second reference pass reduces failing cases from 160 to 56; the remaining
load errors include the 15 legacy upgrade states and two newly specified late
setup blocks. It exposes production PQ gaps: bid verification must use PQ
preferences/XMSS, preference dependencies must retain branch-relative Gloas
rules, and envelope/PTC rejection must retain known-consensus-failure checks.
These fixes are implemented, including atomic gossip observation independent
of durable RPC payload availability. Parent gas limits learned from an import
are now distinct from Seen used for gossip bid validation. The reference
harness keeps CL payload-hash checks enabled and honors explicit late metadata.
All-targets workspace compilation passes; the new functional rerun is pending.

Component execution at `7174a3ee9` passes 121 unit tests plus 53 keystore
integration tests, including the ERC-8517/8519 vectors and the real in-process
leanVM prove/merge/verify test. Three measurement tests are explicitly ignored.
These component results do not establish aggregate scheduled-leaf binding or
independent-client finality.

The third gossip-only pass records 229 passes, 21 failures and 19 known skips.
The failures identified three missing PQ bid timing/head-parent conditions and
an overly broad transaction decoder in envelope gossip. Those rules now follow
Gloas p2p-interface and phase0 fork-choice at the selected consensus pin. Gossip
checks the payload block hash; RPC and no-EL optimistic execution retain full
transaction/versioned-hash validation. Abstract zero-hash reference setup
payloads use a separately named EF-only RPC entry requiring Reference prover;
actual gossip messages retain normal hash validation. Advanced timing-ignore
fixtures do not assign timeliness to historical blocks absent from proto-array.
Workspace/all-targets compilation passes; the fourth gossip run is in progress.

The fifth gossip pass is green for the supported cases: 250 passes, zero failures,
19 separately counted known skips. Closest-full-ancestor gas limits now follow
the beacon branch instead of a hash-only cache. All 7,011 tested PQ static SSZ
cases pass with fake BLS for arbitrary fixture points and real XMSS enabled;
369 spec-only helper cases are reported unsupported, not passed.

Full service regression passes: 48 execution-layer, 140 network, 101 validator
service, and 41 measurement tests (three explicitly ignored). Fixed-mainnet
payload tests now name MainnetEthSpec even when another package enables the
minimal preset. Heze inclusion-list RPC remains available; its extension name
is excluded from closed PQ per-method telemetry, and name-based counter lookup
prevents enum insertion from shifting other methods' accounting. Stream totals
still include it.

The node test's old 2f43bc0f post-state root was not replaced by observation alone.
An independent Python build from consensus-specs 66f143ec replayed all 40 actual
Rust-exported signed blocks, with real XMSS, reference concatenation aggregate
proofs, and per-block post-state comparisons. It independently reaches finalized
epoch 3 and root a205283b0e1090556c959d7001433d1d9bfd24405d6025074b2e78640feebecd.
The test now pins that verified root. This block-only sequence has no envelope
execution or independent-client network finality claim. Reproducer and input
hashes are retained alongside the review evidence.

The full final real-crypto state/network run records 1,082 passes, zero case
assertion failures, 15 legacy pre-state load errors, 176 crypto-mode skips and
20 known skips. All 36 network groups pass; the state target fails only its 15
legacy upgrade inputs. The four native node regressions pass, including atomic
gossip observation, wrong-leaf rejection, concurrent RPC import and finalization.

Hosted PR #24 exposed an inherited false MSRV (1.91.0 cannot compile selected
keccak256 cfg_select intrinsics) and unsorted merged manifests. The candidate
now declares Rust 1.99.1, aligned with its selected Docker builder, and preserves
the leanVM CPU-tier wrapper when the udeps job replaces Cargo config. Test-only
helper gates match their actual release/minimal callers; unused imports and the
unused LCLI BeaconChain dependency are removed. Full validation is being refreshed.

The native release build succeeds and runs as Lighthouse v8.4.0-rc.0-11ee7f5;
its SHA-256 is 4a2ea92a71e0ec250895cef81665ddd86b40e45398aeec352eb55ace51560272.
This artifact predates the following lint/metadata cleanup and is not labeled as
the final PR-head binary. Rust 1.99.1 locally checks pq_prover/xmss/leanVM.
The preserved captured Gloas state test actually fails its unchanged SSZ input
with Out-of-range for boolean: 255, confirming the legacy compatibility gate.

CI/compiler checks expose additional upstream optimized-only test adapters and
style issues. Concrete Electra signing assertions are retained in keystore and
fork-choice tests. Safe committee-rotation arithmetic and duration division
preserve the selected formulas; existing PQ rotation/timing tests are rerun.
Clippy's mechanical conditional rewrites, named tuple/cache aliases and scoped
arity/ownership annotations do not select different consensus behavior. VRF
fixed-chunk parsing retains the existing full-length validation.
The pinned Lockbud analyzer's own upstream still requires nightly-2026-02-07;
that compiler cannot compile the selected keccak256 cfg_select dependency.
This analyzer gate remains failed, without a skipped check or widened finding
allowlist. A separate current-PROOF backport is being validated on the unchanged
legacy fork so its wire fix can be reviewed independently of PQ registry layouts.

The independent legacy-compatible wire backport is published as
[PR #25](https://github.com/jiayaoqijia/lighthouse/pull/25). Its independent build
passes all 47 EL unit tests, workspace/all-targets checks and the unchanged
captured Gloas state/root/proofs. This supplies a separately reviewable merge
without importing the PQ registry-layout changes.

After integration cleanup, fresh executed checks pass 19 PQ configuration/type
tests, 11 prover tests (including actual in-process leanVM), 5 initialized-validator
and 9 signing-method tests, 101 validator-service tests, 5 VRF-state tests,
5 XMSS-cache tests and all four native PQ node regressions. Full optimized-mode
workspace lint passes. Minimal-preset lint and a refreshed release build are
being completed. No known legacy fixture is rewritten to make this result green.

Full and minimal-preset optimized workspace lint now both pass. The final
minimal adapters name concrete Gloas envelope messages, preserving all existing
mutation/signature assertions. Native regression results and every selected
reference-handler report hash are retained in VALIDATION.json. The current
PROOF and EIP-8288 draft heads were rechecked and remain c7dc1a49 and 87000095;
no mixed stripped-witness transport is enabled.

The first refreshed executable reported ebec3f6 because its build began while
an ensuing commit hook was still running. It is not labeled as the final source
artifact. A clean, sequential fixed-commit release build is now required after
all source/test/documentation commits finish. Both optimized lint modes and the
recorded native/reference regression results remain separate from this artifact
identity check.

The sequential clean release build is now verified at exact source
68229237ed2c705f3686d5c643096ff29743e7eb. The binary reports that revision;
its SHA-256 is 0d89f6fd54605c45de12c89b93604adea9c06d258e1ed87e0281ffa8de2696e9.
The worktree stayed clean and HEAD stayed fixed before/after compilation.
Beacon/validator CLI help checks pass. RELEASE-68229237.json binds this build; later
commits containing this evidence do not relabel its tested source revision.
No paired network is inferred from this artifact.

A final official-note recheck adds two WOOF transport networks to the December 8
launch plan. TRANSPORT_PLAN.md records the changed note hashes, exact EIP and
implementation heads, and the remaining development/qualification sequence.
This baseline is not claimed to cover all three transports. The latest hosted
legacy backport audit also reports newly published curve25519-dalek/snow issues;
compatible dependency fixes are being tested independently, without an audit
ignore. The fixed artifact above predates that dependency remediation.

## Patched dependency validation

Noise/curve dependencies are updated to snow 0.10.2 and curve25519-dalek
5.1.0. Cargo audit passes with the pre-existing RUSTSEC-2026-0387 policy only.
The post-update workspace/all-target check, all 11 prover tests (including real
in-process prove/merge/verify), and all four optimized PQ node tests pass.
Two preliminary debug node invocations did not execute these optimized-only
tests (first missing the minimal feature, then zero tests); neither is counted.

A new clean release build at 5f17dae9ac7d83e596136e5723bee52075d70e72
reports v8.4.0-rc.0-5f17dae and SHA-256
4752ba1e4a4dc6ae8f68d1a00486d22d729e39720fdfcc1de1232f7b7ab76740.
RELEASE-5f17dae9.json binds this patched source, fixed HEAD and clean worktree; BN/VC
help commands execute. It supersedes the older artifact without claiming a
network run. Later documentation commits do not change the artifact identity.

The final EIP-8529 recheck moved to d8b7046d (392 lines), adding mandatory
sender AggregateID consistency. That transport-specific change is being
implemented/tested on the separate WOOF branch; baseline #24 remains gossipsub.

## Final dependency-policy release

The encoding macro selects existing Syn 2.0.119 within its supported range,
resolving the hosted Syn 1 ban without changing deny.toml. Bans/sources and
locked workspace/all-target checks pass. The new clean release at
c66b064d6 reports its own commit and executes both BN/VC help commands.
RELEASE.json binds that final lockfile/source; previous artifact identities
are retained in separate reports. WOOF frame/policy work is confined to #26.

## Complete SDK source packaging

Hosted check-code exposed a genuine source archival failure: leanVM tier
manifests share code outside each package directory, so ordinary Cargo vendor
omits their library targets. `make vendor` now runs an isolated regression
fixture and the complete-source packaging helper. The SDK remains pinned at
17cb5cc6 with all 4,096 original Git tree files and modes. The project lockfile
is preserved byte for byte; only the temporary packaging workspace uses path
patches, which are absent from the final offline graph.

The real prover library compiles with `--frozen` before and after bundle
relocation, using only its standalone SDK Git database and the ordinary
vendored sources. The fixture also deletes the original Git repository/cache,
tests actual compilation and rejects a missing bundled Git database. Details,
input/log hashes and consumption commands are in SOURCE_PACKAGING.md and
SOURCE_PACKAGING.json. Linux hosted validation of this new helper is pending;
legacy state, analyzer and proof statement gates remain unchanged. This
tooling change does not relabel the qualified c66b064d6 native executable.

The packaging helper is propagated to WOOF #26 and announce/pull #27. The
focused transport CI also installs ripgrep explicitly; its earlier Linux run
passed all three codec/vector cases before failing at the missing log-check
tool. No transport assertion or admission check is removed.
