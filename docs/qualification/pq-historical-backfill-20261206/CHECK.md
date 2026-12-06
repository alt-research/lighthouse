# PQ historical backfill checklist

- [x] Preserve original observer databases, failed attempts and complete signing histories.
- [x] Reproduce native checkpoint backfill returning `UnsupportedPq`.
- [x] Review the pinned specification's proposer/envelope domains and signature-carried leaf, preserving the historical scheduled-leaf profile.
- [x] Verify root-chained PQ history with real XMSS and preserve BLS verification and durability ordering.
- [x] Cover both PQ profiles, full/pruned storage, corrupt signatures, missing/foreign keys, wrong historical leaves and invalid root chains before metadata advancement.
- [x] Commit and reveal nonempty native requests in valid fixtures; recover exact request/authentication bytes.
- [x] Pass release checks, strict Clippy, the complete nine-case PQ target, both eight-case BLS history groups and native production build.
- [x] Confirm the exact old runtime fails all four new regressions with `UnsupportedPq`.
- [x] Resume the same observer, backfill to genesis and reconstruct its complete archive.
- [x] Verify 109 historical roots, 71 native envelopes and all 144 original receipts across three peers.
- [x] Exercise a complete retained-history candidate restart, verify all 397 backup files/two signer databases, preserve every root and authenticate private discovery on all peers.
- [x] Publish PR33 targeting eth2030 with source-bound evidence; require all applicable CI before normal merge and verify its merge commit separately.
