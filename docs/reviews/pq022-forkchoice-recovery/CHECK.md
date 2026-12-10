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

- [x] Record failing jobs and preserve their diagnostics at the submitted head.
- [x] Restore complete native SDK022 EF harness dispatch without dropping original authentication or requests.
- [x] Sort the two reported manifests without changing dependency versions.
- [x] Repair the bounded-bitlist signer fixture while asserting the same aggregate root and participating bits.
- [x] Regenerate the VC CLI reference and repeat the help consistency check.
- [x] Add mainnet/minimal file-loader regressions using unchanged independent fixture bytes and roots; reject retained SDK022 transitions.
- [x] Run the complete workspace check with the declared Rust 1.99.1 MSRV.
- [x] Run both new EF regressions, the real aggregate signer regression, and all ten unchanged native schema/vector tests.
- [x] Run complete mainnet/minimal workspace Clippy, including tests and benches, with Rust 1.100.1 and the unchanged lint rules.
- [x] Recheck the final code with Rust 1.99.1 and match all 13 changed Rust/Cargo inputs against the independently built source.
- [x] Run the existing SDK022 XMSS known-answer, mutation, root and cache tests after the Clippy-only test rewrite.
- [x] Commit and push the CI repairs to PR #35 without skipping tests or changing expected roots.
