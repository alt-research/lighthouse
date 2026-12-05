# Complete selected EIP-8483 reference corpus

Unmodified official consensus-specs `66f143ec87da07452e3059b0954584014043125e`,
real `py_arkworks_bls12381`, mainnet and minimal presets. The original source
archive, generated module identities, generator identities, every fixture hash,
case inventory and independent complete pre/post-state roots are frozen in
`manifest.json`. Generators refuse nonidentical replacements.

All 86 applicable upstream EIP-8483 cases are included. Upstream declares two
consolidation scenarios minimal-only because its small default mainnet registry
has insufficient churn. Both scenarios also receive independent additional
mainnet inputs with 8,224 unique real BLS public keys and unchanged mainnet churn
parameters, processed by the unmodified official functions. These are synthetic
operation states, not a full-process network history. The total is 44 cases per
preset, 88 native cases and 174 independent state-root commitments. No upstream
scenario is omitted from its applicable preset or counted as a skipped client
pass.

The pinned `v1.7.0-beta.4` release has no EIP-8483 corpus. Its exact original
phase0-through-Gloas target inventory remains separate. The mandatory real-BLS
`eip8483_source_pinned_complete_corpus` consumer executes every added operation,
registration, fork upgrade, signed block and fork transition; it rejects any
skipped result, missing/extra case, wrong root or unhandled route. The existing
file-access coverage check also covers these installed fixtures. The fake-BLS
compatibility pass continues to run the original release corpus.

`install_source_pinned_eip8483.py` verifies the complete bundle before adding its
namespace. Existing fixtures are never replaced; a different EIP-8483 corpus is
rejected. Integrity/omission/idempotence/nonreplacement controls run during setup.

To reproduce, build the official mainnet/minimal pyspec at the pinned revision
using its unmodified build system, then use that test environment:

```sh
python generate.py --source /path/to/consensus-specs --source-archive /path/to/consensus-specs-66f143ec.tar.gz
```

This selected Gloas-based profile has a builder registration cap of 16. The
current Heze-based `2f2bf7128c` profile has a cap of 1,024 and separately typed
wire/adaptor controls. Neither corpus activates that different profile in the
node; original historical roots and selected PQ guards remain unchanged.
