# WOOF integration status

This candidate extends yq's PQ baseline with sigp/lighthouse
54ccb90be1fe8e73de68ab1f0eec5dd5f81b3da2, following all 392 lines of the
selected EIP-8529 draft d8b7046d. It retains the fork's recovery/Heze paths,
uses one libp2p/prost-codec source at 3bf763f9, and pins Waggle b9181c6.
Noise/curve dependencies are patched to snow 0.10.2/curve25519-dalek 5.1.0.

Executed checks pass three independent Python/Rust mainnet/minimal vector
tests, 64 Waggle actor/topic/peer tests, and the optimized full and minimal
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

The latest all-target check and both lint presets pass. All four optimized
native PQ node regressions and all 21 optimized validator-store tests pass,
including published XMSS/VRF vectors and cache recovery. Clean-revision
release artifacts are being completed. The separate announce/pull branch
will adopt upstream 8b92b895's 0/0ms parameters, with executed profile tests.

WOOF modifies no beacon state/block container, but inherits baseline PR #24's
pre-PQ registry-layout incompatibility: fresh PQ genesis/datadirs only.
Public/independent-client finality, scale/soak, scheduled-leaf binding in the
aggregate SDK and separate native PROOF/8288 composition remain open gates.
The selected authority/implementation matrix is EIP_8529_REVIEW.md.

## Final draft recheck

EIP-8529 changed at 12:34 UTC to d8b7046d, adding a mandatory rejection of
conflicting AggregateIDs from one sender for a slot/aggregator. The wire and
commitment algorithms are unchanged. The candidate now pins that latest
392-line draft, retains the first eligible sender ID through the entire
tracking window (including reconnect and aggregate deletion), and replaces
the older latest-announcement policy. All 64 actor/topic/encrypted-peer cases, three independent vector cases, the
workspace/all-targets check and both optimized lint presets pass against it.
The obsolete in-progress release build was stopped and will not be reported
as a qualified artifact.

## Release and dependency-policy evidence

The clean standalone release at 45032f025325b692c2352be8e91abd24ea53922f
reports v8.4.0-rc.0-45032f0, SHA-256
90e02f66460906ef691e09f8a8bb5701fb831212ea5cb8667e7a38dc2c4f3b6c.
Both BN/VC help commands execute. RELEASE-45032f02.json binds the fixed source and
clean worktree; the artifact is retained under target/review-artifacts.
It is not a deployed/public network result.

Hosted backport check-code passed audit/lints but exposed the encoding macro's
Syn 1 parser against the existing ban. Select the already locked Syn 2.0.119
within that macro's declared >=1,<4 constraint, without changing deny.toml.
The post-change bans/sources policy, workspace/all-target check and all 64
transport cases pass. This one compile-time dependency edge follows the
45032f0 artifact; the report is not relabeled as a build of the new lock.

Published as draft [PR #26](https://github.com/jiayaoqijia/lighthouse/pull/26),
stacked on #24. The independent legacy-compatible wire fix remains #25.

## Complete framed-message bound

The pinned protobuf codec limits the body, while EIP-8529 limits the body
and its unsigned-varint prefix. Configure the body cap after reserving that
prefix. Tests exercise the exact Waggle codec at the full mainnet/minimal
bound, reject one-byte excess, and reject an oversized declaration before
a body is supplied. The mainnet complete-frame limit is exactly 28211 bytes.
The encrypted peer fixture uses the same framed limit, derived independently.

All 145 network unit tests (including both new boundary cases), 64 transport
actor/topic/peer cases, the real XMSS/Reference-proof admission test, all-target
check, both lint presets, cargo sort and unchanged bans/sources policy pass.
A focused workflow now exercises these targets on both stacked transport PRs,
checking named/nonzero results so optimized-only tests cannot silently run zero
cases. Its YAML and seven shell blocks parse. Earlier artifacts predate this
framing correction; a clean current source release is being built.

## Final framed-transport release

All current framing/sender/dependency fixes are included in clean source
3416d3c9ec7e884e04f872982d32f78bfdaf7480. The executable reports
v8.4.0-rc.0-3416d3c and SHA-256
dc2f7fed32c9bced8c6eb253a06b23fec366a2684d2865e4610f346a3c089ebc.
RELEASE.json binds that fixed source, clean worktree and retained executable;
both BN/VC help commands execute. Documentation after that build does not
relabel its source. The separate 0/0ms announce/pull profile in #27 now has
its own executed component campaign and clean source-pinned release.
Public/independent-client/legacy/SDK gates stay separate.

## Complete SDK packaging and hosted tool dependency

The complete-source SDK packaging fix from #24 is inherited here and in #27.
The real WOOF dependency graph, executed on announce/pull source 1e2b69162,
passes offline metadata and prover compilation both before and after bundle
relocation with the original lockfile. All Cargo manifests, lockfile, tier
wrapper and packaging inputs are byte-identical to WOOF source e6aebcb98;
SOURCE_PACKAGING.json records this reuse explicitly instead of claiming two
separate executions. It retains 4,096 pinned SDK files and 907 ordinary vendor
directories. No SDK source or project lockfile is rewritten.

The focused Linux workflow now installs ripgrep. Its earlier run completed
all three vector tests before the missing log-check tool failed the step;
the fix retains every named/nonzero-test assertion. New hosted runs and the
packaging helper's Linux qualification remain pending. No current-head hosted
pass is inferred from earlier local tests or native artifacts. Legacy-state,
Lockbud, SDK statement-binding and deployed finality gates remain open.
