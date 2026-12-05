# Complete current-profile epoch oracles

These seven new cases come from the unmodified official consensus-specs revision
`2f2bf7128c2431f947d4c605fbeda819b9301212`, minimal preset, with real BLS checks.
They do not replace or update any earlier fixture or expected root. The generator
refuses nonidentical files, including the manifest. Set both the reference root
and `tests/core/pyspec` on `PYTHONPATH` to reproduce them.

Five complete Heze epochs process the pending queue for the pre-existing frozen
admission cases: new BLS credentials submitted before activation, an existing
BLS key's invalid-signature top-up, valid/invalid execution credentials, and
compounding credentials. Two complete PQ epochs prove that both a legacy BLS
key's top-up of an existing XMSS identity and a new legacy validator consume
ordinary deposit churn. All state fields, committee windows and cached roots
are checked by the native runtime acceptance crate.

This is independent epoch acceptance, not a claim of paired node activation.
