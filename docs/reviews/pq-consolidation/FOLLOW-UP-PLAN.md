# Remaining CL compatibility, build and signer work

## Authority and scope

The official December 8 comparison selects consensus-specs 66f143ec, leanVM
17cb5cc6 (bindings 0.19.2), ERC-8517 c431c065 and ERC-8519 c3874cb5.
Rechecked consensus-specs `pq` head
[2f2bf7128c2431f947d4c605fbeda819b9301212](https://github.com/ethereum/consensus-specs/commit/2f2bf7128c2431f947d4c605fbeda819b9301212)
on December 5. It now builds EIP-8483/PQ on Heze, removes Eth1 state and body
fields, and rejects newly created validators with BLS withdrawal credentials.
The preceding 0e087acf profile remains an immutable independent migration
oracle; neither it nor network profile 66f143ec is the latest profile.
Preserve their existing bytes and roots. Current profile requires distinct
state/body/request/indexed-attestation schemas and fork-order/domain handling,
with explicit activation and independent cross-fork root controls.
The registration authentication and reserved-key migration rules still apply.
Fresh PQ genesis is not a registered BLS-to-PQ fork transition.

The latest EIP-8483 draft was rechecked at
[edba685d7f9a99910c0b5bb5d8c99ffd58e9f56d](https://github.com/ethereum/EIPs/blob/edba685d7f9a99910c0b5bb5d8c99ffd58e9f56d/EIPS/eip-8483.md)
on December 5 (file SHA-256 a3fce0187e0b7c3f3ef92b5071b6d8b74435830d25378ae5702f26cebd0e17e7).
Its provisional validator/builder request prefixes are 0x06/0x07, while the
selected and current consensus-specs profiles use 0x05/0x06. The draft explicitly
leaves final coordination to consensus-specs. Keep these source contracts distinct;
do not renumber frozen captures or silently accept both meanings on one network.
Before activation, bind the EL producer and CL decoder to the same explicit profile.

The draft's registration contracts require 2404-byte XMSS proofs of possession
at leaf 0, binding the chain ID, BLS key and XMSS key under the registration domain.
Validator/builder calldata sizes are 2516/2484 bytes; queued records remain
132/100 bytes. Both contracts have their own queue/fee target, first-system-call
fee transition and 30,000,000 dedicated system-call gas allowance. Empty code or
failed calls invalidate the block. Predeploy addresses remain TBD in the draft:
explicit devnet deployment parameters and actual bytecode/Engine execution tests
are required; generic request-prefix acceptance does not implement this producer.
The PoP signer must reserve leaf 0 in the same permanent key-use history and reject
another chain/BLS binding for that leaf. Preserve reservations after cancellation
or failed submission. Ordinary unused-key initialization is insufficient evidence
that an imported key has never signed a registration proof.

## P0: Executable pre-PQ compatibility

PR #28 restores concrete 121-byte BLS validators and 93-byte BLS builders
separately from unchanged PQ records, historical 128-byte BLS diff entries
separately from 145-byte PQ XOR entries, full BLS signature/sync/HTTP identities,
and persistent BLS/PQ/dual key-cache records. BLS-only schema 32/33 migrations
remain lossless, while PQ history rejects unsupported downgrades before metadata
writes. Full-key deposit/consolidation fixtures retain native BLS keys before PQ.

Head 35903562d passes the complete local portable/default-stack debug suite:
1,487 platform tests, nine inherited ignored cases, no added exclusions. Both
column RPC endpoints run independently, and the responder polls its transport
between application submissions; all 4,096 chunk assertions and both deadlines
remain unchanged. The added real consolidation regression separately passes
release and default-stack debug across both presets and native BLS/PQ registries.
The complete current-head hosted matrix now passes: 39 applicable checks succeed,
including 1,488 Linux Debug cases, all 518 HTTP cases, both EF presets, all four
chain presets, 12,195 independent reference cases, WOOF, independent peer and
local testnet. Nine Debug ignores and the inactive conditional checkpoint job
are inherited. PR #28 merged on December 5 as
`6a34b76598dc08cd497ff668bd9bedf684a1fe73`; its tree exactly equals qualified
head 35903562d. The former 13 legacy CI failures are closed by this campaign.

Earlier head 8d4ae4413's hosted merge candidate
3fcb6f1ed923b8f7815bdd130a88eebfaf5bd8ec passes 12,195 independent current-reference
cases, 2,048 release cases, all 518 HTTP cases, both EF presets, network, analyzer,
both simulators and local testnet. Its complete chain matrix exposes five
Gloas/minimal preparation fixtures, corrected by full-key EIP-7251 requests;
all 13 affected preparation controls then pass locally. Its Debug column failure
and WOOF cold-build budget are corrected, with complete current-head hosted
qualification still required. All 38 recorded branch heads remain ancestors;
no original fixture or expected root is modified/deleted.

## P0: Native predecessor and current-profile migration

The separate EIP-8483 integration branch retains the selected Gloas-based
48-field legacy-BLS state, seven-list native requests/envelopes/blocks, ordered
Engine decoding, authenticated registration and cleanup, actual production and
BLS envelope admission, HTTP/SSZ publication/history, fork-domain dispatch,
light-client proofs, and schema-34 persistent native envelope reads. A BLS-only
schema-34 downgrade is permitted; native EIP-8483 or PQ/dual history fails closed
before metadata changes. Head 77a52ee4d passes all 690 Gloas/minimal chain cases,
both optimized workspace lint presets and a real blst/mainnet release build.
Earlier native HTTP lifecycle, valid-registration/FULL-parent and original four
PQ node controls also pass under their recorded source revisions. These source
receipts do not substitute for complete final-head hosted acceptance.

The actual BLS-to-PQ migration consumes concrete legacy records and matches
complete independently generated mixed/unregistered states and roots. Preserve
registered/unregistered/slashed/reserved identities, pending top-up renaming,
payment quorum boundaries, proposer/PTC/bid commitments and aggregate committees.
The selected 66f143ec request schema cannot carry registration lists 5/6 into its
first PQ FULL child. Keep this upstream profile limitation explicit; changing its
frozen root or silently substituting a newer schema is not a compatibility fix.

Current consensus-specs 2f2bf7128c uses Heze with Eth1 fields removed, a different
fork order and distinct gapped state/body/indexed-attestation layouts. Its explicit
wire/adaptor components now pass eight complete state vectors, six wire vectors,
five real-BLS deposit-admission captures and nine independent parent-commitment
acceptance cases. EIP-8365 admission rejects new 0x00 validators even for pre-fork
submissions and retains existing BLS top-ups. First-FULL commitment validation
retains registrations 5/6, selects the old/new schema from the parent bid slot,
rejects premature PQ-only requests and enforces EMPTY-parent requests. These
helpers do not activate that profile in the node: queue churn/dequeue, full parent
execution effects, node/API/Engine dispatch, fork configuration and actual
restart/reorg/fork campaigns remain required. Historical FOCIL Heze and the
selected PQ profile must remain independently encoded.

The next integration order is: qualify/publish the native predecessor in PR #29
and merge its preserved implementation into the already-qualified PR #28 target;
then finish explicit current-profile node activation with independent fork roots
and the actual paired EL producer. Fresh PQ genesis alone cannot close a
registered BLS-to-PQ network transition.

## Native predecessor reference qualification

The release artifact v1.7.0-beta.4 predates EIP-8483. Keep its original eight-fork
handler inventory explicit and retain every original case, access-coverage rule
and expected root. Add a separate mandatory native consumer of every selected
66f143ec EIP-8483 test with real BLS: 86 official generated cases plus two
mainnet consolidation counterparts with the actual mainnet churn threshold
and 8,224 active validators. These two fixtures are synthetic operation states,
not a full reachable network history. Both presets execute 44 semantic cases
and independently compare all 174 available pre/post state roots. No missing,
extra or skipped native case qualifies. Authenticate the source archive,
generators and every added fixture before installing only the new namespace.

This independent corpus found a real cold-state defect: parent request effects
used an uninitialized BLS lookup cache and silently ignored withdrawals and
consolidations, affecting subsequent registration authorization. Initialize the
cache before inherited effects. Keep payment/availability effects on the
normative latest-header slot; only first-FULL schema selection uses the bid slot.

Selected 66f143ec limits builder registrations to 16; current 2f2bf7128c allows
1,024. Preserve distinct native/current wire types. New independent boundaries
cover 16, 17, 1,024 and rejection of 1,025 without replacing any earlier oracle.
Current official progressive decoding is unbounded; its normative request-limit
verifier rejects 1,025, while the Rust bounded decoder rejects it earlier.
The full native corpus and five current-profile boundary/migration controls pass
locally. Complete real/fake EF, default-stack Debug, both optimized lints,
source-identified release and final-head hosted CI are still required for #29.

### Full-block peer progress gate

The complete c9e57809b local Debug replay executes 1,515 cases: 1,514 pass,
one old BlocksByRoot streaming test times out at its unchanged 300-second
deadline, and nine ignores remain inherited. Retain this failure independently
of the earlier complete b52c494f9 Debug pass. Its legacy harness bulk-enqueues
six full block responses while polling both peers inside one select. Drive
both peers independently and poll responder transport between submissions,
matching production, as already required by the 4,096-column test. Keep all
six ordered full-block equality/count checks and every runtime deadline; fail
immediately on RPC errors/disconnection. The focused default-stack replay
passes all three block/Fulu-column/Gloas-column controls in 14.125 seconds.
Final-source complete Debug, release, optimized lints and hosted replay remain
merge gates; live source-bound acceptance is tracked in
[PR #29](https://github.com/jiayaoqijia/lighthouse/pull/29).

## P0: Build qualification

The explicit fake-BLS/KZG transport comparison profile remains distinct from
ordinary portable legacy builds using real blst. Both retain real XMSS/leanVM
controls. The CPU-tier wrapper confines tier libraries to one codegen unit;
ARM64 and x86 portable linking are established. Earlier x86 legacy failures
remain historical failure receipts; the current full legacy matrix must pass.

Lockbud uses its supported dated December 4 compiler. Upstream analyzer tests,
actual clean/double-lock controls and whole-client analysis pass under their
recorded source revisions. All seven critical crates have nonzero completion;
the same 12 reviewed lock pairs remain, with three compiler-dependent records
rebound and the old policy archived. Current-head hosted analysis is still a
required gate. Do not ignore compiler errors, lower MSRV without evidence or
widen analyzer exclusions. A fresh source-identified release, both optimized
workspace lint presets and final-head node controls are required after changes.

## P0: Profile-specific SDK leaf contract

The selected 66f143ec profile requires scheduled-leaf binding. Preserve its
real-proof leaf-substitution reproduction, reference rejection and default
refusal of unsupported aggregate claims. Its explicit experimental exception
must stay visible in configuration and startup logs.

The newer 0e087acf specification deliberately removes consensus leaf-schedule
checks and the leaf index from `XMSSAggregateStatement`. Verification accepts
the carried valid leaf; honest validators still follow a signing schedule to
prevent key reuse. The pinned SDK's `(public key, message)` claim agrees with
that newer consensus statement. This is a normative contract change, not a
circuit fix to the older profile. Implement an explicit source-pinned profile
before activating that behavior; keep independent message/key/signature
negative controls and durable per-leaf signing history. Do not delete the old
profile's guard or change its frozen expected roots to make the new one pass.

## P0: ERC-8519 recovery history

Separate an explicit assertion for never-used keys from recovery. Keystore
copies and BLS interchange must not grant XMSS signing readiness. Bind durable
readiness to key and genesis root, require it at startup and inside the leaf
reservation transaction, and retain every reservation after cancellation.

The supported recovery operation transfers the complete latest local SQLite
slashing database after stopping the old signer, together with the keystore.
Test ordinary restart, full offline DB copy, conflicting leaf, wrong network,
missing history and all-or-nothing initialization. Older databases without a
readiness record require a separately reviewed migration; do not automatically
certify them from one observed leaf. An operator must ensure the transferred
history is complete and current and retire every old signer/backup. This local
contract cannot attest remote signer exclusivity or detect every stale full-DB
copy; an interoperable authenticated handover remains a separate requirement.

## Acceptance after changes

Run affected unit/integration tests, cargo check, both optimized lint presets,
CLI-help generation, a clean source-identified release and a fresh bounded
network with the explicit experimental/fresh-key choices. Retain original
receipts under their original source. Recheck all 38 branch ancestors and
publish to eth2030 without force pushing. Track EL PR184 current-head CI
separately; no merge before the repository's required review is satisfied.

## Implementation sequence after this qualification

Keep the official comparison profile fixed until its organizers select a new
revision. Treat current-head compatibility as a separately identified profile.

| Order | Concrete change | Required evidence |
| --- | --- | --- |
| 1 | Split legacy BLS `Validator`/`Builder` storage from PQ registry types in `consensus/types`, preserving pre-PQ `BeaconState` views and serialized database diffs | Decode unchanged historical full-state captures; compare SSZ bytes and roots against the independent pre-PQ implementation; malformed encodings reject |
| 2 | Route `BeaconState::get_bls_pubkey*`, signature sets, sync committees, genesis, payload-envelope verification and chain/API lookups through the retained BLS registry | Existing real-BLS phase0 through Gloas/Heze suites run without changed expected roots or skipped failures; restart retains exact key/cache identity |
| 3 | Implement actual pre-fork PQ registration state and selected `upgrade_state_to_pq`, replacing the current fresh-PQ-genesis-only registry move | Source-pinned fork vectors for all/partial/no registrations, shared builder/validator identity, exiting and slashed validators, reserved legacy keys, pending deposits/payments and initialized committees |
| 4 | Activate the separately typed current `2f2bf7128c` Heze/EIP-8483/PQ profile after node qualification | Eight complete state bytes/roots, six wire vectors, five real-BLS deposit-admission captures and nine official parent-commitment acceptance cases pass as explicit components; still require queue churn/dequeue, actual parent execution effects, node/API/Engine dispatch, fork configuration and unchanged selected-profile controls |
| 5 | Admit an upstream SDK/circuit contract that binds the scheduled leaf when selected upstream | Re-run the actual currently accepting wrong-leaf proof as a rejection test; cross-message/key/leaf, recursive merge, cache and network admission controls; remove the experimental exception only after this evidence |
| 6 | Define reviewed recovery/migration for older used databases and interoperable signer retirement | Imported keystore and BLS interchange remain insufficient; current complete offline DB restore passes; stale/partial transfer, wrong network, conflicting leaf and simultaneous signer controls fail closed under the selected handover contract |
| 7 | Freeze artifacts and run independent-client/scale acceptance | Exact compiler/SDK/spec/image identities, all normal legacy suites and current PQ components green, three transport profiles, paired native EL and independent client, then the published 65,536-validator/182-node deployment profile |

The actual registration migration now consumes typed legacy BLS records and
matches complete independent mixed/unregistered predecessor states and roots.
That closes the former already-PQ-registry-only component defect. It does not
establish an end-to-end BLS-to-PQ network upgrade: native predecessor production,
registration admission, first FULL parent, restart/reorg and actual PQ activation
must be qualified together. The separate predecessor branch retains those new
implementations; it is not yet merged or release-qualified. Preserve all original
failed captures, test bodies and independent roots.

The three exact compiler-dependent analyzer record rebindings retain the same
12 reviewed lock pairs and the original archived policy. Unknown reports still
fail, and all seven critical crates must emit nonzero completion. A compiler
success without analysis never qualifies the build.

The ERC-8519 local database readiness marker records an explicit unused-key
assertion or a complete local DB transfer. It is not authenticated proof of
remote exclusivity, backup freshness or older history completeness. These are
separate acceptance requirements for the handover/migration work.

## Pinned normative reading

- [Official comparison note](https://notes.ethereum.org/@ethpandaops/pq-devnet-2).
- [Selected PQ beacon-chain contract](https://github.com/ethereum/consensus-specs/blob/66f143ec87da07452e3059b0954584014043125e/specs/_features/pq/beacon-chain.md).
- [Current PQ beacon-chain contract](https://github.com/ethereum/consensus-specs/blob/2f2bf7128c2431f947d4c605fbeda819b9301212/specs/_features/pq/beacon-chain.md), [fork migration](https://github.com/ethereum/consensus-specs/blob/2f2bf7128c2431f947d4c605fbeda819b9301212/specs/_features/pq/fork.md) and [Heze changes](https://github.com/ethereum/consensus-specs/blob/2f2bf7128c2431f947d4c605fbeda819b9301212/specs/heze/beacon-chain.md).
- [Selected ERC-8517](https://github.com/ethereum/ERCs/blob/c431c06599b67dc7cd8385339b930fef0dfad507/ERCS/erc-8517.md) and [ERC-8519](https://github.com/ethereum/ERCs/blob/c3874cb53668850bddb0409aa4e27bfcfa0670e9/ERCS/erc-8519.md). The current ERC-8519 blob is unchanged; AUTHORITY-20261205.json records exact file identities.
- [SDK leaf issue 787](https://github.com/leanEthereum/leanVM/issues/787) and [consensus issue 5829](https://github.com/ethereum/consensus-specs/issues/5829) remain open. Discussion is not an adopted claim-format update.

For the legacy type split, the fixed-size Validator changes from 121 bytes
(BLS48) to 137 bytes (XMSS32 plus VRF32), and the Gloas Builder changes from
93 bytes to 77 bytes. These must remain distinct fork schemas with independent
roots, rather than being inferred from spare cache metadata.

## Reused build caches

The default Docker target cache now has a new policy generation
(`lighthouse-target-cgu1`) so an existing pre-fix cache is not selected on the
first build after the tier-wrapper change. TARGET_CACHE_ID remains overridable;
the qualified 3ba59e319 image used its own explicitly fresh cache. For a reused
local Cargo target, select a fresh CARGO_TARGET_DIR after changing wrapper-added
compiler flags. Keep SDK/target features and real XMSS enabled.

Pair step 3's CL preregistration consumer and fork transition with the EL
request producer/Engine encoding at the same selected revision. Verify the
first-parent pre-fork request root on both sides; the ordinary native EL
process control does not qualify that additional composition.

## Current accepted process evidence and unresolved generator observation

The protected-process-3ba59e319 receipts close the local process campaign: all
three transport profiles and the exact current native EL pair finalize. Actual
public genesis files and the complete before/after public leaf exports are
retained. Keystore-only replacement refuses; a complete latest offline SQLite
transfer retains all old leaves and resumes finality without initialization flags.
Older used DB migration and authenticated remote retirement remain open.

P1: repeat the anomalously slow external genesis generation with frozen public
inputs, a source-identified generator and bounded diagnostic output. Preserve the
controlled-cutoff record; SIGQUIT generated more than Kurtosis's 100 MiB single
message limit and no usable stack was retained. The later successful generation
has a different timestamp and is not root-cause closure. This occurred before
CL/EL node startup and does not change the separate runtime test results.
