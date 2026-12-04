# Current PROOF wire backport

Historical backport base: yq's eth2030 at e021d1bb17c16579432aa402441c82ed375a93ef.
Authority: EIP-8141 PROOF c7dc1a493dac3aa607ef9aea36e7bd38aff7c49a.

- [x] Read the selected six-field transaction authority and existing parser.
- [x] Backport only wire parsing and independent EL vectors.
- [x] Run parser tests, legacy captured-state regression, cargo check and formatting.
- [x] Commit and submit an English PR targeting eth2030: [PR #25](https://github.com/jiayaoqijia/lighthouse/pull/25).

- [x] Remediate audit findings without adding advisory ignores.
- [x] Recheck EL, legacy state, all-targets and release network tests.
- [x] Execute pinned independent encrypted peer and actual delivered-byte KZG validation.

- [x] Resolve the hosted Syn 1 dependency ban with an already supported parser; rerun the actual encrypted peer and delivered-byte KZG consumer.

## Target branch synchronization after PQ integration

- [x] Identify the advanced eth2030 target a8fce1fe9, which merged #24 and already contains the PROOF parser with PQ handling.
- [x] Merge the target while preserving its parser, PQ support and complete dependency lockfile.
- [x] Verify the resulting runtime tree against the target and rerun locked compilation/parser tests (48 pass, zero failures/skips).
- [x] Separate historical legacy-state/CI evidence from the current PQ baseline and update the English PR scope.
- [x] Push and verify GitHub reports the PR conflict-free against the latest eth2030 target (merge source 740712d58 is MERGEABLE; fresh CI remains separate).
