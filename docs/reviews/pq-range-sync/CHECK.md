# Current PQ Frame transaction range-sync regression

- [x] Reproduce a fresh third peer rejecting a real finalized private Frame payload.
- [x] Preserve the original chain, keys, complete signer histories and failed logs.
- [ ] Correct the selected-fork transaction parser without weakening blob commitment checks.
- [ ] Exercise existing immutable EL vectors on every supported current profile and retain old-fork rejection.
- [ ] Check a public stripped transaction captured from the actual network against its unchanged trie root.
- [ ] Run cargo check, targeted tests and a native image build.
- [ ] Resume the same observer database and require peer catch-up and verified finality.
- [ ] Submit an English PR to eth2030 and follow the applicable CI gates.
