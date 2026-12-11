#!/usr/bin/env python3
"""Regression gates for the GAR workflow's source and publication boundaries."""
import pathlib
import unittest
import yaml

ROOT = pathlib.Path(__file__).resolve().parents[2]


class GARWorkflowTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.workflow = yaml.load(
            (ROOT / ".github/workflows/gar-image.yml").read_text(),
            Loader=yaml.BaseLoader,
        )
        cls.job = cls.workflow["jobs"]["build-docker"]
        cls.steps = cls.job["steps"]

    def step(self, name):
        return next(step for step in self.steps if step.get("name") == name)

    def test_auth_file_is_outside_source_context_even_for_old_refs(self):
        checkout = self.step("Checkout source")["with"]
        source = pathlib.PurePosixPath("/workspace") / checkout["path"]
        context = pathlib.PurePosixPath("/workspace") / self.step("Build image")["with"]["context"]
        self.assertNotEqual(source, pathlib.PurePosixPath("/workspace"))
        self.assertTrue(context.is_relative_to(source))
        self.assertFalse(pathlib.PurePosixPath("/workspace/gha-creds-example.json").is_relative_to(context))
        self.assertIn("inputs.ref", checkout["ref"])
        # No dependency on the checked-out revision having a new ignore rule.
        self.assertEqual(self.step("Source revision")["working-directory"], checkout["path"])

    def test_credentials_are_created_after_build_cache_and_smoke_checks(self):
        names = [step.get("name") for step in self.steps]
        self.assertLess(names.index("Build image"), names.index("Smoke test image"))
        self.assertLess(names.index("Smoke test image"), names.index("Authenticate to GCP"))
        self.assertLess(names.index("Authenticate to GCP"), names.index("Push and verify image"))
        self.assertIn("mode=max", self.step("Build image")["with"]["cache-to"])

    def test_untested_images_cannot_be_pushed_by_the_build_action(self):
        build = self.step("Build image")["with"]
        self.assertEqual(build["push"], "false")
        self.assertEqual(build["load"], "true")
        for name in ("Validate publication settings", "Authenticate to GCP",
                     "Set up Cloud SDK", "Configure Docker for GAR", "Push and verify image"):
            self.assertEqual(self.step(name)["if"], "env.PUBLISH == 'true'")
        smoke = self.step("Smoke test image")["run"]
        self.assertIn("--network none", smoke)
        self.assertIn("org.opencontainers.image.revision", smoke)
        publish = self.step("Push and verify image")["run"]
        self.assertIn('docker push "$tag"', publish)
        self.assertIn('docker pull "$published"', publish)

    def test_branch_push_bootstraps_dispatch_without_a_release_tag(self):
        events = self.workflow["on"]
        self.assertIn("ci/gar-image-pq8288", events["push"]["branches"])
        self.assertIn("pq8288-devnet-*", events["push"]["tags"])
        self.assertEqual(events["workflow_dispatch"]["inputs"]["publish"]["type"], "boolean")

    def test_old_source_refs_do_not_replace_workflow_regression_tests(self):
        validation = self.workflow["jobs"]["validate"]
        checkout = next(step for step in validation["steps"]
                        if step.get("uses", "").startswith("actions/checkout@"))
        self.assertNotIn("ref", checkout.get("with", {}))
        self.assertEqual(self.job["needs"], "validate")

    def test_source_ref_is_passed_as_data_to_the_shell(self):
        step = self.step("Source revision")
        self.assertIn("inputs.ref", step["env"]["SOURCE_REF"])
        self.assertNotIn("${{", step["run"])
        self.assertIn('ref="$SOURCE_REF"', step["run"])


if __name__ == "__main__":
    unittest.main()
