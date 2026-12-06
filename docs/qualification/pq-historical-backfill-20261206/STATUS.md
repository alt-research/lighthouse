# PQ historical backfill status

The implementation now authenticates historical and current PQ proposers and self-build envelopes, while retaining the original BLS verification path. Current signatures verify their carried leaf; the retained historical profile enforces its scheduled leaf. Root-chain checks, missing-envelope behavior, payload-hash checks and database durability ordering remain active.

Historical storage now preserves the original fork-specific requests and signature authentication alongside both complete and pruned payloads. Payload-hash verification uses the native request schema and original payload. A PQ-only batch is accepted only after its actual XMSS proposer checks pass; the BLS batch verifier is still required whenever BLS signatures are present.

Local Darwin cargo check and native Linux ARM64 release checks passed. Four new native tests passed with no ignored cases, covering both PQ profiles and full/pruned payload storage, corrupt proposer/envelope signatures, wrong historical leaf, current carried leaves, disconnected roots, exact authentication recovery and rejection before anchor advancement. Broader preservation tests, native production deployment, actual genesis backfill/archive reconstruction and hosted CI are still pending. No final acceptance is claimed yet.

Authority: [consensus-specs fe2a31bd](https://github.com/ethereum/consensus-specs/blob/fe2a31bd5314a673b4fcb21ae8b6a353ca824f35/specs/_features/pq/beacon-chain.md), `verify_block_signature`, `verify_execution_payload_envelope_signature` and `xmss_verify`. The existing historical profile retains its separate scheduled-leaf rules. Historical import authenticates a checkpoint-rooted chain; full archive state reconstruction is a separate gate. Existing external-builder historical verification limits and fail-closed missing BLS identities remain unchanged.

The cold observer and its original databases/failed attempts are retained. Signing nodes, validator keys and complete signing histories are untouched. No existing expected roots, workflow selections, test ignores or network timeouts changed.
