# syntax=docker/dockerfile:1@sha256:572cebbc2b15e6f84c077742952674889cb63cd5e9b80abdffcbe587b6f19183
FROM lighthouse:pq022-native-builder-response-bounds
WORKDIR /lighthouse
COPY . .
ARG SOURCE_REVISION
ENV LIGHTHOUSE_SOURCE_REVISION=$SOURCE_REVISION
RUN --mount=type=cache,target=/usr/local/cargo/registry --mount=type=cache,id=lighthouse-git,target=/usr/local/cargo/git --mount=type=cache,id=lighthouse-target-cgu1,target=/lighthouse/target,sharing=locked <<'SH'
set -eu
trap 'status=$?; if [ "$status" -ne 0 ]; then tail -n 70 /qualification/*.log; fi; exit "$status"' EXIT
mkdir -p /qualification
find . -path ./refs -prune -o -path ./target -prune -o -path ./.git -prune -o -type f \( -name '*.rs' -o -name Cargo.toml -o -name Cargo.lock \) -exec touch {} +
cargo check --locked --release --tests -p http_api -p eth2 -p warp_utils -p state_processing --features types/portable,spec-minimal --message-format=short > /qualification/check.log 2>&1
tail -3 /qualification/check.log
cargo test --locked --release -p types --test types_tests pq022_schema --features portable,spec-minimal --message-format=short -- --test-threads=1 > /qualification/schema.log 2>&1
tail -4 /qualification/schema.log
cargo test --locked --release -p state_processing --lib private_8288_profile_tests --features types/portable,spec-minimal --message-format=short -- --test-threads=1 > /qualification/transport.log 2>&1
tail -4 /qualification/transport.log
cargo test --locked --release -p http_api --features types/portable,spec-minimal --test bn_http_api_spec_minimal_tests native_builder_inputs_http_uses_real_preferences_and_reports_inactive_registration --message-format=short -- --nocapture --test-threads=1 > /qualification/publication.log 2>&1
tail -4 /qualification/publication.log
SH
