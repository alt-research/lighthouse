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
- [ ] Pass local builds, check/lint, affected execution-layer tests and the existing network matrix without new exclusions or root edits.
- [ ] Preserve the completed source20f network recovery evidence before recording a new-source retained upgrade and fresh PQ finality.
- [ ] Build with controlled observer/explorer maintenance so live producers keep their complete histories and avoid the reproduced concurrent-build memory pressure.
- [ ] Update the existing English PR and require every applicable final-head hosted check before formal review.

The existing official-composition EL process campaign and source20f private
network acceptance remain separate successful observations. This bridge change
does not add official public-Gloas FRAMES_ENABLED activation or claim external
client interoperability.
