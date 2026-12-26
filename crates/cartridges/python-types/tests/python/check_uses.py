"""The types themselves, tested: mypy accepts `right_uses.py`, and reports in
`wrong_uses.py` each error it announces, and no other."""

from __future__ import annotations

import re
import subprocess
import sys
from pathlib import Path

HERE = Path(__file__).parent


def reported(name: str) -> set[tuple[int, str]]:
    command = ["mypy", "--strict", "--cache-dir=/dev/null", "--no-error-summary"]
    done = subprocess.run(
        [*command, "--hide-error-context", "--no-pretty", str(HERE / name)],
        capture_output=True,
        text=True,
        check=False,
    )
    found = re.findall(r"^[^:]*:(\d+): error: .*\[([a-z-]+)\]$", done.stdout, re.M)
    if done.returncode > 1 or (done.returncode == 1 and not found):
        sys.exit(f"mypy failed:\n{done.stdout}{done.stderr}")
    return {(int(line), code) for line, code in found}


def main() -> None:
    wrong = (HERE / "wrong_uses.py").read_text().splitlines()
    marks = ((n, re.search(r"  # mypy: ([a-z-]+)$", s)) for n, s in enumerate(wrong, 1))
    expected = {(n, mark[1]) for n, mark in marks if mark}
    found = reported("wrong_uses.py")
    for n, code in sorted(expected - found):
        print(f"wrong_uses.py:{n}: no error [{code}]: {wrong[n - 1].strip()}")
    for n, code in sorted(found - expected):
        print(f"wrong_uses.py:{n}: an error [{code}] that is not announced")
    accepted = reported("right_uses.py")
    for n, code in sorted(accepted):
        print(f"right_uses.py:{n}: an error [{code}]")
    if expected != found or accepted:
        sys.exit(1)
    print(f"mypy reports the {len(expected)} wrong uses, and none of the right ones")


main()
