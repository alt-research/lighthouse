# Pinned analyzer compiler compatibility

Upstream Lockbud is fixed at a1b5303cdbb1d4d0ad886359cc71418570e7c5fd.
Its supported February nightly is below this client's Rust 1.99.1 MSRV and
cannot compile current dependencies. lockbud-toolchain.json pins the qualified
December 4 nightly and exact compiler commit, plus the local patch digest.
The installer fetches the immutable source, verifies/applies that patch and
installs into a caller-provided private directory. It preserves the upstream
BSD license and never replaces a user's global binary.

The patch ports private compiler APIs (entrypoint, MonoItem, binders, MIR Use
retag metadata and deref patterns). It also identifies real build-script crates
by crate name: modern Cargo puts ordinary crate outputs under /build/, so the
old directory check silently excluded them. Detector exclusions and the exact
reviewed lock-pair inventory is unchanged (12 cases). Three compiler-dependent
standard-library spans were re-reviewed and rebound without adding an exception;
the original policy and exact old/new hashes are archived in
docs/reviews/pq-consolidation/analyzer/REVIEW-20261205.json.

LOCKBUD_CHECK_ONLY=1 uses cargo check while explicitly running the same
monomorphized-MIR collection query. It avoids LLVM/link work after analysis;
it does not replace the detector with a source checker. Both actual clean and
double-lock edition-2024 controls must run and report nonzero analyzed roots.
The client wrapper also requires nonzero completion records for the seven
critical client crates. An inert tool, incomplete compiler run, malformed
report, missing completion or unreviewed finding fails the job. Standalone
library crates can legitimately have no monomorphic roots; generic instances
are analyzed in the consuming crates.

The original compiler failure, preliminary native code-generation run and
metadata-mode controls retain separate logs. A stopped or incomplete run is
not a successful whole-client analysis. Current-source full analysis and
hosted Linux outcomes are recorded separately from the tool's 32 upstream
unit tests and two positive/negative fixture controls.
