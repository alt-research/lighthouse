# ETH2030 PQ devnet-2 integration

Fork base: `e021d1bb17c16579432aa402441c82ed375a93ef` (`eth2030`).
PQ source: `4c2f21662396fee06302040813aa53812b96e59c` (`sigp/pq-devnet-2`).
Shared ancestor: `3777cfd74868563842b9a535e34498f82cb16fe1`.

- [x] Inventory ancestry and overlapping files (255/67 commits, 93 shared paths).
- [x] Trial merge: 22 content conflicts; no target branch changed.
- [x] Read pinned PQ consensus and ERC-8517/8519 key/proof interface authority.
- [x] Retain fork implementations and run focused Engine/PTC/self-build recovery regressions.
- [ ] Establish legacy registry/state/database compatibility (original capture and 15 upgrade inputs still fail).
- [x] Integrate upstream PQ types, signer/registry, networking and telemetry.
- [x] Resolve each conflict by behavior; reconcile locked dependencies.
- [x] Verify the latest native Frame codec/blob-hash path with shared EL vectors.
- [x] Run workspace/all-targets cargo check and formatting.
- [x] Run targeted consensus/PQ/Engine regressions; count skips and legacy load errors separately.
- [x] Build and execute the native release candidate; artifact pin is recorded in STATUS.md.
- [ ] Run bounded paired-process acceptance and independent-client finality.
- [x] Record source/statement/environment gates and submit [draft PR #24](https://github.com/jiayaoqijia/lighthouse/pull/24).

- [x] Patch Noise/curve audit findings without adding advisory ignores.
- [x] Recheck real prover and four optimized node cases after dependency updates.
- [x] Rebuild a clean patched revision and verify the embedded commit and CLI.

## Selected SDK source packaging

- [ ] Preserve the complete pinned SDK Git tree: tier libraries share source outside their individual package directories.
- [ ] Vendor the remaining dependency graph without modifying the project lockfile or SDK source.
- [ ] Prove offline consumption with the original lockfile and a relocated, self-contained pinned SDK Git cache.
- [ ] Add an isolated fixture reproducing ordinary Cargo vendor failure and fail-closed missing-source controls.
- [ ] Run real SDK offline library compilation, retain provenance and propagate the tooling to both transport branches.
