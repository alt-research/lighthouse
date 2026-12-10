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

Resume loads the persisted proto-array, fork-choice store and unsatisfied IL
roots, computes `get_head` at the current slot, and loads the chosen full block,
state and execution envelope. Merely retaining newer block files cannot repair
missing proto-array membership. Existing finalization-before-migration ordering
and atomic fast-confirmation writes remain unchanged; the repair adds the missing
application-owned shutdown checkpoint.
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

## Local private network rehearsal

The nine-service network used a new independent SDK022 genesis, the qualified CL
image and unchanged EL/Dora/local verification workers. Both clients selected
external builder 0 after actual finalization. Slot 37 carried a mode1 dependency
aggregate in its real builder-owned envelope. Original bid/envelope and retained
nonempty IL signatures passed independent-process SDK checks, including changed
message, leaf and signature rejection. The empty self-build bid was rejected as
an external signature. Some slots used the normal self-build path; slot 40 is
not counted as an external-builder success. Worker admission backpressure under
builder traffic was retained in the evidence and recovered without a bypass.

The complete published transaction suite passed: 11 positive cases, 11 rejection
controls, original block audits, service union/pruning, and three multi-key cases
containing four transactions. Dora original materials matched both EL/CL peers
for 14 fixture blocks. Its 221-request surface sweep had no transport, JSON or
template errors; all 19 non-200 responses were classified, and valid validator
queries were rechecked successfully. Native PTC audits before and after recovery
verified eight committee positions from two distinct signers and both observers.

At 03:25:53.025 UTC CL2 started `Improvement(Slot(39))`. The normal signing-safe
stop began about three seconds later. Both CLs explicitly checkpointed at
03:25:57.47; CL2 still reached the existing runtime deadline and exited at
03:26:12.505. Supported `db inspect` on separate stopped DB copies confirmed all
observed roots from slots 30–37 in both records. No original database was edited.

The complete stopped snapshot, verification and restoration covered 3,308 file,
permission and link entries and all four databases. The original stopped tree
was preserved. After normal startup, all 38 old canonical CL headers, 37 old EL
headers and 19 receipts remained identical on both peers; head advanced from 37
to 39. Immutable reservations and signed leaves remained present with unchanged
bindings and monotonic SQL counters and all 17 fences. New mode1 execution at
slot 40 passed actual SDK/header/MPT/state checks, and its 164,032-byte proof and
original Dora downloads matched. New external-builder authentication at slot 41
also passed independently.

Post-recovery finality passed: both clients advanced from finalized epoch 2 to
6 at head slot 64, with checkpoint root
`0x8a5091c41de00a17d74f7c45436fa4002b140737a8150de38d5a5da6938ff8da`. Every old canonical header and receipt was rechecked at
that point. The new post-recovery transaction and builder block remained
canonical, all four databases passed integrity checks, and all immutable native
history and 17 fence bindings were retained with monotonic high-water values.

The initial recovery interval remains visible in the evidence. Slots 39–44 had
no aggregate attestations; actual committee proving resumed at 43/44 and
attestation inclusion resumed at 45. Epoch 4 retained 8/16 participation and
epoch 5 eventually reached 10/16, both below quorum; the next full epoch reached
16/16. The read-only observation window was extended to cover the later complete
epochs. No protocol test, expected root, node setting or signing state changed.

Cold-duty replay is a separate latency follow-up. The existing VC subscription
scheduler deliberately subscribes more than two slots ahead, while native duty
registration uses those subscriptions and native proof preparation adds its own
pipeline. Do not reset histories, reuse leaves, override finality, or reinterpret
the original roots to hide that recovery interval. Add an imminent-duty restart
regression before changing subscription/prover startup behavior in a follow-up.

This rehearsal covers the published private functional/recovery suite.
Latest-draft-wide and adverse-network qualification remain separate. Forced signed IL omission/EMPTY,
genuinely cold complete-package ReqResp, and builder fault injection remain
separate live gates. The older failed campaign and its advanced used histories
and fences remain stopped and intact. CI waiting is explicitly waived; no CI
success or merge is claimed.

Published as [PR #35](https://github.com/alt-research/lighthouse/pull/35), targeting
`codex/eip8288-mode5-wrapper`. The repository has moved to
`alt-research/lighthouse`. CI was not awaited and no merge was performed.

## CI follow-up

At submitted head `f4318f284`, workflow `48468214628` exposed three shared causes:
unsorted root/LCLI dependency tables, eight missing SDK022 EF harness branches,
and a native bounded bitlist used directly in a progressive API test fixture.
The missing branches also block Lockbud, unused-dependency analysis and both EF
presets; the bitlist error blocks debug and minimal tests. CLI compilation passes
but its consistency check requires the four existing native VC options in the
generated reference. None of these failures is a changed expected root.

The EF adapters now preserve native bounded attestation indices, SDK022 carried
leaf signatures, and complete current-profile envelopes/requests. Payload votes
retain the specification's callback semantics for duplicates and slot mismatches.
Native genesis dispatch is explicit; a retained-state SDK022 transition fails
instead of reinterpreting the older schema. Historical and BLS branches remain.

New file-loader regressions consume the existing independent mainnet/minimal
zero/pattern corpus through raw Snappy files and compare the original bytes and
roots through both body loaders. They also reject older schema families and
unsupported retained-state transitions. These are loader checks; patterned
signatures are not cryptographic proofs. Test-only `flate2` and `tempfile` use
existing locked workspace versions; the lockfile changes only their two edges
in the EF test package and normalizes one existing dependency-name ordering pair.
No dependency revision or fixture/root changes.

The complete workspace passes `cargo check --locked --workspace` with Rust
1.99.1 and warnings denied, repeated after the final code repairs. Both exact
CI Clippy targets (`make lint-full` and `make lint-spec-minimal`) pass with Rust
1.100.1, including workspace tests and benches and both database backends. The
full check exposed the current `chunks_exact_to_as_chunks` lint in the independent
XMSS root test; its pair iteration was rewritten without changing the calculation
or assertion. No lint allowance was added.

The real aggregate signer regression passes with its original history/fence
assertions and the added bit/root preservation checks. Both new EF regressions
and all ten original `types_tests` SDK022 schema/vector tests pass, including
both independently encoded presets, retained storage tags and pruned sidecar
authentication. Formatting, manifest sorting, diff checks, the regenerated help
consistency check and the five Lockbud-report parser tests pass. Actual Lockbud
analysis and unused-dependency analysis remain remote CI checks; their original
EF compile blocker is repaired, without changing either job.

All three existing SDK022 XMSS tests pass: the official full-tree known answer
and negative mutations, independent SSZ/Merkle root, and pruned cache binding to
range, seed, key and reserved leaf. In total, 16 selected regression tests pass
with zero failures and zero ignored tests.

All 13 changed Rust/Cargo input hashes match the independently built source.
The running network, production node paths and qualified recovery evidence above
remain unchanged by this test-harness/documentation follow-up. No remote CI
success is claimed and no merge is performed.
