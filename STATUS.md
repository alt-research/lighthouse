## 2026-12-21 · Public8288 proposer resampling

The isolated proposer loop at `9f57dcd95` rechecks the wall clock within 25 ms of requested sleep and keeps its highest dispatched slot through rollback. The three proposer tests replay both P5 forward steps, genesis, rollback and a multi-slot gap. Locked cargo check, the targeted test suite and the optimized minimal development build passed. Slashing checks and the 500 ms publication limit are unchanged.

With EL `c756d2f4`, the 32,768-user staggered replay passed 1,637 consecutive slots with a 92.013 ms maximum local delay. The original arrival pattern passed the publication check through 1,640 slots but failed the EL admission and transaction wait checks. A later EL repeat lost both GPU hosts at height 1,212. The complete trials observed no host step of at least 5 ms. A jump into an already late slot can still breach the deadline. See the ETH2030 P6 report in docs/reviews/public8288-p6-clock.md.

## 2026-12-20 · Public8288 ready-channel retry and isolated repeat

Lighthouse 9464277fd reserves ready-channel capacity for deferred Public8288 envelopes and permits one bounded 25 ms retry. Repeated wakeups leave that timer alone. Ten envelope tests, locked package checks and the minimal build passed. Both peers imported all 32 deferred receipts within 80 ms of deferral. Channel saturation was tested separately. See docs/reviews/public8288-silver-repeat.md in ETH2030.

From Silver genesis all 24,576 positions and 24,512 scheduled PTC publication counts passed across 4,096 two-second slots. Silver finalized epochs 2–129 consecutively. The P0 peers finalized all 2,084 signed transactions with a maximum interval of 4,569 ms across six series. All 6,528 prior signing files and 2,730 earlier evidence files matched by hash. SDK022, historical 8288, P0 pins and defaults are unchanged.

## 2026-12-20 · Public8288 deferred envelope registration

The first isolated trial lost slot 70 after a peer imported the slot 69 envelope about four seconds after the block. Public8288 now rechecks fork choice after registering a deferred envelope and wakes the matching root through the same queue. The minimal build at ae08f7636 passed locked package checks and nine envelope tests. The full repeat saw 24 deferred receipts across both peers. All had matching imports within 81 ms of the logged receipt. The repeat does not identify which notification released each envelope.

With EL 83ed629a the two peers finalized 2,084 signed P0 transactions across consecutive finalized epochs 2–261. Maximum EL import intervals were 4,488 and 4,419 ms. The concurrent Silver network met all 24,576 first-read positions and 24,490 scheduled PTC publications across 4,096 two-second slots from genesis. All three nodes finalized epochs 2–129. See the ETH2030 report in docs/reviews/public8288-silver-isolation.md. The previous failure remains recorded. Historical signing state, SDK022, legacy 8288, the P0 lock and default profiles are unchanged.

## 2026-12-18 · Public 8288 proposal and payload timing

Public8288 rechecks the slot clock after early wakeups for proposer polling and payload preparation. Locked Cargo check, both timing tests and the minimal preset build passed. Other profiles keep their scheduling behavior.

The controlled run covered 1280 two second Silver slots from genesis. All 7680 positions passed first read and canonical inclusion. All 7666 PTC acknowledgements matched and the three peers finalized epochs 2 through 38. The four EL streams completed 853 rounds with a maximum interval of 3070.230 ms. On a separate four second chain using the same GPU, both execution clients verified 674 real P0 transactions and the Lighthouse peers finalized epochs 2 through 85. EL2 recorded one 5085 ms interval. The repeat timed out in round 71 and had an eight second P0 block gap. Joint acceptance remains open. The P0 lock, SDK022, historical 8288, signing history and defaults remain unchanged.

## 2026-12-08: History-bound builder journal checkpoint foundation

The existing key/genesis-scoped complete SQLite history can atomically retain a
local builder manifest hash. Exact checkpoint retries allocate no XMSS leaf.
Stale competing updates, wrong chains and attempts to replace missing journals
for already-used bid/envelope/coverage histories are refused. Earlier native
preregistration remains intact. Closing/copying/reopening the complete database
retains the checkpoint. This pointer itself grants no signing/EL authority;
the fsynced immutable-plan consumer and process remain open work.

Building the full lcli target also exposed a missing native-mode argument in
its bootnode generator. It now selects the real custom genesis spec instead
of inheriting default BLS configuration, removes native syncnets, and preserves
old forks and the specified64-bit Attnets wire width. Existing output-directory
protection and pre-genesis zero-GVR digest behavior remain unchanged.

Lighthouse/lcli build checks and all89 unique cases pass without skips:73
slashing library cases and all16 lcli key generation, request/PoP, history,
recovery and bootnode tests. Existing schemas/roots and allocator purposes are
preserved. Exact evidence is in NATIVE-BUILDER-JOURNAL-BINDING-20261208.json.
Actual journal files/signing plans, native builder lifecycle, remaining EL work,
Dora, new shipping release, own full devnet and hosted CI remain open. This
component image inherits an ancestor executable and is not deployed.

## 2026-12-08: Native CL latest EIP-8141 PROOF flags

Native material profile4 dependency/header parsing now composes the latest
EIP-8141 d44d2fd4 zero-PROOF-flags rule. Earlier dependency profiles retain their
COMMIT behavior. Header hashing selects the actual persisted profile; opaque
proof bytes still grant no cryptographic or transaction-admission authority.
The5 original upstream hash vectors are copied byte for byte and pass under
all3 dependency profiles. Flags0/8/16/255 controls cover the native header path
and historical COMMIT acceptance. Old8 keyed vectors and their hashes remain.

All74 execution-layer library cases pass without skips, together with a full
relevant shipping/integration-target cargo check. Source freshness now occurs
inside the same locked Cargo-cache RUN as the checks/tests. Exact hashes/logs
are in NATIVE-LATEST8141-PROOF-FLAGS-20261208.json. The production Docker cache
still needs the same hardening and a newly linked release; this component image
inherits an ancestor executable. Builder process/lifecycle, remaining EL work,
Dora, own whole devnet and hosted CI remain open.

## 2026-12-08: Bounded native builder input service and full-target compatibility

A private profile4 builder input service now resolves the actual imported parent,
FULL/EMPTY execution parent, authenticated native proposer preferences, native
builder identity/activity/collateral, full original IL materials and unsigned
committee roots. It shares the real self-build withdrawal/state preparation.
Non-genesis FULL parents cannot silently lose their execution envelope/requests.
Reading inputs grants no bid, IL, execution or signing authority. Inactive
builders are reported honestly; no genesis finalization/activation shortcut.

Four independent response-memory reservations stay separate from IL ingress.
Shared CPU work, queue/encoding deadlines and fresh branch/clock checks bound
processing. Owned Bytes retain the response reservation through final transport
clones/slices. The client enforces64MiB while reading unknown-length responses,
before JSON proof allocation, and checks request slot/index/value/explicit parent.
Late verified originals retain exact material and unsigned roots, while build
transactions are a deduplicated union. Genuine SDK preferences protect the node
and HTTP tests; the IL gateway fixture explicitly controls the EL verdict.

Full target compilation exposed old integration harness gaps: self-build now
requires its optional envelope; SDK019 activation cannot masquerade as SDK022;
IL parent choice receives the actual chain spec and legacy views assert no
native material. Existing roots and assertions remain. All539 unique component
cases execute successfully, including both real SDK019 activation/restart tests,
both isolated beacon cases and8 new input-service controls. All52 original
native vectors and fixed/private oracles are unchanged. Exact source hashes,
all8 attempts and logs are in NATIVE-BUILDER-INPUTS-20261208.json.

Actual native registered-builder FULL-parent production/envelope, finalized
activation, role-bound persistent signer process, EMPTY-head gas recovery,
shipping cache hardening/new release, EL remaining work, Dora, whole own devnet
and hosted CI remain open. This image inherits an ancestor shipping executable;
no new full devnet is started or claimed qualified.

## 2026-12-08: Coverage cold consumers and native bare external proposal wiring

Authenticated coverage now triggers bounded complete-original recovery, including
HTTP-first claims later relayed as duplicate gossip. Per-claim leases/cooldown
bound retries and release on cancellation/pruning. Root lookup runs under shared
bounded workers with fresh actual branch/window checks. An ACK cannot create IL
authority. A next-slot genuine SDK claim at the exact previous PTC deadline now
exercises the actual complete-package gateway and current-view transition; its
EL verdict remains controlled, separately from final genuine devnet acceptance.

The producer rechecks native bid/coverage signatures, current builder collateral,
actual execution parent/gas, authenticated preferences, all current original ILs
and parent exits. Previously authenticated lower retained candidates survive an
uncovered higher bid. PQ exit filtering now matches the normative final32-byte
key rule irrespective of the48-byte request prefix; BLS mapping is preserved.
External native bids bypass local self-payload construction and return bare
blocks. VC signs/publishes the block and cannot sign a builder-owned envelope.
Local envelopes retain exact commitment checks; inconsistent payload metadata
rejects before signing across both fallback passes. API values reuse Gwei-to-Wei.
The VC service-flow fixture is not actual registration or cryptographic authority.

A source-fresh locked shipping check and1597 unique cases pass, including both
original isolated cases explicitly, full legacy/native types and history, real
SDK beacon tests, canonical fake-BLS network roots, real peer/HTTP/VC controls.
All52 official native vectors across both presets and private wire oracle remain
unchanged. No new skips, no unexecuted original ignored cases, no oracle edits.
An adverse test exposed shared Cargo artifacts newer than changed source mtimes
from an older overlapping Docker snapshot. Historical cached attempts are not
used as final exact-source evidence: the final full matrix refreshed all local
source mtimes after COPY under a unique epoch and locked target cache. Exact
source hashes and all attempts are in NATIVE-COVERAGE-SELECTION-20261208.json.

Actual registered-builder production/envelope lifecycle, builder input service/
process, EMPTY-head retained gas recovery, production Docker cache hardening,
new linked shipping binaries, EL remaining audits, Dora, own full devnet and
hosted CI remain open. The component image inherits an ancestor executable;
it is not deployment-qualified. No fresh full devnet has started.

## 2026-12-08: Native coverage runtime gateway and bounded transport

Actual imported parent state, branch committee/dependency and current proposer/
builder authority now feed the genuine SDK verifier on bounded blocking workers.
Original arrival is frozen before queuing and clock/branch eligibility is checked
again before cache import. Authentication never creates IL material or a valid bid.

Private profile4 coverage gossip has exact2198-byte pre-decompression bounds and
shares the bounded IL processor admission. Invalid signatures reject/penalize;
local capacity/availability ignore without penalty. Private HTTP JSON/SSZ ingress
reserves before the body and publishes only authenticated new claims. Shared
private IL HTTP bodies now release admission after an8-second incomplete-read
deadline, verified using actual partial TCP requests. Previously accepted lower
native gossip candidates remain in bounded64-entry history, independently of
unchanged canonical highest-only bid rules; the current highest remains visible.

Current-source locked shipping cargo check and928 unique cases pass, with an
additional real-crypto processor execution. Both original isolated beacon tests
ran explicitly; no new skips, no unexecuted original ignored cases, no frozen
root changes. All52 official native vectors and the independent private oracle
remain unchanged. NATIVE-COVERAGE-RUNTIME-INGRESS-20261208.json retains exact
source hashes and all five attempts. The image is a component qualification,
not a newly linked shipping executable.

Cold-root consumers, actual covered selection, external bare-block production,
builder process/lifecycle, EL scheduling/performance, Dora, own full network and
hosted CI remain open. No new full devnet has started.

## 2026-12-08: Native builder coverage authority foundation

A private642-byte coverage message and2198-byte signed sidecar bind the complete
unsigned bid root, actual parent, proposer/builder identity and previous-slot
unsigned IL roots. Domain0x82880c01 is explicitly private and genesis/fork-bound;
no native consensus bid/block fields or frozen roots changed. An independent
Python SSZ/Merkle/signing oracle agrees with the actual Rust wire and roots.

A blocking prepared-state verifier requires independently resolved parent,
committee and dependency inputs, actual proposer/active payload-builder state,
and real carried-leaf SDK022 signatures. A separate sealed assertion is retained
in a chain-bound256-entry cache with monotonic pruning and immutable claims.
It does not create a valid bid or grant IL/EL authority. One-lock proposer views
bind unsigned committee roots to all original materials, include late observed
lists, and fail explicitly on missing/pruned/unrepresented originals.

The direct-builder verifier previously unconditionally called BLS. It now uses
the native builder signature path; genuine SDK bids, bad signatures and parent
mismatches are exercised. Coverage duty12 shares the durable key-global counter
with preregistration, bid and envelope duties, including exact retries and full
DB/fence recovery. Role provisioning and actual registration remain separate.

Locked shipping cargo check and991 unique cases pass:453 types,70 slashing
protection,466 real beacon-chain and both original isolated cases explicitly.
All52 source-pinned native vectors across both presets and old expected roots
remain unchanged. NATIVE-BUILDER-COVERAGE-FOUNDATION-20261208.json retains all
source hashes and five attempts. No new skips. The component image has not
relinked a new shipping release executable.

Actual parent resolution/admission, HTTP/gossip coverage transport, cold-root
consumer, covered-candidate selection and external bare-block/builder process
are still open. These prepared-state components do not qualify a complete
external-builder path or an own full devnet. No new full network has started.

## 2026-12-08: Native PQ networking metadata and discovery qualification

Latest upstream pins were rechecked: consensus-specs pq780d3d1f, EIP8288
7188434f and EIP8141 d44d2fd4 remain current. The Pq022 profile now negotiates
metadata/4 with the exact24-byte seq_number/attnets/custody_group_count layout.
The attnets bitfield remains64 bits, with only the first16 usable. Inactive
bits are rejected on receipt and cleared on projection. Empty requests and
per-version response bounds are enforced; native outbound requests do not
silently fall back to old metadata protocols.

Local metadata switches at native fork activation, not mere scheduling. All
retained formats preserve sequence history; native v4 persists its actual
schema and clean restarts do not invent another upgrade. Existing v2 disk
encoding and v1-v3 protocol encodings remain available for old profiles.
Native ENRs omit syncnets at startup and remove the field at activation;
the same signed ENR is shared with discovery, NetworkGlobals and disk. Late
removed-subnet events cannot recreate it. Identity JSON omits syncnets too,
while custody-group peer accounting continues for v4. Light-client RPCs are
removed from native protocol advertisement, preserving pre-native behavior.

Locked shipping cargo check and415 unique executed cases pass:162 complete
real network-library,245 canonical fake-BLS network-library,7 subnet cases
including actual encrypted TCP/QUIC negotiation and1 identity JSON case.
Activation/restart, all52 native schema vectors across both presets and the
original frozen roots pass unchanged. NATIVE-PQ-METADATA-20261208.json retains
source hashes and all five attempts, including failures. No new test skips.
The component image has not relinked a new shipping release executable. This does not close the external-builder/coverage,
producer, whole-network performance, paired lifecycle, Dora or hosted-CI gates.
No fresh full devnet has been started; it follows completion of implementation.

## 2026-12-08: Authenticated full-material native IL store and Engine activation

The distinct persisted private profile eip8288-7188434f-pq780d3d1f-il-v1 uses
fork version0x82880004 and the unchanged native schema/PTC. The fresh-genesis
builder accepts it explicitly and round-trips the actual state; old versions
and frozen roots remain unchanged. Complete JSON/SSZ packages preserve exact
original statements and grant structural authority only.

A sealed gateway requires native signature/committee/branch/arrival checks plus
an explicit EL crypto verdict before atomic store/seen mutation. False proofs,
local outages, wrong genesis, canceled work and capacity failures cannot consume
valid-message budgets. In-flight SDK work retains its permit after cancellation;
original timely arrivals retain EIP7805's extra slot without widening fresh RPC.
The bounded store keeps256 originals/64 MiB, shared immutable raw materials,
and independent native signature versus unsigned-content equivocation budgets.

Proposer preparation/direct production and envelope import now obtain union and
all originals from one branch-scoped snapshot. Material-only changes refresh
proposer attributes; known missing material fails locally. The new profile
requires explicit V2 snapshots plus native service capabilities with no V1
fallback. Existing profiles and consensus-only test doubles retain their scope;
new transport tests explicitly select the shipping method gates.

Locked shipping cargo check and998 unique executed tests pass:450 types,
72 execution-layer,459 beacon-chain,15 lcli plus both existing isolated cases.
No new skip or expected-root change; all52 independent native vectors across
both presets and the independent Go material bytes still agree. Evidence,
source hashes and every failed/successful attempt are retained in
SDK022-NATIVE-IL-PACKAGE-20261208.json. The component image has not relinked the
new shipping release executable and is not deployment-qualified.

