#!/usr/bin/env bash
set -euo pipefail
directory="$(cd "$(dirname "$0")" && pwd)"
destination="${1:?Pass a private installation directory}"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
revision=a1b5303cdbb1d4d0ad886359cc71418570e7c5fd
toolchain=nightly-2026-12-04
compiler=5989b83b125120725b75332ca63d15fe93c912dd
actual="$(rustc +"$toolchain" -Vv)"
[[ "$actual" == *"commit-hash: $compiler"* ]] || { echo 'Unexpected analyzer compiler' >&2; exit 1; }
python3 - "$directory" "$revision" "$toolchain" "$compiler" <<'PY'
import hashlib, json, pathlib, sys
root = pathlib.Path(sys.argv[1])
manifest = json.loads((root / 'lockbud-toolchain.json').read_text())
if [manifest['revision'], manifest['toolchain'], manifest['rustc_commit']] != sys.argv[2:]:
    raise SystemExit('Analyzer manifest and installer disagree')
actual = hashlib.sha256((root / 'lockbud-rustc-1.102.patch').read_bytes()).hexdigest()
if actual != manifest['patch_sha256']:
    raise SystemExit('Analyzer source patch does not match its manifest')
PY
git -C "$work" init --quiet
git -C "$work" fetch --quiet --depth=1 https://github.com/BurtonQin/lockbud "$revision"
git -C "$work" checkout --quiet --detach FETCH_HEAD
[[ "$(git -C "$work" rev-parse HEAD)" == "$revision" ]]
git -C "$work" apply --check "$directory/lockbud-rustc-1.102.patch"
git -C "$work" apply "$directory/lockbud-rustc-1.102.patch"
cargo +"$toolchain" install --force --locked --path "$work" --root "$destination"
cp "$directory/lockbud-UPSTREAM-LICENSE" "$destination/LOCKBUD-LICENSE"
