# Consolidated PQ devnet transport status

## Legacy compatibility merged (2026-12-05)

PR #28 merged qualified head 35903562d into eth2030 at
6a34b76598dc08cd497ff668bd9bedf684a1fe73 with an identical tree. All 39
applicable hosted checks pass; all 13 earlier legacy failures are closed.
The complete Linux Debug run passes 1,488 cases with nine inherited ignores,
HTTP passes all 518, and independent reference passes all 12,195. Full WOOF,
independent-peer and local-testnet jobs succeed. All 38 prior heads and original
PQ roots remain retained. Historical failed campaigns below keep their identities.

PR #29 separately qualifies native EIP-8483 and current-profile adapters. All 88
new real-BLS semantic cases and their 174 independent pre/post roots pass locally;
full EF and current-head hosted acceptance remain required before merging.
Selected 66f143ec and current 2f2bf7128c remain explicit distinct profiles;
current Heze-based node activation is not implied by adapter tests.

## Qualified security/build follow-up (2026-12-05)

The current runtime is 3ba59e319b2f27d3a3281494370189828ba90b0b. See
BUILD-3ba59e319.json, TESTS-3ba59e319.json, COMPONENTS-CI-3ba59e319.json,
analyzer/ and protected-process-3ba59e319/ for clean artifacts, 95 local passes,
380 hosted component passing test events (including repeated transport profiles),
actual analysis on macOS/Linux, all three transport networks and current native
EL pairing. All four network controls reach common nonoptimistic finality.
Offline restore additionally reaches epoch 4 with all 698 prior reservations
retained and 317 new leaves. The keystore-only control refuses startup.

SUITE-3ba59e319.json preserves the full normal CI result: build/tooling/CLI/
Engine checks pass, while 13 tasks still fail on legacy BLS registry availability
or unchanged SSZ captures. A cache-codec pass does not close full old-state or
fork migration. SDK scheduled-leaf binding, authenticated complete-history
handover and public/independent-client acceptance remain open in FOLLOW-UP-PLAN.md.
The failed setup, wrong EL entrypoint build and unresolved external generator
cutoff retain their own identities. Older records below keep their original scope.

The user authorized bringing every retained implementation into the actual
`eth2030` target. The candidate descends from target `2c5c93039` and merges
both feature-branch merge commits `a5dbbc769` and `5c286c6f8`. Its ancestry
contains the complete baseline, WOOF, announce/pull and PROOF validation work.
The earlier PRs #26/#27 were merged into feature branches after their parents
had already entered eth2030; those PR states alone did not put the transports
on the target.

One binary now selects `gossipsub`, `waggle` or `announce-pull` with
`--pq-aggregate-transport` on both BN and VC. Gossipsub remains the default.
The baseline subscribes/publishes full aggregates and signs their SSZ root.
WOOF subscribes/publishes committed chunks and signs the aggregate header.
Both WOOF profiles retain the same validation, sender-ID ledger, proof-before-
admission, framing, quota and reconnect rules, with 250/100ms and 0/0ms
push/request timings respectively. Configuration is serialized explicitly;
old configurations default to the baseline. Chain/network selection mismatch
fails at startup. Gossip bandwidth accounting follows the selected transport.

## Executed local verification

- 67 actor/topic/peer tests, including explicit dual timing-policy and topic routing controls.
- 146 network unit tests, including exact framed-codec bounds and transport-aware telemetry.
- One transport/signing-root/serialization test and one CLI test for each client.
- Three independent Python/Rust SSZ/chunk/Merkle/signing vector tests.
- Two optimized production-admission tests: baseline gossip and actual encrypted WOOF delivery, real XMSS and Reference aggregate proofs. Each rejects the other transport's otherwise valid XMSS signing statement.
- All four optimized native PQ node regressions pass, including finalization, invalid authentication and envelope duplicate handling.
- All 21 optimized validator-store unit tests pass; zero doc-tests are not counted.
- Locked workspace/all-target checks and both optimized lint presets pass.
- All three YAML configurations parse and differ only in the paired transport flags; the launcher passes shell syntax validation.

The test harness selects the transport without replacing its established
Reference prover and mock-EL configuration. Preliminary setup runs that
overrode those defaults failed; an initial command selecting the wrong test
binary executed zero tests. Neither is counted as qualification. The actual
`--test pq --features spec-minimal --release` target executes all four cases.
The first telemetry test exposed the baseline aggregate category missing
from the WOOF-only accounting assumptions; both selected category sets now
have explicit checks.

