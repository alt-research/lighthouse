# Independent PQ node replay

The previous node test pinned a root replayed against old consensus revision
2f43bc0f. The new pin is not a Rust-observed expected-value replacement.
All 40 signed blocks exported by the actual Rust chain test independently pass
Python state transition at consensus-specs
`66f143ec87da07452e3059b0954584014043125e`, including real XMSS verification,
reference aggregate signature verification, block state-root checks, and exact
post-state roots at every slot. Finalized epoch is 3; final root is
`0xa205283b0e1090556c959d7001433d1d9bfd24405d6025074b2e78640feebecd`.

Use Python 3.12 and install the selected consensus checkout's test dependencies.
Generate all inherited specs using `python -m pysetup.generate_specs --all-forks`
from that checkout. Then run from the Lighthouse checkout:

```sh
PQ_CHAIN_REPLAY_DIR=/tmp/pq-node-replay RUST_MIN_STACK=8388608 \
  cargo +stable test --locked --release -p beacon_chain --features spec-minimal \
  --test pq pq_reference_chain_finalizes_and_rejects_bad_authentication
/path/to/spec-venv/bin/python scripts/local_testnet/pq-devnet-2/replay-node.py \
  --input /tmp/pq-node-replay --output /tmp/pq-node-replay.json
```

The test's optional exporter records genesis plus each signed block and post-state.
The standalone Python script imports the independently generated spec and compares
all 40 post-states. `independent-node-replay.json` binds the run to 81 input SHA-256
hashes and the generated Python module hash. Regeneration is deterministic.

This sequence is block-only. It uses real XMSS and the reference signature-
concatenation aggregate backend, not real aggregate STARKs. Python uses the spec's
NoopExecutionEngine; no envelopes are executed in this sequence. It does not
prove independent-client network finality or aggregate scheduled-leaf binding.
The separate prover component test exercises actual in-process leanVM proof
creation, merging, verification and rejection of wrong claims.
