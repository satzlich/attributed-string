#!/usr/bin/env python3
"""Run the pinned BigString/Zed comparison and retain its raw measurements."""

import argparse
import csv
import datetime
import hashlib
import json
import os
from pathlib import Path
import platform
import re
import statistics
import subprocess
import sys

HERE = Path(__file__).resolve().parent
ROOT = HERE.parent.parent
ZED_REV = "3db79f291a3d326ab8589d1aa6a81f87300154bb"
SAMPLES = 7
TRACKED = set(
    "newline_count tab_count newline_select tab_select newline_rank tab_rank "
    "newline_count_in tab_count_in byte_to_point point_to_byte byte_to_point16 "
    "point16_to_byte point_to_point16 point16_to_point point_to_utf16_offset "
    "point16_to_utf16_offset utf16_offset_to_point16 line_len".split()
)
UNITS = {
    "mixed": 'fn main() { let x = "café 😀"; }\n\t',
    "ascii": 'fn main() { let x = "abc xyz"; }\n\t',
    "dense": "😀é日漢🇺🇸a\n\t",
    "long-line": "fn café😀 xyz; " * 512 + "\n\t",
}


def command(*args, cwd=None):
    return subprocess.run(
        args, cwd=cwd, check=True, text=True, stdout=subprocess.PIPE
    ).stdout.strip()


def digest(data):
    return hashlib.sha256(data).hexdigest()


def check_reference(path):
    path = path.resolve(strict=True)
    revision = command("git", "-C", str(path), "rev-parse", "HEAD")
    if revision != ZED_REV:
        raise ValueError(f"Zed revision {revision} does not match {ZED_REV}")
    if command("git", "-C", str(path), "status", "--porcelain", "--untracked-files=no"):
        raise ValueError("Zed checkout has tracked modifications")
    for source in ("crates/rope/src/rope.rs", "crates/ztracing_macro/src/lib.rs"):
        if not (path / source).is_file():
            raise ValueError(f"Zed checkout is missing {source}")
    link = HERE / "reference"
    if link.is_symlink():
        if link.resolve() != path:
            raise ValueError(f"{link} points to a different checkout")
    elif link.exists():
        raise ValueError(f"{link} exists and is not a symlink")
    else:
        link.symlink_to(path, target_is_directory=True)
    return revision


def load_cases():
    with (HERE / "cases.csv").open(newline="", encoding="utf-8") as file:
        rows = list(csv.DictReader(file))
    cases = {row["case"]: row for row in rows}
    if len(cases) != len(rows):
        raise ValueError("duplicate case in cases.csv")
    for row in rows:
        if row["kind"] not in ("direct", "adapter", "none"):
            raise ValueError(f"invalid comparison kind for {row['case']}")
        if row["scope"] not in ("large", "edge"):
            raise ValueError(f"invalid scope for {row['case']}")
        if bool(row["reference"]) != (row["kind"] != "none"):
            raise ValueError(f"inconsistent reference for {row['case']}")
    public = set()
    for path in (ROOT / "src" / "big_string").glob("*.rs"):
        public.update(re.findall(r"\bpub fn\s+(\w+)\s*(?:<|\()", path.read_text()))
    missing = public - {row["method"] for row in rows}
    if missing:
        raise ValueError(f"public methods absent from cases.csv: {sorted(missing)}")
    return cases


def source_hashes():
    paths = [ROOT / "Cargo.toml", ROOT / "Cargo.lock"]
    paths.extend(sorted((ROOT / "src").rglob("*.rs")))
    paths.extend(HERE / p for p in (
        "Cargo.toml", "Cargo.lock", "cases.csv", "run.py",
        "zed-rope/Cargo.toml", "ztracing/Cargo.toml",
    ))
    paths.extend(sorted((HERE / "src").rglob("*.rs")))
    paths.extend(sorted((HERE / "tests").rglob("*.rs")))
    paths.extend(sorted((HERE / "tests").rglob("*.py")))
    return {str(p.relative_to(ROOT)): digest(p.read_bytes()) for p in paths}


def run_binary(binary, text_path, policy, check_only):
    env = {k: v for k, v in os.environ.items() if not k.startswith("BENCH_")}
    env["RAYON_NUM_THREADS"] = "1"
    if text_path is not None:
        env["BENCH_INPUT"] = str(text_path)
    if policy == "off-off":
        env["BENCH_OFF"] = "1"
    if check_only:
        env["BENCH_CHECK_ONLY"] = "1"
    return subprocess.run(
        [str(HERE / "target" / "release" / binary)],
        check=True, env=env, text=True, stdout=subprocess.PIPE,
    ).stdout


