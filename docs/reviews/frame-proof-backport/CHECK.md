# Current PROOF wire backport

Base: yq's eth2030 at e021d1bb17c16579432aa402441c82ed375a93ef.
Authority: EIP-8141 PROOF c7dc1a493dac3aa607ef9aea36e7bd38aff7c49a.

- [x] Read the selected six-field transaction authority and existing parser.
- [x] Backport only wire parsing and independent EL vectors.
- [x] Run parser tests, legacy captured-state regression, cargo check and formatting.
- [x] Commit and submit an English PR targeting eth2030: [PR #25](https://github.com/jiayaoqijia/lighthouse/pull/25).

- [x] Remediate audit findings without adding advisory ignores.
- [x] Recheck EL, legacy state, all-targets and release network tests.
- [x] Execute pinned independent encrypted peer and actual delivered-byte KZG validation.

- [x] Resolve the hosted Syn 1 dependency ban with an already supported parser; rerun the actual encrypted peer and delivered-byte KZG consumer.
