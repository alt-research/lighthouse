# WOOF announce/pull profile

Base: the final yq-derived WOOF branch, qualified release source 3416d3c9e.
Authority: EIP-8529 d8b7046df4a344907247bcc3c0c5fd82834cbf41.
Selected profile: sigp/lighthouse@8b92b895b17b2a9f7054a95ce77bb8800692b677.

- [x] Merge the selected zero push-phase/request-delay profile without weakening sender, chunk, proof or framing guards.
- [x] Exercise immediate requests, announcement-only relays, publisher pushes, quotas, reconnect and multi-hop convergence.
- [x] Run actual encrypted XMSS/Reference-proof admission, independent vectors and framed boundary cases.
- [x] Run workspace/all-target, optimized lint, formatting, dependency policy and audit checks.
- [x] Build and execute a clean fixed-revision release; retain exact source/log/artifact identities.
- [x] Submit English stacked PR #27; the cross-repository merge plan is updated in ETH2030 #183.
- [x] Keep public/independent-client finality, legacy upgrades, SDK leaf binding and separate native PROOF/8288 gates explicit.
- [x] Execute complete pinned SDK packaging with the original lockfile and prover compilation before/after archive relocation.
- [ ] Complete new hosted Linux packaging and focused transport checks without waiving inherited legacy/analyzer failures.
