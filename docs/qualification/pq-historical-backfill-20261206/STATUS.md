# PQ historical backfill status

The cold observer starts with a trusted checkpoint independently agreed by two producers and weak subjectivity verification enabled. Native debug logs show historical batches downloading correctly, then `import_historical_block_batch` rejects every PQ block with `UnsupportedPq`. No historical batch has passed acceptance yet.

The existing root-chain, signature, payload-hash, envelope and database durability checks must remain. Historical import authenticates the finalized chain rather than reconstructing every old state before import; archive reconstruction remains a separate forward state-transition verification. The existing BLS registry and migration paths must be preserved.

The observer is isolated from both signing nodes. Original chain databases and all failed-attempt records are retained, and neither validator keys nor signing histories are reinitialized.
