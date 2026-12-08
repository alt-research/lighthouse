# PQ780d3d1f native schema oracles

The independent Python stdlib oracle covers fixed signed containers and both
PTC presets/windows. The unmodified generated consensus specification separately
checks those roots and freezes52 complete container/state/block encodings.
Zero and patterned inputs exercise every native container for both presets.
They test SSZ layout and hashing; they are not valid signatures or state
transition inputs. Existing fixtures in every historical namespace are untouched.

Source: ethereum/consensus-specs commit
`780d3d1f6f2d70e54adf277ae124a53b95011bc2`. The19 source hashes are in
`sources.json`. Generate the complete source's executable specifications with
its pinned dependencies, including `eth-ssz-specs==0.2.0`,
`py-lean-pq==0.22.0` and uv>=0.13.4. Keep Python assertions enabled.

```sh
python3 generate_fixed_schema.py --check
export PQ022_SPEC_ROOT=/path/to/unmodified/consensus-specs-780d3d1f
cd "$PQ022_SPEC_ROOT"
uv sync --all-extras
uv run python -m pysetup.generate_specs --all-forks
cd /path/to/lighthouse/testing/ef_tests/source-pinned/pq780d3d1f
"$PQ022_SPEC_ROOT/.venv/bin/python" generate_native_schema.py --check
```

Both generators refuse to replace a nonidentical existing fixture. Rust tests
check every manifest case, both compressed/raw digests, exact bytes and roots;
full states also check the cached root and explicit native-fork decode. The
normal types test target executes these checks. Private8288 proof-retention and
append-only storage selectors have additional tests alongside the oracles.
