# Selected PQ devnet-2 integration

This candidate combines `jiayaoqijia/lighthouse:eth2030@e021d1bb` with
`sigp/lighthouse:pq-devnet-2@4c2f2166`. Consensus authority is
`ethereum/consensus-specs@66f143ec87da07452e3059b0954584014043125e`.
Use a dedicated PQ-from-genesis network, fresh datadirs and matching devnet-2
XMSS/VRF artifacts. The historical `pq-genesis` devnet-1 instructions are not
an artifact-generation recipe for this target.

The checked-in `smoke.yaml` selects two Lighthouse/geth pairs, 128 minimal-preset
validators and committee counts `[4, 2, 1]`. `start_smoke.sh` pins ethereum-package
`85627e652359da1fb019c4a71861c4b5eb2a3bb6`. Its stock geth pairing does not test
ETH2030 native Frame execution. Follow the script's image build instructions;
the config alone is not evidence that a network ran.

The consolidated `eth2030` implementation selects all three transports in one
binary. Set the same `--pq-aggregate-transport` on the BN and VC:

| Value | Aggregate topic and signature | Push / request delay |
| --- | --- | --- |
| `gossipsub` (default) | Full aggregate on gossipsub; signature over the aggregate | Baseline |
| `waggle` | WOOF chunks; signature over the commitment header | 250 / 100 ms |
| `announce-pull` | WOOF chunks; signature over the commitment header | 0 / 0 ms |

The profile is fixed at startup. The selector changes neither consensus-state
containers nor the proof-before-admission checks. Each smoke configuration
uses the same network and validator settings and explicitly selects the mode
on both clients. Select a separate enclave for each run:

```sh
PQ_AGGREGATE_TRANSPORT=gossipsub ./scripts/local_testnet/pq-devnet-2/start_smoke.sh
PQ_AGGREGATE_TRANSPORT=waggle ./scripts/local_testnet/pq-devnet-2/start_smoke.sh
PQ_AGGREGATE_TRANSPORT=announce-pull ./scripts/local_testnet/pq-devnet-2/start_smoke.sh
```

The launcher checks that both client commands in the built image expose the
selector. Retain image digests and actual per-run finality/transport logs when
qualifying a deployment; native component tests do not provide that evidence.

The native Frame parser accepts current six-field c7 PROOF bytes and historical
seven-field bytes. It preserves raw transaction trie commitments. The EL must
still explicitly select and activate a valid transaction/proof profile. Official
PQ devnet-2 does not select this additional native EL composition.

[Review status](../../../docs/reviews/pq-devnet-2/STATUS.md),
[Frame wire vectors](../../../docs/reviews/pq-devnet-2/FRAME_BRIDGE.md), and
[independent replay](../../../docs/reviews/pq-devnet-2/REPLAY.md) describe tested
scope and remaining gates. This merge is not qualified for an existing legacy
Gloas/Heze database: upstream changes registry layouts globally. It also does not
close the aggregate scheduled-leaf binding issues in leanVM #787 and
consensus-specs #5829, PQ DC/DA, or independent-client network acceptance.

## Explicit experimental and fresh-key choices

The selected leanVM circuit proves `(pubkey, message)`, without the scheduled
XMSS leaf. A PQ BN now refuses that contract by default. These local comparison
fixtures explicitly pass `--allow-unbound-pq-aggregate-leaves`; this exception
preserves the experimental wire profile and does not fix or qualify leaf
binding. Do not use it to claim public consensus security. The independent
wrong-leaf controls and upstream issues remain in the development plan.

The fixtures use disposable pregenerated public test keys in new isolated
slashing databases and explicitly pass `--initialize-unused-pq-keys` on VCs.
Reusing these public fixture identities does not certify that they are globally
unused or qualify their cryptographic safety for a real deployment. This flag is an assertion that keys have
never signed, not a recovery procedure. Ordinary `--init-slashing-protection`
and BLS interchange no longer grant ERC-8519 keys XMSS history readiness. For
recovery, stop and retire the previous signer and transfer its complete latest
`slashing_protection.sqlite` together with the keystores. Preserve the entire
DB with its readiness and leaf records; do not merge only BLS interchange or
reuse an old backup. After an unclean shutdown, preserve any pending SQLite
journal/WAL state and make a consistent offline SQLite backup; copying only
the main file while journal state is pending can lose reservations. Restore with both initialization flags absent. The caller
is responsible for complete, current history and exclusive use across machines.
Older DBs without readiness need a separately reviewed migration.

For the separate latest Heze/EIP-8483/PQ lineage, see the [current activation
qualification plan](../../../docs/reviews/pq-devnet-2/CURRENT_HEZE_ACTIVATION.md).
The selected-profile smoke configuration above is preserved unchanged.