Next: complete signed package producer/gossip/public/cold transport and native
external-builder coverage/selection/process; close general Frame IL predicates,
multi-wrapper scheduling, real deadlines/performance, paired request lifecycle,
Dora and exact shipping images. Gateway boundary tests use real SDK signatures
but controlled EL verdicts over opaque codec proofs; actual EL proof interop,
full own devnet and exact-head hosted CI remain mandatory before PR.

## 2026-12-08: Complete native IL material transport foundation

The CL can now encode/decode complete original IL statements with borrowed RLP
preflight, canonical wire checks and explicit transaction/proof/count budgets.
Independent Go vectors agree, including original duplicate/order preservation.
The type grants structural authority only. Native consensus bid/block/PTC SSZ
schemas and all52 independent frozen vectors remain unchanged.

Material-aware Engine V2 is separately advertised, parsed and selected without
falling back to V1. Immutable package sidecars and optional private FCU attributes
preserve all previous no-material constructors/wire. Native producer/verifier
clients use strict DATA and crypto-only Boolean responses. This is transport
foundation; actual signed package intake/cold retrieval/store snapshots and
producer/builder wiring still need implementation and qualification.

Locked shipping cargo check passes. All447 types,71 execution-layer and453
beacon-chain library tests pass; the two existing isolated ignored cases are
also explicitly executed and pass. These973 unique tests have no failures or
unexecuted existing ignored cases. The two independent schema oracles still
match52 native vectors across both presets. Source-bound logs, initial errors,
upstream head rechecks and component image identity are retained in
SDK022-NATIVE-IL-MATERIAL-ENGINE-20261208.json. This check/test image has not
relinked the new release executable and is not a deployment-qualified image.

Final full-material activation must be distinct from existing bare-native IL
network configuration. Signed bundle/cold retrieval, actual snapshots, external
builder coverage/process, remaining Frame prefix shapes, multi-wrapper pool
scheduling, one-second aggregation performance, native64-MiB Engine capacity,
paired request lifecycle, Dora, full own devnet and exact-head CI remain open.

## 2026-12-08: Offline native request production

The actual CLI now signs validator/builder preregistration and validator exits
against the selected local native genesis. It opens existing seed-authenticated
SDK022 material, complete history and an independent fence under one exclusive
keystore session. Chain/role metadata, immutable registration binding, exact
retries and counter sharing with IL/bid duties are enforced. Outputs are new
0600 files; failures never reset or roll back a reserved leaf.

All 14 lcli tests pass with real SDK signatures and no ignored cases. Three
independent Go ownership-domain vectors agree; the actual CLI loads an SSZ
genesis, signs, refuses overwrite and preserves exact retry/recovery. Locked
shipping check and release link plus command help pass. The source-bound
SDK022-NATIVE-REQUEST-SIGNER-20261208.json records all attempts and binary hash.
This remains a component checkpoint: paired native EL/CL lifecycle, complete
IL material transport and builder selection, own devnet, Dora and final hosted
CI remain open. No frozen expected root or test exclusion changed.

## 2026-12-08: Fixed-root native VRF production windows

The native producer can now load later2^20-slot windows under the same registered
31-depth VRF root. Absolute-slot secrets, lower siblings and upper-branch bit
orientation are checked before readiness. The old strict slot-zero loader and
explicit finite private prefix remain intact. No post-PQ identity rotation or
signing-counter reset is introduced.

An explicit public-window directory feeds the existing bounded CPU/maintenance
scheduler. It retains current/next windows, revisits readiness on proposer-duty
refresh and rejects missing, malformed, oversized or non-regular records. Live
preparation obeys the proposer deadline and background reads are bounded.
The real VC RANDAO producer crosses the2^20 boundary under one immutable root;
its XMSS next leaf remains520. Last31-bit-slot and seed/root/window/path controls
also pass. Synthetic test upper anchors are explicitly not full-tree KATs.

Source-hash-qualified locked shipping cargo check, all8 genesis and25 signer
library tests pass with no ignores. Both independent schema oracles remain
unchanged at52 vectors. SDK022-NATIVE-VRF-WINDOWS-20261208.json retains the initial
Epoch/u64 compile error and both subsequent passes. The component test image is
not a deployment-qualified release binary. External builders, native Engine
IL satisfaction, native EL request/PoP, final full regressions/Dora/own devnet
and exact-head CI remain open before review-ready PRs.

## 2026-12-08: Authenticated SDK0.22 native inclusion lists

Native IL signatures now survive real VC signing, bounded gossip/ReqResp,
store, JSON/SSZ publication, observation and SSE without BLS placeholders.
The private native IL policy is separate from Heze schema activation: latest
bid/block roots remain unchanged. Invalid messages do not populate seen/store;
two valid wire signatures and unsigned-content equivocation have independent
atomic limits. RPC cannot consume a member before successful verification.
The VC uses its existing fenced global leaf counter and the actual IL deadline.

Real HTTP qualification exposed legacy-only Heze gates after an earlier wrong
test target executed zero cases. Both attempts are retained. The corrected
minimal-preset entry point executes the genuine SDK test successfully, and CI
requires its exact name plus one-pass/zero-failure/zero-ignore result.

Source-hash-qualified shipping cargo check and346 selected/library tests pass:
32 IL (explicit FORK_NAME=heze plus unguarded native),153 network,23 signer,
113 services,23 eth2,1 genuine HTTP integration and1 policy test. Both independent
oracle checks still match all52 native vectors. No old expected root, fixture
or test exclusion changed. SDK022-NATIVE-IL-20261208.json retains all attempts.

This is a component checkpoint. The native proof-aware Engine IL verdict,
external builders/coverage, native EL preregistration/exit, fixed-root VRF
windows, Dora, full shipping regressions, own complete devnet and final hosted
CI remain required. The test image is not a deployment-qualified binary.

## 2026-12-08: Native SDK0.22 producer startup, duties and offline tools

The real VC now opens authenticated SDK0.22 key/range material and a shared
owned signing session before duty services start. Every configured native key
must have complete counter/slashing history and an independent retained fence.
Historical cache URLs, the old unused-key initialization flag, BLS-derived
identities and historical aggregate transports cannot select this native path.

Block, single/aggregate attestation, PTC, reorg-aware preferences and self-built
envelope duties use typed native messages and the same committed global leaf
counter. Historical producers and all expected roots remain unchanged.
Real public-duty integration starts at leaf513, verifies signatures and checks
conflicting retries, expiry, mismatched identity and cross-family refusal.

New offline pq022-keygen and pq022-init-signer commands separate encrypted
key/public-cache generation from explicit unused history initialization. Used
keys, disabled keys, wrong genesis and missing retained fences cannot be reset.
Private pruned XMSS and bounded VRF-prefix generation are explicit; builders
have no VRF requirement and the strict full-tree VRF importer remains intact.
See docs/designs/SDK022-PRIVATE-SIGNER-OPERATIONS.zh-CN.md.

Final component evidence:69 slashing library+2 integration,23 validator-store,
10 lcli,7 genesis and108 validator-service tests, all without ignores; locked
shipping checks and actual lighthouse/lcli release linking/start pass. Both
independent native schema/root checks still match all52 fixtures.
SDK022-NATIVE-PRODUCER-20261208.json retains source hashes, binaries and every
failed/successful build attempt. Component image labels deliberately do not
claim an exact deployment commit before the source is committed.

Native PQ IL and external-builder integration, EL registration/preregistration/
exit, VRF refresh/history, final lifecycle scheduling, full own devnet and
exact-head hosted CI remain open. No new persistent devnet or review-ready PR
has been started.

## 2026-12-08: Isolated SDK0.22 signing and commit-before-crypto adapter

The historical SDK0.19.2/protocol1 family and every 2404-byte signature type,
fixture and expected root remain unchanged. `xmss::v022` uses the separately
pinned real SDK0.22, including when the old fake_crypto feature is enabled.
The unchanged official 97ce1a2d full-tree KAT verifies at its carried leaf.
Independent fixed SSZ/merkleization, wrong key/message/leaf/path, old-length
refusal, explicit pruned-key range binding and authenticated cache checks pass.
Pruned generation is explicitly private-devnet setup, not a full-tree KAT or
an official key-generation claim. No public fixture seed is reused for signing.

`xmss_signer_v022` connects real signing to committed key-global reservations.
Blocks and attestations run existing slashability checks in that same SQLite
transaction. Additional duties share the counter and exact-request bindings.
Native failures retain reservations; retries return the same leaf. Four real
crypto controls cover commit-before-sign, shared block/attestation checks,
full DB reopen/external fences, concurrent duties and exhaustion. Genesis slot
zero receives a nonzero internal object namespace. Database exclusive locking
is preserved; recovery closes the old pool before opening a new one.

The old single-revision build guard initially rejected the new dependency.
It now checks explicit historical and SDK0.22 alias/package families separately,
requires both complete lock families, and rejects missing, unknown, swapped or
mismatched revisions. This is not an unchecked second SDK. Its mutation test
passes. The historical prover still exports its original SDK revision.

Local release evidence: 57 slashing library tests plus 2 migration/interchange
tests, all 15 old/new XMSS tests, 3 real SDK0.22 tests under fake_crypto, and the
revision guard pass with zero ignored. Locked release cargo check passes for
execution_layer, beacon_chain, lcli, validator_client and slashing_protection.
Log: `/tmp/eth2030-cl-signer022-check4.log`. CI requires every new test name;
source changes do not disable old checks. This is still a component checkpoint:
new 1556-byte fork/state/PTC containers, producer selection, SDK0.22 consensus
aggregate proofs, authenticated PQ IL/builder and final devnet/CI remain open.
Per user ordering, no new persistent devnet has been started.

## 2026-12-05: Preserve legacy YAML defaults and exhaustive RPC schedules

The complete ARM64 Debug run at 4ba828391 executes all 1,512 cases: 1,507 pass
and five configuration/RPC controls fail, with nine inherited ignored. The full
log is retained; the run is not qualified. Missing optional EIP-8483 versions in
legacy YAML now inherit the network preset only while unscheduled. Activation
without an explicit version fails closed. A new mainnet/minimal/Gnosis control
compares the complete restored ChainSpec, proves no activation, rejects missing
activation versions, and round-trips an explicitly configured version. Existing
built-in network equality assertions and original YAML files are unchanged.
The upstream Config comparison resolves this omitted optional metadata under the
same disabled-only rule and retains its complete equality assertion.

Both RPC test constructors now schedule EIP-8483 between Gloas and PQ and assert
that every known fork has an epoch. Every request/fork round-trip remains in the
test. All six focused controls pass on the default Debug stack, including the
five failures and the new per-preset compatibility control. No expected root or
original fixture is modified. Complete new-head Debug, both optimized lints,
release and hosted acceptance remain required. The four-group ordinary matrix
was interrupted for the fixes and must be restarted in full.

PR28's current hosted release suite now passes as well as its complete 1,488-case
Linux Debug, independent reference and independent peer workflows. Its remaining
ordinary chain/HTTP/WOOF/testnet gates are still being followed before merging.

## 2026-12-05: Complete native fork context coverage and bound harness futures

PR29 hosted Debug exposes omitted EIP-8483 execution-payload context coverage and
a Linux bootstrap-import stack overflow. Both payload inventory failures reproduce
locally. The payload tests now exercise every merged/blob fork context, including
EIP-8483 and the previously filtered PQ alias. The selected official 66f143ec
pyspec independently confirms both retain the exact Gloas payload bytes/root.
Existing round-trip and exhaustive-fork assertions remain; no root is changed.

Nested native block-production, envelope-import and chain-construction futures
are heap-bound. The thread stack and all authentication/bootstrap assertions are
unchanged. All three focused default-stack Debug controls pass on ARM64; the
bootstrap control also passed locally before the change, so the actual hosted
Linux failure remains an explicit required qualification gate. Workspace Debug
and release targets now use --no-fail-fast to expose every remaining failure,
without changing test selections, expectations or runtime deadlines.

Source 2e6ee8d9d passed both optimized lint presets, a source-identified real
blst/mainnet release, all four current-profile components, all five native node
controls with zero skipped and unchanged PQ roots, and the real native HTTP
JSON/SSZ lifecycle. Its ordinary matrix was interrupted for these new fixes and
is not counted as a complete pass. Complete final-head replay remains open.

PR28 head 35903562d now passes hosted Linux Debug: all 1,488 tests, nine inherited
ignored, including Fulu/Gloas full 4,096-chunk RPC controls at 10.278s/20.894s.
The rest of its updated hosted suite is still running. No eth2030 merge yet.

## 2026-12-05: Poll transport between column response submissions

Hosted debug run 47492054456 fails explicitly after receiving 1,770/4,096 Gloas
column responses with a truncated stream. The independent endpoint tasks still
submitted the entire application response queue before polling the responder
swarm. The harness now polls its transport before each response submission,
matching the production network/application select loop. Both complete Fulu and
Gloas controls pass locally (12.618s/13.428s). Every chunk equality assertion,
response count, 10-second production timer and 300-second overall deadline is
unchanged. Full debug and updated hosted qualification remain required.

The added real consolidation regression also passes default-stack debug across
both presets and BLS/PQ registries. Both optimized workspace lint presets and
the actual blst/mainnet release build pass at a525d636d; that binary is frozen
separately with SHA-256 23c6b6fa057da8f52860156f78165c2c25712ec82b5f27f0dff0d71cabd05f46.
The independent current-reference workflow for that head completes successfully.
The separate EIP-8483 integration head 77a52ee4d passes all 690 Gloas/minimal
chain controls, both optimized workspace lint presets and its real release build.
No original fixture/root was changed, and no eth2030 merge has been performed.

## 2026-12-05: Current-profile admission and predecessor commitments

The separately typed consensus-specs 2f2bf7128c profile now implements EIP-8365
pending-deposit admission and first FULL parent request-commitment validation.
Five independent real-BLS complete pre/deposit/post captures prove pre-fork
submission does not grandfather a new 0x00 validator, existing BLS top-ups
ignore signatures, invalid new signatures are skipped, and valid execution/
compounding deposits preserve the full native identity and parallel arrays.
Nine independently executed official parent-processing cases cover every common
request list, retained registration lists 5/6, skipped slots, old/new root
mismatches, all three forbidden pre-fork PQ-only lists and EMPTY parents.
All four profile component tests pass, including existing full migration and
gapped wire/root controls. No historical fixture/root is changed. These are
explicit profile helpers: queue churn/dequeue, full parent execution effects
and full-node activation remain open; the selected 66f143ec profile is unchanged.
Both lint presets and a fresh release build remain required for this checkpoint.

Before these helpers, head 77a52ee4d passes all 690 Gloas/minimal chain controls,
including native EIP-8483 light-client fork transition and legacy schema/store
migration. Its real blst/mainnet release and both optimized workspace lint
presets also pass. The source-identified release is frozen separately. Every
one of the 38 recorded fork branch heads remains an ancestor. The implementation
is preserved on its integration branch and has not been merged into eth2030.

## 2026-12-05: Native consolidation regression in both presets

A new real state-processing control passes across mainnet/minimal and BLS/PQ
registries. It verifies the complete legacy key or unchanged padded XMSS key,
rejects the wrong withdrawal owner, applies the actual compounding transition,
preserves the native public key in the queued excess deposit, and proves a
repeated request does not queue funds twice. This covers mainnet behavior even
though the existing preparation module is registered only in the minimal test
binary; the attempted mainnet preparation filter selected zero cases and is
not counted as a pass. The 13 minimal preparation controls remain successful.
Default-stack debug, optimized lint and updated hosted qualification are open.

## 2026-12-05: Last hosted Gloas/minimal preparation fixtures corrected

The complete ninth hosted chain matrix passes all 567 Fulu/mainnet, 684 Fulu/
minimal and 567 Gloas/mainnet cases. Gloas/minimal runs every case and passes
679/684; its five failures share an EIP-7251 request fixture still encoding a
projected PQ identity instead of the complete 48-byte legacy BLS public key.
The harness now obtains its concrete BLS key before PQ and retains the padded
XMSS key only for PQ. All 13 minimal preparation controls pass with the actual
CI portable/fork-from-env/LMDB features, including the five failures and all
existing withdrawal-difference assertions. Mainnet and updated hosted checks
remain required. No original fixture, expected root or assertion is changed.

The same hosted head passes all 518 HTTP cases across both presets/forks with
zero skipped tests, all 2,048 release cases (six inherited ignored), both EF
presets, network, analyzer and all 12,195 independent current-reference cases.
Debug's one RPC timeout and WOOF's cold-build job budget are corrected locally;
complete new-head qualification is pending. No eth2030 merge has been made.

## 2026-12-05: Cold WOOF workflow budget

