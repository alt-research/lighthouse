# Native fork-choice shutdown and recovery

- [x] Freeze the failed network, original stopped snapshot and advanced signing histories/fences.
- [x] Confirm both live heads were62, while CL2's persisted fork choice lacks roots59/62.
- [x] Recover original file logs: CL2 timed out at the runtime's15-second shutdown limit during native proving, without the final persistence log.
- [ ] Reproduce stale disk fork choice while a blocking proof owner retains the live chain.
- [ ] Persist explicitly during orderly application shutdown, before runtime teardown, and surface persistence failures.
- [ ] Preserve existing schemas, IL verdicts, native/BLS behavior and all signing/fence data.
- [ ] Add disk round-trip and shutdown failure regressions without changing expected roots.
- [ ] Run cargo check, formatting and relevant regression suites with existing hooks enabled.
- [ ] Build the shipping image from the committed source and record its exact identity.
- [ ] Re-run our complete private native devnet workload, local verification, PTC/builder/Dora and retained recovery acceptance.
- [ ] Publish a separate English PR without waiting for CI or merging it.
