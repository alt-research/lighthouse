# syntax=docker/dockerfile:1@sha256:572cebbc2b15e6f84c077742952674889cb63cd5e9b80abdffcbe587b6f19183
FROM lighthouse:pq022-native-envelope-qualified
WORKDIR /lighthouse
COPY . .
ARG SOURCE_REVISION
ENV LIGHTHOUSE_SOURCE_REVISION=$SOURCE_REVISION
RUN --mount=type=cache,target=/usr/local/cargo/registry --mount=type=cache,id=lighthouse-git,target=/usr/local/cargo/git --mount=type=cache,id=lighthouse-target-cgu1,target=/lighthouse/target,sharing=locked <<'SH'
set -eu
trap 'status=$?; if [ "$status" -ne 0 ]; then tail -n 70 /qualification-native-aggregate/*.log; fi; exit "$status"' EXIT
mkdir -p /qualification-native-aggregate
find . -path ./refs -prune -o -path ./target -prune -o -path ./.git -prune -o -type f \( -name '*.rs' -o -name Cargo.toml -o -name Cargo.lock \) -exec touch {} +
cargo check --locked --release --tests -p lighthouse -p lcli -p http_api -p eth2 -p lighthouse_validator_store -p validator_services --features lighthouse/portable,lighthouse/spec-minimal,lcli/portable,http_api/spec-minimal,types/portable --message-format=short > /qualification-native-aggregate/aggregate-check.log 2>&1
tail -3 /qualification-native-aggregate/aggregate-check.log
cargo test --locked --release -p eth2 --lib --features types/portable,types/spec-minimal --message-format=short -- --test-threads=1 > /qualification-native-aggregate/aggregate-client.log 2>&1
tail -4 /qualification-native-aggregate/aggregate-client.log
cargo test --locked --release -p lighthouse_validator_store --lib native_aggregate_api_input --features types/portable --message-format=short -- --nocapture --test-threads=1 > /qualification-native-aggregate/aggregate-signer.log 2>&1
tail -5 /qualification-native-aggregate/aggregate-signer.log
cargo test --locked --release -p validator_services --lib --features types/portable,types/spec-minimal --message-format=short -- --test-threads=1 > /qualification-native-aggregate/aggregate-services.log 2>&1
tail -4 /qualification-native-aggregate/aggregate-services.log
SH
