# Independent Heze-based PQ migration vectors

Generated from unmodified official consensus-specs
`2f2bf7128c2431f947d4c605fbeda819b9301212`, minimal preset. The archive SHA-256
is `b34c2fc35fb07f78ec35a1b411f8e2080f24156b3d62f17b4e5891631015fb15`.

Eight complete state vectors cover Gloas → Heze → EIP-8483 → PQ with mixed
registrations or no registrations, a reserved-key registration, slashed/earlier
withdrawable validators, pending old/new deposits, preserved proposer/PTC/bid
commitments, and builder payment quorum settlement. Nondefault Eth1 data in the
Gloas input exercises its deliberate removal in Heze. Six additional wire
vectors cover gapped state/body/indexed-attestation layouts and retained
registration request lists 5/6.

The generator refuses to replace nonidentical outputs. These fixtures do not
replace any historical vector. The explicit wire/adaptor tests do not activate
or qualify this profile in the full node.
