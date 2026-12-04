# Retained fork implementation history

The fork had 38 branch heads at audit time. All 38 are now ancestors of the
consolidation candidate, including every recent CI, PQ, WOOF, announce/pull and
PROOF branch. No fork branch or original implementation commit was deleted.
BRANCH-ANCESTRY.json records each full head and the checked target.

Two previously separate historical lineages required distinct treatment:

- pr/glamsterdam-qualified-20261122 (69392d845) merges cleanly. Its only resulting
  tree delta is six source-scoped qualification documents (102 lines). Its
  previously merged runtime fixes are already present. Historical reports keep
  their original source/date/scope; they are not relabeled as current passes.
- feat/fix-native-aa and its backup both point to 6552c7124. Their pre-PQ tree
  uses superseded Gloas/Heze/account-abstraction structures and conflicts with
  the current specification. An explicitly documented history-only merge
  retains every original commit while preserving the qualified 836134f runtime.
  It does not claim to execute the archived wire/state formats.

The legacy functionality was compared with its current counterparts:

| Historical area | Current implementation retained |
| --- | --- |
| IL publication to all BNs | inclusion_list_service::publish explicitly calls BeaconNodeFallback::broadcast, independent of the old default ApiTopic switch |
| IL duties, signing, validation, fork choice and Engine integration | Current Heze inclusion-list service, typed inclusion-list validation/store, HTTP view and Engine paths |
| Gloas envelope availability, pending execution and PTC votes | Current envelope verification, fork-choice payload state, availability persistence and payload attestation services |
| Native AA transaction handling | Explicit fork-gated frame blob extraction with historical and latest PROOF wire/trie tests |
| Gloas/Heze state and light-client structures | Current source-pinned fork structures; old captured state migration remains an explicit unclosed gate |

The two archival merges change no production source relative to 836134f.
They preserve recoverable implementation history without undoing the current
normative contracts. Historical/pre-PQ database compatibility, leaf-binding,
key-history transfer and older light-client profile interoperability are not
certified by ancestry preservation.