Run 47483903948 passes the raw PROOF bridge, CLI/profile controls, all 146 network
units, both 67-case transport profiles, real aggregate admission, the SDK leaf
policy/cache controls, 11 real prover cases, 47 durable history cases, scheduler
control and all four native PQ nodes. Its fixed 60-minute job budget expires
while compiling the final validator-store target. No test failed, but the
workflow is cancelled and does not qualify the head. The cold-runner job budget
is now 90 minutes. Every test command, assertion, feature composition and runtime
deadline remains byte-identical; the full workflow must be rerun through its
artifact step. Hosted release separately passes all 2,048 cases (six inherited
ignored), and HTTP has completed successfully; full chain remains in progress.

## 2026-12-05: Registration draft/profile reconciliation

Rechecked EIP-8483 edba685d7f9a and consensus-specs pq 2f2bf7128c. The draft's
provisional 0x06/0x07 prefixes differ from the consensus profiles' 0x05/0x06;
final numbering is explicitly coordinated by consensus-specs. The follow-up plan
now pins both, preserves historical encodings, and records the missing EL
predeploy/system-call acceptance, proof-of-possession leaf-0 signing history,
and explicit devnet deployment parameters. Draft addresses remain TBD. The
plan also replaces the stale already-PQ-only migration assessment with current
component evidence and the still-open full-node activation gates.

## 2026-12-05: Current hosted legacy replay and duplex RPC correction

PR28 merge candidate 3fcb6f1ed923b8f7815bdd130a88eebfaf5bd8ec contains head
8d4ae4413 and eth2030 e2aba439b. Its independent current-reference artifact
reports all 12,195 cases passing, including the formerly misrouted static
registries; network and independent peer component checks also pass. Debug
passes 1,389 cases before the Gloas column RPC reaches its unchanged 300-second
deadline, leaving 98 cases unrun under fail-fast. This is not a complete pass.

The column RPC harness now drives each peer on an independent Tokio task,
retaining every response assertion and existing deadlines. RPC failures and
requester disconnects fail immediately with the received chunk count instead
of being ignored until the outer timeout. Both complete Fulu/Gloas controls
pass locally. The complete portable/default-stack debug replay passes all 1,487
local-platform tests, with nine inherited ignored cases and no new exclusions.
Fulu/Gloas column RPCs pass in 10.1/12.2 seconds under the full run; real PQ
prove/merge/wrong-claim rejection also passes. Updated hosted CI is pending.
The isolated-target real-crypto PQ node campaign passes all four tests at
8d4ae4413 with the original 40-block reference root unchanged.

## 2026-12-05: Lossless legacy BLS schema-34 migration

Schema 34 now retains metadata-only 32/33/34 round trips for BLS-only databases
instead of blocking every older reader. Before any metadata change, native epr
records, retained hot/cold EIP-8483 states and all existing PQ/dual history guards
reject incompatible downgrades. Future fork schedules alone do not imply stored
new-fork data. Malformed retained summaries propagate errors rather than being
ignored. Shared retained-state scanning preserves the prior PQ checks.

All nine focused schema/history controls pass: exact 48-byte BLS preservation,
three native-history storage planes across multi-version downgrade attempts,
malformed records, existing PQ/dual barriers and old proto/snapshot safeguards.
The actual legacy store matrix and optimized lint remain required. No legacy
BLS/PQ record, diff, capture or expected root is rewritten.

## 2026-12-05: Actual Gloas/predecessor transition and light-client proofs

The actual cross-fork control first exposed a lossy five-list harness envelope,
then a legacy concrete-body getter, a 46-field proof mask incorrectly reused for
the 48-field predecessor, and a storage schema check rejecting its inherited
light-client wire type. Native BLS production/signing/verification and atomic
summary persistence now keep all seven lists. The light-client proof path uses
the exact predecessor field mask and accepts its concrete body. Stored light-
client records retain the existing Gloas tag and bytes; only the explicit native
fork context is admitted in addition to the old context.

The cross-fork finality control passes with existing finalized-root/header
assertions intact and an additional native-state fork assertion. Independent
Python confirms Gloas/predecessor light-client wire equivalence. Five focused
controls pass, including three exact official Python state-proof branches from
the original frozen post-fork state/root and a native body execution-hash proof.
No original root/capture changed and all prior function declarations remain.

All five real-crypto PQ/predecessor node tests pass. The predecessor control now
admits actual validator and builder registrations from Engine requests through
subsequent FULL parents, verifies overwrites and rejects invalid owners. All
four original PQ controls retain the original reference chain root. Complete
optimized minimal/portable lint passes. Mainnet lint/release, safe legacy schema-
34 downgrade, latest-profile node activation and hosted integration remain open.

## 2026-12-05: Native predecessor HTTP lifecycle and minimal lint

The complete optimized minimal/portable workspace lint now passes, including
all test and bench targets. Missing native fork dispatch in slashing/store test
fixtures is implemented, copy-only upgrade fields are copied directly, and
native type imports/default initialization obey the existing lint policy.
No lint exclusion, historical expected root or captured byte is changed.

A real HTTP lifecycle test passes with nonempty builder registration requests
for both JSON and SSZ: v4 production, exact native cache reads, BLS signing,
block and envelope publication, subsequent FULL parent and persistent signed
history. The test retains the seven-list commitment and rejects equivalence
with its five-list projection. Dedicated native EIP-8483 history client methods
preserve the existing Gloas methods. The legacy response helper is explicitly
scoped to its legacy wire type; this new control exercises the native response.
Mainnet lint, full release and actual cross-fork/light-client lifecycle remain
open, along with latest-profile full-node activation and hosted acceptance.

## 2026-12-05: Explicit latest Heze-based migration checkpoint

The 2f2bf7128c profile now has separate Heze/EIP-8483/PQ wire states and bodies,
PQ requests retaining registration lists 5/6, and the gapped indexed-attestation
commitment. Historical FOCIL Heze and selected PQ schemas/roots are unchanged.
Explicit fork adapters reuse the authenticated registration migration without
persisting or hashing the temporary metadata projection. Pending vector updates
are settled before exposing the new profile commitment.

Two optimized minimal tests compare eight complete state byte strings and roots
plus six additional wire vectors generated by the unmodified official Python
specification. Both pass, with original captures untouched. The generator rejects
nonidentical replacement outputs. These component checks do not activate or qualify
the latest profile in a full node; EIP-8365 pending-deposit changes, first FULL
parent handling, node/API/Engine dispatch and release qualification remain open.
The primary BLS identity/cache/schema fixes through 8d4ae4413 are merged here.

## 2026-12-05: Selected-profile native envelope checkpoint

The Gloas-based EIP-8483 predecessor now carries its exact seven-list request
schema through production, BLS signing (local and versioned remote requests),
validator/beacon APIs, gossip and lookup/range sync. Native requests are retained
atomically in the distinct `epr` summary column (schema 34), preserving existing
`pys`/`pqa` bytes. Missing or inconsistent native summaries fail closed.

The whole workspace/all-target check passes. Five direct type/API/remote-signing/
store/gossip component tests pass. Five optimized minimal node/store-streamer
controls pass, including three actual self-built FULL parents with nonempty
registration requests, real BLS signatures, Engine execution and persistent
native reads. The existing PQ reconstruction control also passes. No prior
fixture, expected root or test exclusion changed.

This is a component checkpoint, not complete release qualification. Full fork-
from-env builds/lints, API publication and migration lifecycle controls, existing
PQ replay, all hosted CI and latest Heze-based 2f2bf7128c profile remain open.
The BLS CI candidate's new cache/schema corrections will be integrated next.
Neither this branch nor PR28 is merged into eth2030 yet. Earlier checkpoints
below retain their historical source scope.

## 2026-12-05: Typed Engine response preservation

The selected predecessor now keeps all seven request lists through Engine
getPayloadV6 decoding, normalized payload contents and tuple conversions.
Historical Gloas/Heze responses retain their existing types; old PQ request
prefixes and roots remain unchanged. Eleven component checks pass, now also
covering exact 132/100-byte Engine records, fork gating, ordering/truncation,
actual validator/builder exit cleanup and normalized response preservation.
Full beacon-chain envelope admission/persistence and block-production dispatch
remain incomplete. The separate legacy CI branch is still under full hosted
qualification and has not been merged to eth2030.

## 2026-12-05: Selected-profile EIP-8483 component checkpoint

The isolated branch now decodes the full 48-field predecessor, consumes its
registrations in the actual PQ upgrade entry point, authenticates full BLS
registration requests and cleans them up on exits/consolidation. Engine request
prefixes 0x05/0x06 have their own fork-gated typed codecs. The first FULL Gloas
parent retains its original five-list commitment; post-fork parents require the
seven-list commitment. New independent selected-source fork fixtures preserve
complete bytes from official 66f143ec. Existing 0e087acf predecessor-to-PQ
outputs and all prior captured roots are unchanged.

Eight isolated component controls execute against normal type/state-processing
libraries: authorization/overwrite/cleanup, exact wire lengths, complete fork
SSZ, first-parent acceptance/injection rejection and actual registered migration.
They do not replace main workspace tests. The full beacon-chain build currently
has five missing fork dispatches; typed Engine getPayload responses, envelope
admission/storage and block production still require integration. This branch
must not be merged or described as a working EIP-8483 node. Latest upstream
2f2bf7128c's Heze-based schemas remain a separate explicit profile.

## 2026-12-05: EIP-8483 type integration checkpoint

The isolated predecessor branch now passes `cargo check --locked -p types`.
Only genuinely extended wire schemas have new concrete variants; identical
messages retain their existing Gloas representation. The historical payload
summary remains unchanged and the extended requests use a separate summary.
No original function declaration has been removed. This is not a workspace
build or a complete node implementation. A new upstream commit 2f2bf7128c
moves EIP-8483/PQ onto Heze and removes Eth1 fields. That distinct profile
requires further schema/transition work and must not replace historical PQ
captures or expected roots.

## EIP-8483 predecessor integration workspace (in progress)

This branch is stacked on the BLS compatibility candidate d51f4763e. It adds
explicit EIP-8483 fork types and configuration while preserving the legacy
Gloas schemas. The type integration is not yet compiling: remaining work covers
shared payload aliases, registry projections, codec dispatch and node/Engine
integration. It is not a qualified or mergeable candidate. The independent
current-PQ migration SSZ/root controls remain in the parent branch.
## 2026-12-05: Native validator identity API compatibility

The custom identity endpoint now returns complete 48-byte BLS keys from legacy
states. A separate native list wrapper preserves the existing 32-byte PQ JSON
and SSZ response and PQ client method; legacy and native JSON client methods
are additive. Exact codec controls pass (64-byte legacy records, unchanged
48-byte PQ records). A real HTTP regression covers phase0, Gloas and PQ genesis,
index/key queries and both JSON/SSZ formats, including the unchanged PQ client.
The source including tests passes cargo check and optimized minimal lint.

At b882c1dd3 the complete default-stack portable debug campaign runs all 1,486
tests successfully, with nine inherited ignored cases and no new exclusions.
The previously timed-out column RPC passes under the full load in 10.5 seconds.
Optimized mainnet lint and all 120 Fulu/minimal store/cache/schema controls pass.
The independent static registry consumer now passes all retained mainnet and
minimal Builder/Validator fixture bodies locally. Updated hosted qualification
and complete predecessor/current-profile migration remain open; no target merge
has been made.

## 2026-12-05: Exact cache invariants and legacy schema migration

Hosted run 47477598725 passes all 565 ordinary Fulu chain cases, then exposes
29 minimal store failures. Exact cache records now retain 48-byte BLS and
84-byte migrated dual encodings in the invariant context instead of reconstructing
32-byte projected records. Lossless BLS schema 32/33 migration is restored;
PQ cache/authentication and retained hot/cold PQ history reject older readers
before metadata changes. The Fulu top-up fixture now supplies its full BLS key.
All 120 focused store/cache/schema cases pass with the CI Fulu, minimal,
portable and LMDB feature composition. Existing roots and assertions remain.

The independent current-reference consumer also had two remaining static
registry routes pointing at PQ records. Both now select concrete legacy BLS
records; its full unchanged vector replay is pending. The seventh hosted debug
campaign passes 1,387 tests before one Gloas column RPC timeout (local identical
test passes in 9.3 seconds); the remaining full hosted matrix is still open.
No eth2030 merge has been performed.

## 2026-12-05: Remaining debug CLI fixture corrected

Hosted run 47475775234 at 22ebc53f1 passes check-code, mainnet EF, minimal
normal, op-pool, fork-choice, Engine integration, state vectors, MSRV, beta,
feature and dependency checks. Debug runs 1,369 tests: 1,368 pass and one
standalone validator CLI fixture fails clap's debug validation because its
parent-provided global datadir argument is missing. The fixture now supplies
the real parent argument as the existing CLI tests do; all five validator-client
debug tests pass with zero skipped tests, and cargo check including tests passes.
No production parsing rule, assertion, captured byte or expected root changed.
The remaining full hosted matrix is not yet qualified.

## 2026-12-05: Additional default-stack and network qualification

All five builder debug cases now pass with the default test-thread stack.
The focused chain/state/store/genesis run passes 179 of 180 cases; its remaining
Fulu test used the penultimate slot for epoch processing. Advancing the fixture
to the actual dependent root slot fixes that case, which now passes separately.
All 114 Gloas sync/service/persisted-DHT cases pass with fake BLS/KZG and real
XMSS/leanVM, including the 29 prior network failures. All four native PQ node
tests pass again with the existing independent 40-block root unchanged and
zero skipped tests. No existing captured bytes or expected roots were replaced.
Hosted full-matrix qualification and predecessor-node integration remain open.

## 2026-12-05: Legacy BLS compatibility restoration (in progress)

Work is isolated on `codex/bls-state-fork-compatibility`, based on the complete
`eth2030` head e2aba439b. Concrete legacy validator/builder records now retain
48-byte keys, historical SSZ field order and roots independently of PQ records.
State processing, sync committees, signatures, APIs and historical state diffs
use fork-specific records. The existing 137-byte PQ validator and 145-byte XOR
diff remain unchanged. A typed key-cache migration retains both BLS and PQ
identities across restart rather than discarding historical BLS metadata.

The workspace/all-target check, all six genesis tests, 23 store tests (including
unchanged PQ snapshot roots), 85 state-processing tests, five cache tests and
three focused fork-migration tests pass locally. The full minimal preset passes
424 type, 86 state-processing and 23 store tests. Four real PQ node tests retain
the independently replayed 40-block final root. A bootstrap lookahead regression
was found and fixed without changing that expected root. Both mixed and fully
unregistered migration outputs match complete SSZ bytes and roots generated by
the current official Python fork transition. The first hosted campaign
passes state-transition vectors and exposes HTTP fixtures gated by
`fork_from_env`; those fixtures are being updated to retain typed BLS records.
Full unchanged legacy suites, hosted CI and actual EIP-8483 predecessor-node
integration are still being completed. No CI skip,
capture replacement, expected-root change or eth2030 merge has been made.

The latest checked PQ head is 2f2bf7128c2431f947d4c605fbeda819b9301212,
which moves EIP-8483/PQ onto Heze and removes Eth1 fields. The independent
0e087acf migration vectors retain their original profile and roots; current
profile node support remains separate and open. Historical profile 66f retains
its explicit SDK scheduled-leaf-binding guard.

Hosted run 47472429184 at c4764f8ac passes op-pool, fork-choice,
state-transition vectors, spec-minimal, Engine integration, MSRV, beta, udeps
and feature checks. Debug CI exposes three builder-fixture stack overflows;
a no-fail-fast local replay exposes all five related cases. The chain suite
runs all 565 tests and exposes seven fixture/schema inventory failures.
All five builder cases now pass locally on the default debug stack after
bounding nested harness futures. Complete typed BLS builder fixtures, full-key
interop credential hashing and the inherited pqa column inventory are fixed;
the focused chain cases pass. The Gloas/Heze mock genesis now has a valid gas
limit for nonempty payloads; the separately pinned PQ genesis bytes are kept.
The whole workspace/all-target check with fork_from_env passes. Full network
and updated hosted qualification remain pending. Both optimized lint presets
pass at c4764f8ac. No eth2030 merge has occurred.

## 2026-12-05: PQ compatibility, build and signer qualification

Runtime source 3ba59e319 is integrated into eth2030 with all 38 observed fork
branch heads retained. Its 95 focused tests, both optimized lints, workspace
all-target check, clean ARM64 Linux release and hosted WOOF component campaign
pass. Full Lockbud analysis passes locally and on hosted Linux with seven
nonzero critical crate records, the same 12 reviewed lock pairs and zero
unreviewed findings. Original report policy and both raw analysis logs remain
archived. Portable x86 linking is fixed; the ordinary network job executes
125 tests (102 pass, 23 legacy BLS failures).

All three protected transport networks finalize at epoch 2. The current native
EL pair also finalizes with matching nonoptimistic checkpoints. Complete offline
signer restore rejects keystore-only startup, retains all 698 previous leaves,
adds 317 and resumes matching finalized epoch 4 without initialization flags.
Actual public genesis files, history exports, artifacts and failed attempts are
retained in docs/reviews/pq-consolidation/protected-process-3ba59e319/.

