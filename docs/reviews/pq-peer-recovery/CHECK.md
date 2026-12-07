# PQ fork recovery checklist

- [x] Preserve the retained devnet, all signing histories, failed coordinator observations and peer-score diagnostics.
- [x] Recheck EIP-8529 PR12792 at d8b7046df4a344907247bcc3c0c5fd82834cbf41 (still open). Its message rejection is mandatory; peer penalties are SHOULD.
- [x] Add a regression for ineligible announcements under fork-dependent committees, with no tracking or downloads.
- [x] Keep rejection and all cryptographic, duplicate-ID, chunk, timeout and resource checks unchanged; scope the peer-score exception to prolonged nonfinality.
- [x] Pass cargo check, formatting, lint, 70 real-crypto transport tests and all 735 existing project network matrix executions without changing expected roots, exclusions or deadlines.
- [x] Build the actual native SDK image and recover the retained network with preserved histories and fresh common finality.
- [x] Fix latest keyed PROOF commitment parsing, preserve original vectors/roots and fork gates, and pass all 62 execution-layer tests plus a fresh 735/70 network/real-crypto rerun.
- [x] Qualify final runtime source d89649cca through retained CL/VC-only upgrade, fresh common finality 934 and independent audit at epoch 940; keep all EL processes and every prior signing reservation intact.
- [x] Record evidence and publish English draft PR34 to the user's eth2030 branch.

Formal review requires every applicable hosted check passing on the final PR head. The existing public-network checkpoint job requires the `syncing` label; no test or workflow condition was changed here. `RESULTS.json` records sources, full local commands/log digests, actual retained recovery and preserved failed attempts.
