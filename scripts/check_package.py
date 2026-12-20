#!/usr/bin/env python3
"""Verify the complete Cargo package inventory and generated archive."""

import json
from pathlib import Path, PurePosixPath
import subprocess
import sys
import tarfile


ROOT = Path(__file__).resolve().parent.parent
REQUIRED = {"Cargo.lock", "Cargo.toml", "Cargo.toml.orig", "LICENSE", "README.md"}
REQUIRED_SOURCE = {
    "src/lib.rs",
    "tests/attribute_map.rs",
    "tests/attributed_string.rs",
    "tests/big_string.rs",
    "tests/normalization.rs",
}
OPTIONAL = {".cargo_vcs_info.json"}
FORBIDDEN_COMPONENTS = {"benchmarks", "private-docs", "results", "target"}


def output(command, root):
    return subprocess.check_output(command, cwd=root, text=True)


def expected_files(root):
    tracked = output(["git", "ls-files", "-z", "--", "src", "tests"], root).split("\0")
    sources = {path for path in tracked if path}
    for path in sources:
        parts = PurePosixPath(path).parts
        if (
            not path.endswith(".rs")
            or any(part.startswith(".") or part in FORBIDDEN_COMPONENTS for part in parts)
        ):
            raise ValueError(f"unreviewed tracked source or test path: {path}")
    missing = REQUIRED_SOURCE - sources
    if missing:
        raise ValueError(f"required tracked files are missing: {sorted(missing)}")
    return REQUIRED | sources


def validate_inventory(paths, expected, label):
    paths = list(paths)
    if len(paths) != len(set(paths)):
        raise ValueError(f"{label} contains duplicate paths")
    actual = set(paths)
    missing = expected - actual
    unexpected = actual - expected - OPTIONAL
    if missing or unexpected:
        raise ValueError(
            f"{label} mismatch: missing={sorted(missing)}, unexpected={sorted(unexpected)}"
        )


def listed_files(root):
    return output(
        ["cargo", "package", "--list", "--locked", "--allow-dirty"], root
    ).splitlines()


def package_metadata(root):
    metadata = json.loads(
        output(["cargo", "metadata", "--locked", "--no-deps", "--format-version", "1"], root)
    )
    manifest = (root / "Cargo.toml").resolve()
    package = next(
        package
        for package in metadata["packages"]
        if Path(package["manifest_path"]).resolve() == manifest
    )
    return package, Path(metadata["target_directory"])


def archive_members(archive, prefix, expected):
    members = []
    for member in archive.getmembers():
        path = PurePosixPath(member.name)
        if (
            not member.isfile()
            or not path.parts
            or path.parts[0] != prefix
            or any(part in (".", "..") for part in path.parts)
        ):
            raise ValueError(f"invalid package archive entry: {member.name}")
        relative = PurePosixPath(*path.parts[1:]).as_posix()
        if member.name != f"{prefix}/{relative}":
            raise ValueError(f"invalid package archive entry: {member.name}")
        members.append((member, relative))
    validate_inventory((relative for _, relative in members), expected, "package archive")
    return members


def main():
    expected = expected_files(ROOT)
    validate_inventory(listed_files(ROOT), expected, "package list")
    subprocess.run(
        ["cargo", "package", "--no-verify", "--locked", "--allow-dirty"],
        cwd=ROOT,
        check=True,
    )
    package, target = package_metadata(ROOT)
    prefix = f"{package['name']}-{package['version']}"
    archive_path = target / "package" / f"{prefix}.crate"
    with tarfile.open(archive_path, "r:gz") as archive:
        members = archive_members(archive, prefix, expected)
    print(f"Package inventory verified: {len(members)} reviewed files.")


if __name__ == "__main__":
    try:
        main()
    except ValueError as error:
        print(f"Package check failed: {error}", file=sys.stderr)
        sys.exit(1)
