"""Keep the vendored forks' records in step with the manifests they describe.

Every `third_party/` checkout is selected by a `[patch]` entry and carries a
patch record stating which upstream release or revision it is based on. Those
facts drift silently: bump a fork's version, move a pin, add a fourth fork, and
the record, `AGENTS.md` and the patch files keep claiming the old thing. These
checks read both sides and fail on the difference.
"""
from pathlib import Path
import re
import tomllib
import unittest


ROOT = Path(__file__).resolve().parents[1]
THIRD_PARTY = ROOT / "third_party"


def manifest(path):
    return tomllib.loads(path.read_text())


def patched_checkouts(root_manifest):
    """`third_party/<name>` paths reached through any `[patch]` table."""
    checkouts = {}
    for table in root_manifest.get("patch", {}).values():
        for crate, source in table.items():
            path = source.get("path") if isinstance(source, dict) else None
            if path and Path(path).parts[:1] == ("third_party",):
                checkouts[crate] = Path(path)
    return checkouts


def record_file(directory):
    for name in ("CLARION_PATCHES.md", "README.realand.txt"):
        candidate = directory / name
        if candidate.is_file():
            return candidate
    return None


def recorded_version(record):
    """The upstream version the record claims its checkout is based on."""
    text = record.read_text()
    for pattern in (
        r"Base:[^\n]*?\*\*(\d+\.\d+\.\d+)\*\*",  # "Base: the published `x` **1.2.3** crate"
        r"^Version:\s*(\d+\.\d+\.\d+)\s*$",  # smithay's "Version: 0.7.0"
    ):
        match = re.search(pattern, text, re.M)
        if match:
            return match.group(1)
    return None


def recorded_revision(record):
    text = record.read_text()
    match = re.search(r"Revision:\s*`([0-9a-f]{9,40})`", text)
    return match.group(1) if match else None


class VendorRecordTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.root_manifest = manifest(ROOT / "Cargo.toml")
        cls.checkouts = patched_checkouts(cls.root_manifest)
        cls.agents = (ROOT / "AGENTS.md").read_text()
        cls.directories = {
            path.name: path for path in THIRD_PARTY.iterdir() if path.is_dir()
        } if THIRD_PARTY.is_dir() else {}

    def test_every_patched_checkout_exists_and_is_named_in_agents(self):
        self.assertTrue(self.checkouts, "Cargo.toml patches no third_party checkout")
        for crate, relative in self.checkouts.items():
            with self.subTest(crate=crate):
                self.assertTrue(
                    (ROOT / relative).is_dir(),
                    f"[patch] selects a missing checkout: {relative}",
                )
                if relative.as_posix() not in self.agents:
                    self.fail(f"AGENTS.md does not describe the patched checkout {relative}")

    def test_every_third_party_directory_is_patched(self):
        patched = {relative.name for relative in self.checkouts.values()}
        for name in self.directories:
            with self.subTest(checkout=name):
                self.assertIn(
                    name,
                    patched,
                    f"third_party/{name} is not selected by any [patch] entry, so it is "
                    "dead weight or the patch was dropped",
                )

    def test_patch_record_states_the_vendored_version(self):
        for relative in self.checkouts.values():
            directory = ROOT / relative
            with self.subTest(checkout=relative.as_posix()):
                record = record_file(directory)
                self.assertIsNotNone(
                    record,
                    f"{relative} has no CLARION_PATCHES.md or README.realand.txt record",
                )
                package = manifest(directory / "Cargo.toml").get("package", {})
                self.assertEqual(
                    recorded_version(record),
                    package.get("version"),
                    f"{record.relative_to(ROOT)} claims a different base version than "
                    f"{relative}/Cargo.toml; update the record when the fork moves",
                )

    def test_recorded_revision_matches_agents_md(self):
        revisions = set()
        for relative in self.checkouts.values():
            record = record_file(ROOT / relative)
            revision = recorded_revision(record) if record else None
            if revision:
                revisions.add((relative.as_posix(), revision))
        for checkout, revision in revisions:
            with self.subTest(checkout=checkout):
                if revision not in self.agents:
                    self.fail(
                        f"{checkout} records upstream revision {revision} but AGENTS.md "
                        "does not mention it; document the baseline you measure diffs against"
                    )

    def test_agents_md_quotes_the_manifest_pins(self):
        """A rev bump in Cargo.toml has to touch the documentation too."""
        for name, dependency in self.root_manifest["workspace"]["dependencies"].items():
            if not isinstance(dependency, dict) or "rev" not in dependency:
                continue
            with self.subTest(dependency=name):
                if dependency["rev"][:9] not in self.agents:
                    self.fail(
                        f"AGENTS.md does not mention the `{name}` rev "
                        f"{dependency['rev'][:9]}…; document the pin with the change"
                    )

    def test_recorded_patch_files_still_apply_to_existing_paths(self):
        for directory in self.directories.values():
            for patch in sorted(directory.glob("clarion-*.patch")):
                with self.subTest(patch=patch.relative_to(ROOT).as_posix()):
                    text = patch.read_text()
                    touched = re.findall(r"^\+\+\+ b/(\S+)$", text, re.M)
                    self.assertTrue(touched, f"{patch.name} records no file changes")
                    for relative in touched:
                        self.assertTrue(
                            (directory / relative).is_file(),
                            f"{patch.name} references {relative}, which the checkout "
                            "no longer has; regenerate the patch after the sync",
                        )


if __name__ == "__main__":
    unittest.main()
