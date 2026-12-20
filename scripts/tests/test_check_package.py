import io
import re
from pathlib import Path
import shutil
import subprocess
import sys
import tarfile
import tempfile
import unittest


sys.path.insert(0, str(Path(__file__).resolve().parent.parent))
import check_package


class PackageInventoryTests(unittest.TestCase):
    def test_rejects_missing_and_unexpected_files(self):
        expected = {"Cargo.toml", "README.md", "src/lib.rs"}
        with self.assertRaisesRegex(ValueError, "README.md"):
            check_package.validate_inventory(expected - {"README.md"}, expected, "fixture")
        for unexpected in ("private-docs/secret.md", "benchmarks/results/data.csv"):
            with self.subTest(unexpected=unexpected):
                with self.assertRaisesRegex(ValueError, "unexpected"):
                    check_package.validate_inventory(expected | {unexpected}, expected, "fixture")

    def test_optional_cargo_metadata_is_allowed(self):
        expected = {"Cargo.toml", "src/lib.rs"}
        check_package.validate_inventory(expected | {".cargo_vcs_info.json"}, expected, "fixture")

    def test_rejects_unsafe_archive_entry(self):
        data = io.BytesIO()
        with tarfile.open(fileobj=data, mode="w:gz") as archive:
            archive.addfile(tarfile.TarInfo("fixture-0.1.0/../private-docs/secret.md"))
        data.seek(0)
        with tarfile.open(fileobj=data, mode="r:gz") as archive:
            with self.assertRaisesRegex(ValueError, "invalid package archive entry"):
                check_package.archive_members(archive, "fixture-0.1.0", set())

    def test_allowlist_and_regression_in_disposable_checkout(self):
        with tempfile.TemporaryDirectory(prefix="package-inventory-test-") as directory:
            root = Path(directory)
            tracked = subprocess.check_output(
                ["git", "ls-files", "-z", "--", "src", "tests"],
                cwd=check_package.ROOT,
                text=True,
            ).split("\0")
            files = ("Cargo.toml", "Cargo.lock", "README.md", "LICENSE", *filter(None, tracked))
            for name in files:
                source = check_package.ROOT / name
                destination = root / name
                destination.parent.mkdir(parents=True, exist_ok=True)
                shutil.copyfile(source, destination)
            subprocess.run(["git", "init", "-q"], cwd=root, check=True)
            subprocess.run(
                ["git", "add", "Cargo.toml", "Cargo.lock", "README.md", "LICENSE", "src", "tests"],
                cwd=root,
                check=True,
            )
            for name in ("private-docs/fixture.md", "benchmarks/results/fixture.csv"):
                fixture = root / name
                fixture.parent.mkdir(parents=True, exist_ok=True)
                fixture.write_text("synthetic fixture\n")

            expected = check_package.expected_files(root)
            check_package.validate_inventory(check_package.listed_files(root), expected, "allowlist")

            manifest = root / "Cargo.toml"
            original = manifest.read_text()
            modified, count = re.subn(
                r"^include\s*=.*$", 'include = ["**"]', original, count=1, flags=re.MULTILINE
            )
            self.assertEqual(count, 1)
            manifest.write_text(modified)
            leaked = check_package.listed_files(root)
            self.assertIn("private-docs/fixture.md", leaked)
            self.assertIn("benchmarks/results/fixture.csv", leaked)
            with self.assertRaisesRegex(ValueError, "unexpected"):
                check_package.validate_inventory(leaked, expected, "regression")


if __name__ == "__main__":
    unittest.main()
