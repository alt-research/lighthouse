# syntax=docker/dockerfile:1@sha256:572cebbc2b15e6f84c077742952674889cb63cd5e9b80abdffcbe587b6f19183
FROM lighthouse:pq022-native-builder-response-bounds
RUN --mount=type=cache,id=lighthouse-git,target=/cargo-git cp -a /usr/local/cargo/git/. /cargo-git/
