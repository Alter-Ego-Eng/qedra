#!/usr/bin/env python3
"""The migrations of a plan do what they say, on a real PostgreSQL (step 64c).

For each pair of models in model/fixtures/migrations, and for each recorded
session whose model has a database: the schema of the old model, its rows,
`forward`; then the schema is the one made for an empty database, and the rows
say what `kept.txt` holds. `back`; then it is the old schema again, with the
rows there were, unless the plan said that going back does not restore them.
A migration that stops (`stops`, `back-stops`) changes nothing.

Usage: scripts/check-migrations.py (needs Docker, the Lean gate, target/debug/qed)
"""

import json
import os
import pathlib
import shutil
import subprocess
import sys
import tempfile
import time

ROOT = pathlib.Path(__file__).resolve().parent.parent
QED = os.environ.get("QED", str(ROOT / "target/debug/qed"))
os.environ.setdefault("QED_CHECK", str(ROOT / "lean/.lake/build/bin/qed-check"))
IMAGE = "postgres:17.12-alpine"
NAME = f"qed-migrations-{os.getpid()}"

# What a database has, in no order of its own: a column that was added is the
# last one of its table.
CATALOGUE = """
SELECT 'column', table_name, column_name, data_type, udt_name, character_maximum_length, is_nullable, column_default,
  col_description(format('%I', table_name)::regclass, ordinal_position)
  FROM information_schema.columns WHERE table_schema = 'public' AND table_name <> 'qed_schema'
UNION ALL SELECT 'constraint', conrelid::regclass::text, conname, pg_get_constraintdef(oid), NULL, NULL, NULL, NULL, NULL
  FROM pg_constraint WHERE connamespace = 'public'::regnamespace AND contype <> 'n'
UNION ALL SELECT 'index', tablename, indexname, indexdef, NULL, NULL, NULL, NULL, NULL
  FROM pg_indexes WHERE schemaname = 'public'
UNION ALL SELECT 'table', relname, obj_description(oid), NULL, NULL, NULL, NULL, NULL, NULL
  FROM pg_class WHERE relnamespace = 'public'::regnamespace AND relkind = 'r' AND relname <> 'qed_schema'
ORDER BY 1, 2, 3, 4;
"""


def psql(base: str, sql: str, fails: bool = False) -> str:
    """Run statements in a database; with `fails`, its words for the failure."""
    done = subprocess.run(
        ["docker", "exec", "-i", NAME, "psql", "-U", "postgres", "-d", base, "-qAtX", "-v", "ON_ERROR_STOP=1"],
        input=sql, capture_output=True, text=True)  # fmt: skip
    if fails:
        return done.stderr if done.returncode else ""
    if done.returncode:
        raise AssertionError(done.stderr.strip()[:600])
    return done.stdout


def rows(base: str) -> dict[str, str]:
    """Each table with its rows, as JSON, which names the columns."""
    tables = psql(base, "SELECT tablename FROM pg_tables WHERE schemaname = 'public' ORDER BY 1;").split()
    return {t: psql(base, f'SELECT to_jsonb(t) FROM "{t}" t ORDER BY to_jsonb(t)::text;') for t in tables}


def schema(model: pathlib.Path, work: pathlib.Path) -> str | None:
    """The schema generated for an empty database, none for a refused model."""
    shutil.rmtree(work / "generated", ignore_errors=True)
    made = subprocess.run([QED, "gen", "local", "--model", str(model)], cwd=work, capture_output=True, text=True)
    found = list(work.glob("generated/local/*/sql-postgres/schema.sql"))
    return found[0].read_text() if made.returncode == 0 and found else None


