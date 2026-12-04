# WOOF announce/pull qualification

This branch follows sigp/lighthouse
8b92b895b17b2a9f7054a95ce77bb8800692b677 on the yq-derived WOOF integration
(#26). The source authority remains EIP-8529 d8b7046d. Only PUSH_PHASE and
REQUEST_DELAY change, from 250/100ms to 0/0ms. All sender-ID, XMSS/header,
chunk/proof, Seen and complete-frame bounds remain intact. SCOPE.json verifies
that the production body differs only in those two values/comments, and
records byte-identical critical validation/signer/dependency files.

The first unchanged actor suite reported 60 passes and four policy-expectation
failures: it expected relay pushes, delayed requests and a future delay timer.
The updated cases verify announcement-only relays, publisher pushes, immediate
first requests without advancing time, no duplicate outstanding request and no
immediate timer busy loop. No validation check is removed or ignored.

Current execution passes all 64 actor/topic/encrypted-vector peer cases,
including four-hop convergence, all 145 network units (including both exact
frame boundaries), three independent Python/Rust vector tests, and actual
encrypted aggregate delivery with real XMSS/Reference-proof node admission.
Workspace/all-targets, both optimized lint presets, cargo sort and unchanged
dependency bans/sources checks pass. Audit passes with the existing policy
only. The base's separately executed four native node and 21 validator-store
cases are retained as base evidence, not recounted as new profile runs.

The clean standalone release at 737397bf89bc8f3672b12296ac6a21417349f57a
reports v8.4.0-rc.0-737397b, with SHA-256
115faead6103cbf57a91ccd6ec974b23a98e0ba58f06e438c24f7ef321dcf429.
The source/worktree remain fixed and clean through compilation; both BN/VC
help commands execute. RELEASE.json binds the retained executable and build
log. This is not a deployed network or independent-client finality run.
The change is published as draft [PR #27](https://github.com/jiayaoqijia/lighthouse/pull/27),
stacked on #26 after #24. Documentation commits do not relabel the tested
source or earlier base campaigns. This is fresh PQ genesis/datadirs only. Independent-client/public
finality, scale/soak, legacy database upgrades, SDK aggregate scheduled-leaf
binding and native PROOF/EIP-8288 composition remain unqualified.

## SDK packaging follow-up

This profile executes the complete-source packaging check at source 1e2b69162:
original locked metadata and prover compilation pass offline before and after
archive relocation. All 4,096 SDK Git tree files are retained and checked, with
907 ordinary dependency directories. Packaging inputs and all Cargo manifests
are byte-identical to WOOF e6aebcb98. The shared evidence in
../pq-waggle/SOURCE_PACKAGING.json identifies the actual executed profile,
lockfile, helper, SDK and log hashes; it does not count another transport run.
The focused workflow's ripgrep prerequisite is fixed. Hosted Linux packaging
and transport jobs remain pending, and legacy-state/Lockbud failures remain
explicit. No release binary is relabeled by these tooling/documentation edits.
