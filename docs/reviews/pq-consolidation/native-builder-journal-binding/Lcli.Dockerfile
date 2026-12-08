# syntax=docker/dockerfile:1@sha256:572cebbc2b15e6f84c077742952674889cb63cd5e9b80abdffcbe587b6f19183
FROM lighthouse:pq022-native-builder-journal-binding
WORKDIR /lighthouse
COPY --exclude=.git . .
RUN printf '%s\n' 'd68a6d43cf81452337fc8fceccffbd7942dce373147b37ec48479f0730540779  validator_client/slashing_protection/src/lib.rs' '37b1386fa9184efc672fadcd373678a24973ac2d1087c68e0469a6c5029419ed  validator_client/slashing_protection/src/slashing_database.rs' 'ac2b4053d2e0a44962b2fb2451225c1855fe1721471fe7900b6dbe7a14dd81e2  validator_client/slashing_protection/src/xmss_counter_v022.rs' 'c1345f9b8856396ea1bb07bc75e16cc2f1203f8f9e03904a572278905e376d2a  validator_client/slashing_protection/src/xmss_signer_v022.rs' '86b1e8ed9b4a1b92fa352d283845578265895f1d989dda67d1bb1348798bc4d8  lcli/src/generate_bootnode_enr.rs' 'ae64431180d756876274747773a107218cf39ad1643947050eb38c2bc36c822a  lcli/src/main.rs' | sha256sum --check
ARG SOURCE_EPOCH
RUN --mount=type=cache,target=/usr/local/cargo/registry --mount=type=cache,id=lighthouse-target-cgu1,target=/lighthouse/target,sharing=locked test -n "$SOURCE_EPOCH" && find . -path ./refs -prune -o -path ./target -prune -o -path ./.git -prune -o -type f \( -name '*.rs' -o -name Cargo.toml -o -name Cargo.lock \) -exec touch {} + && cargo test --locked --release -p lcli --features portable --bin lcli --message-format=short
