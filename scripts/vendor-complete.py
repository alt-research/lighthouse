#!/usr/bin/env python3
"""Vendor crates and retain the pinned leanVM Git source as a complete tree.

Tier manifests use library paths outside their package directories. Cargo's
per-package directory source cannot represent them. Only the packaging scratch
workspace uses path patches; the delivered graph uses the original lockfile and
a standalone Git database, with every other remote source provided by vendor.
"""

import argparse
import hashlib
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys
import tempfile


def run(args, cwd, env=None):
    print("+ " + " ".join(map(str, args)), file=sys.stderr)
    return subprocess.check_output(list(map(str, args)), cwd=cwd, env=env).decode()


def packages(lock):
    result = []
    for block in lock.split("[[package]]")[1:]:
        fields = {}
        for key in ("name", "version", "source"):
            match = re.search(r'^' + key + r' = (".*")$', block, re.M)
            if match:
                fields[key] = json.loads(match[1])
        result.append(fields)
    return result


def external_ids(lock, source):
    return {(p["name"], p["version"], p["source"]) for p in packages(lock)
            if p.get("source") and not p["source"].startswith("git+" + source + "?")}


def materialize(repo, revision, output):
    """Read raw Git blobs: export-ignore, export-subst and smudge filters do not apply."""
    entries = subprocess.check_output(
        ["git", "ls-tree", "-rz", revision], cwd=repo).split(b"\0")
    records = []
    with subprocess.Popen(["git", "cat-file", "--batch"], cwd=repo,
                          stdin=subprocess.PIPE, stdout=subprocess.PIPE) as blobs:
        for entry in entries:
            if not entry:
                continue
            description, raw_path = entry.split(b"\t", 1)
            mode, kind, oid = description.decode().split()
            path = Path(os.fsdecode(raw_path))
            if path.is_absolute() or ".." in path.parts or kind != "blob":
                raise ValueError("Unsupported SDK tree entry: " + str(path))
            destination = output / path
            destination.parent.mkdir(parents=True, exist_ok=True)
            # Refuse traversal through symlinks from an earlier tree entry.
            if not destination.parent.resolve().is_relative_to(output.resolve()):
                raise ValueError("SDK path escapes output: " + str(path))
            blobs.stdin.write(oid.encode() + b"\n")
            blobs.stdin.flush()
            header = blobs.stdout.readline().decode().split()
            if len(header) != 3 or header[:2] != [oid, "blob"]:
                raise ValueError("Invalid Git blob response")
            data = blobs.stdout.read(int(header[2]))
            if len(data) != int(header[2]) or blobs.stdout.read(1) != b"\n":
                raise ValueError("Truncated Git blob")
            if mode == "120000":
                target = os.fsdecode(data)
                if not (destination.parent / target).resolve().is_relative_to(output.resolve()):
                    raise ValueError("SDK symlink escapes tree: " + str(path))
                destination.symlink_to(target)
            elif mode in ("100644", "100755"):
                destination.write_bytes(data)
                destination.chmod(0o755 if mode == "100755" else 0o644)
            else:
                raise ValueError("Unsupported Git mode: " + mode)
            records.append({"path": str(path), "mode": mode, "git_blob": oid,
                            "sha256": hashlib.sha256(data).hexdigest()})
        blobs.stdin.close()
    return records


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--manifest-path", type=Path, default=Path("Cargo.toml"))
    parser.add_argument("--git-source", default="https://github.com/leanEthereum/leanVM")
    parser.add_argument("--output", type=Path, default=Path("vendor"))
    parser.add_argument("--verify-package", default="pq_prover")
    args = parser.parse_args()
    root = args.manifest_path.resolve().parent
    output = args.output.absolute()
    if output.exists():
        raise ValueError("Refusing to overwrite output; select a new directory: " + str(output))
    original = (root / "Cargo.lock").read_bytes()
    source_prefix = "git+" + args.git_source + "?"
    sdk_packages = [p for p in packages(original.decode())
                    if p.get("source", "").startswith(source_prefix)]
    sources = {p["source"] for p in sdk_packages}
    if len(sources) != 1:
        raise ValueError("Expected exactly one pinned SDK Git source")
    source = sources.pop()
    revision = source.rsplit("#", 1)[-1]
    if not re.fullmatch(r"[0-9a-f]{40}", revision):
        raise ValueError("SDK requires a complete commit pin")
    run(["cargo", "fetch", "--locked"], root)
    metadata = json.loads(run(["cargo", "metadata", "--locked", "--offline",
                               "--format-version", "1"], root))
    sdk_manifest = next(Path(p["manifest_path"]) for p in metadata["packages"]
                        if p.get("source") == source)
    checkout = Path(run(["git", "rev-parse", "--show-toplevel"], sdk_manifest.parent).strip())
    namespace = checkout.parent.name
    if run(["git", "rev-parse", "HEAD"], checkout).strip() != revision:
        raise ValueError("SDK checkout does not match the lockfile")
    output.parent.mkdir(parents=True, exist_ok=True)
    # Sibling staging makes the final directory rename atomic.
    with tempfile.TemporaryDirectory(prefix=".vendor-complete-", dir=output.parent) as staging:
        bundle = Path(staging) / "vendor"
        sdk_tree = bundle / "_sdk" / "source"
        sdk_tree.mkdir(parents=True)
        hashes = materialize(checkout, revision, sdk_tree)
        cache = bundle / "_sdk" / "cargo-home"
        database = cache / "git" / "db" / namespace
        database.parent.mkdir(parents=True)
        run(["git", "init", "--bare", database], root)
        run(["git", "fetch", "--depth=1", checkout.as_uri(), revision], database)
        run(["git", "update-ref", "refs/heads/selected", revision], database)
        run(["git", "symbolic-ref", "HEAD", "refs/heads/selected"], database)
        if (database / "objects/info/alternates").exists():
            raise ValueError("SDK Git database must not borrow objects")
        with tempfile.TemporaryDirectory(prefix="lighthouse-vendor-consumer-") as scratch:
            consumer = Path(scratch) / "consumer"
            shutil.copytree(root, consumer, symlinks=True, ignore=shutil.ignore_patterns(
                ".git", "target", "vendor", ".vendor-complete-*", "__pycache__", ".interop"))
            (consumer / "vendor").symlink_to(bundle, target_is_directory=True)
            manifests = {}
            for manifest in sdk_tree.rglob("Cargo.toml"):
                text = manifest.read_text()
                package_section = re.search(r"(?ms)^\[package\]\s*\n(.*?)(?=^\[|\Z)", text)
                name = re.search(r'^name\s*=\s*(".*")\s*$', package_section[1], re.M) if package_section else None
                if name:
                    package_name = json.loads(name[1])
                    if package_name in manifests:
                        raise ValueError("Ambiguous SDK package: " + package_name)
                    manifests[package_name] = manifest.parent
            patch = Path(scratch) / "sdk-packaging-patches.toml"
            patch.write_text("[patch." + json.dumps(args.git_source) + "]\n" + "\n".join(
                json.dumps(p["name"]) + " = { path = " + json.dumps(str(manifests[p["name"]])) + " }"
                for p in sdk_packages) + "\n")
            run(["cargo", "--config", patch, "metadata", "--offline", "--format-version", "1"], consumer)
            if external_ids(original.decode(), args.git_source) != external_ids(
                    (consumer / "Cargo.lock").read_text(), args.git_source):
                raise ValueError("Packaging changed another locked dependency")
            config_text = run(["cargo", "--config", patch, "vendor", "--locked", "--offline",
                               "--no-delete", "vendor"], consumer)
            if not config_text.strip():
                config_text = '[source.crates-io]\nreplace-with = "vendored-sources"\n[source.vendored-sources]\ndirectory = "vendor"\n'
            (bundle / "source-config.toml").write_text(config_text)
            (consumer / "Cargo.lock").write_bytes(original)
            config = consumer / ".cargo" / "vendor-source.toml"
            config.parent.mkdir(exist_ok=True)
            config.write_text(config_text)
            environment = dict(os.environ, CARGO_HOME=str(cache))
            run(["cargo", "--config", config, "metadata", "--frozen", "--format-version", "1"], consumer, environment)
            run(["cargo", "--config", config, "check", "--frozen", "-p", args.verify_package,
                 "--lib"], consumer, environment)
            shutil.rmtree(cache / "git" / "checkouts", ignore_errors=True)
            provenance = {"git_source": source, "git_commit": revision,
                          "git_tree": run(["git", "rev-parse", revision + "^{tree}"], checkout).strip(),
                          "cargo_lock_sha256": hashlib.sha256(original).hexdigest(),
                          "cargo_version": run(["cargo", "--version"], root).strip(),
                          "offline_checked_package": args.verify_package, "files": hashes}
            (bundle / "SDK-PROVENANCE.json").write_text(json.dumps(provenance, indent=2) + "\n")
            bundle.rename(output)
            # Check portability after relocation and checkout reconstruction.
            (consumer / "vendor").unlink()
            (consumer / "vendor").symlink_to(output, target_is_directory=True)
            environment["CARGO_HOME"] = str(output / "_sdk" / "cargo-home")
            run(["cargo", "--config", config, "metadata", "--frozen", "--format-version", "1"], consumer, environment)
            run(["cargo", "--config", config, "check", "--frozen", "-p", args.verify_package,
                 "--lib"], consumer, environment)
            shutil.rmtree(output / "_sdk" / "cargo-home/git/checkouts", ignore_errors=True)
    if (root / "Cargo.lock").read_bytes() != original:
        raise ValueError("Original lockfile changed")
    print("Complete offline source bundle: " + str(output))
    print("Copy source-config.toml to .cargo/vendor-source.toml; set CARGO_HOME to "
          "vendor/_sdk/cargo-home and use cargo --config .cargo/vendor-source.toml check --frozen.")


if __name__ == "__main__":
    main()
