# syntax=docker/dockerfile:1@sha256:572cebbc2b15e6f84c077742952674889cb63cd5e9b80abdffcbe587b6f19183
FROM lighthouse:pq022-native-builder-journal-binding-lcli
WORKDIR /lighthouse
COPY --exclude=.git . .
RUN printf '%s\n' '701152889d4a1dcaacb5ce4959a77047c97170f8c6fee13aa2182ff6b57d4520  validator_client/slashing_protection/src/lib.rs' 'b80e39f6643de0f89de1750fd163ba0f5c4c6e9ee95e6371c8403cda30099efd  validator_client/slashing_protection/src/xmss_signer_v022.rs' '9d061a9cb5ea0a6c0dfc450564a80acf62756515ac7e496b04800cdbc31ba57c  validator_client/slashing_protection/src/xmss_builder_journal_v022.rs' 'e00c72c8b7e38264ecc861849aa483916351e88fe43952acb1af92f3ef2cc413  validator_client/slashing_protection/src/xmss_builder_journal_v022/tests.rs' | sha256sum --check
ARG SOURCE_EPOCH
RUN --mount=type=cache,target=/usr/local/cargo/registry --mount=type=cache,id=lighthouse-target-cgu1,target=/lighthouse/target,sharing=locked test -n "$SOURCE_EPOCH" && find . -path ./refs -prune -o -path ./target -prune -o -path ./.git -prune -o -type f \( -name '*.rs' -o -name Cargo.toml -o -name Cargo.lock \) -exec touch {} + && cargo check --locked --release -p lighthouse -p lcli --features portable,spec-minimal --message-format=short && cargo test --locked --release -p slashing_protection --lib --features types/portable --message-format=short
