# Independent Heze deposit admission vectors

Unmodified official consensus-specs `2f2bf7128c2431f947d4c605fbeda819b9301212`,
minimal preset, real `py_arkworks_bls12381` signatures. The generator refuses
nonidentical replacement. Complete pre/deposit/post SSZ bytes and roots cover
new BLS credentials submitted before activation (slot zero), existing BLS
validator top-ups with invalid signatures, valid/invalid execution credential
admission, and valid compounding credential admission. Existing validator
credentials and every other state field are compared, not projected roots.

Run with both the reference repository root and `tests/core/pyspec` on
`PYTHONPATH`. The test covers `apply_pending_deposit`, not queue churn/dequeue
or full-node activation. Historical profile fixtures remain untouched.
