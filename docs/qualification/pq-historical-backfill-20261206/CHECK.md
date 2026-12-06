# PQ historical backfill checklist

- [x] Preserve the original observer databases, failed attempts and complete signing histories.
- [x] Reproduce checkpoint backfill repeatedly returning `UnsupportedPq` on the native current-profile network.
- [x] Review the pinned PQ specification: proposer/envelope signature domains, actual signature-carried leaf and historical scheduled-leaf profile.
- [x] Admit root-chained historical PQ blocks with real XMSS proposer and self-build envelope verification; preserve BLS verification and database durability ordering.
- [x] Cover valid current/historical PQ, corrupt signatures, unknown/mismatched keys, invalid root chains and atomic rejection before metadata advancement.
- [ ] Confirm nonempty native requests remain bound to their committed roots and survive full/pruned storage.
- [ ] Run local cargo check, relevant regression suites and native production build.
- [ ] Resume the same cold observer, backfill to genesis, reconstruct archive states and verify current nonoptimistic finality and original transaction history.
- [ ] Submit a separate PR targeting eth2030 after PR32, follow all applicable CI and normal merge gates.
