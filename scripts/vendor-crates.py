#!/usr/bin/env python3
"""Make each published crate self-contained before `cargo publish`.

Library code includes files that live outside its crate, at one place in
the repository: models (`model/self/*.tuml`, the lexicon, targets, units),
qed's own generated IR (`generated/self/rust/*.rs`) and examples. A crate on
crates.io holds only its own directory, so this script copies each such
file into `<crate>/vendor/<its path in the repository>` and rewrites the
literal that names it (`include_str!`, `include_bytes!`, `include!`,
`#[path = "…"]`) to the copy.

It runs in CI only, on a fresh checkout, right before packaging; the
repository keeps one source for every file. Files outside `src/` (tests,
templates) are left alone: cargo does not build them when it verifies a
package.

    scripts/vendor-crates.py           copy and rewrite
    scripts/vendor-crates.py --list    print what it would copy, change nothing
"""

import pathlib
import re
import shutil
import sys

ROOT = pathlib.Path(__file__).resolve().parent.parent
LITERAL = re.compile(
    r'((?:include_str|include_bytes|include)!\(\s*"|#\[path\s*=\s*")([^"]+)(")'
)


def published_crates():
    for manifest in sorted([*ROOT.glob("crates/**/Cargo.toml"), *ROOT.glob("components/*/Cargo.toml")]):
        if "publish = false" in manifest.read_text():
            continue
        yield manifest.parent


def main():
    listing = "--list" in sys.argv[1:]
    copied = 0
    for crate in published_crates():
        for source in sorted((crate / "src").rglob("*.rs")):
            text = source.read_text()

            def vendor(m):
                nonlocal copied
                target = (source.parent / m.group(2)).resolve()
                try:
                    target.relative_to(crate)
                    return m.group(0)
                except ValueError:
                    pass
                rel = target.relative_to(ROOT)
                copy = crate / "vendor" / rel
                if not target.is_file():
                    sys.exit(f"{source.relative_to(ROOT)}: {rel} does not exist")
                copied += 1
                if listing:
                    print(f"{crate.relative_to(ROOT)}: {rel}")
                    return m.group(0)
                copy.parent.mkdir(parents=True, exist_ok=True)
                shutil.copyfile(target, copy)
                new = pathlib.Path(
                    *([".."] * len(source.parent.relative_to(crate).parts)),
                    "vendor",
                    rel,
                ).as_posix()
                return m.group(1) + new + m.group(3)

            changed = LITERAL.sub(vendor, text)
            if changed != text and not listing:
                source.write_text(changed)
    print(f"{copied} file(s) {'to vendor' if listing else 'vendored'}")


if __name__ == "__main__":
    main()
