# Native fork-choice shutdown recovery

Base:1c850f9a4d4aa7723c816d41671c50cfc013f272, containing all deployed native SDK022
work and the eth2030 branch at8b0baeb29. The new branch preserves that complete
implementation rather than replacing it with the older eth2030 tip.

The original stopped snapshot's CL2 file log records native proposal improvement
work starting at20:11:57.903UTC, SIGINT at20:12:06.956 and no final persistence log.
Its container exited at20:12:21.985, matching the15-second runtime shutdown limit.
CL1 persisted and exited immediately. Both clients reported live head62 beforehand;
CL2's persisted fork-choice record lacks known roots59/62 and restarts at56.

`start_pq_aggregation` moves an `Arc<BeaconChain>` into each native blocking proof
closure. The runtime's bounded shutdown can abandon that closure before the
final destructor checkpoint. The application now retains its completed client,
signals shutdown, explicitly checkpoints on a blocking worker, and propagates
checkpoint failures as unsuccessful exit. The existing destructor remains a
fallback. The15-second runtime limit and all fork-choice schemas/rules remain.

Cargo check passed for the real Lighthouse binary. Disk round-trip regressions
with a retained blocking owner and poisoned-fork-choice rejection are building.
No existing test expectation, node data, signing history or fence was changed.
The failed restored network remains stopped; its used signing state is newer
than the original snapshot and must not be overwritten by it. CI waiting is waived.
