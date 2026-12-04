# Pinned PQ SDK source packaging

The selected leanVM `17cb5cc6bb9af2321cfff3a50ccbeaf612e0113b` tier
manifests refer to shared library files outside their individual package
directories. Ordinary Cargo vendor normalizes each package separately and
fails with `no targets specified in the manifest`. Flattening those packages
would lose the selected source layout.

Run `make vendor` from a clean workspace with Rust, Git, Python 3.9 or newer,
and the normal native build prerequisites installed. Initial dependency
hydration requires network access. The output directory must not already
exist; select a fresh path with `python3 scripts/vendor-complete.py --output
/absolute/path/to/new-vendor` when retaining a previous archive.

The helper performs the following checks before reporting success:

1. Resolve the locked graph and require exactly one complete SDK commit pin.
2. Read every SDK blob and executable mode directly from that Git commit,
   without checkout filters, export substitutions or dirty checkout contents.
3. Fetch only that commit into a new standalone bare Git database. No global
   Cargo configuration, credentials, alternate object databases or unrelated
   repository history is copied.
4. Use SDK path patches only in a temporary copy of the consumer workspace
   while Cargo vendors the remaining sources. Verify that no other external
   package name, version or source changes.
5. Restore the exact original consumer lockfile and remove those temporary
   patches. Resolve the original graph with an isolated Cargo home containing
   only the SDK Git database and the vendored sources, then run
   `cargo check --frozen -p pq_prover --lib`.
6. Move the complete bundle, remove generated SDK checkouts and resolve the
   original graph and compile the prover again with `--frozen`. Record the original lockfile SHA-256,
   SDK commit/tree, every SDK file hash and the tested Cargo version in
   `SDK-PROVENANCE.json`.

To consume an archive, place it at `vendor/` in the original source workspace:

```sh
cp vendor/source-config.toml .cargo/vendor-source.toml
export CARGO_HOME="$PWD/vendor/_sdk/cargo-home"
cargo --config .cargo/vendor-source.toml check --frozen -p pq_prover --lib
```

Retain the project's existing `.cargo/config.toml`, including the SDK tier
compiler wrapper. There is no SDK path patch in the delivered configuration;
the original Git source identity remains in `Cargo.lock`. `_sdk/source` is the
complete auditable tree and `_sdk/cargo-home/git/db` supplies Cargo's original
Git dependency graph. Other external sources use Cargo's generated vendor
configuration and checksums.

Cargo documents its home/cache format as unstable. The archive records the
Cargo version used to qualify it; a new toolchain must repeat the offline
checks. This packaging check covers source availability and compilation of
the prover library. It does not qualify proof statement binding, old database
layouts, Lockbud compatibility or a deployed network.

The isolated regression fixture reproduces ordinary vendor failure, preserves
the original lockfile, excludes dirty cached source, runs a real Cargo test
after archive relocation and deletion of the original repository/cache, and
requires failure when the bundled Git database is removed.

Authority: [Cargo vendor](https://doc.rust-lang.org/cargo/commands/cargo-vendor.html)
and [Cargo home](https://doc.rust-lang.org/cargo/guide/cargo-home.html).