The default node refuses the SDK's missing scheduled-leaf binding. ERC-8519
local signing requires per-key/network history at startup and inside the atomic
leaf reservation. Old 48-byte BLS cache records preserve exact bytes, while
full legacy Validator/Builder state/diff/fork compatibility remains open. Full
normal CI still has 13 legacy BLS/state-decoding failures, without changed roots
or test exclusions. Upstream circuit binding and interoperable authenticated
history handover also remain open. An anomalous external genesis generation
was stopped diagnostically and remains an unresolved reproducibility item.

EL PR184 head 1ab9eae6 has all 17 hosted checks successful and still requires
repository review. The ordered implementation plan, full CI scope and exact
qualified sources are in docs/reviews/pq-consolidation/. Publication commits
retain runtime Rust/Go source; Docker's default cache generation is isolated
from pre-fix CPU-tier artifacts and passes Docker's build check.

## Runtime correction and restarted48h qualification (2026-11-22)

The previous48h attempt failed after23545.5357s; it remains failed. Its entire observed beacon prefix64059–71906 is independently BLS-authenticated, and all7872 native/Geth execution-prefix commitments agree. Two confirmed async executor blocking defects are corrected and tested; the original hung stack was unavailable, so exact incident causality remains partially unresolved. Functional release57ccb466 passes the bounded recovery/clean-stop smoke. New round04 begins accepted observation at2026-11-22T05:11:01Z and cannot satisfy48h before2026-11-24T05:11:01Z; full BLS closure and cleanup remain required.

