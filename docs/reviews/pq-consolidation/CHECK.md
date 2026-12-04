# Consolidated PQ devnet implementation

Target: jiayaoqijia/lighthouse eth2030 at 2c5c930394ec7bcba3d5f0715c785108a1f5813e.
The user explicitly authorized consolidating every implementation into eth2030.

- [x] Preserve ancestry of the merged baseline, WOOF and announce/pull branches.
- [x] Reconcile implementation and tracking conflicts without losing target fixes.
- [x] Provide independently selectable gossipsub, WOOF 250/100ms and announce/pull 0/0ms profiles.
- [x] Verify fork/topic subscription and publication select the same transport.
- [x] Exercise both timing policies, codec/frame bounds, encrypted admission and CLI/config persistence.
- [x] Recheck PQ key/keystore, committee rotation, expiry, telemetry and native PROOF bridge coverage.
- [x] Build the consolidated revision and update qualification boundaries and source identities.
- [x] Publish all retained implementation ancestry to eth2030 and verify the actual remote target.

- [x] Fix and exercise the pre-genesis payload-attestation busy loop found by actual process acceptance.

- [x] Retain all 38 observed fork branch heads, explicitly separating archival ancestry from current executable profile compatibility.
- [ ] Finish fixed-source three-profile network receipts and keep unresolved SDK/x86/legacy/history gates explicit.