def one(name: str, old: pathlib.Path, change: pathlib.Path, new: pathlib.Path, work: pathlib.Path) -> str | None:
    """Check one change; what was checked, none when it has no migration."""
    (work / "profiles").mkdir(exist_ok=True)
    shutil.copy(ROOT / "profiles/local.toml", work / "profiles")
    at = [QED, "plan", str(old), str(change), "--profile", "local", "--out", "plan.json"]
    (work / "plan.json").unlink(missing_ok=True)
    said = subprocess.run(at, cwd=work, capture_output=True, text=True)
    if not (work / "plan.json").exists():
        if name.startswith("fixture"):
            raise AssertionError(said.stderr[:600])
        return None
    plan = json.loads((work / "plan.json").read_text())
    found = [p["migration"] for p in plan["profiles"] if p["migration"]]
    if not found:
        return None
    migration, folder = found[0], old.parent
    before, after = schema(old, work), schema(new, work)
    assert before and after, "no schema"
    for base in ("moved", "fresh"):
        psql("postgres", f"DROP DATABASE IF EXISTS {base};")
        psql("postgres", f"CREATE DATABASE {base};")
    versions = "CREATE TABLE qed_schema (version bigint NOT NULL); INSERT INTO qed_schema VALUES ({});"
    psql("moved", versions.format(migration["oldVersion"]) + before)
    psql("fresh", versions.format(migration["newVersion"]) + after)
    if (folder / "rows.sql").exists():
        psql("moved", (folder / "rows.sql").read_text())
    first, had = psql("moved", CATALOGUE), rows("moved")
    stops = "BEGIN RAISE EXCEPTION USING" in migration["forward"]
    if stops or (folder / "stops").exists():
        assert any(s["question"] for s in migration["steps"]), "it stops and asks nothing"
        assert psql("moved", migration["forward"], fails=True), "it does not stop"
        assert (psql("moved", CATALOGUE), rows("moved")) == (first, had), "it stopped half way"
        if stops:
            return "stops, and changes nothing"
        # Without rows there is nothing to decide.
        for table in had:
            if table != "qed_schema":
                psql("moved", f'DELETE FROM "{table}";')
        had = rows("moved")
    psql("moved", migration["forward"])
    same(psql("moved", CATALOGUE), psql("fresh", CATALOGUE), "after the migration")
    if (folder / "kept.sql").exists():
        same(psql("moved", (folder / "kept.sql").read_text()), (folder / "kept.txt").read_text(), "kept")
    assert migration["oldVersion"] == migration["newVersion"] or psql("moved", migration["forward"], fails=True), (
        "it runs twice")  # fmt: skip
    if "RAISE EXCEPTION USING" in migration["back"]:
        return "done; going back is to be decided"
    if (folder / "back-stops").exists():
        # What was dropped is needed by the old schema, where there are rows.
        assert any(not s["restored"] for s in migration["steps"]), "going back stops, and the plan does not say so"
        now = (psql("moved", CATALOGUE), rows("moved"))
        assert psql("moved", migration["back"], fails=True), "going back does not stop"
        assert (psql("moved", CATALOGUE), rows("moved")) == now, "going back stopped half way"
        return "done; going back stops, and changes nothing"
    psql("moved", migration["back"])
    same(psql("moved", CATALOGUE), first, "after going back")
    lost = {(s["table"], s["column"]) for s in migration["steps"] if not s["restored"]}
    now = rows("moved")
    for table, was in had.items():
        gone = {c for t, c in lost if t == table}
        if (table, None) not in lost:
            same(without(now[table], gone), without(was, gone), f"rows of {table}")
    return "done and undone"


def without(lines: str, gone: set[str | None]) -> str:
    """Rows without some of their columns."""
    all_rows = [{k: v for k, v in json.loads(x).items() if k not in gone} for x in lines.splitlines()]
    return "\n".join(sorted(json.dumps(r, sort_keys=True) for r in all_rows))


def same(a: str, b: str, when: str) -> None:
    if a != b:
        x, y = set(a.splitlines()), set(b.splitlines())
        raise AssertionError(f"{when}:\n  is        " + "\n  is        ".join(sorted(x - y)) +
                             "\n  should be " + "\n  should be ".join(sorted(y - x)))  # fmt: skip


def main() -> int:
    cases = [(f"fixture {d.name}", d / "before.tuml", d / "after.tuml", d / "after.tuml")
             for d in sorted((ROOT / "model/fixtures/migrations").iterdir())]  # fmt: skip
    for d in sorted((ROOT / "model/sessions").iterdir()):
        model = ROOT / (d / "model").read_text().strip() if (d / "model").exists() else None
        if model and "self-" not in d.name and (d / "round-1.tpatch").exists() and (d / "result.tuml").exists():
            cases.append((f"session {d.name}", model, d / "result.tuml", d / "result.tuml"))
    subprocess.run(["docker", "run", "-d", "--rm", "--name", NAME, "-e", "POSTGRES_HOST_AUTH_METHOD=trust",
                    "--network", "none", IMAGE], check=True, capture_output=True)  # fmt: skip
    wrong = tried = 0
    try:
        for _ in range(60):
            # The server of the first start, which only prepares, has no TCP.
            ready = ["docker", "exec", NAME, "pg_isready", "-h", "127.0.0.1", "-U", "postgres"]
            if subprocess.run(ready, capture_output=True).returncode == 0:
                break
            time.sleep(1)
        for name, old, change, new in cases:
            with tempfile.TemporaryDirectory() as work:
                try:
                    told = one(name, old, change, new, pathlib.Path(work))
                except AssertionError as e:
                    wrong += 1
                    print(f"FAIL {name}: {e}")
                    continue
            if told:
                tried += 1
                print(f"ok: {name}: {told}")
    finally:
        subprocess.run(["docker", "rm", "-f", NAME], capture_output=True)
    print(f"{tried} migrations checked, {wrong} wrong")
    return 1 if wrong or tried < 4 else 0


if __name__ == "__main__":
    sys.exit(main())
