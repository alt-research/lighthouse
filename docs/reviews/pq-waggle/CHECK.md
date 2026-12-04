# WOOF transport integration

Base: yq-derived PQ baseline with validated release source 68229237e.
Waggle source: sigp/lighthouse@54ccb90be1fe8e73de68ab1f0eec5dd5f81b3da2.
Announce/pull source: sigp/lighthouse@8b92b895b17b2a9f7054a95ce77bb8800692b677.
EIP-8529 draft: kamilsa/EIPs@d8b7046df4a344907247bcc3c0c5fd82834cbf41.

- [x] Read all 392 EIP-8529 lines and the revised official three-network plan.
- [x] Merge WOOF while retaining yq state/recovery guards and the validated baseline.
- [x] Unify Waggle and retained libp2p sources; resolve all compiler conflicts.
- [x] Independently verify chunk/SSZ/signature roots and malformed-input limits.
- [x] Exercise actual encrypted peers, tracking/quotas, timeout, metadata and proof admission.
- [x] Validate both selected push/request parameter profiles.
- [x] Run full/all-target checks, optimized lint presets, focused node/crypto tests.
- [x] Build exact clean revisions and submit English stacked PRs #26 and #27.
- [ ] Record public-network/independent-client/legacy/leaf-binding gates separately.

- [x] Recheck the 392-line d8b7046d draft and implement mandatory first sender-ID retention.
- [x] Reject ID rotation across pending verification, reconnect and aggregate deletion; preserve other peers and clean up expired ledgers.

- [x] Account for protobuf unsigned-varint framing and exercise the exact codec at and above the whole-frame boundary.
- [x] Add focused stacked-PR CI with named/nonzero executed-test checks.

- [x] Build the final framed-transport source from a clean fixed revision, verify embedded version/BN/VC CLI, and publish draft PR #26.
