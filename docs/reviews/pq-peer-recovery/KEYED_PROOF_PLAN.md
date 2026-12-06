# Keyed PROOF payload bridge

Final cross-layer inspection found that the CL Frame commitment reader expects
an integer nonce immediately after chain ID. The latest EIP-8250 composition
replaces it with a key list and sequence. Add structural decoding for that
replacement while preserving six-field PROOF, historical seven-field signature
lists and the historical keyed signature-list form. Execution authorization and
profile activation remain the EL's responsibility; existing fork gates remain.

Authority: merged EIPs PR12714 at 7188434ff8a816c192663fb8b150ae344ad52fa3,
author head 75fa26cc90d42dbb34e34fa69e7363ae7cc4c7e0, EIP-8250 blob
dbf71e94c81be44651f3b17efc2a55db3a6afd0b. Copy all seven original upstream
keyed hash vectors verbatim into a new fixture and independently derive their
actual-wire transaction trie roots using Python. Preserve all original fixtures
and expected roots. Check malformed/trailing/noncanonical wire and wrong blob
versions. Extend hosted bridge acceptance to require the new cases in addition
to every existing case.

- [x] Reproduce rejection of valid upstream keyed vectors under the old reader.
- [x] Add nonce-replacement structural parsing and independent vector/control coverage.
- [x] Pass local builds, check/lint, all 62 execution-layer tests, all 735 existing matrix executions and 70 real-crypto transport tests without new exclusions or root edits.
- [x] Preserve completed source 20f recovery evidence and qualify source d89649cca through a new retained upgrade, fresh common finality 934 and full SDK/receipt/trie/history audit at epoch 940.
- [x] Build with controlled observer/explorer maintenance: all seven producer/EL containers remain running and unchanged with no OOM; all prior signing histories survive the later CL/VC-only upgrade.
- [x] Update the existing English draft PR with final-source evidence and require every applicable final-head hosted check before formal review.

Final acceptance preserves all 265,054 pre-upgrade leaf/root reservations and
observes 268,395 reservations, 128 active unslashed validators, two peers on
every CL, no optimistic/offline state and unchanged SDK 17cb. The fresh signed
PQ block has a 161,480-byte native aggregate proof and 2,404-byte proposer
signature identically on all three peers. Complete signer backups contain 197
files each; no used key or genesis was initialized. The earlier qualification
is retained verbatim in `history/source-20f-accepted.json`.

The existing official-composition EL process campaign and source 20f private
network acceptance remain separate successful observations. This bridge change
does not add official public-Gloas FRAMES_ENABLED activation or claim external
client interoperability.
