# WOOF transport integration

Base: yq-derived PQ baseline with validated release source 68229237e.
Waggle source: sigp/lighthouse@54ccb90be1fe8e73de68ab1f0eec5dd5f81b3da2.
Announce/pull source: sigp/lighthouse@8b92b895b17b2a9f7054a95ce77bb8800692b677.
EIP-8529 draft: kamilsa/EIPs@562417d2886dd49c24baaf282775f8cdc0d768b1.

- [x] Read all 391 EIP-8529 lines and the revised official three-network plan.
- [ ] Merge WOOF while retaining yq state/recovery guards and the validated baseline.
- [ ] Unify Waggle and retained libp2p sources; resolve all compiler conflicts.
- [ ] Independently verify chunk/SSZ/signature roots and malformed-input limits.
- [ ] Exercise actual encrypted peers, tracking/quotas, timeout, metadata and proof admission.
- [ ] Validate both selected push/request parameter profiles.
- [ ] Run full/all-target checks, optimized lint presets, focused node/crypto tests.
- [ ] Build exact clean revisions and submit English stacked PRs.
- [ ] Record public-network/independent-client/legacy/leaf-binding gates separately.
