# Complete chunked column stream qualification

- [x] Preserve CL31 and all previous PQ, compatibility, Heze and transport implementations.
- [x] Capture the merged-mainline failure: the original 4,096-chunk Gloas TCP response ends at 2,706 chunks in debug CI.
- [x] Read Req/Resp and column protocol rules and the pinned libp2p connection poll order.
- [x] Reproduce truncation with a six-millisecond application read delay and all 4,096 unchanged payloads; retain failing logs.
- [x] Yield response notifications once so the multiplexer can flush receive-window updates; preserve all protocol deadlines and idle-stream reclamation.
- [x] Pass native Linux ARM64 cargo check, both complete slow-reader regressions, all default network integration cases and 150 library tests.
- [ ] Finish the production image and retained-history live rollout.
- [ ] Pass final exact-head hosted checks and normally merge into eth2030.

The two pre-existing optional integration harnesses remain separately declared:
OTLP metrics export and pinned independent Lodestar tooling. No ignore, retry,
filter, timeout, response count, expected data or expected root was changed.
