#!/usr/bin/env python3
"""Measure merges on qed's own history (roadmap step 61): what Git stops on and
`qed merge` does, and what Git accepts and the gate refuses.

    scripts/measure-merges.py QED [--history DIR] [--out FILE.json]

Pairs: two recorded sessions of one model, both patches applied to the text the
earlier one was recorded on: changes really made, as if at the same time. A
patch that does not apply there is left out, and counted. `--history` adds the
models of real merges, one directory each with `base`, `ours` and `theirs`
(`scripts/measure-merges.py --extract DIR` writes them from the merge commits
of this repository). Needs the Lean gate, as `qed` does.
"""

import json
import pathlib
import shutil
import subprocess
import sys
import tempfile

ROOT = pathlib.Path(__file__).resolve().parent.parent


def run(*args, cwd=None):
    return subprocess.run([str(a) for a in args], capture_output=True, text=True, cwd=cwd)


def extract(to):
    """The models both parents of a merge commit changed, with all models beside."""
    git = lambda *a: run("git", *a, cwd=ROOT)
    n = 0
    for m in git("log", "--all", "--merges", "--format=%H").stdout.split():
        parents = git("log", "-1", "--format=%P", m).stdout.split()
        if len(parents) != 2:
            continue
        base = git("merge-base", *parents).stdout.strip()
        changed = [
            set(git("diff", "--name-only", base, p, "--", "model/self", "model/domain").stdout.split())
            for p in parents
        ]
        for f in sorted(changed[0] & changed[1]):
            if not f.endswith(".tuml"):
                continue
            into = to / f"{m[:8]}-{pathlib.Path(f).stem}"
            texts = [git("show", f"{r}:{f}") for r in (base, *parents)]
            if any(t.returncode for t in texts):
                continue
            into.mkdir(parents=True, exist_ok=True)
            # What the merge left of the models beside it is what it uses.
            directory = str(pathlib.Path(f).parent)
            for other in git("ls-tree", "--name-only", f"{m}:{directory}").stdout.split():
                if other.endswith(".tuml"):
                    (into / other).write_text(git("show", f"{m}:{directory}/{other}").stdout)
            (into / "model").write_text(pathlib.Path(f).name)
            for name, t in zip(("base", "ours", "theirs"), texts):
                (into / name).write_text(t.stdout)
            n += 1
    print(f"{n} models changed on both sides of a merge")


def one(qed, where, name, texts):
    """What Git and qed do with one pair, in the directory `where`."""
    paths = [where / f"{n}.text" for n in ("base", "ours", "theirs")]
    for p, t in zip(paths, texts):
        p.write_text(t)
    base, ours, theirs = paths
    lines = run("git", "merge-file", "-p", ours, base, theirs)
    target = where / name
    git = "conflict" if lines.returncode else "merged"
    if git == "merged":
        target.write_text(lines.stdout)
        checked = run(qed, "check", target)
        git = "merged" if checked.returncode == 0 else "refused"
    target.write_text(texts[1])
    done = run(qed, "merge", base, ours, theirs, "--path", target, "--json")
    try:
        result = json.loads(done.stdout)
    except json.JSONDecodeError:
        return git, "failed", [], done.stderr[-300:]
    rules = sorted({c["rule"] for c in result.get("conflicts", [])})
    if result["passes"]:
        mine = "merged"
    elif rules and rules != ["M.Together"]:
        mine = "conflict"
    else:
        mine = "refused"
    return git, mine, rules + ["surprising"] * bool(result.get("surprising")), ""


def pairs(qed, work):
    """Pairs of recorded changes of one model on the text of the earlier."""
    by_model = {}
    for s in sorted((ROOT / "model/sessions").iterdir()):
        before = s / "before.tuml"
        rounds = sorted(s.glob("round-*.tpatch"), key=lambda p: int(p.stem.split("-")[1]))
        if before.exists() and (s / "result.tuml").exists():
            name = before.read_text().split(",")[0].removeprefix("Model ").strip()
            by_model.setdefault(name, []).append((s, rounds[-1]))
    skipped = 0
    for name, sessions in sorted(by_model.items()):
        for s, patch in sessions:
            where = work / s.name
            shutil.copytree(s, where)
            base = (where / "before.tuml").read_text()
            mine = (s / "result.tuml").read_text()
            for other, theirs in sessions:
                # Each unordered pair on either text it can be made on.
                if other == s:
                    continue
                r = run(qed, "apply", where / "before.tuml", theirs, "--dry-run")
                if r.returncode != 0 or r.stdout == base:
                    skipped += 1
                    continue
                yield f"{s.name} + {other.name}", where, "before.tuml", (base, mine, r.stdout)
            shutil.rmtree(where)
    print(f"{skipped} pairs left out: one patch does not apply to the other's text", file=sys.stderr)


def main():
    args = sys.argv[1:]
    if args[:1] == ["--extract"]:
        return extract(pathlib.Path(args[1]))
    qed = pathlib.Path(args[0]).resolve()
    option = lambda n: args[args.index(n) + 1] if n in args else None
    table, cases, failed = {}, [], []
    with tempfile.TemporaryDirectory() as tmp:
        work = pathlib.Path(tmp)
        sources = [("sessions", pairs(qed, work))]
        if history := option("--history"):
            real = [
                (d.name, d, (d / "model").read_text(), tuple((d / n).read_text() for n in ("base", "ours", "theirs")))
                for d in sorted(pathlib.Path(history).iterdir())
            ]
            sources.append(("merges", real))
        for source, items in sources:
            for name, where, model, texts in items:
                git, mine, rules, error = one(qed, where, model, texts)
                key = f"{source}: git {git}, qed {mine}"
                table[key] = table.get(key, 0) + 1
                cases.append({"case": name, "git": git, "qed": mine, "rules": rules})
                if error:
                    failed.append((name, error))
    for k in sorted(table):
        print(f"{table[k]:5} {k}")
    kinds = {}
    for c in cases:
        for r in c["rules"]:
            kinds[r] = kinds.get(r, 0) + 1
    print("conflicts by kind:", kinds)
    for name, error in failed[:20]:
        print(f"failed: {name}: {error}")
    if out := option("--out"):
        # Those that merge are only counted.
        asked = [c for c in cases if c["qed"] != "merged"]
        lines = ",\n".join("  " + json.dumps(c, sort_keys=True) for c in asked)
        head = json.dumps({"summary": table, "kinds": kinds}, indent=1, sort_keys=True)
        text = f'{head[:-2]},\n "asked": [\n{lines}\n ]\n}}'
        pathlib.Path(out).write_text(text + "\n")


if __name__ == "__main__":
    main()
