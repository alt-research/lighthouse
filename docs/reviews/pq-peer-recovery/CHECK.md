# PQ fork recovery checklist

- [x] Preserve the retained devnet, all signing histories, failed coordinator observations and peer-score diagnostics.
- [x] Recheck EIP-8529 PR12792 at d8b7046df4a344907247bcc3c0c5fd82834cbf41 (still open). Its message rejection is mandatory; peer penalties are SHOULD.
- [ ] Add a regression for ineligible announcements under fork-dependent committees, with no tracking or downloads.
- [ ] Keep rejection and all cryptographic, duplicate-ID, chunk, timeout and resource checks unchanged; scope the peer-score exception to prolonged nonfinality.
- [ ] Run cargo check, affected tests, formatting, lint and required hosted checks without skipping tests or changing expected roots.
- [ ] Build the actual native SDK image and recover the retained network with preserved histories and fresh common finality.
- [ ] Record evidence and submit an English PR to the user's eth2030 branch; require all applicable CI green before formal review.
