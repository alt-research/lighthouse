# Native fork-choice shutdown recovery

The fix is based on `1c850f9a4d4aa7723c816d41671c50cfc013f272`, the complete
SDK022 integration branch. It includes `eth2030` at `8b0baeb29` and preserves the
native implementation. The separate recovery PR targets that active parent.

## Failure and repair

The original CL2 file log records native proposal improvement work starting at
20:11:57.903 UTC on December 9, SIGINT at 20:12:06.956, and no final persistence
log. Its container exited at 20:12:21.985, matching the 15-second runtime shutdown
limit. CL1 persisted and exited immediately. Both live heads were at slot 62;
CL2's stopped fork-choice record lacks the known roots at slots 59 and 62 and
resumes at slot 56.

`start_pq_aggregation` moves an `Arc<BeaconChain>` into blocking proof work.
The bounded runtime shutdown can leave this owner alive until process exit,
preventing the last-owner destructor from checkpointing the live fork choice.
The application now retains its completed client and explicitly persists after
signalling shutdown, while the runtime remains alive. Persistence errors produce
an unsuccessful exit after cleanup. The destructor remains a fallback.

The existing atomic fork-choice/fast-confirmation persistence path, stored
schema, fork-choice rules, native and BLS implementations, and 15-second runtime
limit remain in use. This is a lifecycle repair, not a new head-selection rule.
It does not make hard process termination or power loss a clean shutdown.
Relevant consensus references are [Gloas fork choice](https://ethereum.github.io/consensus-specs/specs/gloas/fork-choice/)
and [EIP-7732](https://eips.ethereum.org/EIPS/eip-7732).

## Completed source qualification

The actual shipping executables were built from `967976cdb0dde0536b648e1b6fb7fcbeca03992f`.
Both executable versions, the source-revision file, SDK pin, dynamic libraries,
and immutable image identity were checked. All 1,248 baseline Rust/Cargo inputs
matched the active parent before applying the four changed Rust files.

- ARM release check, check including tests, strict Clippy with the unchanged
  parent allowlist, formatting and diff checks passed.
- Two new disk-backed tests passed: restoration of the exact head despite a
  retained blocking owner, and rejection of a poisoned shutdown checkpoint.
  Existing expected roots and assertions were not changed.
- The negative control removes only the explicit checkpoint from a copied test.
  The unchanged persisted-head assertion then fails, reproducing the old path.
- Existing finalization restart and database-invariant tests passed, together
  with all 4 fork-choice, 43 proto-array and 76 signing-history tests.
- All 33 selected native tests passed. The upstream test requiring an isolated
  global observer was also executed alone with `--ignored` and passed.
- On x86, the real binary check, both new tests and all 47 fork-choice/proto-array
  tests passed independently.

An intermediate matrix reused the newer negative-control test binary from the
shared Cargo cache. Its failure log is retained. Forcing recompilation of the
correct source inputs resolved that cache contamination; the complete matrix
was rerun successfully. Production inputs were not changed by the control.

## Local network acceptance in progress

A new independent genesis uses the qualified image, unchanged EL/Dora and real
local verification workers. Both CLs are producing the same nonoptimistic head.
The builder completed actual mode5 preregistration and deposit, with finalized
activation still enforced. Slot 5 PTC verification passed: two distinct native
signers cover eight committee positions, with both observers retained and
changed-message, expected-leaf and signature controls rejected by the SDK.

The full transaction, multi-key, builder-selection, explorer and stopped-snapshot
recovery campaign is still running. Completion requires preserving all observed
canonical CL/EL history and receipts, newly advancing finality after restart,
and monotonic complete signing histories and all 17 independent fences.

The original failed campaign, original snapshot and advanced used signing state
remain preserved and stopped. An older snapshot must never overwrite that newer
used state. No CI qualification or latest-draft-wide conformance is claimed;
CI waiting is explicitly waived for this PR.
