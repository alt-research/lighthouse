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
Local application builds and hosted Linux/amd64 runs are pending. No successful
GAR publication is claimed. Repository-level publication variables are absent;
organization-level availability and live authentication will be checked by
publication preflight. No protocol or EIP behavior is changed.
