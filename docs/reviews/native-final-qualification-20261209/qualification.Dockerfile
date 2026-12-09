# syntax=docker/dockerfile:1@sha256:572cebbc2b15e6f84c077742952674889cb63cd5e9b80abdffcbe587b6f19183
FROM lighthouse:pq022-native-gossip-completion-qualified AS gitseed
FROM gitseed
ENV CARGO_NET_OFFLINE=false
WORKDIR /lighthouse
COPY . .
ARG SOURCE_REVISION
ENV LIGHTHOUSE_SOURCE_REVISION=$SOURCE_REVISION
RUN --mount=type=bind,from=gitseed,source=/usr/local/cargo/git,target=/seed-git,readonly --mount=type=cache,target=/usr/local/cargo/registry --mount=type=cache,id=lighthouse-git,target=/usr/local/cargo/git --mount=type=cache,id=lighthouse-target-cgu1,target=/lighthouse/target,sharing=locked <<'SH'
set -eu
cp -an /seed-git/. /usr/local/cargo/git/
mkdir -p /qualification-native-gossip-completion-final
trap 'status=$?; if [ "$status" -ne 0 ]; then tail -n 70 /qualification-native-gossip-completion-final/*.log; fi; exit "$status"' EXIT
find . -path ./refs -prune -o -path ./target -prune -o -path ./.git -prune -o -type f \( -name '*.rs' -o -name Cargo.toml -o -name Cargo.lock \) -exec touch {} +
cargo check --locked --release --tests -p lighthouse -p lcli -p http_api -p network --features lighthouse/portable,lighthouse/spec-minimal,lcli/portable,http_api/spec-minimal,network/spec-minimal,types/portable --message-format=short > /qualification-native-gossip-completion-final/check.log 2>&1
tail -3 /qualification-native-gossip-completion-final/check.log
cargo clippy --locked --release --tests -p network --features types/portable,spec-minimal --message-format=short -- -D clippy::fn_to_numeric_cast_any -D clippy::manual_let_else -D clippy::large_stack_frames -D clippy::disallowed_methods -D warnings -A clippy::derive_partial_eq_without_eq -A clippy::upper-case-acronyms -A clippy::vec-init-then-push -A clippy::question-mark -A clippy::uninlined-format-args -A clippy::enum_variant_names > /qualification-native-gossip-completion-final/clippy.log 2>&1
tail -3 /qualification-native-gossip-completion-final/clippy.log
cargo test --locked --release -p types --test types_tests --features portable,spec-minimal --message-format=short -- --test-threads=1 > /qualification-native-gossip-completion-final/types.log 2>&1
tail -4 /qualification-native-gossip-completion-final/types.log
cargo test --locked --release -p state_processing --lib --features types/portable,spec-minimal --message-format=short -- --test-threads=1 > /qualification-native-gossip-completion-final/state-processing.log 2>&1
tail -5 /qualification-native-gossip-completion-final/state-processing.log
cargo test --locked --release -p eth2 --lib --features types/portable,spec-minimal --message-format=short -- --test-threads=1 > /qualification-native-gossip-completion-final/eth2.log 2>&1
tail -5 /qualification-native-gossip-completion-final/eth2.log
cargo test --locked --release -p network --lib --features types/portable,spec-minimal --message-format=short current_envelope_tests -- --nocapture --test-threads=1 > /qualification-native-gossip-completion-final/native-real.log 2>&1
tail -5 /qualification-native-gossip-completion-final/native-real.log
cargo test --locked --release -p network --lib --features types/portable,spec-minimal --message-format=short crypto_on -- --test-threads=1 > /qualification-native-gossip-completion-final/crypto-on.log 2>&1
tail -5 /qualification-native-gossip-completion-final/crypto-on.log
cargo test --locked --release -p network --lib --features types/portable,spec-minimal,fake_crypto --message-format=short -- --test-threads=1 > /qualification-native-gossip-completion-final/network.log 2>&1
tail -5 /qualification-native-gossip-completion-final/network.log
cargo test --locked --release -p network --lib --features types/portable,fake_crypto --message-format=short -- --test-threads=1 > /qualification-native-gossip-completion-final/network-mainnet.log 2>&1
tail -5 /qualification-native-gossip-completion-final/network-mainnet.log
cargo test --locked --release -p http_api --features types/portable,spec-minimal --test bn_http_api_spec_minimal_tests --message-format=short -- --nocapture --test-threads=1 > /qualification-native-gossip-completion-final/http.log 2>&1
tail -4 /qualification-native-gossip-completion-final/http.log
cargo test --locked --release -p beacon_chain --features types/portable,spec-minimal --test pq --message-format=short -- --test-threads=1 > /qualification-native-gossip-completion-final/legacy-pq.log 2>&1
tail -4 /qualification-native-gossip-completion-final/legacy-pq.log
cargo test --locked --release -p beacon_chain --features types/portable,spec-minimal --test current_activation --message-format=short -- --test-threads=1 > /qualification-native-gossip-completion-final/legacy-current.log 2>&1
tail -4 /qualification-native-gossip-completion-final/legacy-current.log
SH
