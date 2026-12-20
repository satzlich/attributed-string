#!/usr/bin/env python3
"""Compare this crate's attributed strings with a local textkit-rs checkout."""

import argparse
import csv
import datetime
import platform
import statistics
import subprocess
from pathlib import Path

HERE = Path(__file__).resolve().parent
ROOT = HERE.parent.parent


def command(args, **kwargs):
    return subprocess.run(args, check=True, text=True, **kwargs)


def parse_samples(output):
    rows = list(csv.DictReader(output.splitlines()))
    samples = {}
    for row in rows:
        case, implementation = row["case"].rsplit("/", 1)
        key = (case, implementation)
        sample = int(row["sample"])
        if sample in samples.setdefault(key, {}):
            raise ValueError(f"duplicate sample for {key}: {sample}")
        samples[key][sample] = float(row["ns_per_operation"])
    return samples


def git_value(repository, *args):
    return subprocess.check_output(
        ["git", "-C", str(repository), *args], text=True
    ).strip()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--textkit",
        type=Path,
        default=Path.home() / "workplace" / "satzlich" / "textkit-rs",
    )
    parser.add_argument("--bytes", type=int, default=65_536)
    parser.add_argument("--samples", type=int, default=7)
    parser.add_argument("--iterations", type=int, default=256)
    parser.add_argument("--toolchain", default="stable")
    parser.add_argument("--output", type=Path)
    args = parser.parse_args()

    if args.bytes < 1_024 or args.bytes % 256:
        parser.error("--bytes must be >= 1024 and divisible by 256")
    if args.samples < 1 or args.iterations < 1:
        parser.error("--samples and --iterations must be positive")
    textkit = args.textkit.resolve()
    textkit_manifest = textkit / "crates" / "textkit-rs" / "Cargo.toml"
    if not textkit_manifest.is_file():
        parser.error(f"textkit-rs manifest not found: {textkit_manifest}")

    build_dir = HERE / "target" / "comparison"
    build_dir.mkdir(parents=True, exist_ok=True)
    binary_name = "textkit-comparison"
    manifest = build_dir / "Cargo.toml"
    manifest.write_text(
        f"""[package]
name = "textkit-comparison"
version = "0.1.0"
edition = "2024"
publish = false

[dependencies]
attributed-string = {{ path = {str(ROOT)!r} }}
sorted_vector_map = "0.2"
textkit-rs = {{ path = {str(textkit / "crates" / "textkit-rs")!r} }}

[[bin]]
name = "{binary_name}"
path = {str(HERE / "src" / "main.rs")!r}
""",
        encoding="utf-8",
    )
    cargo = ["rustup", "run", args.toolchain, "cargo", "build", "--release"]
    if (build_dir / "Cargo.lock").exists():
        cargo.append("--locked")
    cargo.extend(["--manifest-path", str(manifest)])
    command(cargo)

    options = [
        "--bytes",
        str(args.bytes),
        "--samples",
        str(args.samples),
        "--iterations",
        str(args.iterations),
    ]
    binary = build_dir / "target" / "release" / binary_name
    output = command([str(binary), *options], stdout=subprocess.PIPE).stdout
    samples = parse_samples(output)

    cases = {case for case, _ in samples}
    for case in cases:
        if (case, "current") not in samples or (case, "textkit") not in samples:
            raise ValueError(f"missing paired implementation for {case}")
    expected_samples = set(range(args.samples))
    for key, values in samples.items():
        if set(values) != expected_samples:
            raise ValueError(f"sample count mismatch for {key}")

    output_dir = args.output or HERE / "results" / datetime.datetime.now().strftime("%Y%m%d-%H%M%S")
    output_dir.mkdir(parents=True, exist_ok=False)
    with (output_dir / "samples.csv").open("w", newline="", encoding="utf-8") as file:
        writer = csv.writer(file)
        writer.writerow(["case", "sample", "ns_per_operation", "implementation"])
        for (case, implementation), values in sorted(samples.items()):
            for sample, value in sorted(values.items()):
                writer.writerow([case, sample, f"{value:.3f}", implementation])

    with (output_dir / "summary.csv").open("w", newline="", encoding="utf-8") as file:
        writer = csv.writer(file)
        writer.writerow(["case", "current_median_ns", "textkit_median_ns", "current_over_textkit"])
        for case in sorted(cases):
            current = statistics.median(samples[case, "current"].values())
            textkit_median = statistics.median(samples[case, "textkit"].values())
            writer.writerow(
                [
                    case,
                    f"{current:.3f}",
                    f"{textkit_median:.3f}",
                    f"{current / textkit_median:.6f}",
                ]
            )

    metadata = [
        f"Date: {datetime.datetime.now().astimezone().isoformat()}",
        f"OS: {platform.platform()}",
        f"Machine: {platform.machine()}",
        f"Rust: {subprocess.check_output(['rustup', 'run', args.toolchain, 'rustc', '--version'], text=True).strip()}",
        f"Toolchain: {args.toolchain}",
        f"Bytes: {args.bytes}",
        f"Samples: {args.samples}",
        f"Iterations per sample: {args.iterations}",
        f"Attributed-string revision: {git_value(ROOT, 'rev-parse', 'HEAD')}",
        f"Attributed-string status: {git_value(ROOT, 'status', '--porcelain') or 'clean'}",
        f"textkit-rs revision: {git_value(textkit, 'rev-parse', 'HEAD')}",
        f"textkit-rs status: {git_value(textkit, 'status', '--porcelain') or 'clean'}",
    ]
    (output_dir / "metadata.txt").write_text("\n".join(metadata) + "\n", encoding="utf-8")
    print(f"Results: {output_dir}")


if __name__ == "__main__":
    main()
