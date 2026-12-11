## GAR image workflow repair (2026-12-10)

PR: https://github.com/alt-research/lighthouse/pull/37

The source checkout is isolated under `source/`; builds and maximum-mode cache
exports finish before cloud authentication. The exact loaded image receives
revision/startup smoke tests before any push. Registry publication subsequently
pushes that tested image, pulls its digest, and rechecks the source revision.

The PR branch now has a build-only push trigger to bootstrap workflow
registration before default-branch integration. Explicit manual dispatch
supports older source refs and a `publish=false` validation mode. The CLI and
default-branch UI requirements are documented in `.github/GAR_IMAGE.md`.

Validation so far: six local regression tests and actionlint v1.7.7 passed.
No successful
GAR publication is claimed. Repository-level publication variables are absent;
organization-level availability was checked by the live publication preflight
below. No protocol or EIP behavior is changed.

## Live validation

- Local build: cargo checks and full builds of both lighthouse (`spec-minimal,portable`) and lcli (`portable`) passed with Rust 1.99.1. Both built binaries executed `--version` successfully. Full builds used `CARGO_BUILD_JOBS=2 CARGO_PROFILE_DEV_DEBUG=0 CARGO_INCREMENTAL=0` after the default debug build exhausted local disk space. The compact build completed despite an optional rust-objcopy/libLLVM warning. Only the newly created worktree's build artifacts were cleaned afterwards to restore disk space.
- Six regression checks, actionlint v1.7.7, and syntax checks for all nine shell blocks passed.
- The first branch-push workflow registered successfully. An explicit CLI dispatch against `ci/gar-image-pq8288` with the old RC2 source and `publish=true` was accepted: https://github.com/alt-research/lighthouse/actions/runs/48555485672.
- That publication attempt stopped at preflight with `Set GAR_IMAGE before publishing`; no build, authentication, or registry write occurred in that run. Required cloud variables have been requested. Live GAR authentication and publication remain blocked on configuration.
- The exact common push/verify shell block passed against an isolated local registry using a small ARM64 fixture: three tags pushed, digest pulled, and revision label verified. Fixture digest: `sha256:c9f3ebceea4be13eb2cc1357234f1275b1d06971b2629e7257651a1eb476718c`. This validates shell publication mechanics, not GAR IAM or the application images. The test container, registry data volume, and fixture image tags were removed afterwards.
- Hosted Linux/amd64 application image build and smoke validation **passed** for source `c922b9715de4dc309ec446e45286fe2bed5bc66e`: https://github.com/alt-research/lighthouse/actions/runs/48556311532. Both lighthouse and lcli executed their version commands, the image architecture/revision matched, and the source-revision file matched the checkout. Build-only mode skipped cloud authentication and publication. Review-evidence-only commits do not retrigger branch builds, while tag pushes retain publication behavior.
- Live preflight logs confirm that all three required publication variables were empty in the workflow context, including organization-supplied values. Actual GAR authentication, push, and digest verification remain blocked on those values; successful publication is not claimed.

## Other repository checks

The existing test-suite workflow is not green: https://github.com/alt-research/lighthouse/actions/runs/48556326115. Its check-code/check-msrv jobs fail because EF-test matches omit `Pq022` variants (eight E0004 errors); cargo-sort also reports unsorted lighthouse/lcli dependencies. The application sources, Cargo manifests/lockfile, EF tests, and test-suite workflow are unchanged from the original PR head `b381031661c21552c980b03fd56cde5e1eedc9fb`. These inherited failures are separate from the GAR workflow validation; no full-suite success or merge readiness is claimed.