## Qualification boundaries

The actual remote eth2030 target was fast-forwarded to ec53e276a on 2026-12-05.
All stacked implementation ancestors were checked before publication. The clean
native release embeds ec53e27 and has SHA-256
`efe496577eac1953d3a5fda7576eb0964df223f6394f2a248949cf8fc8020f05`.
The exact-source binary is retained under target/review-artifacts/ec53e276a76b80f9a2be72ca802e1feeab98da8c.
`make cli-local` generated the paired help pages. Historical and mode-3 PROOF
wire bridge tests both pass (two tests, five upstream cases each). The exporter
now takes an exact revision and retains the historical default.
Fixed-source image construction and all three bounded process/network controls
now pass; the exact post-fix receipts are recorded below. The workflow now runs
on pushes to eth2030 and exercises all profile/CLI guards, both admission
paths, the independent vectors and native node/key cases with nonzero-test
assertions. The existing full-suite legacy failures and Lockbud compiler
incompatibility are not hidden or skipped.

The official plan remains consensus-specs 66f143ec, ERC-8517 c431c065,
ERC-8519 c3874cb5, leanVM 0.19.2 at 17cb5cc6 and telemetry efdd060b, with
fresh PQ genesis/datadirs. SDK aggregate claims still omit the scheduled
leaf required by the selected consensus statement (leanVM #787 and
consensus-specs #5829); transport selection does not repair that circuit
contract. Legacy state/database upgrades, independent-client finality,
public admission and scale/soak remain distinct open gates.

The EL PROOF draft separately advanced to 75fa26cc (mode 3). That additional
EL transaction profile is not selected by the official all-geth aggregate-
transport comparison. Its implementation and qualification are tracked in
the EL repository; no combined PROOF/EIP-8288 or PQ DC/DA activation is invented.

## Key recovery audit

ERC-8517 derivation and both ERC-8519 KDF/encoding paths have dedicated vectors.
The signer commits XMSS leaf reservations before signing, preserves reservations
across restart and refuses conflicting messages; keystore file locking prevents
concurrent opening of the same local file. These controls cannot prove that an
imported or copied v5 keystore carries the complete history of a previous signer.
ERC-8519 explicitly forbids signing restored keys without that history. Generic
BLS interchange does not carry XMSS leaf history. Fresh devnet keys with retained
datadirs must not be represented as backup/restore qualification; a compatible
history transfer/import contract remains open.

## Actual gossipsub process acceptance and scheduler correction

The clean ec53e276a Linux image ran two BN/VC/geth pairs and 128 validators
with minimal 6-second slots and the official public fixture key 0/root 0.
Both nonoptimistic heads reached slot 32 and the same finalized checkpoint at
epoch 2. The selected geometry is [4,2,1], PQ starts at epoch 0 and Heze is
unscheduled. This is bounded honest-chain SDK acceptance, not leaf-binding,
backup/restore, independent-client or scale qualification.

The original run also exposed a pre-genesis payload-attestation loop returning
without awaiting the next boundary. Each VC emitted over 240,000 repeated clock
errors before genesis. The scheduler now yields until the boundary; a paused-
clock regression fails on the old immediate return and verifies normal deadline
waiting resumes after genesis. All 25 payload-attestation service tests pass.
The fix changes no signing domain, leaf, fork schedule or publication validity.
New source artifacts and post-fix network receipts are tracked independently.

All 38 observed fork branch heads have now been retained in target ancestry.
The historical qualified branch contributes documents only. The pre-PQ native
AA branch is explicitly archived as implementation history; production source
remains byte-identical to the tested 836134f revision. See
ARCHIVE-PRESERVATION.md and BRANCH-ANCESTRY.json for the distinction between
retained history and executable profile compatibility.

Hosted b2ec66a73 test-suite failures have been inspected: old fixtures fail with
BlsRegistryKeysUnavailable or boolean-255 state decoding. Lockbud selects Rust
1.95 nightly while the client requires 1.99.1. The x86 portable + fake_crypto network test target
also fails to link selected SDK CPU-tier symbols under Rust 1.100.1. This is a
separate unresolved build gate, not a passing transport test. No capture/root,
analyzer allowlist, SDK revision or test exclusion was changed to hide these.

## Fixed-source process acceptance and paired native EL

The clean post-fix runtime is 836134f7d2ab52f5cc952cbb0ad83a3436983569.
The native release digest is
`f6e93fec34b42e874e3c33968e6d93eb24ef68d1c07d046595c378b52eaf2945`;
Linux ARM64 image ID is
`sha256:7924342295dd69aab2b5ad190e0065ca804f51f6db788d342d102dfa6632526e`.
Each fixed gossipsub, Waggle and announce/pull run uses two BN/VC/geth pairs,
128 validators and the actual selected SDK. Both nonoptimistic heads reach
slot 33 with a common finalized epoch-2 checkpoint. Both VCs report zero
pre-genesis clock errors. Exact arguments, images, keys, fork schedules,
observations and log digests are in process-acceptance/*.json. These are
three separate bounded executions, not scale or independent-client acceptance.

A fourth execution pairs this same CL runtime with two native ETH2030 ELs
at e60563b2e54c7f65e297c02a264a802b151dfba2. After connecting the package's
explicit discovery flags to authenticated UDP discovery, both nonoptimistic
heads reach slot 32 and the same finalized epoch-2 root. This additional
gossipsub control retains the package's ordinary genesis and adds no optional
PROOF/aggregation activation. Its receipt and reproducible recipe are in EL
PR184, docs/reviews/post-merge-pq/NATIVE-PROCESS-ACCEPTANCE.json and
NATIVE-CONTROL.md. It is one native-EL control, distinct from the three geth runs.

Hosted WOOF component run 47377600912 succeeds at the exact runtime source
836134f, including the actual encrypted admission, native node and scheduler
regressions. The normal x86 real-crypto component job passes; the separate
portable + fake_crypto link failure is not a general production-x86 failure.
The full legacy suite and Lockbud failures above remain unresolved. Later
commits retain archives and qualification documents only; source equivalence
is checked before publication.

## CPU-tier portable linking follow-up

The x86 portable network test linked real XMSS/leanVM despite fake_crypto
selecting fake BLS/KZG only. Keep all of those features and SDK pins. The tier
wrapper now requests one codegen unit for each optimized CPU-tier library to
prevent cross-CGU hidden monomorphizations from being discarded across target
feature boundaries. ARM64 release portable linking, all 67 transport cases and
all 11 real prover/claims cases pass locally. Add the exact portable network
profile to hosted component checks; an x86 result is required before closing
that build gate. Existing full-suite legacy and analyzer failures are separate.
## Remaining-security implementation follow-up

The current fork/SDK/ERC comparison and ordered acceptance plan are recorded in
FOLLOW-UP-PLAN.md. PQ startup now defaults to refusing the unbound SDK contract;
the historical selected devnet can explicitly acknowledge its experimental
exception. Real SDK verification of a proof under a different scheduled leaf
is retained as a limitation regression, not described as a security pass.

ERC-8519 signing additionally requires durable key/network history readiness at
startup and in the atomic leaf reservation transaction. Keystore-only copies
and BLS interchange cannot grant it. An explicit never-used-key assertion can
initialize a fresh history; used DBs without readiness cannot be automatically
relabelled fresh. Complete latest offline SQLite transfer is the local recovery
contract. Cross-machine exclusivity and stale-backup provenance still require
operator discipline and an interoperable handover contract; they are not
cryptographically inferred from the readiness marker.

The Linux x86 portable network profile now links and executes at 18bef3d03.
Its 102 passes and 23 legacy BLS failures are retained separately in
X86-PORTABLE-LINK.json; the full job remains red. Historical 48-byte BLS
pubkey-cache records can now be decoded without rewriting their bytes, with
typed legacy lookup and separate 32-byte PQ records. This closes a cache-format
loss but does not restore the globally replaced pre-PQ Validator/Builder wire
schemas, state transitions or database diffs; those remain in FOLLOW-UP-PLAN.md.

History readiness I/O runs in a blocking worker at startup, and validation is
still repeated within the blocking signature worker's leaf-reservation
transaction. Docker accepts TARGET_CACHE_ID so an exact-source qualification
build can isolate its target cache after compiler-wrapper changes. Registry
downloads remain reusable. Both optimized lint presets and current node/key
regressions are recorded separately from historical source receipts.
