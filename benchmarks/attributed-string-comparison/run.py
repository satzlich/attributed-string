#!/usr/bin/env python3
"""Build and compare the attributed-string Rust and Foundation benchmarks."""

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
        sample = int(row["sample"])
        key = (case, implementation)
        if sample in samples.setdefault(key, {}):
            raise ValueError(f"duplicate sample for {key}: {sample}")
        samples[key][sample] = float(row["ns_per_operation"])
    return samples


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--bytes", type=int, default=65_536)
    parser.add_argument("--samples", type=int, default=7)
    parser.add_argument("--iterations", type=int, default=256)
    parser.add_argument("--toolchain", default="1.90")
    parser.add_argument("--output", type=Path)
    args = parser.parse_args()
    if args.bytes < 1_024 or args.bytes % 256:
        parser.error("--bytes must be >= 1024 and divisible by 256")
    if args.samples < 1 or args.iterations < 1:
        parser.error("--samples and --iterations must be positive")

    target = HERE / "target"
    target.mkdir(exist_ok=True)
    rust_binary = target / "release" / "attributed-string-comparison"
    swift_binary = target / "foundation-comparison"
    command(
        [
            "rustup",
            "run",
            args.toolchain,
            "cargo",
            "build",
            "--release",
            "--locked",
            "--manifest-path",
            str(HERE / "Cargo.toml"),
        ]
    )
    command(
        [
            "swiftc",
            "-O",
            str(HERE / "swift" / "main.swift"),
            "-o",
            str(swift_binary),
        ]
    )
    options = [
        "--bytes",
        str(args.bytes),
        "--samples",
        str(args.samples),
        "--iterations",
        str(args.iterations),
    ]
    rust_output = command([str(rust_binary), *options], stdout=subprocess.PIPE).stdout
    swift_output = command([str(swift_binary), *options], stdout=subprocess.PIPE).stdout
    rust_samples = parse_samples(rust_output)
    swift_samples = parse_samples(swift_output)

    expected_cases = {case for case, _ in rust_samples}
    if expected_cases != {case for case, _ in swift_samples}:
        raise ValueError("Rust and Swift benchmark case inventories differ")
    expected_samples = set(range(args.samples))
    for language, data in (("Rust", rust_samples), ("Swift", swift_samples)):
        for case, values in data.items():
            if set(values) != expected_samples:
                raise ValueError(f"{language} sample count mismatch for {case}")

    output = args.output or HERE / "results" / datetime.datetime.now().strftime("%Y%m%d-%H%M%S")
    output.mkdir(parents=True, exist_ok=False)
    with (output / "samples.csv").open("w", newline="", encoding="utf-8") as file:
        writer = csv.writer(file)
        writer.writerow(["case", "sample", "ns_per_operation", "implementation"])
        for data, implementation in (
            (rust_samples, "Rust"),
            (swift_samples, "Foundation"),
        ):
            for (case, _), values in sorted(data.items()):
                for sample, value in sorted(values.items()):
                    writer.writerow([case, sample, f"{value:.3f}", implementation])

    with (output / "summary.csv").open("w", newline="", encoding="utf-8") as file:
        writer = csv.writer(file)
        writer.writerow(["case", "rust_median_ns", "foundation_median_ns", "rust_over_foundation"])
        for case in sorted(expected_cases):
            rust = statistics.median(rust_samples[case, "rust"].values())
            foundation = statistics.median(swift_samples[case, "swift"].values())
            writer.writerow(
                [
                    case,
                    f"{rust:.3f}",
                    f"{foundation:.3f}",
                    f"{rust / foundation:.6f}",
                ]
            )

    metadata = [
        f"Date: {datetime.datetime.now().astimezone().isoformat()}",
        f"OS: {platform.platform()}",
        f"Machine: {platform.machine()}",
        f"Rust: {subprocess.check_output(['rustup', 'run', args.toolchain, 'rustc', '--version'], text=True).strip()}",
        f"Swift: {subprocess.check_output(['swift', '--version'], text=True).splitlines()[0]}",
        f"Rust toolchain: {args.toolchain}",
        f"Bytes: {args.bytes}",
        f"Samples: {args.samples}",
        f"Iterations per sample: {args.iterations}",
        "See README.md for case semantics and comparison limitations.",
    ]
    (output / "metadata.txt").write_text("\n".join(metadata) + "\n", encoding="utf-8")
    print(f"Results: {output}")


if __name__ == "__main__":
    main()
