# WOOF integration status

This candidate extends yq's PQ baseline with sigp/lighthouse
54ccb90be1fe8e73de68ab1f0eec5dd5f81b3da2, following all 391 lines of the
selected EIP-8529 draft 562417d2. It retains the fork's recovery/Heze paths,
uses one libp2p/prost-codec source at 3bf763f9, and pins Waggle b9181c6.
Noise/curve dependencies are patched to snow 0.10.2/curve25519-dalek 5.1.0.

Executed checks pass three independent Python/Rust mainnet/minimal vector
tests, 63 Waggle actor/topic/peer tests, and the optimized full and minimal
lint presets. The vector fixture covers 0/1/63/64/65/200000/1048576-byte
proofs, SSZ/signing roots, Merkle branches, raw Snappy pieces, and the exact
6683/23276-byte mainnet bounds. Synthetic proofs/zero signatures in the
codec fixture are explicitly not authenticated gossip.

An additional optimized node-admission test passes after actual
TCP/Noise/Yamux/Waggle delivery of all 64 chunks, using real XMSS and a
Reference concatenation aggregate proof. It checks wrong-leaf headers, forged
aggregator membership, modified/invalid proofs, unknown-block reprocessing,
Seen and proposal-pool admission, and duplicate handling. It does not claim
STARK finality or an independent WOOF client.

Review found that rotating header roots while XMSS verification was pending
could evade the per-peer pre-verification tracking bound. The merge limits
each sender to one pending header per slot/aggregator. A 128-root regression
checks the bound and another peer's independent valid progress.

Final all-target checks, fresh native node regressions and clean-revision
release artifacts are being completed. The separate announce/pull branch
will adopt upstream 8b92b895's 0/0ms parameters, with executed profile tests.

WOOF modifies no beacon state/block container, but inherits baseline PR #24's
pre-PQ registry-layout incompatibility: fresh PQ genesis/datadirs only.
Public/independent-client finality, scale/soak, scheduled-leaf binding in the
aggregate SDK and separate native PROOF/8288 composition remain open gates.
The selected authority/implementation matrix is EIP_8529_REVIEW.md.
