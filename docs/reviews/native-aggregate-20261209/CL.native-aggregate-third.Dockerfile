# syntax=docker/dockerfile:1@sha256:572cebbc2b15e6f84c077742952674889cb63cd5e9b80abdffcbe587b6f19183
FROM lighthouse:pq022-native-aggregate-second
WORKDIR /lighthouse
COPY . .
ARG SOURCE_REVISION
ENV LIGHTHOUSE_SOURCE_REVISION=$SOURCE_REVISION
RUN --mount=type=cache,target=/usr/local/cargo/registry --mount=type=cache,id=lighthouse-git,target=/usr/local/cargo/git --mount=type=cache,id=lighthouse-target-cgu1,target=/lighthouse/target,sharing=locked <<'SH'
set -eu
trap 'status=$?; if [ "$status" -ne 0 ]; then tail -n 70 /qualification-native-aggregate/*.log; fi; exit "$status"' EXIT
find . -path ./refs -prune -o -path ./target -prune -o -path ./.git -prune -o -type f \( -name '*.rs' -o -name Cargo.toml -o -name Cargo.lock \) -exec touch {} +
cargo check --locked --release --tests -p lighthouse -p lcli -p http_api -p eth2 -p lighthouse_validator_store -p validator_services --features lighthouse/portable,lighthouse/spec-minimal,lcli/portable,http_api/spec-minimal,types/portable --message-format=short > /qualification-native-aggregate/aggregate-check.log 2>&1
tail -3 /qualification-native-aggregate/aggregate-check.log
cargo clippy --locked --release --tests -p eth2 -p lighthouse_validator_store -p validator_services --features types/portable,spec-minimal --message-format=short -- -D clippy::fn_to_numeric_cast_any -D clippy::manual_let_else -D clippy::large_stack_frames -D clippy::disallowed_methods -D warnings -A clippy::derive_partial_eq_without_eq -A clippy::upper-case-acronyms -A clippy::vec-init-then-push -A clippy::question-mark -A clippy::uninlined-format-args -A clippy::enum_variant_names > /qualification-native-aggregate/clippy.log 2>&1
tail -3 /qualification-native-aggregate/clippy.log
cargo test --locked --release -p eth2 --lib --features types/portable,types/spec-minimal --message-format=short -- --test-threads=1 > /qualification-native-aggregate/aggregate-client.log 2>&1
tail -4 /qualification-native-aggregate/aggregate-client.log
cargo test --locked --release -p validator_services --lib --features types/portable,types/spec-minimal --message-format=short -- --test-threads=1 > /qualification-native-aggregate/aggregate-services.log 2>&1
tail -4 /qualification-native-aggregate/aggregate-services.log
cargo test --locked --release -p lighthouse_validator_store --lib --features types/portable --message-format=short -- --nocapture --test-threads=1 > /qualification-native-aggregate/store.log 2>&1
tail -4 /qualification-native-aggregate/store.log
cargo test --locked --release -p types --test types_tests --features portable,spec-minimal --message-format=short -- --test-threads=1 > /qualification-native-aggregate/types.log 2>&1
tail -4 /qualification-native-aggregate/types.log
cargo test --locked --release -p http_api --features types/portable,spec-minimal --test bn_http_api_spec_minimal_tests --message-format=short -- --nocapture --test-threads=1 > /qualification-native-aggregate/http.log 2>&1
tail -4 /qualification-native-aggregate/http.log
cargo test --locked --release -p beacon_chain --features types/portable,spec-minimal --test pq --message-format=short -- --test-threads=1 > /qualification-native-aggregate/legacy-pq.log 2>&1
tail -4 /qualification-native-aggregate/legacy-pq.log
cargo test --locked --release -p beacon_chain --features types/portable,spec-minimal --test current_activation --message-format=short -- --test-threads=1 > /qualification-native-aggregate/legacy-current.log 2>&1
tail -4 /qualification-native-aggregate/legacy-current.log
SH
