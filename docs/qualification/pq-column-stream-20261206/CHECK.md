# Complete chunked column stream qualification

- [x] Preserve CL31 and all previous PQ, compatibility, Heze and transport implementations.
- [x] Capture merged-mainline failure: original 4,096-chunk Gloas TCP response ends at 2,706 chunks in debug CI.
- [ ] Read the current Req/Resp and column protocol rules; identify the actual truncation cause.
- [ ] Reproduce with the unchanged workload and immutable expected data; retain failing logs.
- [ ] Fix the cause without extending protocol deadlines, reducing chunks, skipping tests or changing roots.
- [ ] Run cargo check and relevant debug/release transport tests; follow all exact-head hosted checks.
- [ ] Preserve complete live signer histories and normally merge the fix into eth2030.
