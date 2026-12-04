# Remaining CL compatibility, build and signer work

## Authority and scope

The official December 8 comparison selects consensus-specs 66f143ec, leanVM
17cb5cc6 (bindings 0.19.2), ERC-8517 c431c065 and ERC-8519 c3874cb5.
Recheck current consensus pq head ce96e033f01d138c72cf74f4faa1dfb80e84a08c,
including its fork document, without silently relabelling the selected network.
The current fork spec still migrates a BLS registry using pre-fork PQ
registrations and exits unregistered validators. Fresh PQ genesis is not that
migration. Current head also changes IndexedAttestation active fields and
retains pre-fork execution request lists for the first PQ block. These changes
need their own pinned profile and cross-fork root controls before activation.

## P0: Executable pre-PQ compatibility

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
Port the pinned analyzer to a reproducible supported compiler, execute its
clean/double-lock controls and actual whole-client analysis, then review exact
new reports. Do not ignore compiler errors, lower MSRV without evidence, widen
analyzer exclusions or treat a source-only checker as completed analysis.

## P0: SDK scheduled-leaf binding

leanVM issue 787 and consensus-specs issues 5829/5840 remain open. Current
claims contain key and message only; upstream discussion is not an adopted
circuit/claim-format change. Preserve both the real-proof leaf-substitution
reproduction and reference rejection. Default node initialization must refuse
the unsupported aggregate contract. The selected experimental devnet may use
an explicit exception, recorded in configuration and startup logs; that is not
leaf-binding qualification. Close this gate only after a selected upstream
spec/circuit/claim-format update passes independent wrong-leaf controls.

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
