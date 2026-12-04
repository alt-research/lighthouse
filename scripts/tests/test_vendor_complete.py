#!/usr/bin/env python3
"""Exercise shared-source Git packaging with real Cargo and an isolated cache."""

import json
import os
from pathlib import Path
import shutil
import subprocess
import tempfile
import unittest


HELPER = Path(__file__).resolve().parents[1] / "vendor-complete.py"


class CompleteVendorTest(unittest.TestCase):
    def test_original_graph_survives_relocation_without_source_repository(self):
        with tempfile.TemporaryDirectory(prefix="sdk-vendor-test-") as temporary:
            root = Path(temporary)
            sdk = root / "sdk"
            (sdk / "tier").mkdir(parents=True)
            (sdk / "shared/src").mkdir(parents=True)
            (sdk / "Cargo.toml").write_text('[workspace]\nmembers = ["tier"]\nresolver = "2"\n')
            (sdk / "tier/Cargo.toml").write_text(
                '[package]\nname = "shared-sdk-tier"\nversion = "0.1.0"\nedition = "2021"\n'
                '[lib]\npath = "../shared/src/lib.rs"\n')
            (sdk / "shared/src/lib.rs").write_text("pub fn answer() -> u8 { 17 }\n")
            environment = dict(os.environ, CARGO_HOME=str(root / "online-cache"))
            environment.pop("CARGO_TARGET_DIR", None)

            def run(args, cwd, env=environment, check=True):
                return subprocess.run(list(map(str, args)), cwd=cwd, env=env, check=check,
                                      stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True)

            run(["git", "init", "-q"], sdk)
            run(["git", "add", "."], sdk)
            run(["git", "-c", "user.name=Fixture", "-c", "user.email=fixture@example.invalid",
                 "commit", "-qm", "Pinned shared-source fixture"], sdk)
            revision = run(["git", "rev-parse", "HEAD"], sdk).stdout.strip()
            consumer = root / "consumer"
            (consumer / "src").mkdir(parents=True)
            (consumer / "Cargo.toml").write_text(
                '[package]\nname = "consumer"\nversion = "0.1.0"\nedition = "2021"\n'
                '[dependencies]\nshared-sdk-tier = { git = ' + json.dumps(sdk.as_uri()) +
                ', rev = ' + json.dumps(revision) + ' }\n')
            (consumer / "src/lib.rs").write_text(
                'pub fn answer() -> u8 { shared_sdk_tier::answer() }\n'
                '#[test] fn pinned_answer() { assert_eq!(answer(), 17); }\n')
            run(["cargo", "generate-lockfile"], consumer)
            original_lock = (consumer / "Cargo.lock").read_bytes()
            ordinary = run(["cargo", "vendor", "--locked", root / "incomplete"], consumer, check=False)
            self.assertNotEqual(ordinary.returncode, 0, ordinary.stderr)
            self.assertIn("no targets specified", ordinary.stderr)
            # Dirty cached checkout data must never enter the raw Git tree bundle.
            cached = next((root / "online-cache/git/checkouts").glob("*/*/shared/src/lib.rs"))
            cached.write_text("pub fn answer() -> u8 { 99 }\n")
            bundle = root / "complete"
            result = run(["python3", HELPER, "--manifest-path", consumer / "Cargo.toml",
                          "--git-source", sdk.as_uri(), "--output", bundle,
                          "--verify-package", "consumer"], consumer, check=False)
            self.assertEqual(result.returncode, 0, result.stderr)
            self.assertEqual((consumer / "Cargo.lock").read_bytes(), original_lock)
            self.assertIn("{ 17 }", (bundle / "_sdk/source/shared/src/lib.rs").read_text())
            provenance = json.loads((bundle / "SDK-PROVENANCE.json").read_text())
            self.assertEqual(provenance["git_commit"], revision)
            self.assertFalse(list((bundle / "_sdk/cargo-home").rglob("alternates")))
            relocated = root / "relocated/vendor"
            relocated.parent.mkdir()
            bundle.rename(relocated)
            shutil.rmtree(sdk)
            shutil.rmtree(root / "online-cache")
            (consumer / "vendor").symlink_to(relocated, target_is_directory=True)
            (consumer / ".cargo").mkdir()
            config = consumer / ".cargo/vendor-source.toml"
            shutil.copyfile(relocated / "source-config.toml", config)
            offline_env = dict(environment, CARGO_HOME=str(relocated / "_sdk/cargo-home"))
            run(["cargo", "--config", config, "test", "--frozen"], consumer, offline_env)
            self.assertEqual((consumer / "Cargo.lock").read_bytes(), original_lock)
            # A mirrored source directory alone must not substitute for the pinned Git graph.
            shutil.rmtree(relocated / "_sdk/cargo-home/git")
            missing = run(["cargo", "--config", config, "metadata", "--frozen",
                           "--format-version", "1"], consumer, offline_env, check=False)
            self.assertNotEqual(missing.returncode, 0)
            self.assertIn("offline", missing.stderr)


if __name__ == "__main__":
    unittest.main()
