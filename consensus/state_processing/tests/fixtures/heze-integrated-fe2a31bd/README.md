# Integrated Heze registration reference

These new oracles use unmodified ethereum/consensus-specs
`fe2a31bd5314a673b4fcb21ae8b6a353ca824f35`. Existing historical and
`2f2bf7128c` inputs and roots remain untouched.

The integrated Heze state has progressive width 48 (gaps 8, 9, 10, 28), with
seven execution request lists. Its native registered-BLS schema is physically
identical to the retained EIP-8483-current component. The explicit network
profile selects the new Gloas -> Heze -> PQ schedule and canonical names; it
does not reinterpret an existing database as a different profile.

Both mainnet and minimal freeze complete Gloas, initial/registered Heze,
pre-PQ Heze and post-PQ states, including registered, unregistered, reserved-key,
slashed-validator, pending-deposit and builder-payment cases. Minimal uses 16
validators and mainnet 64, providing nonempty committees for the official PTC
sampler. Every SSZ byte, independent root and content hash is retained.

The separate parent corpus executes the official Heze parent-processing
function for eight cases per preset: Gloas and Heze commitments, skipped slots,
wrong roots, registration injection and empty-parent decisions. Selection uses
the actual bid slot, independently of the later header/child slot.

Generate executable specs at the exact source revision, then set
`FE2_SPEC_ROOT` and prepend its `tests/core/pyspec` and root to `PYTHONPATH`.
Run `generate.py --output /absolute/new-output` and
`generate_parents.py --output /absolute/new-output/parents` using normal Python.
The generators verify nine normative Git blob hashes and reject different
existing bytes or roots. Optimized Python is rejected because it disables the
official specification's consensus assertions. Reference inputs are not PoP
proofs; actual SDK and native EL PoP composition is qualified separately.
