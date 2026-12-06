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
