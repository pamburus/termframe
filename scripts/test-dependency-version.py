#!/usr/bin/env -S uv run --script
# /// script
# requires-python = ">=3.12"
# dependencies = []
# ///
"""Check how automated updates to the product dependency graph select a version bump."""

import runpy
from pathlib import Path
from unittest import TestCase, main

script = runpy.run_path(str(Path(__file__).with_name("dependency-version.py")))
parse_tree = script["parse_tree"]
bump_level = script["bump_level"]


class DependencyVersion(TestCase):
    def test_dev_or_tool_only(self):
        before = parse_tree("0 termframe v1.0.0 (/base)\n1 tidy-themes v0.1.0 (/base/tools/tidy-themes)", Path("/base"))
        after = parse_tree("0 termframe v1.0.1-alpha.1 (/pr)\n1 tidy-themes v0.1.0 (/pr/tools/tidy-themes)", Path("/pr"))
        for branch in ("renovate/cargo-minor-jsonschema", "security-update"):
            self.assertIsNone(bump_level(before, after, branch))

    def test_renovate_uses_update_type_even_when_transitive_versions_jump(self):
        before = {("termframe", "a", "v1.0.0", ""), ("a", "b", "v1.0.0", "")}
        after = {("termframe", "a", "v1.0.1", ""), ("a", "b", "v2.0.0", "")}
        self.assertEqual(bump_level(before, after, "renovate/cargo-patch-group"), "patch")
        patch_only = {("termframe", "a", "v1.0.1", ""), ("a", "b", "v1.0.0", "")}
        self.assertEqual(bump_level(before, patch_only, "renovate/cargo-minor-group"), "minor")

    def test_security_fix_in_embedded_build_input(self):
        def graph(version):
            return parse_tree(f"0 termframe v1.0.0\n1 tidy-themes v0.1.0\n2 serde v{version} (*)", Path("/repo"))

        for version, level in [("1.2.4", "patch"), ("1.3.0", "minor"), ("2.0.0", "minor")]:
            with self.subTest(version=version):
                self.assertEqual(bump_level(graph("1.2.3"), graph(version), "security-update"), level)

    def test_revision(self):
        before = {("termframe", "a", "v1.0.0", "(https://example.org/a#abcdef12)")}
        after = {("termframe", "a", "v1.0.0", "(https://example.org/a#12345678)")}
        self.assertEqual(bump_level(before, after, "renovate/hl-crates"), "patch")

    def test_parallel_patch_fixes(self):
        before = {("parent", "a", "v1.1.0", ""), ("parent", "a", "v2.1.0", "")}
        after = {("parent", "a", "v1.1.1", ""), ("parent", "a", "v2.1.1", "")}
        self.assertEqual(bump_level(before, after, "security-update"), "patch")

    def test_switch_to_an_already_built_version(self):
        tree = "0 termframe v1.0.0\n1 a v1.0.0\n2 b v1.0.0\n1 b v2.0.0"
        before = parse_tree(tree, Path("/repo"))
        after = parse_tree(tree.replace("2 b v1", "2 b v2"), Path("/repo"))
        self.assertEqual(bump_level(before, after, "security-update"), "minor")

    def test_parallel_parents_converge_on_one_dependency_version(self):
        tree = "0 termframe v1.0.0\n1 a v1.0.0\n2 b v0.2.0\n1 a v2.0.0\n2 b v0.3.0"
        before = parse_tree(tree, Path("/repo"))
        for first, second, child in [
            ("1.0.0", "2.0.0", "0.3.0"),
            ("1.0.1", "2.0.0", "0.3.0"),
            ("1.0.1", "2.0.1", "0.3.0"),
            ("1.0.1", "2.0.0", "0.3.1"),
        ]:
            updated = f"0 termframe v1.0.0\n1 a v{first}\n2 b v{child}\n1 a v{second}\n2 b v{child}"
            after = parse_tree(updated, Path("/repo"))
            self.assertEqual(bump_level(before, after, "security-update"), "minor")

    def test_missing_tree_fails_closed(self):
        with self.assertRaises(ValueError):
            parse_tree("", Path("/repo"))


if __name__ == "__main__":
    main()
