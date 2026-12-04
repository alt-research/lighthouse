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