[Fork review4](https://github.com/jiayaoqijia/lighthouse/pull/4) targets eth2030. The old deadlock analyzer could not parse edition2024 and its wrapper ignored that failure. The corrected pinned analyzer exposes12 dependency diagnostics. Each is individually reviewed against actual Tokio1.53.2 source (guard transfer, mutually exclusive branches, or spawned-thread call graph); complete report fingerprints are recorded rather than blacklisting Tokio. Unknown/changed reports, malformed output and tool/compiler failures reject. The actual full-project pinned analyzer now completes successfully with exactly12 individually reviewed diagnostics and zero unreviewed findings; its raw output is retained. Hosted EF tests additionally expose old v1.7.0-beta.4 vectors differing from the selected2ea9d96a contract and a simulator HTTP/P2P port collision. These are handled by an independent source-vector/listener review; hosted CI reconciliation and integration remain pending. See [qualification record](docs/qualification/soak-runtime-stall-20261122.md).

## Signed builder payment component controls qualified (2026-11-19)

At test source 39168a37d, real signed external bid recording, current/previous/evicted windows, quorum boundaries, proposer-slashing cancellation, exit gates and actual withdrawals pass. Two behavior mutations are detected. All 65 release state-processing tests and full workspace check pass after production source restoration. Runtime production code remains 0262e8f. See docs/verification/glamsterdam-builder-payment-windows-20261119.md; registry eviction and independent full-process supply/recovery remain open, so R07 is not closed.

## Builder settlement campaign in progress (2026-11-19)

The selected 2ea9d96a contract defers bid payment to parent application or epoch quorum processing, clears settled slots, removes pending payments on proposer slashing and debits builders when the expected withdrawal is applied. New actual signed-bid and payment-window/withdrawal controls are being added. Calling the late-parent helper twice on an unchanged synthetic state is not treated as a valid chain replay: block processing replaces latest_execution_payload_bid. Cross-client process settlement remains a separate gate.

## Signed envelope admission correction qualified (2026-11-19)

Source 0262e8f90 rejects correctly signed state-inconsistent envelopes before observation/cache insertion and rejects empty transactions through the common verifier. Actual cache/source controls pass, along with 243 explicit-Gloas minimal chain entries (one separately reproduced ignored crash case remains open), both explicit fork envelope repeats, all 62 state-processing release tests, full workspace check and release build. The runtime reports 0262e8f/mainnet. See docs/verification/glamsterdam-envelope-state-admission-20261119.md. Remaining R06-R13 obligations are not waived.

## Envelope admission qualification in progress (2026-11-19)

The selected consensus-specs 2ea9d96a gossip contract requires state-consistent parent, timestamp, withdrawals, randao and gas limit before observation. The current gossip wrapper checks signature and some bid fields but defers full state checks until after marking the envelope seen and recording its claimed gas limit. A correctly re-signed inconsistent envelope is being reproduced through actual admission; completion is not claimed. The ignored fast-confirmation crash scenario also reproduces a confirmed-position rollback (43 to 39); its persistence/recovery boundary remains under investigation.

# Authorized Glamsterdam integration into eth2030

The user authorized direct integration into `eth2030`. The candidate retains target `29d66c23805f01cd8441825f7e803b394db50244`, the qualified source candidate `4432411764d89be3fad6af98b42cdd4e995d8a82`, and all three original reviewed heads as ancestors. Existing Heze/Frame/checkpoint paths remain present. Original reviews: [1](https://github.com/jiayaoqijia/lighthouse/pull/1), [2](https://github.com/jiayaoqijia/lighthouse/pull/2), [3](https://github.com/jiayaoqijia/lighthouse/pull/3).

Source `50c8be1a92ed4fd517d30ba5ee16ce3873732008` passes 62 release `state_processing` library tests (including Gloas fork slot/ring-wrap, credential-first independent builder/validator onboarding, cache/full verification, and real-BLS native EL request consumption), 12 release inclusion-list/Heze integration tests, full workspace `cargo check` and release Lighthouse build. Git formatting hooks remain enabled. The binary reports `Lighthouse v8.4.0-rc.0-50c8be1`.

The initial 13 minimal-spec envelope test entries returned at fork guards and are excluded from evidence. Corrected release runs enable the existing `fork_from_env` test feature and explicitly select `FORK_NAME=gloas` and `FORK_NAME=fulu`. Together they execute 11 distinct Gloas bodies and two Fulu bodies successfully, including request-root rejection, duplicate/modified-slot cache controls, optimistic ancestor promotion and envelope lookup after restart. [Exact qualification and remaining scope](docs/verification/glamsterdam-envelope-fork-controls-20261119.md).

The first debug workspace check encountered a reset downloading a fixed deposit-contract ABI. It was rerun successfully after restoring existing build-cache inputs whose four SHA-256 values match the build script's required values. Release tests initially exposed two identical test definitions imported through the original review ancestry; those exact duplicate bodies were removed before the successful final run.

This closes integration/build qualification of the three existing fixes (R05). It does not claim completion of R06 authentication/lifecycle, R07 payment invariants, R08 independent progressive proofs, R09 real-peer recovery, or R10–R13 full-client/resource/release campaigns. Those remain active in the EL program tracker. The original unstable-target PRs remain open for their original review lineage.

## Preserved prior task records

# Lighthouse implementation status

## Heze checkpoint envelope parent repair (2026-11-18)

- Based on ETH2030 `a05a56de`, in isolated branch `fix/heze-checkpoint-history`.
  Consensus specification `14e6ce5a5334910b0d0575d782e468305ad92373`,
  `specs/heze/fork-choice.md#get_forkchoice_store`, initializes the trusted
  anchor's inclusion-list satisfaction to true.
- The actual checkpoint-envelope regression failed before the fix with
  `MissingBeaconBlock` for its unavailable pre-anchor parent. Payload notification
  now recognizes only the root-bound trusted anchor at/before the store anchor
  slot; ordinary parent/list lookups retain their errors.
- The regression uses real signed blocks and an empty checkpoint store, forces
  Engine notification, rejects bad signatures and mismatched bids, and waits for
  verified custody columns before importing. Engine V6 wire assertions require
  an explicit empty anchor IL and retain the nonempty observed IL on live payloads.
- Five Heze regressions pass, including true/false verdict persistence, empty-head
  deferred FCU, proof relay and self-build list parity. `cargo fmt --all`, full
  `make lint-fix` and scoped `cargo check` pass. Release build and paired live
  history qualification remain pending.
- Compared upstream experimental Heze `f66bd5ac`: its list helper returns empty
  on all lookup errors. This patch keeps the strict live-view behavior and scopes
  the bootstrap treatment to the specification's trusted anchor.

## Worktree build version cache repair (2026-11-18)

- The first release build contained the checkpoint fix but reported the earlier
  `952464b` commit: the inherited version build script treated a worktree's
  `.git` file as a directory, so Cargo did not track its HEAD or common refs.
- Git plumbing now resolves the actual HEAD, loose branch ref and packed refs.
  Packed-to-loose updates watch the existing ref directory. Source archives
  without Git retain the existing version fallback.
- A real cached Cargo probe failed before the fix, then passed through ordinary
  checkout commits, worktree commits, packed refs, detached HEAD and paths with
  spaces. Fixture Git state is isolated from parent Git environment and hooks.
- Five version tests, cargo sort, cargo fmt, scoped cargo check and full
  make lint-fix pass. The release must be rebuilt and checked before using it
  in live evidence; the mismatched-version image has not run a devnet.

## Qualified paired history control (2026-11-18)

- Runtime `a4ceb86e` reports its actual commit and passed with native EL
  `e0451092`: coded sponsorship finalized through signed FOCIL at slot 66 and
  the blob Frame at slot 165. A new validator-free CL joined at slot 256,
  checkpoint-synced and returned both original finalized historical envelopes.
  Raw transaction identities, Beacon/execution roots and commitments matched.
- Actual EL restart preserved both workloads' receipts, historical storage and
  paymaster settlement. The enclave, all labeled containers/volumes and its
  engine were removed. The new CL shares the synchronized second EL; independent
  EL late join is a separate gate.
- The checkpoint and Git-version regressions, cargo fmt/sort, scoped cargo check,
  full lint-fix and release build passed. Code is published on `eth2030`.
- [Paired evidence](https://github.com/fyInALT/eth2030/blob/feat/frame-8141-execution/docs/verification/frame-8141-20261118-paymaster-history-final.json)

## Gloas reference-vector source alignment (2026-11-22)

The inherited v1.7.0-beta.4 fork vectors conflict with selected consensus reference2ea9d96a on the fork-slot availability and credential-first independent builder/validator onboarding updates. Production behavior matches the selected source. A separate review is generating source-pinned reference vectors and retaining actual BLS/full-state comparisons rather than reverting or skipping the normative behavior. [Checklist](docs/qualification/gloas-vector-source-alignment-20261122.md). Two independent reference runs produce344 byte-identical files, all152 actual Rust fork/transition cases pass with real BLS (149 positive post-states and3 invalid expected outcomes), and six admission/rollback controls pass. The fixed complete simulator run and hosted full-suite CI remain pending. Independent review: https://github.com/jiayaoqijia/lighthouse/pull/5 .

## 2026-11-23 eth2030 PR integration

User-authorized Lighthouse-only integration is recorded in docs/qualification/eth2030-merge-20261123. PR4–12 are merged sequentially;1–3 were already contained and their duplicate reviews are closed. Final code head572fe1ff matches the qualified production source, format/all-target checks and500 scoped tests pass. Hosted integrated CI is a distinct pending gate, not a retrospective correction of old failed standalone CI or an original-incident/48h pass.


## 2026-12-04 PQ devnet-2 integration candidate

The user-confirmed target is this fork's `eth2030@e021d1bb`. The isolated
`codex/pq-devnet-2-integration` branch merges upstream `4c2f2166`, retains the
fork's recovery and Heze RPC paths, and adds current native PROOF wire support.
Pinned official gossip cases now record 250 passes and 19 known skips with no
failures; static SSZ records 7,011 passes and 369 unsupported helper cases.
The selected 40-block node sequence was independently replayed with real XMSS
at consensus-specs 66f143ec before updating its expected root. Full evidence,
compatibility restrictions and outstanding paired-network gates are tracked in
[the PQ integration review](docs/reviews/pq-devnet-2/STATUS.md). Existing legacy
datadirs are not qualified for upstream's globally changed registry layouts.

The PQ baseline's patched Noise/curve graph passes audit with the existing
policy, workspace checks, all 11 real/reference prover tests and all four
optimized PQ node regressions. The clean 5f17dae release reports its exact
commit; artifact identity is recorded in the integration review. WOOF's latest
EIP-8529 sender-ID requirement is tracked separately from this gossipsub branch.

The baseline's encoding-macro parser is unified at existing Syn 2, with no
dependency-policy exception. Locked workspace/policy checks and the final
clean c66b064d6 native release pass; RELEASE.json preserves the exact artifact
and retained executable path. WOOF remains the separate stacked PR #26.

Complete pinned leanVM source packaging now passes local offline prover
compilation before and after relocation with the original lockfile. The
isolated fixture reproduces ordinary vendor failure, excludes dirty cached
source, deletes the original repository/cache and rejects missing pinned Git
objects. `make vendor` runs both checks; detailed provenance is retained in
docs/reviews/pq-devnet-2/SOURCE_PACKAGING.json. Hosted Linux validation remains
pending and does not waive existing legacy-state or Lockbud failures.


## PROOF validation PR target synchronization

PR #25 is synchronized with eth2030 a8fce1fe9 after #24 merged. The integrated
PROOF/PQ parser and full dependency lockfile are preserved unchanged. The
remaining diff retains historical independent-backport validation records;
their old-state and hosted CI results apply to 59dfb2c03, not the new PQ
baseline. The duplicate exporter is consolidated at the target's existing
scripts/local_testnet/pq-devnet-2/export-frame-vectors.go. Current inherited
PQ compatibility and statement/analyzer gates remain explicit in the review.
Locked workspace/all-target compilation, 48 EL unit tests, formatting,
dependency policy and canonical fixture regeneration pass at 740712d58.
GitHub reports that merge source conflict-free; fresh hosted CI is separate.

## 2026-12-04 WOOF transport integration

The yq-derived candidate now merges the selected Waggle transport, with a single
retained libp2p source and patched Noise dependencies. Independent codec vectors,
64 actor/topic/peer cases, actual encrypted aggregate delivery with real XMSS
admission, and both optimized lint presets pass. A pending-header state-bound
regression closes a root-rotation queue amplification found during EIP review.
[Transport review](docs/reviews/pq-waggle/STATUS.md) retains the remaining
profile/build, legacy and independent-client gates.

The final EIP-8529 d8b7046d update requires retaining the first eligible sender
AggregateID through its tracking window, rather than only bounding pending
verification. The WOOF candidate implements that rule with reconnect/deletion/
expiry controls; 64 transport cases, three independent vector cases, four PQ
node regressions, 21 validator-store cases, all-target check and both lint
presets pass. The previous in-progress artifact was stopped on the spec update.

WOOF draft PR #26 is published with a clean source-pinned 45032f0 release,
separate checked-source/log hashes and explicit proof/backend boundaries.
The encoding macro now selects existing Syn 2 within its supported range;
Cargo deny policy and all 64 transport regressions pass without exceptions.

The WOOF message cap now includes its unsigned-varint framing, as required by
EIP-8529. Both boundary tests, all 145 network units, 64 transport cases and
actual encrypted admission pass, with current compile/lint/policy checks. A
focused workflow covers both stacked WOOF profiles and rejects zero-test runs.

The final WOOF standalone release is fixed at clean 3416d3c9e, reports that
revision and executes BN/VC help. Its full framing fix and source/log identities
are recorded in the transport review. The announce/pull profile follows it
as a separate stacked branch with the same verification rules.

## 2026-12-04 WOOF announce/pull profile

The separate 0/0ms profile follows selected upstream 8b92b895 on #26. Source
comparison confirms the same production validation body apart from the two
dissemination values/comments. All 64 actor/peer cases, 145 network units,
three independent vector cases, real encrypted XMSS/Reference admission and
compile/lint/policy checks pass. Four inherited nonzero-delay expectations
were replaced with actual immediate-request/announcement behavior checks.
[Profile qualification](docs/reviews/pq-announce-pull/STATUS.md) retains the
release/public/legacy/SDK boundaries and exact campaign identities.

The announce/pull candidate is published as draft PR #27. Its clean release
at 737397bf8 reports the exact revision and executes BN/VC help; the source,
retained executable, hash and build log are recorded in the profile review.
Both WOOF parameter sets now have separate executed tests and fixed-revision
artifacts, with public/independent-client/legacy/SDK gates still explicit.

## Consolidated eth2030 transport implementation

The user-authorized consolidation retains all baseline, WOOF and announce/pull
ancestry and supplies three explicit BN/VC profiles in one binary. Baseline
aggregate signatures/subscriptions and both WOOF timing policies are retained,
with cross-profile signature rejection and transport-aware telemetry. Local
67-case actor, 146-case network, 4-case native node, 21-case validator-store,
3-case independent vector and 2-case admission campaigns pass, as do client
configuration tests, all-target checks and both optimized lint presets.
Clean artifact publication and process/network acceptance remain in progress.
See docs/reviews/pq-consolidation/STATUS.md for exact scope and inherited gates.

### 2026-12-05: Actual eth2030 target consolidation

Published ec53e276a to jiayaoqijia/lighthouse:eth2030 with every merged transport
ancestor retained. All three profiles are selectable on BN/VC. Clean release,
local optimized admission/node checks and both PROOF wire revisions are verified;
image/network acceptance and upstream leaf/history qualification remain tracked
in docs/reviews/pq-consolidation/STATUS.md.

Actual process acceptance found a pre-genesis payload-attestation wait that
returned without sleeping, spinning the VC producer loop. Add a paused-clock
regression and wait until the next clock boundary without signing before genesis.
The original ec53 image run remains separately identified; new runtime artifacts
must be rebuilt before a post-fix network pass is recorded.

## 2026-12-05: Fixed-source PQ network acceptance

- [x] Retain all 38 observed fork branch heads in eth2030 ancestry, with obsolete AA formats explicitly archived.
- [x] Execute all three fixed-source SDK transport profiles to common nonoptimistic finalized epoch 2.
- [x] Qualify the post-fix scheduler with zero pre-genesis clock errors in all three controls.
- [x] Pair the same CL runtime with two native ETH2030 ELs to common finalized epoch 2.
- [x] Record exact-source release/image and successful hosted component checks.
- [ ] Close upstream scheduled-leaf binding, interoperable restored-key handover and full legacy state/fork compatibility before public qualification; portable linking and analyzer gates are qualified in the follow-up.

See docs/reviews/pq-consolidation/STATUS.md and process-acceptance/ for scope
and source identities. Network passes do not waive the remaining gates.

## 2026-12-05: CL compatibility and signer follow-up

Work is tracked in docs/reviews/pq-consolidation/FOLLOW-UP-PLAN.md. The selected
SDK aggregate contract now requires an explicit experimental exception; PQ
keystore signing requires network-bound durable XMSS history readiness. These
local controls do not replace the upstream circuit/spec decision or a complete
legacy fork/database migration. Current-head test/build/hosted outcomes remain
separately source-scoped.

## 2026-12-05: Legacy compatibility merged; native predecessor qualification

PR #28 is merged into eth2030 as 6a34b76598dc08cd497ff668bd9bedf684a1fe73,
with the exact qualified 35903562d tree: all 39 applicable hosted checks pass,
including all 518 HTTP and 12,195 independent reference cases. The former 13
legacy failures are resolved without changing frozen roots or adding exclusions.
All 38 recorded branch heads remain ancestors.

PR #29 retains the native EIP-8483 predecessor and separate current-profile
adapters. Its new complete source-pinned real-BLS corpus passes all 88 cases
and 174 independent state-root commitments, exposing and fixing cold-state
parent-request lookup. Selected/current builder caps remain distinct (16/1,024),
with independent boundary and existing migration controls passing. Complete EF,
current-head builds/lints and hosted acceptance remain pending before merge.
Current Heze-based full-node activation and the SDK/history upstream contracts
remain explicitly gated in docs/reviews/pq-consolidation/FOLLOW-UP-PLAN.md.

## 2026-12-05: Current Heze node and registration producer integration

PR #29 merged into eth2030 as 0d7d77817 with the exact qualified tree:
39 applicable hosted checks, 1,516 Linux Debug, 2,076 release, 2,526 chain
and all 520 HTTP cases pass. The one inactive conditional job and existing
ignored cases remain inherited. All 40 current remote branch heads are retained.

The next implementation starts from that merged source. Current consensus
2f2bf7128c requires a separate runtime profile: Gloas -> Heze -> EIP-8483 -> PQ,
Eth1-free progressive layouts, current registration/queue semantics and explicit
canonical wire-name/configuration/storage binding. Preserve selected 66f143ec,
historical FOCIL Heze, all frozen oracles and SDK/history guards. Pair it with
actual EIP-8483 edba685d bytecode and leaf-0 PoP through the native EL. Addresses
remain explicit devnet parameters because the draft has not assigned them.
No current-profile activation or producer acceptance is claimed yet.


### 2026-12-05: Real registration PoP and permanent leaf-zero protection

The `xmss` library now computes the exact EIP-8483 edba685d7f Keccak registration
binding and verifies only leaf zero. A new frozen real-SDK capture is shared
byte-for-byte with the EL tests, where the unmodified official contracts and
an independent geth EVM agree on admission, dequeue and complete state roots.
The message binds uint256 chain ID, legacy BLS key and XMSS key; it intentionally
does not bind role or the validator VRF root. Existing scheduled-duty guards
and all prior roots/fixtures remain unchanged.

The authenticated POST
`/lighthouse/validators/{local_pq_pubkey}/registration_pop` and typed HTTP client
sign using a checked local ERC-8519 validator identity. The legacy BLS target is
separate from that local XMSS identity. Full per-key/genesis history is required;
leaf zero is atomically reserved in the same permanent database as duty signing
and committed before the SDK signs. Cross-BLS rebinding, conflicting duty use,
keystore-only readiness and wrong-genesis recovery fail closed. Identical retries
and a complete offline database restore retain the original proof/reservation.
Real store/restart/recovery tests, all 12 XMSS tests, authenticated endpoint
controls and affected cargo checks pass. Current-Heze node activation, builder
signer integration, paired-client qualification and full CI remain unfinished.


### 2026-12-05: Typed current-profile runtime checkpoint

Current Heze, EIP-8483 and PQ now have separate native state/block/body/request/
envelope variants and explicit `CONSENSUS_PROFILE: heze-2f2bf7128c` selection.
Historical selectors 8/9/10, profiles, SSZ captures and expected roots remain
unchanged. Current state caches use the normative Eth1 gaps; current indexed
PQ attestations retain the removed-signature position. Current PQ requests keep
all ten lists, including legacy registrations 5/6. Current Engine response types
retain the complete lists through normalization instead of narrowing to Gloas.

The new `current_profile` acceptance crate passes five tests, zero ignores:
eight full native-state SSZ/direct/cached-root controls; current sparse body/
indexed/request vectors; 16/17/1,024 admission and 1,025 rejection captures;
profile/old-selector isolation; and native Gloas -> Heze -> EIP-8483 -> PQ
migration, including actual owner-authorized registrations matching the frozen
registered predecessor. All expected bytes/roots come from the existing official
2f2bf7128c captures. The affected types/state-processing/profile cargo check passes.

This is a runtime/schema checkpoint, not full-node qualification. Whole-node
production/envelope dispatch and Eth1 caller compatibility still have compilation
gaps; canonical API names, persistence fencing, current signature/SDK semantics,
complete slot/epoch controls, native paired clients and full CI remain required.
The Heze epoch implementation now preserves existing-key topups and removes new
0x00 creation, while current PQ consumes legacy-deposit churn separately from
the historical exemption. Independent epoch/block controls are still pending.

### Current native envelope and SDK integration checkpoint

The complete workspace and every target pass cargo check. Native current
requests now survive typed Engine responses, BLS block production, pending
envelope caching, gossip/RPC/range-sync verification, data availability, atomic
storage and payload-body pruning/reconstruction. A separate current-profile
authentication sidecar retains all ten PQ lists and the original signature.
Schema 35 rejects downgrade once incompatible native history exists; an immutable
profile identity prevents reopening current data under the historical lineage.
Old BLS registry bytes and schema 32/33/34 controls remain intact. The new cpa
column is added to the stability inventory; no expected root is changed.

Ten independent native controls pass, including all nine frozen parent-bid cases
through the actual runtime checker. All thirteen real prover tests and all
twenty-nine store tests pass with zero ignores. A real leanVM proof accepts a
valid carried leaf under the explicit current profile, rejects changed messages,
and leaves historical signing admission strict. PoP still requires leaf zero;
permanent signing/recovery history is unchanged. Current-profile genesis and
parent effects use native variants, and legacy deposits keep distinct current
churn accounting. Whole chain regressions are running.

This checkpoint does not qualify full activation. Current PQ producer/VC paths,
canonical external API contexts, independent epoch/deposit controls, protected
builder signing, paired current CL/EL nodes and final CI remain open. EL PR186
has nine successful pre-PR CI jobs and successful upstream main/race/EF/PQ jobs;
the real-PROOF executor/STF families are still executing, and repository review
is required. Historical proof/network receipts keep their original identities.

### Current authorization cleanup and genesis controls

The native acceptance crate now passes thirteen tests, zero ignores. Actual
validator exit removes current predecessor authorization before PQ migration.
An owner-authorized builder exit retains its registration while payment is
pending; real settlement, deferred parent effects and withdrawals clear the
obligation before exit removes the registration. A fresh current PQ genesis with
the preset's minimum active set advances two complete epochs, retains no removed
Eth1/BLS fields, and agrees between direct and cached state roots. Shared bid
containers now recognize their explicit current-profile contexts.

The original chain library passes 424 tests with its two inherited ignores; no
new ignore or expected-root change was introduced. Current scoped all-target
checks and the two complete-request Engine normalization controls pass. These
checks retain their bounded component scope; complete current-node activation
and the final full CI campaign remain open.

### Current producer, client and queue follow-up

The native current PQ producer now retains all ten request lists and publishes
its own block/envelope types. The VC signs the complete native envelope root;
current BLS modular production also retains Heze/EIP-8483 request schemas.
Canonical API fork names are resolved using the explicitly configured profile,
including JSON metadata, SSZ headers and event context. Application data is not
rewritten. Current PQ networking/duties/subnets/lookup repair now use PQ
capabilities rather than testing the historical fork selector only.

Sixteen independent runtime tests pass, including seven NEW complete official
Heze/PQ epoch captures (full bytes and roots), fresh PQ genesis through two epochs,
carried-leaf signatures, strict historical/PoP controls, and actual leanVM indexed
slashing proofs with wrong-key/message/proof rejection. No earlier capture or
expected root was modified. Node admission verifies current indexed proofs with
its selected backend before using the existing NoVerification transition/replay
contract. Historical reference proof behavior remains intact.

The offline builder PoP command is implemented with checked ERC-8519 role/network
and derived-public-key checks, the VC's keystore lock, complete genesis-bound
signing history and committed permanent leaf-zero reservation. Its recovery/CLI
acceptance and the full workspace campaigns are still being run. Current paired
CL/EL activation, reorg/restart, exact-head hosted CI and normal merge remain open.
EL PR186 now has all 17 checks green at b4c6806913440f7b13a2dc771052513815e3c556;
normal merge is blocked by the upstream required-review policy, and auto-merge
is disabled. No administrative override was used.

### Regression repair and native HTTP checkpoint

The first unchanged full Debug campaign ran 1,559 cases: 1,533 passed and 26
failed, with 9 inherited ignores. Twenty-three failures exposed single-lineage
fixture inventories; three exposed oversized VC async frames. The inventories
now cover both explicit lineages and preserve all original cases. Production VC
composition moves its large inner future to the heap without increasing stack
limits. All 182 targeted repair/network/state-diff cases pass on the default
Debug stack; the next complete campaign remains required. The 573 cases outside
that focused filter were not counted as verified by the targeted run.

The builder CLI/recovery control passes with real leanXMSS. Current EIP-8483
HTTP production, JSON/SSZ publication, full request-root commitments and native
historical reads pass through actual node handlers. The current PQ lifecycle
control found a missing unsigned-envelope cache entry; production now retains
its native ten-list requests there, and that control is being rerun. The mock's
historical FOCIL Engine API activation is gated by the actual historical profile;
current Heze inherits the Gloas API family. Complete API, activation and CI
qualification are not yet claimed.

A fresh ancestry audit retains all 40 remote CL branch heads. No pre-existing
fixture bytes, expected roots or test functions are removed or replaced.

### Complete Debug and cross-fork native SDK acceptance

The second unchanged complete Debug campaign passes all 1,562 cases, with only
the 9 inherited ignores. The two current HTTP lifecycle cases also pass with
zero ignores: native EIP-8483 and PQ production, signed JSON/SSZ publication,
complete requests, parent effects and historical reads.

A new native CL campaign crosses Gloas -> current Heze -> current EIP-8483 ->
current PQ over 80 actual blocks. Eight registrations migrate the BLS registry;
real leanVM gossip aggregates enter the pool and block production without the
historical unbound-leaf exception. Quorum finality advances past epoch 6. The
node closes its LevelDB databases, reopens them and restores the exact head,
state and native envelope history. The full test passes in 67.93 seconds. The
restart fixture retains its testing clock, as an actual restarted node would.
This campaign deliberately uses a mock EL and does not qualify native CL/EL
pairing. WOOF CI now runs it explicitly and retains source-labelled captures.

Full release/chain/HTTP/EF/lint campaigns, actual native EL composition,
reorg acceptance and exact-head hosted CI remain open before publishing/merging
the CL PR. Existing fixture roots and all 40 remote branch ancestries are retained.

The unchanged release campaign exposed eight test compilation errors behind its release-only cfg. Legacy Electra deposit controls now unwrap their existing Eth1 fields explicitly; slashing mutation helpers handle the appended current variant. All assertions and fixture roots remain unchanged. A complete rerun is required.

### Actual native CL/EL composition

The first actual pairing campaign passes (115.70 seconds, one test, zero ignores).
Eight real SDK validator PoPs are signed at leaf zero and submitted as ordinary
fee-paying EIP-1559 transactions to the native ETH2030 predeploy. The unchanged
native contract verifies them; exact anonymous registration records and the
Amsterdam EIP-7708 transfer records are checked. Engine API transports the
requests at EIP-8483 activation, the CL applies their native parent effects,
and all eight keys migrate at PQ activation. Eighty actual blocks include real
SDK aggregates and reach quorum finality. Both clients close/reopen their disk
databases and retain the expected CL head/state/envelope history and EL hash.
CL-side payload hash recomputation remains enabled for this actual EL mode.

The test supports independently labelled mock and native modes. WOOF retains
both and builds the native EL from the exact green PR186 source
b4c6806913440f7b13a2dc771052513815e3c556. Captures include native genesis, EL logs,
binary SHA-256, all CL blocks/post-states and source-labelled manifests. The
native fixture uses only disposable test keys and isolated temporary datadirs.

Owned-builder composition, whole-pair canonical reorg, final full regressions,
source-bound hosted CI and normal merge remain open. A newly found current
profile bid head-reorg gate is being repaired against current Gloas p2p rules;
legacy test-only fallible Eth1 reads retain their original assertions.

The owned-builder native campaign now also passes (111.84 seconds, zero ignores):
one builder uses its actual execution owner, real 2484-byte PoP calldata and a
separate XMSS key. Both request families are checked at EIP-8483 and both native
registries migrate at PQ. No expected root or fixture was modified.

The first complete Release run finishes with 2,075 passing and 48 failing cases
(6 inherited skips). Its root cause is an unconditional `types/spec-minimal`
dependency in the new current-profile oracle crate, which unintentionally changes
the shared workspace Spec alias. Those oracles already explicitly select
MinimalEthSpec; removing the unnecessary feature restores mainnet assumptions
without changing assertions, expected roots, or excluding tests. Original failed
families and all current oracles are being rerun before a full repeat.

### Native canonical reorg and PTC qualification

The expanded actual pair passes in 86.94 seconds with zero ignores. Eight
validator registrations and one owned-builder registration enter the actual EL
contracts as real leaf-zero PoP transactions. A disposable BLS proposer produces
two slot-15 Heze siblings; the honest next proposer uses the specified
weak-head/equivocation reorg into EIP-8483, including the correct full slot-14
parent and request schema. A separately re-signed registration-root mutation is
rejected with the specific consensus root-mismatch error. Native PTC messages,
BLS beacon votes and later XMSS/SDK aggregates drive fork choice and epoch-8
finality. Both databases reopen to the exact head/state and EL canonical hash.
Canonical envelope authentication survives, while both finalized orphan
sidecars are atomically pruned as required by normal block pruning.

This campaign exposed two current-profile production gaps. Proposer equivocation
now uses the current Gloas alternate reorg branch (next slot and weak head,
without importing the late-head branch's extra predicates). Valid current RPC
envelopes now record their first arrival for PTC timeliness, independently of
gossip deduplication and gossip-only observation/event maps. The historical
profile and SDK leaf guard remain intact. Native captures retain both main and
sibling block/envelope bytes. The final source-bound rerun remains required;
intermediate captures explicitly mark a dirty tracked source when applicable.

All 114 cases in the original failed release families plus independent current
oracles now pass with zero skips. The local missing Java runtime was supplied
using the same major version 25 as CI. The full original campaigns and strict
all-target Clippy continue. Heap allocation of the large current PQ auth payload
retains its original union selectors and SSZ payload format; new exact wire and
malformed-input controls accompany it, without changing any frozen root.

### Both-preset strict release lint checkpoint

Release all-target Clippy passes with `-D warnings` for both mainnet (121) and
minimal (123). The remaining legacy release-only fixtures now explicitly handle
all appended current variants and fallible Eth1 reads. Current Heze/EIP-8483
light-client fixtures use their inherited Gloas representation; current PQ has
no light-client update container. No assertion or expected root was changed.
Internal enum names and small helper expressions were made lint-clean without
adding suppression attributes. The complete unchanged release/debug campaigns
and final clean-source native captures remain in progress.

### 2026-12-06: Full release and compile verification

The unchanged full Release suite passes 2,111 cases with zero failures and six
inherited skips. Both presets pass actual workspace all-target release cargo
check and strict Clippy. Workspace dependency sorting and CLI help generation
also pass; help output is unchanged and the CLI installation used an isolated
temporary root. Debug, chain and the remaining original matrices are in progress.

The final native-pair repeat completed its 80 blocks, real registrations,
canonical reorg and CL restart, then hit the EL cold replay readiness deadline
under concurrent compilation. Readiness now has an explicit 120-second wall
bound, covering persisted replay; consensus/root/signature assertions are
unchanged. Go fixture generation and real SDK proving run on blocking workers.
A new clean-source native capture is required before publication. EL PR186
remains green on all 17 checks and awaits its required upstream review; the user
will notify when that review is complete.

### Latest-fork state pruning fixtures

All nine original network groups pass: 726 executed cases across phase0, Fulu
and Gloas, including their unchanged real-crypto groups. The EF mainnet real
and synthetic-signature lanes pass 88 and 147 groups respectively, followed by
the unchanged file-access coverage check; minimal lanes remain in progress.

The complete HTTP campaign found a latest-fork fixture mismatch after 222
mainnet passes: `ForkName::latest()` now selects native PqCurrent, while the
generic harness only dispatched historical Pq and the test's explicit config
had no PQ prover. The harness now builds the correct sparse current PQ body
and ten-list request commitment, retains the historical construction and uses
the profile-specific reference proof. Test HTTP clients select their actual
network profile. The original latest-fork pruning test remains; three added
controls retain historical Heze and cover native current Heze/EIP-8483. All
four pass with unchanged finality and state-root assertions (82.561 seconds).
The repaired minimal targets pass cargo check and strict full all-target Clippy.
Complete HTTP repetition, remaining EF/lint, final clean-source receipts and
hosted checks are still required before normal merge.

### Upstream pq advanced during qualification

The official pq branch now points to fe2a31bd5314a673b4fcb21ae8b6a353ca824f35,
a merge of master published at 2026-12-05 16:50 UTC. It integrates EIP-8483
registration into Heze and removes the separate predecessor fork. Existing
2f2bf712 qualification remains preserved and valid for that selected profile;
it is not claimed as acceptance of this newly published lineage. The new
normative diff, schema/fork migration and full-node activation path are being
audited before extending the implementation. EIP-8483's own latest contract
revision and ERC-8517/8519 file revisions are unchanged.

### Integrated-Heze core matches independent reference

The explicit `heze-fe2a31bd53` profile selects Gloas -> registered Heze -> PQ,
rejects an independently scheduled EIP-8483 fork and preserves historical and
2f2bf712 behavior. Registered Heze uses the existing exact width-48 native
registered-BLS component; profile identity remains distinct in configuration
and storage. Its public name must be Heze, not the component's internal name.
Public API/SSE wiring and latest full-node acceptance are still being completed.

The direct Gloas upgrade initializes both registration lists while preserving
the original Gloas previous version and bid commitment. PQ uses Heze as its
previous version. Parent request verification uses the effective registration
epoch (Heze for this profile), and retains the actual bid-slot schema rule.

Unmodified official fe2a31bd executable specs generated 20 complete states and
eight wire vectors across mainnet/minimal, plus 16 independent first-FULL-parent
decisions. Nine normative Git blob hashes and executable-module origins are
checked. All native bytes, derived roots and cached roots match. No pre-existing
fixture or root changed. All 471 current-profile/types cases pass with zero
ignores; actual cargo check passes. These records do not claim completion of
latest metadata transport, paired activation or exact-head hosted CI.

The repaired previous-profile HTTP matrix passes all 530 cases with no skips,
and both fork-choice groups pass all 80 cases. The standalone WOOF and complete
12,195-case reference jobs at 35d7d464 are green and preserved as historical
qualification. Remaining original EF minimal synthetic-signature cases continue
under their unchanged recipe. EL PR186 is unchanged and awaits required review.

## 2026-12-06: Genesis-first PQ/8288 acceptance priority

The user clarified that a fresh genesis on the latest protocol is sufficient.
Legacy startup and fork migration no longer block this devnet milestone.
Existing implementations and regressions remain preserved. The required result
is a native composed 8288/PQ network, including real transaction proofs; an
ordinary PQ control network or component-only aggregation does not qualify.

The latest official sources remain PQ fe2a31bd, PROOF 75fa26cc, 8288 rewrite
87000095 and Engine d2a7534c. PROOF PR12714 is now merged. The existing 8288
implementation remains an isolated experimental module, and the native ordinary
PQ control explicitly disables 8288. The new checklist prioritizes integrating
that concrete gap at genesis, including CL proof carriage and native execution.

Integrated-Heze metadata unit tests pass (2/2), both initial all-target release
checks pass, and independent official regeneration matches all 122 new oracle
files. Expanded HTTP/network tests and both activation controls are being run;
none of these partial results establishes the composed genesis devnet.

Fresh latest-PQ genesis tooling now accepts public XMSS keys, VRF roots,
credentials, balances and the actual EL genesis header, without requiring BLS
migration. It rejects duplicate/zero material, detached EL identity, invalid
rotation/active-set setup and overwriting an existing genesis. Actual lcli
all-target cargo check and all three new tests pass. The predecessor fork field
retains Heze as required by the official fe2a31bd genesis helper; no old root or
fixture was changed. Full paired process acceptance is still pending.

The user has explicitly selected the private 8288 fresh-genesis rule: complete
and stripped transactions share the canonical signature hash as RPC/receipt ID.
It will be separately bound to configuration and storage, while merged PROOF's
witness-bound identity remains available unchanged in the older profiles.

Latest PQ-from-genesis HTTP production/publication/history now passes alongside
all retained registration and PQ controls: five lifecycle tests, zero failures
or ignores. The fresh-genesis lcli binary and the real Lighthouse CLI-help build
also pass; generated help is unchanged. WOOF now explicitly checks the three
new public-material genesis controls. These passes do not yet include the
private 8288 dependency-proof payload extension, which is still being wired.

## 2026-12-06: Explicit private 8288/PQ genesis composition checkpoint

The private `pq8288-87000095-sighash-v1` profile keeps integrated Heze/PQ schemas
and requires direct PQ genesis with a distinct private PQ version 0x82880001.
A private payload appends ByteList[1048576] dependency_proof as progressive field
19. Absent proof preserves the exact original 19-field SSZ and root; available
empty proof has the new schema. The native PQ authentication sidecar retains
proof bytes separately from the prunable shared body, with a new local storage
union selector; all old selectors and summary/body encodings remain unchanged.

The CL derives exact stripped dependencies from canonical included mode-3 frame
bytes, resolves zero messages through the canonical signature hash, sorts and
deduplicates message/key pairs and appends the two EL RLP commitments. Invalid
stripped conditions fail before block-hash comparison. This does not substitute
for the EL's cryptographic aggregate verification. Explicit profile guards reject
missing private proof data and proof presence on older consensus profiles.

The production execution client selects provisional newPayloadV7 (four params),
getPayloadV8 and body-ByHashV3 only for this profile, requires its method pair,
keeps forkchoice V4 even when the EL also advertises V5, and preserves all older
method selection. The lcli public-material genesis builder accepts the private
profile and retains the real EL genesis in latest_block_hash and the empty bid's
parent, as the official fe2a31bd genesis helper requires.

Independent Python generation matches all 19 new immutable private SSZ/root,
RLP and Keccak vector files, and a source-pinned CI step reproduces their full
inventory without replacing fixtures. Full types/current-profile tests pass
(441 unit, 11 integration, 23 current-profile cases), all 59 execution-layer unit
tests pass, the four genesis CLI tests pass and all-target cargo checks and strict
workspace Clippy pass for mainnet and minimal. No historical expected root or
fixture was changed, and no new skip/ignore/lint allowance was added.

Actual CL/EL/VC process finality, rotation/transports, restart and sync remain
mandatory. The latest PQ request families 0x07/0x08/0x09 already exist in CL but
still need native EL preregistration/exit admission and dequeue support; retain
this as an explicit release gap rather than equating an empty genesis network
with complete PQ support. The standalone SDK/node tests are not relabeled as
composed-network acceptance.


## 2026-12-06: Actual private 8288/PQ finality across all transports

CL source 0395116e runs two independent current CL/EL/VC pairs with 128 fresh
ERC-8517/8519 protected XMSS validators, strict current-profile verification and
complete durable signing histories. The approved private profile uses direct
latest-PQ genesis. Actual SPHINCS transaction
`0x54b5fcc75f8eb09edc23291cc057d11c2cf7a74de690a1cd0ac7bf5f922eb7bc`
is stripped, genuinely aggregated, executed and finalized on both native ELs.
Both CLs apply the exact validator/builder preregistration records. The exit
submission names an unknown key and is correctly ignored; this is not a live
eligible-validator exit claim.

Independent Python RLP/Keccak reconstruction matches the transaction identity,
exact dependencies and 25-field execution header. Both real Engine endpoints
retain the identical 149,816-byte nonempty proof; the actual pinned native SDK
verifies exact transaction-derived claims and rejects corrupted-proof/changed-
claim controls. All six processes cleanly restart with their original directories
and latest signing histories into waggle, then announce-pull, producing fresh
common nonoptimistic finalized epochs 64/70/74 across the three phases. No
`--allow-unbound-pq-devnet-leaf-indices` or history reinitialization is used.
Finalized slots 96/160/224 demonstrate 2/1/4 committees with matching roots.

EL fixes found by this campaign and public source/build/genesis/checkpoint,
header/receipt/request observations are in
[EL PR188](https://github.com/alt-research/eth2030/pull/188), including its
`docs/reviews/pq-genesis-8288/PROCESS-ACCEPTANCE.json` and reproducible procedure.
Upstream EL PR186 is now merged and included. All seven current EL SDK packages
pass 207 race cases without skips; its full module passes 24,916 named tests.
A third fresh durable EL downloads/executes the actual aggregate over encrypted
RLPx in the separate native integration campaign; no additional live CL process
is claimed by that result.

The fresh preservation audit covers all 41 current fork branch heads (all are
ancestors of 0395116e), no changed existing vector files or removed 32-byte root
literal lines, no new ignores and no removed existing test functions among 1,167
in changed Rust files. Historical qualifications retain their original source
identities. The current-source broad ordinary matrix and exact PR-head hosted CI
remain required before normal merge to eth2030.


PR30's first integrated-reference attempt exposed a setup-only dependency
conflict: its new fe2a31bd generator reused d2021d27's eth-ssz-specs 0.1.0 lock,
while the pinned official fe2a31bd pyproject requires 0.2.0 and py-lean-pq 0.19.0.
A separate fe2a31bd constraint file now freezes those exact official requirements;
the predecessor lock is unchanged. A fresh Python 3.12 environment installs the
complete test extras and regenerates the official modules. All 122 integrated
and 19 private oracle files match byte for byte. No fixture/root or inventory
check is changed. Hosted current-head verification remains required.


## 2026-12-06: Preserve Debug stream progress and publication completion

PR30 e375bb7c's full hosted Debug run retains all 1,578 cases: 1,576 pass,
two fail, and nine original cases remain ignored. The maximum column-stream
case closes after 1,770 of its original 4,096 chunks under concurrent Debug load.
Its test responder uses an always-ready application branch; after Tokio's
cooperative budget is exhausted this can monopolize the producer instead of
letting the swarm/socket/reader advance. It now explicitly yields after each
queued response. The full request size, exact chunk/body/end assertions and
original production ten-second per-chunk timeouts are unchanged.

The timer/head deduplication test sees a repeated slot-1 HTTP submission while
expecting the next slot. The service's slot latch is serial, but the test advances
paused time after the mock records a request body, before the publisher's HTTP
acknowledgment necessarily completes. This can time out/retry the earlier request.
A per-service test-only TaskTracker now follows actual publisher lifetime; the
harness waits for its completion before advancing time again. All thirteen
sync-committee Debug controls pass with unchanged slot/root/post-count assertions.
No production scheduling, consensus encoding/root, test ignore or retry policy
is changed. Required all-target local cargo check passes.

Local network Debug linking temporarily exhausts disk after downloaded signer
packages and test objects accumulate. Only this task's exact temporary public
signer downloads, failed link output, completed generator venv and superseded
debug EL binaries are cleaned. Large task test logs are losslessly compressed
and checksum-verified; chain data, encrypted keys, histories and shared caches
are retained. Verification continues with CI's `-D warnings -C debuginfo=0`
settings. Full current-head hosted Debug/network/ordinary gates remain required.

## 2026-12-06: Require the complete latest-genesis CI inventory

At f0c7bc1f, hosted Debug passes all 1,578 executed cases (nine inherited
skips), and hosted Release passes all 2,139 executed cases (six inherited
skips). WOOF's actual four genesis tests also all pass, but its stale three-pass
log guard fails the step and prevents the remaining native activation checks.
The workflow now requires each of the four existing test names, including the
private PQ/8288 genesis binding, and the exact four-pass/zero-failure/zero-ignore
summary. The original cargo selection, consensus code, fixtures and root
assertions are unchanged. Complete current-head hosted qualification remains
required; the previous head's successful suites are retained as historical runs.

The exact new guard admits the actual hosted four-case log and rejects all
eleven missing-case, replacement, failed, ignored and stale-count controls.
All four original tests pass again from the retained unchanged release lcli
binary, and that log passes the exact workflow guard. Required all-target
`cargo check -p lcli` passes. No Rust source or fixture is changed by this fix.
2026-12-08: Started the independent EIP8288 mode5 profile from maintained
eth2030 tip8b0baeb29 in a separate worktree. Existing private SDK protocol1,
six-field/stripped identity, PQ schemas, signer histories and all expected roots
remain preserved. Review found that execution_layer::pq8288 still derives only
the old message/key digest and six-field PROOF dependency view, so it cannot
hash the new keyed mode5 payloads. Profile-selected commitment derivation,
transport, PQ IL/builder and full paired qualification are pending. No complete
new-profile support is claimed.

2026-12-08 mode5 compatibility checkpoint: the separately named genesis
profile selects keyed/latest-PROOF mode5 dependency parsing, native SDK-order
header commitments and proof-carrying Engine/history transport. Existing
private profile parsing and BLS/PQ containers retain their original behavior.
Eight independently generated Python vectors cover zero-message resolution,
keyed PROOF/ASSERT composition, duplicate declarations and differing EIP/SDK
sort orders. Cargo check of execution_layer, beacon_chain and lcli passes;
the complete types/execution_layer/lcli test selection passes without ignored
tests. A new genesis control binds fork version82880002 and rejects the private
82880001 version. Full beacon-chain/paired-node, PQ IL and final hosted CI
qualification remain pending. No existing expected root was changed.

2026-12-08 latest PQ counter foundation: added independent SDK0.22 history
tables and process-local readiness, without converting historical fixed-leaf
keys or changing consensus containers. Reservations and caller duty/slashability
checks commit atomically before the leaf is returned. All duties share one
per-key stream; retries bind purpose/object/root and conflicting requests fail.
Concurrent callers, native-failure reservation retention, uint32 exhaustion,
partial/complete rollback, range/network mismatches and complete disk recovery
are tested. Recovery requires an externally retained high-water fence; a fully
rolled-back DB alone cannot prove that no later signature existed. BLS
interchange cannot transfer readiness and existing used-leaf export refusals
remain intact. All53 library plus2 integration tests pass with zero ignored;
execution_layer/beacon_chain/lcli/validator_client/slashing_protection cargo
check passes. New counters are not yet connected to a1556-byte new consensus
schema/producer or PQ IL: those and full paired devnet/CI remain required.


2026-12-08 SDK0.22 native schema/PTC checkpoint: pinned current PQ780d3d1f,
EIP8288/7188434f and SDK9d84a9bf. Added an independent Pq022 lineage at fresh
genesis version82880003; existing BLS/PQ2404 profiles, private aggregation,
persisted selectors and all old expected roots remain intact. Native1556-byte
containers and PTC32/8 windows match52 frozen full container/state/block vectors
from the unmodified generated reference and independent stdlib fixed-container
roots. Full-state direct/cached roots, explicit fork decoding, append-only
storage tags and proof/signature retention after body pruning are covered.
Fork choice selects the block's actual committee threshold and keeps the
local-availability gate. New empty-block proof and cheap slashing gates fail
before cryptographic work; SDK0.22 uses protocol5 and refuses old witnesses,
reference proofs and real historical SDK proofs. The old backend remains pinned.

Release cargo check passes for execution_layer, beacon_chain, lcli,
validator_client and slashing_protection. Types442 library+21 integration,
proto_array43 and prover15 tests pass unfiltered, plus focused genesis6 and
transition-guard3 tests; all have zero ignored. Both independent oracle checks
pass. These are component qualifications, not full node/devnet acceptance.
Producer/cache/fence integration, latest gossip and proof transports, PQ IL and
builder/EL registration, complete transition regression and performance remain
open. No new persistent devnet or review-ready PR has been started. See
SDK022-SCHEMA-PTC-20261208.json and the current CHECK.md gates.

The new production profile now refuses reference-proof encoding and configures
its requested SDK pool before cold replay; both focused backend-policy controls
pass. The full Lighthouse shipping check was also executed and found seven
remaining HTTP integration type errors (produce_block, beacon/pool and
validator/mod). They are retained in the evidence and are the next build gate;
the five-package check is not presented as a successful shipping binary build.


## 2026-12-08: SDK0.22 wire and proof-backed block construction

The complete Lighthouse executable now passes locked release cargo check. Native
block/envelope responses and1556-byte proposer slashings, PTC messages and
preferences have independent typed ingress/egress paths. Latest batch gossip
uses the real SDK0.22 verifier and protocol5 witness pool. A fresh native
component test follows verified single attestations through a real aggregate,
packing, nonempty proof-backed block construction and full-signature state
reprocessing; the resulting state root matches, and corrupted proof rejects.
The latest profile signs the full AggregateAndProof over gossipsub as specified
by PQ780d3d1f. Historical header-signing Waggle/announce-pull remains intact and
is refused for this new profile.

This uncovered and repaired a native transition bug: block processing demanded
a second per-index proof even though the block carries its collective proof.
Native indexed bounds/nonempty/sorted checks remain enforced, followed by the
block STARK check. The2-slot inclusion delay and16-attestation runtime limit
are now applied to the native lineage. The13 codec failures are fixed by adding
a separate latest-profile test schedule, preserving every old-fork assertion.

Current component results: beacon-chain450 ordinary tests plus both separately
executed original isolated tests, network151, state-processing101 and
slashing-protection62+2 pass. The independently retained file fence is monotone,
key/genesis/range bound, exclusively locked across signing sessions and fsynced
after SQL reservation but before SDK signing. Failure prevents native signing
and does not reclaim the reservation. The complete CI-preset operation-pool44 suite and release binary link/startup
checks also pass. The build base retains a historical Git version stamp, so
this component artifact is not accepted for live-network deployment; a clean
provenance build is required. Existing52 pinned native vectors remain
unchanged. No pre-existing root, expected fixture or test exclusion was changed.

Shipping VC key/cache/fence startup and all typed duties, authenticated PQ IL,
external builders and SDK0.22 EL registration/PoP remain open. No full fresh
private devnet, hosted-CI acceptance or review-ready PR is claimed by these
component results.

See SDK022-WIRE-PRODUCER-20261208.json for the owned source hashes, retained
failed attempts, final component logs and explicit remaining production gates.

2026-12-08 native IL Engine/producer checkpoint: native envelopes preserve
proof/all request lists while attaching the authenticated parent-branch IL
snapshot to private `engine_newPayloadPqIlV1`. Responses require a Boolean
exactly for VALID; FCU uses V5 and never falls back to legacy methods. Native
IL service/duty scheduling is independent of historical Heze schema selection;
failed native IL reads abort production. Native bids now apply the previous-slot
PTC deadline with inclusive-boundary tests. Source-bound locked shipping check,
638 executed component tests (including both existing isolated tests), unchanged
52 independent vectors and real release link/version/BN/VC help pass. No
expected root changed. Self-contained dependency IL material/cold retrieval,
private omission predicate, external builder, fenced request production, paired
genesis and complete private network/CI remain open. The common execution mock
is not native EL crypto acceptance. No persistent devnet or review-ready PR
started. Evidence: SDK022-NATIVE-ENGINE-IL-20261208.json.


## 2026-12-08: Native complete IL producer and live ingress

Profile4 now produces exact complete unsigned candidates against a stable canonical
head for next-slot execution. The VC validates scope/duty/deadlines before its
existing durable signing path, then broadcasts the full package. Private gossip,
HTTP JSON/SSZ and processor queues share bounded admission before expensive work;
arrival time is retained across asynchronous authentication. Only successful native
signature, committee/branch and EL verification can import, consume seen budget or
emit observations/SSE. Historical bare-native and BLS paths remain present.

Actual HTTP exposed early-rejection/backtracking bugs; they are fixed without
changing the original capacity-status assertion. Shipping locked release check,
1,308 unique component tests, both existing isolated tests explicitly, and both
unchanged independent oracle checks pass. The count includes the two isolated
cases, not the repeated focused gateway/VC/codec tests. See
SDK022-NATIVE-IL-NETWORK-20261208.json for exact source, all failures and scope.

This component uses genuine SDK signatures with controlled EL verdicts; genuine
EL material interoperability and encrypted peer delivery are not yet qualified.
Cold full-package retrieval, external builder coverage/selection/process, proof
deadline performance and exact release artifacts remain open before the full own
devnet. No fresh persistent network, hosted CI or PR is claimed.


## 2026-12-08: Complete native IL cold package recovery

A distinct private profile4 by-unsigned-root protocol now serves complete retained
packages and binds slot, dependent root, exact original scope and fork context.
Requests are bounded to16 unique nonzero roots and32 pending lifecycles, with
8-second monotonic expiry and shared16-packet pre-queue admission. Neither bad
chunks nor EOF consume missing-root authority. Completion waits for genuine
native signature/committee/branch plus EL verification, atomic import and a fresh
sealed-store read. Missing packages, incomplete EOF, local overload, cancellation,
timeout and outages cannot become an empty successful view.

Shipping/test-target checks, complete245 network tests in the existing fake-BLS
sync matrix,156 real-profile transport units,460 real beacon-chain tests, both
existing isolated cases explicitly, and real TCP/QUIC16 maximum package transport
pass:864 unique component cases, zero newly skipped. The cold authorization case
also passes separately with real crypto. Both independent oracle checks preserve
52 vectors. The original frozen random root and its original test source remain
unchanged; two subnet inputs now use the actual slot-within-epoch in either
preset and retain all assertions. See SDK022-NATIVE-IL-COLD-20261208.json for all
failed attempts, exact sources and test-profile rationale.

External builder coverage/selection/cold consumers and process, genuine paired EL
proof acceptance, native lifecycle and performance, exact release artifacts and
whole own-network/CI acceptance remain open. No persistent devnet or PR started.


## 2026-12-09: Durable native builder public-plan recovery

Native builder candidates and selected envelopes now have a bounded immutable
public-data journal. Fsynced bodies/manifests are checkpointed in the existing
complete signing DB before any associated signature; missing or corrupt restore
material refuses startup. All bid, coverage and envelope signatures use the
same genuine SDK022 key-global counter and independent recovery fence. Finalized
cache pruning never deletes signing history. This is a storage primitive; the
actual external builder process and typed plan authority remain open.

Shipping lighthouse/lcli check, all76 slashing library cases, unchanged old BLS
v0 migration and original official interchange integration pass:78 top-level
cases, zero failures or skips (38 interchange files run normal and minified).
No expected roots or old fixtures changed. See NATIVE-BUILDER-JOURNAL-STORE-20261209.json.
Parent execution gas recovery, builder activation/lifecycle, exact deployment
artifacts, remaining EL/Dora work and whole own-network/hosted CI gates remain.
No fresh devnet or review-ready PR is claimed.


## 2026-12-09: Known execution-parent gas and bounded retained recovery

Native builder inputs/selection now recover actual execution-parent gas from an
optional atomic summary index, including EMPTY branches. Every point hint is
checked against its retained summary; stale or malformed hints, zero hashes and
unexecuted bid gas cannot grant authority. Legacy recovery walks at most64 branch
headers. Native RPC-imported parents can validate bids without consuming a gossip
observation or bypassing builder activity, signature or gas-target checks. Builder
inputs also expose the registered builder coinbase separately from proposer fees.

Shipping/test-target checks and543 distinct executed cases pass, including both
original isolated cases, all four selected native HTTP gateways, and both old
SDK019 activation/restart cases. The existing production8-second deadlines and
all old assertions/root fixtures remain intact. All52 frozen vectors under both
independent oracles remain unchanged. See NATIVE-PARENT-EXECUTION-GAS-20261209.json.

The actual standalone builder process is still under qualification. Real native
registered/finalized activation, selected envelopes, retained EMPTY-head network
restart/performance, exact linked deployment artifacts, remaining EL/Dora work
and full independent-network/hosted-CI acceptance remain open. No persistent fresh
devnet or review-ready PR has started.

## Native builder deployment packaging (qualification in progress)

The shipping Dockerfile now installs both lighthouse and lcli, retains the
historical and SDK022 revision artifacts, and serializes the shared target cache.
Local Rust/Cargo inputs are refreshed inside that same locked build step so an
archived checkout cannot reuse a newer artifact from different source bytes.
Archived/worktree builds can supply a validated full SOURCE_REVISION; unrelated
host Git metadata is excluded. Three metadata unit controls, actual standalone
archive-version execution controls and Docker BuildKit's static check pass.
Full exact-committed-source release linking/startup remains required before any
of these artifacts can be deployed; no fresh own-network campaign has started.

## Native external builder process component qualification

The standalone lcli pq022-builder now uses actual local genesis, authenticated
builder material, complete signing history/fence and the durable public journal.
It retains one Engine payload ID across proof retries, requires exact native
VALID/hash/IL verdicts, verifies real KZG cells/proofs and publishes authenticated
coverage/bids only in the PTC/current-next-slot window. A selected canonical block
must contain the entire matching signed bid before a builder-owned envelope can
be signed. Fsynced candidate/selected plans and all duties retain one global leaf
counter; cancellation/reorg task identity and retained CPU permits are bounded.

1,380 distinct component cases pass, including full types/state/Engine libraries,
476 ordinary beacon-chain cases plus both original isolates actually executed,
120 validator-services cases, real native HTTP gateways and both original SDK019
activation/restart cases. Unchanged CI Clippy rules pass for nine affected crates;
workspace format and52 independent native vectors pass. Internal IL/witness boxes
resolve size lints without changing signature bytes, network schemas or roots.
See NATIVE-BUILDER-PROCESS-20261209.json and PQ-UPSTREAM-RECHECK-20261209.json.

Controlled TCP Engine/Beacon fixtures do not establish real paired EL crypto or
finalized native activation. Those lifecycle checks, exact linked deployment
artifacts, response/combined transport bounds, EL scheduling/performance, Dora,
our updated private launch path and full own-network/hosted CI remain required.
No fresh persistent devnet or review-ready PR has started.

## Native builder bounded Engine replies and archive identity controls

The explicit material profile now streams builder/IL replies within a64-MiB local
transport budget before JSON Value allocation, including unknown/chunked lengths.
Oversize, truncation and timeout remain unavailable transport, with no fabricated
execution/IL verdict. Old profiles and historical bulk-body/blob methods retain
their transports. Actual TCP boundary/negative cases, full Engine79, lcli24 and
source-version7+2 integrations pass:112 executed, zero ignored/failures. CI lint
rules and workspace format pass. The original worktree version probe now copies
its real helper module, preserving every Git-cache assertion; a new archive case
checks explicit metadata/cache invalidation. See NATIVE-BUILDER-RESPONSE-BOUNDS-20261209.json.
Exact release linking/startup and complete combined-request dimensions remain open.

## Exact-source native builder release artifact

Built the actual shipping Dockerfile from clean git archive03c95916ab45184c3669e07ba7fa0ed08841fe09.
Image eth2030cl:pq022-native-builder-03c95916ab45 contains newly linked lighthouse
and lcli, both SDK pins and the exact source-revision artifact. Both version
commands and the OCI label match that source; dynamic loading and all native
builder/keygen/init/VC help checks pass with networking disabled. Target-cache
freshness/locking and archived source identity are exercised by the real build.
See NATIVE-BUILDER-SHIPPING-20261209.json. This is an actual executable artifact,
not an inherited component binary. It still does not qualify real genesis/node
activation, selected native envelopes or the complete private network/hosted CI.

## 2026-12-09: Actual native genesis HTTP regression (validation pending)

The owned fresh-genesis network reached both native beacon nodes and 16 real
validators, but did not produce a block. IL duties incorrectly required the BLS
registry and v4 production failures were hidden by unrelated version-gated routes.
Resolve IL duty identities with the existing epoch-aware native API, encode native
keys as 32 bytes, and try v4 production before unrelated v1/v2 POST routes.
Add native current/next epoch, duplicate/unknown index, legacy key codec and real
VRF fresh-genesis production regressions. Compilation and runtime acceptance are
pending; no expected root, fixture, proof validation or prover policy is changed.
The network is stopped cleanly; all three signer DB quick_checks pass, and keys,
independent fences, genesis and the already-signed builder preregistration remain.

The same audit found the state PTC endpoint always constructed legacy PTC_SIZE
vectors even for a native PTC_SIZE_PQ state. Dispatch native responses through a
separate PtcDataPq022 fixed layout and explicit native client method. Existing
legacy types/JSON/SSZ remain unchanged. Added both-preset codec controls and real
native HTTP current/lookahead JSON/SSZ checks; validation remains pending.
The native header test now uses the SDK's1556-byte constant and canonical `pq`
wire name; no frozen root or fixture is changed.

Native HTTP qualification confirms current/next IL duties and native PTC JSON/SSZ
now pass through the real server. The real-VRF production regression reached the
Engine gate and correctly failed because its mock did not advertise the required
private native IL method. Keep that failure as an explicit negative check, then
advertise actual mock capabilities before the positive production path. Do not
weaken the production capability gate. The live network still requires a rebuilt
CL and runtime acceptance.

Full minimal HTTP regression runs42/44 successfully, including all four native
SDK cases. Remaining failures expose v2 aggregate publication and a generic
latest-fork state-query fixture still configured for the legacy reference prover.
Replace the temporary v4 route-order workaround with a distinct low-priority
unsupported-version rejection: actual endpoint body/query/header/production errors
must win independent of route order. Restore the original route order and keep
the original unsupported-only400 behavior. Add rejection priority regressions;
full validation and the native finalized-state fixture are still in progress.

Retain the latest-fork state-query workload at64 blocks/eight epochs and its
unchanged finalized epoch6/root checks. Its native fixture now creates disposable
SDK0.22 keys and VRF genesis, uses the production protocol5 prover, genuine
attestation proofs and carried counter leaves, and imports fully signed EMPTY
execution-branch blocks. All expensive fixture work runs on blocking workers.
No checkpoint injection, reference native proof, test ignore or root rewrite is
introduced; this fixture is under compilation/qualification.

The full45-case run accepts43 cases, including genuine native64-block/eight-epoch
finality and all original finalized-state root queries; the explicit legacy PQ
control also passes. Both remaining failures share the actual routing cause:
private native IL/coverage `.or_else` handlers converted version-prefix rejection
into a response before their path matched, intercepting v2 aggregate and v4 block
requests. Scope local error conversion strictly inside the fully matched private
route. Preserve native body/capacity/deadline/authentication behavior and all roots.
Remove temporary aggregate diagnostics; full regression/lint/shipping and the
owned network resume still require validation.

## 2026-12-09: Native HTTP, finalized history and complete compile qualification

Source34afe6020701719e38b464f0d23d54da0ec5c0f9 passes release cargo check
for Lighthouse, lcli, http_api, eth2 and warp_utils including tests. Strict all-test
Clippy for the three API crates passes. All29 client,5 Warp and45 full minimal HTTP
cases pass, with zero ignored tests. Focused v2 aggregate/v4 native production
rechecks also pass. Full verbose stdout exceeded BuildKit's2MiB cap; the successful
complete RUN and identical cached executable's45/zero-ignored inventory are retained.

The native history fixture genuinely imports64 SDK022-signed/proven EMPTY-branch
blocks over eight epochs, reaches unchanged expected finalized epoch6, and passes
all original pruned-fork-choice state-root queries. It never injects checkpoints
or accepts a reference native proof. An explicit legacy PQ control is retained.
No consensus/crypto/prover/revision/frozen native oracle file changed relative
to03c95916, and no expected root was edited. Evidence is in
`docs/reviews/native-http-20261209/component.json`. This is component qualification;
the actual source-bound shipping image, retained network resume and full native
EL/CL/builder/mandatory aggregator/Dora acceptance remain open.

## 2026-12-09: Real native gossip publication exposes another BLS lookup

The verified shipping34afe6020 image resumed the retained genesis. Both real ELs
advertise V8 and the complete private native IL methods; IL duties now work and
VCs genuinely produce/sign native blocks. Gossip publication still falls through
to the BLS registry because its dispatcher omitted Pq022, although range-sync
verification already supports it. The live network remains at genesis, not accepted.
Stop cleanly and preserve all newly consumed leaves/histories/fences. Add explicit
SDK022 gossip verification and extend the actual native HTTP producer test through
signed v2 publication, including corrupt-signature and unknown-proposer rejection.
Build/lint/tests, replacement shipping image and same-genesis resume are pending.

The actual shipping image `eth2030cl:native-http-34afe6020701` is built and
verified: image sha256:214fe2a6840301b9954e65596bc1f52c3d2cd2113be37ed7ce04d66b6946c04b,
Lighthouse/lcli actual version34afe60, source file full34afe6020, SDK pin9d84a9bf,
and all shared libraries present. `upgrade-cl` preserved the stopped campaign and
recorded its source change. The network resumed; both real ELs advertised all four
required native methods and IL duties became active. Live block publication then
exposed the separate gossip dispatcher gap documented above. It is stopped again
with all three signer DB checks passing and newly consumed leaves retained. See
`docs/reviews/native-http-20261209/shipping.json`; no live acceptance is claimed.

## 2026-12-09: Native gossip-to-import RANDAO dispatch

The real SDK022 signed HTTP publication regression now passes both invalid-signature
and unknown-proposer rejection and reaches full import. It exposed a second omitted
Pq022 branch in `from_gossip_verified_block`: the BLS batch tried to read a native
VRF reveal as a BLS RANDAO signature. Include the native format alongside both
existing PQ formats. Per-block native VRF validation remains unconditional, native
body proof authentication remains configured SDK022 verification, and the computed
state root must still match. No expected root or frozen vector changes. The same
positive publication/head assertion remains the gate; rebuilding and whole live
network acceptance are still pending. The used network remains stopped with a new
complete backup containing its latest histories and independent fences.

The final code076805e437a7 passes shipping-target/test cargo check, strict API
Clippy, all45 minimal HTTP cases,9 historical PQ/BLS/backfill cases and both
real SDK019 activation/restart cases:56 unique executed tests, zero ignored.
The unchanged signed-publication head assertion now passes, together with invalid
signature/unknown proposer rejection. Full logs (including the earlier failures),
exact source archive/hash and commands are retained in
`docs/reviews/native-gossip-20261209/component.json`. No expected roots, frozen
oracles, prover/SDK settings or old profiles changed. Actual newly linked shipping
image and same-genesis whole-network acceptance remain pending; an inherited
component-image executable is not deployed.

## 2026-12-09: Real native block148 exposes missing envelope decoders

The source-bound076805e437a7 production Lighthouse and lcli are built, smoke-checked
and deployed through stopped-only upgrade. Both real CLs import the same SDK022
block148, root de7b07c87b41e895fc7e70fd4cbfa5ff0bd6908730121d243b9a8aa2bc1aedfe.
The actual VC's following1556-byte full-contents envelope is rejected by a missing
Pq022 POST branch (`OffsetSkipsVariableBytes(1560)`), leaving EL heads0 and the
CL block EMPTY. The network is stopped cleanly again; all consumed leaves, complete
histories, independent fences and existing signed builder inputs are retained.
Add explicit native SSZ/JSON decoders and extend the unchanged signed-block test
through real SDK022 envelope publication, all four invalid-signature transport
controls and JSON/SSZ retrieval. Existing native cryptographic/import/Engine checks
remain mandatory. No whole-network success is claimed.

The exact gossip-fix shipping image is
`eth2030cl:native-gossip-076805e437a7`,
sha256:327de46722451b6f825fc22586e3b55e85f205efd731246e962feb960dd74395.
Both executables report076805e, the source file matches its full commit, SDK pin
9d84a9bf matches, and dynamic libraries resolve. Source-bound shipping receipt,
full build log and first actual block/envelope observations are retained under
`docs/reviews/native-gossip-20261209/`. The later envelope repair is a separate
code change; the first shipping receipt does not qualify it.

The expanded envelope test reaches the correct native decoder, then exposes
an obsolete transport-presence guard: `is_private_pq8288` names only the first
private profile and rejects all configured dependency/mode5 profiles. Use the
existing `has_dependency_proof_transport` predicate in both signed-current and
shared envelope field checks. Add all seven profiles with both presence states;
ordinary profiles still reject added transport, private profiles still require
it, and presence never grants payload authority. Retain the original presence
negatives and every expected root. Full native signed publication remains the
positive gate, without changing the explicit controlled EL boundary.

After the transport guard repair, all four invalid SDK022 envelope request forms
reach BadSignature, and the actual VC SSZ method successfully publishes/imports
the real SDK-signed envelope. The subsequent GET exposes omitted Pq022 branches
in the generic signed/unsigned fork-context JSON and SSZ decoders. Add these
explicit branches without changing historical codecs. Extend both presets'
existing independent frozen native envelope vectors with generic-codec byte/root
assertions, and preserve the existing pruned-auth private transport cases. No
frozen bytes, expected roots or original assertions are modified.

The final envelope code47deb13bf0c8 passes shipping/test target cargo check and
strict API plus state-processing Clippy. All208 complete tests pass with zero
ignored:21 type/native-oracle cases,102 state-processing library cases,29 client
cases,45 full minimal HTTP cases,9 historical PQ/BLS/backfill cases and both
real SDK019 activation/restart cases.13 targeted rechecks are not counted twice.
The original52 frozen native fixtures/expected roots remain unchanged; the new
context-codec assertions check the same bytes/roots on both presets. Real SDK022
block/envelope publication, all four bad-signature transports and JSON/SSZ GET
now pass over an explicitly controlled empty EL transport. Actual dependency
crypto/paired EL execution still require the live independent network. Exact
logs, attempts, source/archive/code hashes and commands are retained in
`docs/reviews/native-envelope-20261209/component.json`. Production build retry
is in progress after a transient local proxy failure during apt downloads.
The used network is stopped with latest complete history/fence backup; no whole
network or hosted CI acceptance is claimed.

## 2026-12-09: Native canonical mode5 verified; aggregate publication repair

Production source47deb13bf0c8 now imports native blocks and envelopes on both CLs
and both ELs. A genuine mode5 builder registration succeeds in canonical EL block1
(a3e410a5a67eab9ba73944542cce6cb64cb2f163a12038f320f696f4f88a19d1).
The independent read-only audit verifies the actual164416-byte SDK proof, rejects
corrupted proof and changed statements, recomputes the execution header/MPT and
witness-bound transaction ID, and verifies the carried-leaf1556-byte proposer
signature (slot212, leaf3) on both retained CL blocks. The real builder deposit is
registered at epoch27; finalized activation is still pending, with no checkpoint
override. This is not whole-network acceptance.

Later live slots contain attestation proofs, but VC aggregate publication logs
`historical slot-leaf signer is unavailable in the SDK0.22 profile`. Inspection
finds that the HTTP aggregate response holds shared unsigned committee metadata,
then the VC wraps it unconditionally in historical `Attestation::Pq`, despite
checking the native version. The existing native signer therefore cannot run.
Reify the explicit Pq022 variant after the existing fork/data/committee checks.
The normative aggregation candidates are the attesters of the corresponding
beacon committee (PQ780d3d1f beacon-chain compute_aggregation_committee); no
independent committee-duty API is required. All nine services are stopped cleanly
and a complete private backup retains the latest histories and independent fences
(SHA256 eff14333987de0255c4c8aa8304c1bf9349d47e27dcf8912cd81faac5f4ddb98).
No used genesis, key, history, expected root, prover or SDK setting is reset.

The native signing-input repair preserves the explicitly checked response fork;
old SDK families keep their original signing path. New regressions cover unchanged
shared unsigned SSZ/root identity and a real fenced native signing batch, durable
leaf701, idempotent retry, old-family/conflict/expired rejection without further
allocation. Cargo check and strict Clippy pass on code41158aa11, with all30 client
and120 validator-services tests passing; complete signer/HTTP/oracle/historical
regressions are still running. Strict lint also required two behavior-preserving
updates in the existing native signer test (struct initialization and fixed-size
chunk iteration); its original assertions and root values are unchanged.

The source47 production receipt/full build attempts and real pre-repair canonical
mode5 SDK audit are retained under native-envelope/native-aggregate-20261209.
No private key, used material, signer DB or fence backup is published in evidence.

Native aggregate code41158aa11232 passes complete shipping/test cargo check and
strict affected test-target Clippy. All253 complete tests pass with zero failures,
ignores or filtered cases:30 client,120 validator-services,26 real signer/store,
21 types/oracle,45 full HTTP,9 historical PQ/BLS/backfill and2 genuine SDK019
activation/restart cases. The targeted signer case is not counted twice. All52
native frozen fixtures/expected roots are unchanged. Exact success logs, earlier
failures, recipes, source/archive and code hashes are retained in
`docs/reviews/native-aggregate-20261209/component.json`. The actual production
build is linking both executables from this source before the same-genesis
runtime aggregation/finality gate. No prover or SDK settings are changed.

The real root-Dockerfile production build of lighthouse and lcli from41158aa11232
passes both executable/version/source/SDK/ldd/hash smoke checks. The source-bound
image fba230900950 is deployed on the retained genesis with existing keys, DBs
and independent fences. Both nodes import real blocks/envelopes. Native signed
aggregates publish successfully at slots307 and308 (two authenticated attesters;
HTTP aggregate_and_proofs200). Startup slots303..306 also retain honest no-
aggregate failures; finality and whole-network acceptance remain open. Shipping
receipt, full build/smoke logs and VC observation are retained in the same review
directory. No prover settings or expected roots changed.

Both real CLs finalize epoch39 and justify40. Native registered builder0 is
selected at slot328 and publishes its own1556-byte signed envelope. Dora retains
the full bid SSE/signature (leaf1), selected bid facts and envelope signature
(leaf3), with dual-EL canonical PROOF/keyed/recent-root/ASSERT execution.

Runtime reveals a peer lifecycle gap: CL2 imports envelopes but rejects the
next FULL-parent bid; CL1's HTTP import accepts it. Current-profile gossip's
immediate and deferred branches call process_verified_current_envelope but
omit recompute_head_at_current_slot and notify_payload_envelope_imported, unlike
existing historical gossip/RPC/current HTTP completion. Repair after the live
transaction workload finishes; clean stop and a fresh complete private backup
are required before another heavy Rust qualification. Prover settings unchanged.

The11-case actual native transaction workload completes successfully, including
all11 paired negative controls, genuine recursive union/pruning and each
canonical body's SDK/header/MPT/XMSS audit. Network is cleanly stopped. The fresh
complete private backup SHA256 is
87c79552381991ab64f3eb0b58150c08615718ed4de6b01bb4f850e6d42ac5c9
(used histories/fences are newer than all previous backups). Immediate/deferred
current gossip imports now share imported-only head/waiter completion; three
new real native authentication regressions are awaiting compilation and tests.
No prover settings, SDK pins or expected roots are changed.

Current gossip codec/network code c33501a90 passes complete shipping/test
cargo check and all3 new genuine native envelope completion controls (including
deferred and rejected messages). Strict full-network test lint finds two
pre-existing collapsible ifs in native IL cold tests; collapse only the receive
condition, retaining every original assertion, timeout and root. Full library/
HTTP/oracle/historical regressions continue before new production shipping.

Full minimal-typed network library executes244 cases:242 pass and2 fixture
assumptions fail. stable_arbitrary's unchanged7348573d root is a mainnet Base
SSZ oracle but its generic E follows the selected minimal preset. Pin its
original MainnetEthSpec, preserving the exact expected root. Sync subscription
uses absolute epoch1 against a shared real clock already advanced by previous
tests; retain all5 expected events and derive a genuinely future two-epoch
window. No production rules or assertions are relaxed. Next qualification uses
complete mainnet and explicit network/spec-minimal feature suites, including
minimal-only restart controls rather than enabling only the dependency feature.

Complete explicit minimal executes248 cases:247 pass, including the added
minimal-only restart coverage and the corrected live subscription window. The
unchanged arbitrary root still differs with an explicit MainnetEthSpec, so the
tentative preset explanation was disproved. Inspection of Makefile:test-network
shows the original fixed-root fixture runs with fake_crypto (its arbitrary BLS
decoder retains arbitrary bytes); real BLS arbitrary decoding falls back to
valid empty encodings. Restore the original generic E fixture, never its root.
Run the complete legacy network matrix in its documented backend configuration,
and keep separate real-BLS/genuine-SDK native tests plus real HTTP/oracle/
historical regressions. Shipping remains real blst/XMSS with no fake backend.
All failed attempts are retained; no failure is relabeled as a passed test.

The documented fake-BLS complete minimal network library now passes all248
cases, including the original unchanged7348573d root. An additional full-mainnet
run executes244 cases and exposes eight sync fixture failures; the standard
Makefile runs these sync cases only with minimal. Rather than omitting them
from this broader check, make their setup preset-aware: epoch ranges and the
number of validators populating each slot's committee use the selected epoch
length, preserving every assertion and all minimal values (8). Complete both
libraries and real native/HTTP/oracle/historical qualification again before
shipping. This changes test setup only, with no production/prover/root change.
Native PTC observations had a separate presentation gap: current-profile
messages reached fork choice, but only the legacy verifier emitted the existing
payload_attestation_message SSE topic. Add an explicitly typed1556-byte event
after native signature/membership/duplicate checks, preserving legacy decoding.
Codec controls and both real native gossip-envelope fixtures now require the
original authenticated PTC message, no event for invalid signatures, and no
duplicate event. Final cargo check, affected complete suites and shipping remain
pending for this newer source. No native SSZ container/root or prover changes.
Latest PQ901d0903 type-boundary follow-up: native aggregation bits use a bounded
bitlist representation with unchanged progressive tree hashing; native indexed
attesters use the selected committee product (32768 mainnet,8192 minimal).
Historical types remain separate. Native construction, unsigned-aggregate
conversion, producer and indexed-state paths propagate limit failures without
truncation. New enclosing aggregate/block/slashing JSON/SSZ controls cover exact
limits and limit+1, preserve valid encoding/root equivalence, and retain the
original no-proof-call oversized slashing control at its earlier type boundary.
All52 frozen fixture bytes/roots remain untouched. Full cargo/test/strict-lint
qualification and shipping are pending for this source; no prover changes.
The complete pre-PTC-event gossip baseline abe885c40 is qualified: real shipping/
test cargo check and strict lint, native3 and crypto_on3 with real crypto, full
network minimal248/mainnet244 with their documented fake-BLS configuration,
types21, HTTP45, historical PQ9 and current SDK019 activation2 all pass. The
original7348573d arbitrary root and52 native fixtures are unchanged. Exact
successful and failed logs/recipe/source/image are retained under
docs/reviews/native-gossip-completion-20261209. This component image contains
inherited executables and is never deployed. New PTC SSE and latest SSZ-boundary
source qualification remain pending before real production shipping/resume.
New-source qualification keeps its failures explicit: native PTC codec31 passes,
and real verification emits the expected message, but two added test assertions
mistook the internal Pq022 enum for its canonical JSON name pq. Assert both
identities explicitly without changing message/root expectations. The initial
bounded-bit compilation finds six legacy in-memory pool/subset projections;
convert their already bounded fields explicitly while retaining the original
packing/cache representation and equal-length suppression guard. Full matrices
continue on the corrected source; no test is ignored and no oracle is replaced.
The corrected d898d8bc1 source passes shipping/test cargo check, strict network
Clippy and all23 type integration tests, including the unchanged frozen native
vectors. The newly included full state-processing library exposes two ambiguous
associated-type spellings in its added oversized-slashing construction control;
qualify the test's preset type explicitly and continue the complete matrix. This
does not change any rejection assertion, proof-call expectation or production
behavior. Failed qualification evidence is retained.
Final functional sourcea959681bc passes shipping/test cargo check, strict network
Clippy, types23, state-processing102, eth2 codec31, native-real3, crypto-on3,
complete network minimal248/mainnet244, HTTP45, historicalPQ9 and SDK019 current
activation2. All complete named suites have zero ignored/filtered tests; the two
targeted real-crypto invocations explicitly report245 filtered cases each and
are backed by the complete matrices. These are710 test executions, not710
distinct tests. All52 frozen native vectors and the original7348573d arbitrary
root are unchanged. Exact logs, failures, source and backend scope are retained
underdocs/reviews/native-final-qualification-20261209. Real root-Dockerfile
production shipping and the retained own-network/Dora/recovery/CI gates continue;
the qualification image's inherited executables are never deployed. Prover
optimization and SDK/proving configuration changes remain deferred.
