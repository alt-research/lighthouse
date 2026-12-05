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

Latest local progress: all 120 Fulu/minimal store, key-cache and schema controls
pass with portable/LMDB CI features. Full local portable/default-stack debug at
6fdcd2ff9 passes 1,487 platform tests with nine inherited ignored cases and no
new exclusions. Its column RPC harness drives each endpoint independently and
fails directly on RPC errors, retaining the full response count and deadlines.
All four real-crypto PQ node controls pass at 8d4ae4413 with the original 40-block
root. Full BLS identity JSON/SSZ and the unchanged PQ client also pass real HTTP.

Hosted merge candidate 3fcb6f1ed923b8f7815bdd130a88eebfaf5bd8ec (head 8d4ae4413,
base e2aba439b) passes all 12,195 independent current-reference cases, network,
minimal EF, both simulators and local-testnet checks. Its debug job times out on
one Gloas column RPC before the harness correction. The complete updated hosted
matrix remains required; unfinished/cancelled jobs are not evidence of success.
All 38 observed heads remain ancestors and no original fixture is changed/deleted.

PR #28 targets `eth2030` from the complete e2aba439b ancestry. It restores
concrete 121-byte BLS validators and 93-byte BLS builders separately from
unchanged PQ records, historical 128-byte BLS diff entries separately from
145-byte PQ XOR entries, typed BLS signature/sync paths and persistent dual
BLS/PQ key-cache records. Local genesis, store, state-processing, cache and
migration controls pass. The ordinary state-transition vector CI job passes;
release-only HTTP fixtures and static SSZ routes now retain concrete BLS
records. Both optimized lint presets pass at c4764f8ac. Full minimal normal
suite (1,140 tests) and real-BLS minimal EF suite (111 tests) pass. Hosted
campaign 47472429184 still exposes debug future stack depth, builder bid
fixtures, the interop credential-hash input, and the previously added `pqa`
column missing from the schema column inventory. These findings are corrected;
the remaining current-head hosted acceptance gate stays open. Earlier runs retain
their original source scope and failure records.

The migration helper now covers registered/unregistered/slashed/reserved
identities, pending top-up renaming, payment quorum boundaries and preservation
of proposer/PTC/bid commitments. This does not yet close predecessor-node
integration. The selected Gloas-based EIP-8483 predecessor has a distinct 48-field
progressive state and seven-list requests. Latest 2f2bf7128c instead has a 48-position
state with Heze gaps; legacy Gloas has 46 fields and five lists. Do not append registration fields to
legacy Gloas or rewrite its roots. Add an explicitly activated predecessor
schema, authenticated request processing and exit cleanup, then carry its
registration lists into the actual node fork path. Test the first full parent
on both the selected and current PQ profiles with independent roots.

1. Retain exact 48-byte BLS validator/builder records before PQ. Preserve the
   phase0/Altair/Gloas SSZ shapes, roots, cache identity, sync duties, signature
   sets and payload-envelope verification. Do not hash away the only BLS key.
2. Restore historical state/database/diff decoding and verify unchanged captured
   bytes and roots. Compare complete state processing and restart against an
   independently retained pre-PQ implementation. Existing failures remain tests.
3. Implement the selected BLS-to-PQ registration migration, pending deposit and
   payment handling, committee initialization and first-parent request root.
   Qualify registered, unregistered, slashed and reserved-key negative cases.
4. Pass the actual legacy beacon-chain, HTTP, op-pool, fork-choice and network
   suites. A codec unit pass alone does not close the runtime upgrade gate.

## P0: Build qualification

The portable network profile uses fake BLS/KZG and real XMSS/leanVM. Keep that
composition and its tests. The optimized CPU-tier wrapper now confines each
tier library to one codegen unit; ARM64 link/67 transport/11 prover cases pass.
The actual x86 portable job now links and executes 125 tests (102 pass, 23 fail
on legacy BLS compatibility); X86-PORTABLE-LINK.json closes the link failure,
not the full legacy suite.

Lockbud's pinned February compiler is below the client/dependency MSRV.
The pinned analyzer is now ported to the dated December 4 compiler; 32
upstream unit tests, actual clean/double-lock controls and the merged-source
whole-client analysis pass. All seven critical crates report nonzero analysis;
the same 12 reviewed lock pairs remain, with three compiler-dependent records
rebound and the old policy archived. See analyzer/QUALIFICATION-3ba59e319.json.
Hosted Linux analysis also passes at the same runtime source; its raw artifact
and all seven nonzero completion records are retained in
analyzer/HOSTED-LINUX-3ba59e319.json. Do not ignore compiler errors, lower MSRV without evidence, widen
analyzer exclusions or treat a source-only checker as completed analysis.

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
