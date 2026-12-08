ARG SOURCE_REVISION
FROM rust:1.99.1-bookworm AS builder
ARG SOURCE_REVISION
RUN apt-get update && apt-get -y upgrade && apt-get install -y cmake libclang-dev clang
ARG FEATURES
ARG LCLI_FEATURES=portable
ARG PROFILE=release
ARG CARGO_USE_GIT_CLI=true
ARG CARGO_BUILD_JOBS=2
# Isolate targets compiled before the CPU-tier codegen policy change.
ARG TARGET_CACHE_ID=lighthouse-target-cgu1
ENV LIGHTHOUSE_SOURCE_REVISION=$SOURCE_REVISION
ENV FEATURES=$FEATURES
ENV PROFILE=$PROFILE
ENV CARGO_NET_GIT_FETCH_WITH_CLI=$CARGO_USE_GIT_CLI
ENV CARGO_INCREMENTAL=1
ENV CARGO_BUILD_JOBS=$CARGO_BUILD_JOBS

WORKDIR /lighthouse
COPY . .
# Persist the registry and target file across builds. See: https://docs.docker.com/build/cache/optimize/#use-cache-mounts
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,id=lighthouse-git,target=/usr/local/cargo/git \
    --mount=type=cache,id=${TARGET_CACHE_ID},target=/lighthouse/target,sharing=locked \
    find . -path ./refs -prune -o -path ./target -prune -o -path ./.git -prune -o \
      -type f \( -name '*.rs' -o -name Cargo.toml -o -name Cargo.lock \) -exec touch {} + \
    && make install \
    && make install-lcli FEATURES="$LCLI_FEATURES" \
    && printf '%s\n' "${SOURCE_REVISION:-unknown}" > /lighthouse/source-revision

FROM ubuntu:24.04
ARG SOURCE_REVISION
LABEL org.opencontainers.image.revision=$SOURCE_REVISION
RUN apt-get update && apt-get -y upgrade && apt-get install -y --no-install-recommends \
  libssl-dev \
  ca-certificates \
  && apt-get clean \
  && rm -rf /var/lib/apt/lists/*
COPY --from=builder /usr/local/cargo/bin/lighthouse /usr/local/bin/lighthouse
COPY --from=builder /usr/local/cargo/bin/lcli /usr/local/bin/lcli
COPY --from=builder /lighthouse/scripts/local_testnet/pq-genesis/lighthouse-pq-bn /usr/local/bin/lighthouse-pq-bn
COPY --from=builder /lighthouse/leanvm-revision /usr/local/share/lighthouse/leanvm-revision
COPY --from=builder /lighthouse/leanvm-revision-v022 /usr/local/share/lighthouse/leanvm-revision-v022
COPY --from=builder /lighthouse/source-revision /usr/local/share/lighthouse/source-revision
