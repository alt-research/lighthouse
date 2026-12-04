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

A clean fixed-revision standalone release and English stacked PR are being
prepared. This is fresh PQ genesis/datadirs only. Independent-client/public
finality, scale/soak, legacy database upgrades, SDK aggregate scheduled-leaf
binding and native PROOF/EIP-8288 composition remain unqualified.
