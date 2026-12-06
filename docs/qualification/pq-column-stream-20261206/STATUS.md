# Merged-mainline column flow-control correction

The CL31 PR head passed its 38 applicable checks. Its exact merged commit
68331f395de2604118c6e0215eacc66b557d9f3a then failed debug-tests-ubuntu: the
original Gloas TCP regression stopped at 2,706 of 4,096 chunks. The full job ran
1,579 tests, with 1,578 passes, one failure and nine pre-existing skips. The
original failed logs remain retained; rerunning that job is not a source fix.

A native Linux ARM64 reproduction adds only a six-millisecond application read
delay to the complete original workload. The old handler truncates at 1,770 of
4,096 chunks. Diagnostic tracing shows its peer expiring an inbound request
after 10.023593088 seconds, with 2,326 queued responses and a busy send. The
requester continues consuming buffered valid chunks before seeing truncated EOF.

The pinned libp2p connection polls handler notifications before its multiplexer.
Continuously ready decoded responses can postpone flushing receive-window
updates. The correction retains one response notification and yields Pending
once, waking the connection; its next poll delivers the same event before
other notifications. This lets the multiplexer progress under read backpressure.
The ten-second response timeout, stream limits, idle-stream reclamation, wire
codecs, peer-scoring rules and every original expected payload/root remain.

Source b2ba3f3ae6a9b1ca02e24fffa57ae3829af4976a passes native Linux ARM64 release
cargo check, all 30 default network integration tests including both new full
4,096-chunk slow-reader regressions, and all 150 network-library tests. The same
two pre-existing optional integration harnesses remain ignored by the default
network integration target; no skip or retry setting was added. Production
image rollout and final hosted checks are still being followed.

The live private PQ genesis, every consensus key and complete signing history
remain retained. EL189 is merged at fd6f2a7bb804903ffb11c7d92edbdb16a747353a;
both its submitted head and merged-mainline head have all 16 checks successful.
The original devnet results remain historical evidence rather than being
relabeled with this newer CL source.
