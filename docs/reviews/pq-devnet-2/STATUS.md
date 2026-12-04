# PQ integration status

December 4, 2026 (Asia/Shanghai). The user confirmed
`jiayaoqijia/lighthouse:eth2030` as the target fork. Its current head remains
`e021d1bb17c16579432aa402441c82ed375a93ef`; the selected upstream PQ head remains
`4c2f21662396fee06302040813aa53812b96e59c`.

All 22 textual conflict regions are resolved. The candidate retains the fork's
branch-relative Gloas proposal-state, invalid execution verdict, availability,
Heze/IL RPC, PTC fallback, self-build cache-provider, strict snapshot and signer
JSON behavior while adopting upstream PQ concrete types, duties and telemetry.
Locked libp2p integration `3bf763f9978627d96ef45f9902cd1fcaec103879` preserves
partial-peer repair and PQ accounting; its 195 gossip and four metrics tests pass.

`cargo +stable check --workspace` and `cargo +stable check --workspace --all-targets`
pass on stable Rust 1.100.1. Formatting passes. These are compilation results,
not executed consensus or network results. Functional tests remain in progress.
The selected minimal reference artifact is Actions run 46771372083, artifact
15568646516, consensus revision `66f143ec87da07452e3059b0954584014043125e`,
SHA-256 `5d931248a7bb5de2084d0a75eefc2a0435b1ea5914364d4bd8707244569f7dde`.
It was downloaded and verified into an isolated directory; installed legacy
fixtures and expected roots are unchanged.

Compatibility is not established: upstream globally replaces legacy Validator
and Builder layouts, so this candidate must use a dedicated PQ-from-genesis
network and fresh datadirs. Legacy BLS-key access fails closed rather than
misinterpreting XMSS commitments. Captured legacy authentication and SSZ-root
regressions are retained, not relabeled as successful PQ coverage. Broader
legacy branch adoption needs fork-specific registry/state types and database
qualification.

The official target does not select PQ DC, PQ DA or the additional native EL
PROOF/aggregation composition. leanVM #787 and consensus-specs #5829 remain open
about scheduled-leaf binding in aggregate statements. No image, enclave,
independent-client finality or public launch is qualified by these compile checks.

The native Frame bridge now handles the selected six-field c7 envelope, keeps
the old seven-field form and retains raw transaction trie bytes. Five selected
Rust versioned-hash tests pass using independent EL-exported upstream vectors;
FRAME_BRIDGE.md records reproduction and scope.

The first real-crypto reference run at merge checkpoint `13e221ddd` accounts for
920 passing cases, 160 failing cases, 17 load errors, 176 crypto-mode skips and
20 known skips across the selected state/network handlers. It is not green.
Fifteen load errors are pre-fork registry-layout incompatibility. PQ-specific
gossip decoding and explicit reference-prover setup have now been adapted;
their rerun is pending. Runtime cryptography is not disabled by that test-harness
configuration. All-targets workspace check still passes after these changes.
