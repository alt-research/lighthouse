# Native IL complete material transport checkpoint

This private transport follows EIP8288 `7188434f` complete original
`[transactions, deps_hash, dependency_proof]` scope and PQ `780d3d1f` /
SDK `9d84a9bf`. Frozen consensus bid/block/PTC fields remain unchanged.

The native material codec borrows and checks all RLP fields, count, transaction
bytes (8192), proof bytes (1 MiB) and canonical re-encoding before owned proof
allocation. JSON is strict0x DATA; SSZ is the bounded opaque byte list, not a
new consensus body field. Available-empty statements stay explicit. Original
order and duplicates must match the signed IL exactly. The type proves structure
only: SDK crypto, committee, branch, deadline and mandatory-set checks remain
separate. Independent Go codec vectors include deliberately opaque nonempty
proof bytes and are explicitly not cryptographic fixtures.

`engine_newPayloadPqIlV2` negotiates six arguments independently of V1. Material
sidecars use full immutable original packages with at most16 lists; caller-
selected V2 cannot fall back to a V1-only EL. V1/no-material constructors retain
their prior wire. Private FCU attributes carry `dependencyInclusionMaterials`
only when present, and require material-aware native capability.

Native producer/verifier clients use the separately advertised
`engine_getInclusionListPqV1` and `engine_verifyInclusionListPqV1`. Verification
returns a crypto-only Boolean; errors cannot become false/true defaults. The
private proof-producing request has an8-second work timeout; the original
one-second GetIL method and protocol duty deadlines stay unchanged. This is
not evidence of a one-second aggregation SLA. The VC must cancel at its actual
broadcast deadline even when the underlying RPC work budget is longer.

Whole-network completion still requires signed package production/intake,
bounded pending/cold retrieval, authenticated store snapshots, per-build FCU
scope binding, external builder coverage/candidate/process integration and all
real request lifecycle / performance / Dora / full own-network / hosted CI gates.
Existing bare-signature IL fixtures test their original authentication surface;
they are not proof-package or full-draft IL qualification.

The EL's default5-MiB Engine HTTP body budget cannot hold the largest native
payload plus16 complete proof packages. The independent-network runbook must
explicitly configure and test a bounded64-MiB Engine budget against complete
request sizes, including hex expansion. Raising the private RPC work/body
budget does not change the committee or PTC deadline or waive native proof
verification. This maximum-size integration remains an acceptance gate.

## Required authenticated package activation

A full package pairs the unchanged `SignedInclusionListPq022` with its canonical
material tuple. Exact original transaction bytes/order/duplicates must match
before EL verification. The existing signature binds that complete transaction
statement; a different valid proof of the same deterministic dependencies is
not a new IL message or an equivocation. Seen/signature budgets must key on the
signed IL, never on mutable proof bytes. Invalid/unavailable proof validation
must not consume observed-message budgets or become a mandatory-list entry.

The final transport needs a distinct persisted private genesis selector and
fork version rather than reinterpret an already configured bare-native IL
network. It should retain the SDK022 native consensus schema/PTC and all old
profiles, use the material-aware Engine capability, and carry complete bounded
packages over gossip, cold request/response and public JSON/SSZ publication.
The old signature-only authentication tests remain tests of their original
profile. Full-material tests must use the new selector and real proofs.

Acceptance must check unknown branch, current committee, native signature and
material scope, then await the explicit EL crypto verdict without holding chain
locks. Recheck mutable eligibility/seen state and insert the authenticated pair
atomically only after success. Network arrival time remains the timeliness
input; an invalid or locally unavailable package cannot be promoted. Pending
validation, alternate branches, retrieval requests, proof bytes and retained
slots all need explicit global bounds. Proposer/attester Engine snapshots must
obtain transactions and their complete original materials under one store view,
with absent mandatory material reported as local unavailable, never an empty
fallback. Proof-package authentication still does not authorize a builder bid:
its independent native coverage metadata and fenced builder role remain required.
