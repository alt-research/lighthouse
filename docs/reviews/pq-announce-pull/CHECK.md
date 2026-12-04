# WOOF announce/pull profile

Base: the final yq-derived WOOF branch, qualified release source 3416d3c9e.
Authority: EIP-8529 d8b7046df4a344907247bcc3c0c5fd82834cbf41.
Selected profile: sigp/lighthouse@8b92b895b17b2a9f7054a95ce77bb8800692b677.

- [ ] Merge the selected zero push-phase/request-delay profile without weakening sender, chunk, proof or framing guards.
- [ ] Exercise immediate requests, announcement-only relays, publisher pushes, quotas, reconnect and multi-hop convergence.
- [ ] Run actual encrypted XMSS/Reference-proof admission, independent vectors and framed boundary cases.
- [ ] Run workspace/all-target, optimized lint, formatting, dependency policy and audit checks.
- [ ] Build and execute a clean fixed-revision release; retain exact source/log/artifact identities.
- [ ] Submit an English stacked PR and update the cross-repository merge plan.
- [ ] Keep public/independent-client finality, legacy upgrades, SDK leaf binding and separate native PROOF/8288 gates explicit.
