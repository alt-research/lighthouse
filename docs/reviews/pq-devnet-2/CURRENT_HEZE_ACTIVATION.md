# Current Heze activation qualification

Consensus source: ethereum/consensus-specs
`2f2bf7128c2431f947d4c605fbeda819b9301212`.
Registration contract: EIP-8483
`edba685d7f9a99910c0b5bb5d8c99ffd58e9f56d`.
These pins were rechecked on 2026-12-05. This document records implementation and
remaining qualification gates; component success is not paired-node acceptance.

Select `CONSENSUS_PROFILE: heze-2f2bf7128c` in the network config. This profile
activates Gloas -> Heze -> EIP-8483 -> PQ. Historical FOCIL Heze and the selected
66f143ec PQ lineage remain independently available. Current Heze/PQ states use
sparse progressive schemas, current PQ requests contain ten lists, and current
indexed attestations retain the removed-signature position. Never reinterpret
an existing historical database as the current profile. Schema 35 persists and
checks the selected profile; incompatible retained history blocks downgrade.

External fork names remain `heze`, `eip8483`, and `pq`. Clients must select the
network's explicit profile before decoding canonical JSON metadata or SSZ fork
headers. Current request type prefixes are 0x05/0x06; the standalone EIP draft
uses provisional 0x06/0x07. The EL must explicitly select the matching profile,
activation time, addresses and chain domain. Draft predeploy addresses remain
unassigned. Do not silently mix these two request-tag profiles.

Current consensus verifies the leaf carried by an XMSS signature. Honest duty
signing still allocates scheduled leaves and commits permanent history before
signing. The selected historical profile still requires its scheduled leaf and
retains its default SDK startup guard. Registration PoP strictly uses leaf zero
in either profile. PoP binds chain ID, the legacy BLS key and the XMSS key; it
does not bind the VRF root or the validator/builder role. Role separation belongs
to ERC-8517 derivation and ERC-8519 key loading.

## Protected builder registration

The authenticated validator-client registration endpoint remains the online
validator workflow. For an offline builder, stop its other signer and use:

```sh
lcli pq-builder-registration-pop \
  --keystore /absolute/path/builder.json \
  --password-file /absolute/path/password.txt \
  --slashing-protection-db /absolute/path/slashing_protection.sqlite \
  --chain-id 1337 \
  --genesis-validators-root 0x<32-byte-genesis-root> \
  --bls-pubkey 0x<48-byte-legacy-builder-key>
```

The command checks the ERC-8519 scheme, encrypted key/public-key correspondence,
recorded builder role and chain ID. It uses the VC's keystore lock name and an
exclusive signing database. It requires genesis-bound complete history, commits
the leaf-zero binding before the SDK signs, and emits public JSON containing the
2484-byte calldata. A builder requires no VRF seed or tree.

For a newly generated, never-used key only, `--initialize-unused` explicitly
asserts unused history. It cannot erase conflicting leaf, block or attestation
records. This option is not recovery. A keystore-only restore and BLS interchange
cannot grant signing readiness. Stop and retire the previous signer and transfer
a consistent, complete, latest offline SQLite database, including any pending
journal/WAL state. Identical bindings retry; another BLS target or genesis fails.
Never operate copies of a stateful key on two machines.

## Qualification gates

- Native state, body, request, cap, first-parent and migration oracles preserve
  every existing byte and root. New complete epoch fixtures independently cover
  Heze 0x00 admission, existing-key invalid-signature top-ups and current PQ legacy
  deposit churn; committee geometry is independently captured as well.
- Current block/envelope production, VC publication, canonical JSON/SSZ contexts,
  configured SDK indexed-proof admission and schema-aware state diffs require
  complete unchanged workspace and native HTTP/network regression campaigns.
- Paired native CL/EL activation must cover actual registration PoP transactions,
  the first full parent across each fork, head/finality, request-root rejection,
  canonical reorg and restart with retained authentication and signing history.
- Publish source-bound build/test receipts, recheck official revisions and branch
  ancestry, pass exact-head hosted CI, then merge normally into eth2030. Preserve
  all historical fixtures and implementations. No skip labels or changed expected
  roots are part of qualification.

EL PR186 is green on all 17 hosted checks at
`b4c6806913440f7b13a2dc771052513815e3c556`. Required upstream review is still open;
normal merge is blocked and auto-merge is disabled. That EL-only campaign does
not establish current paired CL/EL activation.

## Native composition checkpoint (2026-12-05)

The native campaign passes with eight validators, one owned builder, nine real
PoP transactions, 80 main proposals and a current-Heze equivocation sibling.
The honest proposer reorgs the weak Heze head at EIP-8483 activation while
preserving the original full parent's schema. Re-signed request-root mutations
are rejected. Real PTC/BLS/XMSS wire messages and 47 SDK aggregates drive epoch-8
finality. Both clients restart; canonical envelope authentication is retained,
and both finalized orphan sidecars are pruned. The latest passing intermediate
run takes 86.94 seconds and has zero ignores. Final captures must be rerun at a
clean committed source and every applicable hosted gate must still pass.

The current RPC arrival timestamp counts toward PTC timeliness independently of
gossip deduplication. The current equivocation reorg branch has exactly the
next-slot/weak-head conditions of the pinned Gloas specification. Historical
behavior and the historical SDK default guard remain available.

To reproduce the native mode, first build `./cmd/eth2030` from the `pkg` module
of a separate EL checkout pinned to
`b4c6806913440f7b13a2dc771052513815e3c556`. Then use absolute paths:

```sh
CURRENT_NATIVE_EL_REPOSITORY=/absolute/path/pinned-eth2030 \
CURRENT_NATIVE_EL_BINARY=/absolute/path/native-eth2030 \
CURRENT_ACTIVATION_CAPTURE_DIR=/absolute/path/new-empty-capture \
cargo test --locked --release -p beacon_chain --test current_activation --features spec-minimal
```

With the native variables unset the same test runs its separately labelled mock
mode. WOOF runs both modes and preserves all historical node tests. Captures
contain each block and envelope, the sibling, complete post-states, native EL
genesis/logs and the binary SHA-256. Successful manifests are written only after
all restart/retention checks finish and record whether tracked source is dirty.
The fixture deliberately withholds slot-15 votes to model the weak equivocating
head; no XMSS duty leaf is reused to construct that adversarial BLS sibling.

All 114 previously affected release-family/oracle cases pass with zero skips.
The oracle crate explicitly selects MinimalEthSpec without changing the shared
workspace preset. Strict all-target lint, complete workspace/chain/API/network/EF
regressions and exact-source hosted CI remain required before normal merge.