def parse_samples(text):
    rows = list(csv.DictReader(text.splitlines()))
    samples = {}
    for row in rows:
        case, implementation = row["case"].rsplit("/", 1)
        key = (case, "big" if implementation == "big" else "zed")
        if implementation != "big" and not implementation.startswith("zed"):
            raise ValueError(f"unknown implementation {implementation}")
        sample = int(row["sample"])
        if sample in samples.setdefault(key, {}):
            raise ValueError(f"duplicate sample {key} {sample}")
        value = float(row["ns_per_operation"])
        if value <= 0:
            raise ValueError(f"nonpositive timing for {key}")
        samples[key][sample] = value
    for key, values in samples.items():
        if set(values) != set(range(SAMPLES)):
            raise ValueError(f"expected {SAMPLES} samples for {key}")
    return {key: statistics.median(values.values()) for key, values in samples.items()}


def validate_samples(samples, cases, policy, scope):
    expected = {case for case, row in cases.items() if row["scope"] == scope}
    expected -= TRACKED if policy == "off-off" else set()
    actual = {case for case, implementation in samples if implementation == "big"}
    if actual != expected:
        raise ValueError(f"case inventory mismatch: missing={expected - actual}, extra={actual - expected}")
    expected_zed = {case for case in expected if cases[case]["kind"] != "none"}
    actual_zed = {case for case, implementation in samples if implementation == "zed"}
    if actual_zed != expected_zed:
        raise ValueError(f"reference inventory mismatch: missing={expected_zed - actual_zed}, extra={actual_zed - expected_zed}")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--zed", required=True, type=Path, help="clean checkout at the pinned revision")
    parser.add_argument("--output", required=True, type=Path, help="new directory for inputs and results")
    parser.add_argument("--toolchain", default="nightly", help="installed rustup toolchain")
    parser.add_argument("--pairs", type=int, default=3, help="independent runs per corpus and policy")
    parser.add_argument("--bytes", type=int, default=1_048_576, help="target bytes per corpus")
    parser.add_argument("--check-only", action="store_true", help="run correctness checks without timing")
    parser.add_argument("--offline", action="store_true", help="build using Cargo's existing cache")
    args = parser.parse_args()
    if args.pairs < 1 or args.bytes < 2048:
        parser.error("--pairs must be positive and --bytes must be at least 2048")
    output = args.output.resolve()
    if output.exists():
        parser.error(f"output already exists: {output}")
    revision = check_reference(args.zed)
    cases = load_cases()
    subprocess.run(
        [sys.executable, "-B", "-m", "unittest", "discover", "-s", str(HERE / "tests"), "-p", "test_*.py"],
        cwd=HERE, check=True,
    )
    build = ["cargo", f"+{args.toolchain}", "build", "--release", "--locked"]
    if args.offline:
        build.append("--offline")
    build_env = os.environ.copy()
    build_env["CARGO_TARGET_DIR"] = str(HERE / "target")
    if build_env.get("CARGO_BUILD_TARGET"):
        raise ValueError("unset CARGO_BUILD_TARGET to run the native benchmark")
    subprocess.run(build, cwd=HERE, check=True, env=build_env)
    test = ["cargo", f"+{args.toolchain}", "test", "--release", "--locked"]
    if args.offline:
        test.append("--offline")
    subprocess.run(test, cwd=HERE, check=True, env=build_env)
    output.mkdir(parents=True)

    cpu = platform.processor()
    if sys.platform == "darwin":
        cpu = command("sysctl", "-n", "machdep.cpu.brand_string")
    metadata = {
        "bigstring_revision": command("git", "rev-parse", "HEAD", cwd=ROOT),
        "bigstring_status": command("git", "status", "--porcelain", cwd=ROOT),
        "zed_revision": revision,
        "source_sha256": source_hashes(),
        "rustc": command("rustc", f"+{args.toolchain}", "-Vv"),
        "cargo": command("cargo", f"+{args.toolchain}", "-V"),
        "os": platform.platform(),
        "cpu": cpu,
        "started_utc": datetime.datetime.now(datetime.timezone.utc).isoformat(),
        "profile": "release, debug=1",
        "rayon_threads": 1,
        "environment": {k: os.environ[k] for k in ("RUSTFLAGS", "CARGO_ENCODED_RUSTFLAGS", "CARGO_BUILD_TARGET") if k in os.environ},
        "generator": "repeated-units-v1",
        "query_positions": 4096,
        "edit_positions": 512,
        "position_seed": "0x7d800a197f4a7c15",
        "samples_per_run": SAMPLES,
        "runs": args.pairs,
        "check_only": args.check_only,
        "corpora": {},
    }
    results = {}
    for corpus in (*UNITS, "edge"):
        text_path = None
        if corpus != "edge":
            unit = UNITS[corpus].encode("utf-8")
            text = unit * (args.bytes // len(unit))
            if len(text) <= 1024:
                raise ValueError(f"{corpus} corpus must exceed 1024 bytes; increase --bytes")
            text_path = output / f"{corpus}.txt"
            text_path.write_bytes(text)
            metadata["corpora"][corpus] = {"bytes": len(text), "sha256": digest(text)}
        else:
            env = {k: v for k, v in os.environ.items() if not k.startswith("BENCH_")}
            env["BENCH_LIST_FIXTURES"] = "1"
            listing = subprocess.run(
                [str(HERE / "target" / "release" / "edges")],
                check=True, env=env, text=True, stdout=subprocess.PIPE,
            ).stdout
            fixtures = {name: bytes.fromhex(value) for name, value in csv.reader(listing.splitlines())}
            metadata["corpora"][corpus] = {
                name: {"bytes": len(text), "sha256": digest(text)}
                for name, text in fixtures.items()
            }
        for policy in ("on-on", "off-off"):
            count = 1 if args.check_only else args.pairs
            for run in range(count):
                print(f"{corpus} {policy} run {run + 1}/{count}", flush=True)
                pieces = []
                for binary in (("queries", "edits") if corpus != "edge" else ("edges",)):
                    raw = run_binary(binary, text_path, policy, args.check_only)
                    if not args.check_only:
                        pieces.append(parse_samples(raw))
                        sample_path = output / "samples.csv"
                        new_file = not sample_path.exists()
                        with sample_path.open("a", newline="", encoding="utf-8") as file:
                            writer = csv.writer(file)
                            if new_file:
                                writer.writerow(["corpus", "policy", "run", "binary", "case", "sample", "ns_per_operation"])
                            for row in csv.DictReader(raw.splitlines()):
                                writer.writerow([corpus, policy, run + 1, binary, row["case"], row["sample"], row["ns_per_operation"]])
                if not args.check_only:
                    combined = {}
                    for piece in pieces:
                        if set(combined) & set(piece):
                            raise ValueError("duplicate cases across benchmark binaries")
                        combined.update(piece)
                    validate_samples(combined, cases, policy, "edge" if corpus == "edge" else "large")
                    results[corpus, policy, run] = combined
        if text_path is not None:
            text_path.unlink()
    (output / "metadata.json").write_text(json.dumps(metadata, indent=2) + "\n", encoding="utf-8")
    (output / "cases.json").write_text(json.dumps(list(cases.values()), indent=2) + "\n", encoding="utf-8")
    if args.check_only:
        return

    report = [
        "# BigString and Zed benchmark",
        "",
        f"BigString revision: `{metadata['bigstring_revision']}`; Zed revision: `{revision}`.",
        f"{args.pairs} independent runs, {SAMPLES} samples per run after warm-up; "
        "times are nanoseconds per operation.",
        "Ratio is the median of paired On/On BigString/Zed ratios; blank means no "
        "comparable reference or a sub-nanosecond measurement.",
        "Direct and adapter comparisons are distinguished below; Off/Off has no Zed ratio.",
        "",
        "| Corpus | Case | Kind | On/On ns | Off/Off ns | Zed ns | Paired ratio |",
        "| --- | --- | --- | ---: | ---: | ---: | ---: |",
    ]
    with (output / "summary.csv").open("w", newline="", encoding="utf-8") as file:
        writer = csv.writer(file)
        writer.writerow(["corpus", "case", "method", "reference", "kind", "on_ns", "off_ns", "zed_ns", "paired_ratio"])
        for corpus in (*UNITS, "edge"):
            for case, definition in cases.items():
                if definition["scope"] != ("edge" if corpus == "edge" else "large"):
                    continue
                on = [results[corpus, "on-on", n][case, "big"] for n in range(args.pairs)]
                off = [results[corpus, "off-off", n][case, "big"] for n in range(args.pairs)] if case not in TRACKED else []
                zed = [results[corpus, "on-on", n][case, "zed"] for n in range(args.pairs)] if definition["kind"] != "none" else []
                ratio = ""
                if zed and min(on + zed) >= 1:
                    ratio = f"{statistics.median(a / b for a, b in zip(on, zed)):.4f}"
                row = [
                    corpus, case, definition["method"], definition["reference"], definition["kind"],
                    f"{statistics.median(on):.3f}", f"{statistics.median(off):.3f}" if off else "",
                    f"{statistics.median(zed):.3f}" if zed else "", ratio,
                ]
                writer.writerow(row)
                report.append(f"| {corpus} | {case} | {definition['kind']} | {row[5]} | {row[6] or '—'} | {row[7] or '—'} | {ratio or '—'} |")
    (output / "report.md").write_text("\n".join(report) + "\n", encoding="utf-8")
    print(f"Results saved in {output}")


if __name__ == "__main__":
    main()
