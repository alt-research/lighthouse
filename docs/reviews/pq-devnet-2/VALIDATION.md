# Reproducing the selected PQ integration checks

Use a fresh PQ-from-genesis datadir. The original legacy fixtures remain unchanged.
The selected minimal artifact is Actions run 46771372083, artifact 15568646516,
consensus revision 66f143ec87da07452e3059b0954584014043125e, SHA-256
5d931248a7bb5de2084d0a75eefc2a0435b1ea5914364d4bd8707244569f7dde.
Extract it separately; do not replace installed legacy fixtures.

```sh
cargo +stable check --locked --workspace --all-targets
make lint-full
make lint-spec-minimal
cargo +stable fmt --all -- --check
cargo +stable sort --workspace --check
RUST_MIN_STACK=8388608 cargo +stable test --locked --release \
  -p beacon_chain --features spec-minimal --test pq -- --test-threads=2
```

For reference accounting, set `CONSENSUS_SPEC_TESTS_DIR` to the extracted artifact
root containing `tests/minimal/pq`, and `PQ_REFERENCE_RESULTS_DIR` to an empty
output directory for each mode. Keep the two modes separate:

```sh
RUST_MIN_STACK=8388608 RAYON_NUM_THREADS=4 cargo +stable test --locked --release \
  --no-fail-fast -p ef_tests --features ef_tests,spec-minimal \
  --test pq_state_transition --test pq_network -- --ignored --test-threads=1
RUST_MIN_STACK=8388608 RAYON_NUM_THREADS=4 cargo +stable test --locked --release \
  --no-fail-fast -p ef_tests --features ef_tests,spec-minimal,fake_crypto \
  --test pq_ssz -- --ignored --test-threads=1
```

The first command is expected to fail the 15 legacy upgrade input loads: 1,082
cases pass, 176 are crypto-mode skips, 20 are known skips. All 36 networking
handler groups pass. There are no case assertion failures in that run. The SSZ
command passes all 7,011 supported cases with 369 unsupported helper cases
reported separately. Fake BLS permits arbitrary fixture curve points; XMSS stays
real. Rust test-group success is not used to count unsupported/skipped cases as
passed. VALIDATION.json retains each handler's counts and raw report hash.

The complete selected gossip subset has 250 passes and 19 known skips. Source
setup payloads with abstract zero execution hashes use an EF-only RPC initializer
requiring the Reference prover. Real gossip still checks the execution block hash,
signatures, consensus failure, finality, branch limits and observation identity.

Additional fresh native checks execute 19 configuration/type, 11 prover,
5 initialized-validator, 9 signing-method, 101 validator-service, 5 VRF-state,
5 XMSS-cache and four PQ node tests. Prover tests include actual in-process
leanVM proof generation, merging, verification and wrong-claim rejection.
The native chain/reference sequence uses signature-concatenation aggregate
proofs; its independent 40-block Python replay is documented in REPLAY.md.
Neither sequence establishes real aggregate-STARK network finality or closes
scheduled-leaf statement binding.

Use independent Cargo target directories for the broad PQ candidate and the
legacy-compatible PR #25 backport. Their identically versioned local packages
must not share generated build outputs. PR #25 passes all 47 EL unit tests,
workspace/all-targets checks and the original captured legacy Gloas state/proofs.
This broad candidate intentionally retains the unchanged capture, which fails
to decode: its registry-layout compatibility gate is still open.
