## GAR workflow fixes (2026-12-10)

- [x] Isolate source checkouts and build before cloud authentication, including old source refs.
- [x] Bootstrap manual dispatch from the PR branch without changing existing release tags.
- [x] Add build-only runs, image smoke checks, and verified registry pushes.
- [x] Run regression checks and local builds; execute and follow hosted workflows.
- [ ] Complete live GAR authentication, push, and digest verification after publication variables are supplied.
- [x] Record results and publication prerequisites in STATUS.md; commit and update the PR.
