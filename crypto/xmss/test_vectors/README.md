# EIP-8483 registration proof

`registration-pop-edba685d.json` is shared byte-for-byte with the native EL
registration execution tests. It uses a public test seed, interop BLS validator
zero and chain ID 1337. The pinned real SDK signs one message at leaf zero and
the identical message at leaf one. Only leaf zero is valid for registration.
The EIP contracts and an independent geth EVM accept/reject these proofs and
compare complete state roots after admission and dequeue. Never use this key
for funds or derive a second message at an already used one-time leaf.

The `registration_fixture` example prints a candidate capture with real crypto;
it never overwrites this frozen file. The tests verify this existing capture.

## SDK0.22 / PQ 97ce1a2d

`xmss-v022-97ce1a2d.json` contains the unchanged message, public key, leaf and
1556-byte signature from consensus-specs commit
`97ce1a2d340024498c9f22fa02a6830f9211c41e`,
`tests/core/pyspec/eth_consensus_specs/utils/xmss_kat.json`. The public test
seed is deliberately omitted: this is a verification fixture, never a signing
key. The KAT is a full-tree key, not one of our explicit pruned devnet keys.
Historical 2404-byte fixtures and their original roots remain unchanged.
