# Native fork-choice shutdown and recovery

- [x] Freeze the failed network, original stopped snapshot and advanced signing histories/fences.
- [x] Confirm both live heads were 62, while CL2's persisted fork choice lacks roots 59/62.
- [x] Recover original file logs: CL2 timed out at the runtime's 15-second shutdown limit during native proving, without the final persistence log.
- [x] Reproduce stale disk fork choice while a blocking proof owner retains the live chain.
- [x] Persist explicitly during orderly application shutdown, before runtime teardown, and surface persistence failures.
- [x] Preserve existing schemas, IL verdicts, native/BLS behavior and all signing/fence data.
- [x] Add disk round-trip and shutdown failure regressions without changing expected roots.
- [x] Run cargo check, formatting and relevant regression suites with existing hooks enabled.
- [x] Build the shipping image from the committed source and record its exact identity.
- [x] Re-run our complete private native devnet workload, local verification, PTC/builder/Dora and retained recovery acceptance.
- [x] Publish a separate English PR without waiting for CI or merging it: [#35](https://github.com/alt-research/lighthouse/pull/35).

## CI follow-up

- [ ] Record failing jobs and preserve their diagnostics at the submitted head.
- [ ] Restore complete native SDK022 EF harness dispatch without dropping original authentication or requests.
- [ ] Sort only the two reported manifests, keeping dependency versions and the lockfile unchanged.
- [ ] Add targeted schema/dispatch regressions and run workspace/MSRV/Clippy checks appropriate to the failures.
- [ ] Commit and push the CI repairs to PR #35 without skipping tests or changing expected roots.
