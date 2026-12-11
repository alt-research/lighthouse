# GAR image workflow

The workflow builds the repository's PQ image for Linux/amd64, loads it into
Docker, checks its revision label and executable startup, and only then
authenticates to Google Cloud and pushes that same tested image. Published images
are pulled back by digest and their revision labels are checked again.

Source checkout uses `source/`. The cloud authentication action runs after the
build/cache export and writes outside that directory. This also protects builds
of older tags whose Docker ignore files have not been updated.

## First run on the release branch

While this file is absent from the repository's default branch, push a commit
containing the workflow to `ci/gar-image-pq8288`. That branch push registers the
workflow and performs a complete build and smoke test with **no registry push or
cloud authentication**. Once registered, use the GitHub CLI with the workflow
branch selected explicitly:

```sh
gh workflow run gar-image.yml --repo alt-research/lighthouse \
  --ref ci/gar-image-pq8288 \
  -f ref=pq8288-devnet-20261209-rc2 -F publish=false
```

Use `-F publish=true` to publish the tested source. Omit `ref` to build the
selected workflow branch. Use the feature branch's name with `--ref` after
merging this workflow into that branch. The web UI's Run workflow button is
available only when the workflow is also present on the default branch.
The existing RC tags do not need to be changed or recreated.

## Publication settings

Before using `publish=true` or pushing a new `pq8288-devnet-*` tag, configure
these repository secrets (or organization secrets available to this repo).
Secrets keep the values masked in public run logs:

- `GAR_IMAGE`: full repository-specific image path,
  `REGION-docker.pkg.dev/PROJECT/REPOSITORY/IMAGE`.
- `GCP_WORKLOAD_IDENTITY_PROVIDER`: full Workload Identity provider resource.
- `GCP_ARTIFACT_WRITER_SERVICE_ACCOUNT`: service account allowed to push and pull
  the configured Artifact Registry repository.

The Workload Identity trust policy must admit the selected workflow branch
and/or release tag. Missing settings fail before the expensive build. No
long-lived Google Cloud key is required.

Review-evidence-only changes under `docs/reviews/` do not retrigger branch
image builds. Tag pushes publish automatically. Manual dispatch defaults to publication;
`publish=false` always selects build-only validation, including when the selected
workflow ref is a tag. Each push receives the source ref name (slashes replaced
with hyphens), a short SHA tag, and the full source SHA tag.

## Regression checks

```sh
python3 -m pip install PyYAML==6.0.2
python3 .github/scripts/test_gar_image.py
actionlint .github/workflows/gar-image.yml
```

A separate read-only validation job runs the regression checks against the
workflow revision, rather than the potentially older source chosen by `ref`.
