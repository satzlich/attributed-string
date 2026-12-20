#!/usr/bin/env python3
"""Build a fresh downstream consumer of the verified package archive."""

import json
import os
from pathlib import Path
import shutil
import subprocess
import tarfile
import tempfile

import check_package


def main():
    root = check_package.ROOT
    package, target = check_package.package_metadata(root)
    prefix = f"{package['name']}-{package['version']}"
    archive_path = target / "package" / f"{prefix}.crate"
    expected = check_package.expected_files(root)

    with tempfile.TemporaryDirectory(prefix="attributed-string-consumer-") as directory:
        base = Path(directory)
        package_dir = base / prefix
        with tarfile.open(archive_path, "r:gz") as archive:
            for member, relative in check_package.archive_members(archive, prefix, expected):
                destination = package_dir / relative
                destination.parent.mkdir(parents=True, exist_ok=True)
                with archive.extractfile(member) as source, destination.open("wb") as target_file:
                    shutil.copyfileobj(source, target_file)

        consumer = base / "consumer"
        (consumer / "src").mkdir(parents=True)
        (consumer / "Cargo.toml").write_text(
            "[package]\n"
            'name = "package-consumer"\n'
            'version = "0.1.0"\n'
            'edition = "2021"\n'
            'rust-version = "1.90"\n\n'
            "[dependencies]\n"
            f"attributed-string = {{ path = {json.dumps(str(package_dir))}, "
            f"version = {json.dumps(package['version'])} }}\n"
        )
        (consumer / "src" / "main.rs").write_text(
            "use attributed_string::{BigString, Off};\n"
            "fn main() {\n"
            '    let text = BigString::<Off, Off>::from_text("hello");\n'
            "    assert_eq!(text.len_bytes(), 5);\n"
            "}\n"
        )
        env = {**os.environ, "CARGO_TARGET_DIR": str(consumer / "target")}
        subprocess.run(
            ["cargo", "run", "--manifest-path", str(consumer / "Cargo.toml")],
            env=env,
            check=True,
        )
        subprocess.run(
            ["cargo", "tree", "--locked", "--manifest-path", str(consumer / "Cargo.toml")],
            env=env,
            check=True,
        )
        print("Fresh downstream consumer built and ran successfully.")


if __name__ == "__main__":
    main()
