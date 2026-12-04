# Protected runtime process qualification

Runtime: CL 3ba59e319b2f27d3a3281494370189828ba90b0b, native EL
1ab9eae660d5f8c36f4bcb15078ccdfc686442d3. All four controls run two BN/VC/EL
pairs with 128 minimal-preset public fixture validators. PQ/Gloas start at
genesis, Heze is unscheduled and committee geometry is [4, 2, 1].

Gossipsub, Waggle and announce/pull each reach identical nonoptimistic slot-33
heads and finalized epoch 2 on both nodes. The native EL control's exact head
and checkpoint are in native-el/QUALIFICATION.json. Its ordinary Engine
configuration does not activate optional PROOF or aggregation. Each receipt
retains actual images, commands, spec/genesis/validator API responses,
observations and raw log digests. Public genesis files are retained; compare
uncompressed bytes with public_genesis_raw_sha256 in each receipt.

The gossipsub recovery retires the old signer before copying its complete
SQLite directory, normalizes the offline DB and refuses a keystore-only
replacement. Its newly created DB has 64 registered keys but no readiness or
leaf reservations. A complete latest DB copy restores the replacement without
--init-slashing-protection or --initialize-unused-pq-keys. Both nodes resume
common nonoptimistic finalized epoch 4 at slot 48. Public history exports show
64 unchanged key/network bindings, all 698 original reservations retained and
317 additional reservations (1,015 total). restored-command.json records the
actual replacement command. These exports contain public keys/roots, not
secret keys.

The executed v3 script records the three successful transport/recovery runs
and a failed native geth-wrapper entrypoint attempt. The v4 script records the
corrected native-only execution. They retain the actual local paths and are
execution records; adapt paths and choose new output/recovery directories when
repeating them. The validated args.yaml files provide each actual launch
recipe. Build the pinned images using ../BUILD-3ba59e319.json and
../EL-BUILD-1ab9eae6.json; pin ethereum-package to
85627e652359da1fb019c4a71861c4b5eb2a3bb6. For native EL, require the embedded
main-package path to end in /cmd/eth2030 and preflight both discovery flags with
--version. The geth-backed /cmd/eth2030-geth is a different entrypoint.

Failed telemetry setup, wrong CLI entrypoint and the controlled cutoff of an
anomalously slow external genesis generator remain separately recorded. The
last has no resolved root cause and no usable Go stack: SIGQUIT output exceeded
Kurtosis's 100 MiB message limit. Its public input files remain available for a
bounded frozen-input investigation. Later successful runs do not erase it.

These are disposable pregenerated public test identities in isolated owned
networks. Their explicit unused-key test assertion does not certify global key
freshness or production key security. The SDK leaf exception is explicit and
not a binding fix. A complete local DB restore is not authenticated proof of
remote signer exclusivity, backup freshness or older history completeness.
No independent-client or 65,536-validator/182-node qualification is inferred.
