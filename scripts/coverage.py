#!/usr/bin/env python3
"""The code coverage of qed's Rust workspace, measured and kept (step 65j).

    scripts/coverage.py COVERAGE.json [--baseline FILE] [--bless] [--markdown] [--print-floor]

COVERAGE.json is what `cargo llvm-cov --json --summary-only` writes. The lines
are counted per crate (tests apart: the filter is given to llvm-cov), and
compared with the floor kept in the repository (`model/self/coverage.measure`,
one line a crate: its name, its lines and the lines covered):

* a crate whose share of lines covered falls by more than 0.3 points below
  its floor fails (a rounding margin: a change that moves a few lines in a
  large crate is not a fall);
* a crate not in the floor is new, and its figure is told;
* `--bless` writes the floor again, with the figures of this run. A change
  that has to lower it says so there, in the diff, for review.

A number is never the aim. The report lists, for each crate, the files with
the most lines no test reaches, which is what says where a test is missing or
the code is not needed.
"""
import json
import posixpath
import sys

FLOOR = "model/self/coverage.measure"
SLACK = 0.3  # points of a hundred


def crate_of(name: str) -> str:
    """The part of qed a file belongs to: its crate, or its directory."""
    name = posixpath.normpath(name)  # `include!` paths climb out of their crate
    if "/generated/" in name:
        rest = name.split("/generated/", 1)[1].split("/")
        return "generated/" + rest[0]
    if "/crates/" in name:
        rest = name.split("/crates/", 1)[1].split("/")
        return "crates/" + ("/".join(rest[:2]) if rest[0] == "cartridges" else rest[0])
    for marker in ("/bindings/", "/components/"):
        if marker in name:
            rest = name.split(marker, 1)[1].split("/")
            return marker.strip("/") + "/" + rest[0]
    return "other"


def measure(path: str):
    data = json.load(open(path))["data"][0]["files"]
    crates: dict[str, list[int]] = {}
    files: dict[str, list[tuple[int, str]]] = {}
    for f in data:
        lines = f["summary"]["lines"]
        c = crate_of(f["filename"])
        t = crates.setdefault(c, [0, 0])
        t[0] += lines["count"]
        t[1] += lines["covered"]
        missed = lines["count"] - lines["covered"]
        files.setdefault(c, []).append(
            (missed, posixpath.normpath(f["filename"]).split("/" + c + "/", 1)[-1])
        )
    return crates, files


def read_floor(path: str) -> dict[str, tuple[int, int]]:
    out = {}
    try:
        for line in open(path):
            if line.startswith("#") or not line.strip():
                continue
            name, count, covered = line.rstrip("\n").split("\t")
            out[name] = (int(count), int(covered))
    except FileNotFoundError:
        pass
    return out


def share(count: int, covered: int) -> float:
    return 100.0 * covered / count if count else 100.0


def main(argv: list[str]) -> int:
    args = [a for a in argv[1:] if not a.startswith("--")]
    flags = [a for a in argv[1:] if a.startswith("--")]
    baseline = FLOOR
    if "--baseline" in flags:
        baseline = args.pop(1)
    if len(args) != 1:
        print(__doc__, file=sys.stderr)
        return 2
    crates, files = measure(args[0])
    floor = read_floor(baseline)
    total = [sum(v[0] for v in crates.values()), sum(v[1] for v in crates.values())]
    markdown = "--markdown" in flags
    out = []
    if markdown:
        out.append("## Code coverage of qed (lines, tests apart)\n")
        out.append("| Crate | Lines | Covered | Share | Floor | Change |")
        out.append("| --- | ---: | ---: | ---: | ---: | ---: |")
    problems = []
    for name in sorted(crates):
        count, covered = crates[name]
        now = share(count, covered)
        if name in floor:
            was = share(*floor[name])
            change = f"{now - was:+.1f}"
            if now + SLACK < was:
                problems.append(
                    f"{name}: {now:.1f}% of {count} lines, below its floor of {was:.1f}%"
                )
            was_text = f"{was:.1f}%"
        else:
            was_text, change = "new", ""
        row = (name, count, covered, f"{now:.1f}%", was_text, change)
        out.append(
            "| " + " | ".join(str(x) for x in row) + " |"
            if markdown
            else f"{name:<40} {count:>8} {covered:>8} {now:>6.1f}%  floor {was_text:>6} {change}"
        )
    all_now = share(*total)
    out.append(
        f"| **all** | {total[0]} | {total[1]} | {all_now:.1f}% | | |"
        if markdown
        else f"{'all':<40} {total[0]:>8} {total[1]:>8} {all_now:>6.1f}%"
    )
    out.append("")
    out.append("Files with the most lines no test reaches:" if not markdown else "\nFiles with the most lines no test reaches:\n")
    worst = sorted(
        ((m, c, f) for c, fs in files.items() for m, f in fs), reverse=True
    )[:25]
    for missed, c, f in worst:
        out.append(f"- `{c}/{f}`: {missed} lines" if markdown else f"  {missed:>6}  {c}/{f}")
    print("\n".join(out))
    if "--bless" in flags:
        with open(baseline, "w") as w:
            w.write(
                "# The code coverage that CI keeps (scripts/coverage.py, step 65j).\n"
                "# A crate, its lines and the lines a test reaches. Written by\n"
                "# `scripts/coverage.py COVERAGE.json --bless`; a crate may not fall by\n"
                "# more than 0.3 points of its lines below it until it is written again.\n"
            )
            for name in sorted(crates):
                w.write(f"{name}\t{crates[name][0]}\t{crates[name][1]}\n")
        print(f"\n{baseline} written", file=sys.stderr)
    if "--print-floor" in flags:
        print("\n--- floor")
        for name in sorted(crates):
            print(f"{name}\t{crates[name][0]}\t{crates[name][1]}")
        print("--- end")
    for p in problems:
        print(f"error: {p}", file=sys.stderr)
    return 1 if problems else 0


sys.exit(main(sys.argv))
