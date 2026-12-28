#!/usr/bin/env python3
"""Judge edits from outside: with IfcOpenShell, which shares no code with them.

    python3 judge.py PROGRAM FILE.ifc... [--most N] [--out RESULTS.json]

PROGRAM is the command `qedra-ifc`. In each file, every kind of edit is made on the
spaces, windows and doors there are (N of each at most, spread over the file), and
each result is looked at:

- every record the report does not name is the same byte for byte, and so is all
  between the records (compared as text, by this script);
- the file opens, and the validator finds nothing it did not find before;
- the hole, the window or door and the wall have the volumes asked for, as
  IfcOpenShell computes them; every other thing measured has the volume and the place
  it had;
- the GlobalIds are those of before and the new ones the report names, none twice;
- the edit undone by its opposite gives back the sizes, and, where the edit
  copied nothing, the file byte for byte.

IfcOpenShell (LGPL-3.0) is used here alone, and is no part of the package.
"""

import argparse
import collections
import json
import pathlib
import re
import subprocess
import sys
import tempfile

import ifcopenshell
import ifcopenshell.geom
import ifcopenshell.util.unit
import ifcopenshell.validate
import numpy

# A comment between records is passed over first: it may look like one.
RECORD = re.compile(rb"/\*.*?\*/|#(\d+)\s*=\s*((?:'(?:[^']|'')*'|/\*.*?\*/|[^';])*);", re.S)
SETTINGS = ifcopenshell.geom.settings()
SETTINGS.set("use-world-coords", True)


class Wrong(Exception):
    pass


def check(truth, why):
    if not truth:
        raise Wrong(why)


def split(data):
    """The records by number, and the text between them."""
    records, rest, at = {}, [], 0
    for m in RECORD.finditer(data):
        if m[1] is None:
            continue
        records.setdefault(int(m[1]), []).append(m[0])
        rest.append(data[at : m.start()])
        at = m.end()
    return records, rest, data[at:]


def problems(f, rules):
    log = ifcopenshell.validate.json_logger()
    ifcopenshell.validate.validate(f, log, express_rules=rules)
    # Without the numbers: a message may quote a record that is there twice.
    return collections.Counter(re.sub(r"#\d+", "#", str(s["message"]))[:300] for s in log.statements)


def measured(f, things):
    """The volume of each thing in cubic metres, and its middle and lowest and highest point."""
    out = {}
    for t in things:
        try:
            shape = ifcopenshell.geom.create_shape(SETTINGS, t)
        except RuntimeError:
            continue
        v = numpy.array(shape.geometry.verts).reshape(-1, 3)
        if not len(v):
            continue
        faces = v[numpy.array(shape.geometry.faces).reshape(-1, 3)] - v.mean(axis=0)
        volume = abs(numpy.einsum("ij,ij->i", faces[:, 0], numpy.cross(faces[:, 1], faces[:, 2])).sum() / 6)
        low, high = v.min(axis=0), v.max(axis=0)
        out[t.GlobalId] = (volume, tuple((low + high) / 2), low[2], high[2])
    return out


def around(f, fill):
    """A window or door, its hole, its wall, and the other things of that wall."""
    hole = fill.FillsVoids[0].RelatingOpeningElement
    wall = hole.VoidsElements[0].RelatingBuildingElement
    others = [v.RelatedOpeningElement for v in wall.HasOpenings if v.RelatedOpeningElement != hole]
    others += [r.RelatedBuildingElement for o in others for r in o.HasFillings]
    return hole, wall, others[:6]


class Judge:
    def __init__(self, program, path, most, work):
        self.program, self.path, self.most, self.work = program, path, most, pathlib.Path(work)
        self.data = pathlib.Path(path).read_bytes()
        self.file = ifcopenshell.open(str(path))
        # Validating a large file takes a minute: there, once for each kind of edit.
        self.small = len(self.data) < 200_000
        self.rules = len(self.data) < 3_000_000
        self.validated = set()
        self.before = problems(self.file, self.rules)
        self.seen = json.loads(self.run("look", path))
        self.records = split(self.data)
        self.counts = collections.Counter()
        self.refusals = collections.Counter()
        self.uncertain = collections.Counter()
        self.metres = ifcopenshell.util.unit.calculate_unit_scale(self.file)

    def run(self, *args):
        done = subprocess.run([self.program, *map(str, args)], capture_output=True, check=False)
        if done.returncode:
            raise subprocess.CalledProcessError(done.returncode, args, done.stdout, done.stderr)
        return done.stdout

    def edit(self, source, change, name="new"):
        """The new file and the report; or none, and why."""
        edits, out, report = (self.work / f"{name}{x}" for x in (".edits.json", ".ifc", ".json"))
        edits.write_text(json.dumps({"edits": [change]}))
        try:
            self.run("edit", source, "--edits", edits, "--out", out, "--report", report)
        except subprocess.CalledProcessError as e:
            return None, e.stderr.decode().split("\n")[0]
        return out, json.loads(report.read_text())

    def text_is_kept(self, new, report):
        (old, between, end), (now, spaces, last) = self.records, split(new)
        changed = {int(c["number"][1:]) for c in report["changed"]}
        added = {int(a["number"][1:]) for a in report["added"]}
        check(set(now) - set(old) == added, "records are there that the report does not name")
        check(set(old) <= set(now), "records are gone")
        wrong = [n for n in old if n not in changed and old[n] != now[n]]
        check(not wrong, f"records differ that the report does not name: {wrong[:5]}")
        check([n for n in changed if old[n] == now[n]] == [], "a record said to be changed is not")
        kept = spaces[: len(between)] if not added else [s for s in spaces if s.strip()]
        first = between if not added else [s for s in between if s.strip()]
        check((kept, last) == (first, end), "the text between the records differs")

    def file_is_sound(self, path, report, kind):
        f = ifcopenshell.open(str(path))
        if self.small or kind not in self.validated:
            self.validated.add(kind)
            new = problems(f, self.rules) - self.before
            check(not new, f"the validator finds more: {list(new)[:3]}")
            self.counts["validated"] += 1
        ids = [x.GlobalId for x in f.by_type("IfcRoot")]
        old = collections.Counter(x.GlobalId for x in self.file.by_type("IfcRoot"))
        made = {m for a in report["added"] for m in re.findall(r"^[^']*\('([0-3][\w$]{21})'", a["text"])}
        check(collections.Counter(ids) == old + collections.Counter(made), "the GlobalIds are not those of before and the new")
        return f

    def size_is_as_asked(self, new, gid, side, by, drawing):
        fill, now = self.file.by_guid(gid), new.by_guid(gid)
        hole, wall, others = around(self.file, fill)
        hole2, wall2, others2 = around(new, now)
        a = measured(self.file, [fill, hole, wall, *others])
        b = measured(new, [now, hole2, wall2, *others2])
        seen = next(s for s in self.seen["fills"] if s["globalId"] == gid)
        old = seen["width" if side == "width" else "height"]
        ratio = (old + by) / old
        near = lambda x, y: bool(abs(x - y) <= max(1e-6, 1e-5 * abs(y)))
        x, y = a[hole.GlobalId], b[hole.GlobalId]
        check(near(y[0], x[0] * ratio), f"the hole has {y[0]:.6f} m3, not {x[0] * ratio:.6f}")
        if gid in a and drawing != "Leave":
            x, y = a[gid], b[gid]
            # A box in the hole moves its ends as the hole does; a drawing
            # is stretched as the hole is.
            box = near(x[3] - x[2], a[hole.GlobalId][3] - a[hole.GlobalId][2])
            if drawing == "Stretch" or box:
                check(near(y[0], x[0] * ratio), f"the {fill.is_a()} has {y[0]:.6f} m3, not {x[0] * ratio:.6f}")
        for o in others:
            if o.GlobalId in a:
                same = all(near(p, q) for p, q in zip(numpy.hstack(a[o.GlobalId]), numpy.hstack(b[o.GlobalId])))
                check(same, f"{o.is_a()} {o.GlobalId} is not as it was")
        if wall.GlobalId in a and wall.GlobalId in b:
            thick = a[hole.GlobalId][0] / (seen["width"] * seen["height"] / 1e6)
            other = seen["height" if side == "width" else "width"]
            less = by * other / 1e6 * thick
            less_now = a[wall.GlobalId][0] - b[wall.GlobalId][0]
            # A hole may reach out of its wall: then the wall loses less.
            sign = 1 if by > 0 else -1
            check(-1e-6 <= sign * less_now <= sign * less + 1e-5, f"the wall loses {less_now:.6f} m3, and the hole gains {less:.6f}")
            self.counts["walls that lose what the hole gains"] += near(less_now, less)
            self.counts["walls that lose less"] += not near(less_now, less)

    def back(self, path, change, report):
        kind, asked = next(iter(change.items()))
        opposite = {kind: {**asked, "byMm": -asked["byMm"]}}
        out, again = self.edit(path, opposite, "back")
        check(out is not None, f"there, and not back: {again}")
        if self.small:
            new = problems(ifcopenshell.open(str(out)), self.rules) - self.before
            check(not new, f"back, the validator finds more: {list(new)[:3]}")
        if not report["added"]:
            data = out.read_bytes()
            if data == self.data:
                self.counts["back to the same bytes"] += 1
                return
            now = split(data)[0]
            number = re.compile(rb"[-+]?\d+\.?\d*(?:[Ee][-+]?\d+)?")
            for c in report["changed"]:
                n = int(c["number"][1:])
                a, b = (number.findall(x[n][0]) for x in (self.records[0], now))
                check(len(a) == len(b) and all(abs(float(x) - float(y)) <= 1e-9 * max(1, abs(float(x))) for x, y in zip(a, b)), f"back, #{n} is not what it was")
            self.counts["back to the same numbers, written otherwise"] += 1
        else:
            seen = json.loads(self.run("look", out))
            of = lambda s: [{k: v for k, v in x.items() if k in ("globalId", "width", "height", "bottom")} for x in s["fills"]]
            check(of(seen) == of(self.seen), "back, the sizes are not what they were")
            self.counts["back to the same sizes"] += 1

    def one(self, change, resized=None):
        kind, asked = next(iter(change.items()))
        out, report = self.edit(self.path, change)
        if out is None:
            why = re.sub(r"'.*?'|#\d+|[\d.]+(?= mm)", "…", report.split(": ", 2)[-1])
            self.refusals[f"{kind}: {why[:150]}"] += 1
            return
        self.text_is_kept(out.read_bytes(), report)
        new = self.file_is_sound(out, report, f"{kind} {asked.get('drawing')}")
        if resized:
            self.size_is_as_asked(new, *resized)
            self.back(out, change, report)
        for u in report["uncertain"]:
            self.uncertain[f"{kind}: {u['type']}"] += 1
        self.counts[f"{kind} made and sound"] += 1

    def wall(self, w, s, by):
        """A wall moved towards a space: volumes and places by IfcOpenShell."""
        change = {"MoveWall": {"wall": w, "toward": s, "byMm": by}}
        out, report = self.edit(self.path, change)
        if out is None:
            why = re.sub(r"'.*?'|#\d+|\d+(?= mm)", "…", report.split(": ", 2)[-1])
            if "is not beside" not in why:
                self.refusals[f"MoveWall: {why[:150]}"] += 1
            return False
        self.text_is_kept(out.read_bytes(), report)
        new = self.file_is_sound(out, report, "MoveWall")
        kinds = [*self.file.by_type("IfcSpace"), *self.file.by_type("IfcWall"), *self.file.by_type("IfcDoor"), *self.file.by_type("IfcWindow")]
        a = measured(self.file, kinds)
        b = measured(new, [new.by_guid(k.GlobalId) for k in kinds])
        near = lambda x, y: bool(abs(x - y) <= 2e-6)
        mine = self.file.by_guid(w)
        holes = [v.RelatedOpeningElement for v in mine.HasOpenings]
        moves = {w} | {r.RelatedBuildingElement.GlobalId for h in holes for r in h.HasFillings}
        others = 0
        for g in a:
            (v, m, _, _), (v2, m2, _, _) = a[g], b[g]
            far = sum((p - q) ** 2 for p, q in zip(m, m2)) ** 0.5
            if g in moves:
                check(near(v, v2) or g == w, f"{g} has another volume")
                check(near(far, by / 1000), f"{g} went {far} m")
            elif not (near(v, v2) and near(far, 0)):
                others += 1
                check(far <= by / 2000 + 2e-6, f"{g} went {far} m, more than one of its ends")
                kind = self.file.by_guid(g).is_a()
                check(kind in ("IfcSpace", "IfcWall", "IfcWallStandardCase"), f"a {kind} moved: {g}")
        s_ = lambda x: x[s][0] / (x[s][3] - x[s][2])
        check(s_(b) < s_(a), "the space it goes towards is no smaller")
        self.counts["MoveWall made and sound"] += 1
        self.counts["walls and spaces that follow"] += others
        for u in report["uncertain"]:
            self.uncertain[f"MoveWall: {u['type']}"] += 1
        return True

    def walls(self):
        walls = [w["globalId"] for w in self.seen["walls"] if w["length"] and w["globalId"]]
        spaces = [s["globalId"] for s in self.seen["spaces"] if s["area"] and s["globalId"]]
        # Most walls of a real file are refused: try until some are moved.
        made = tries = 0
        for w in walls:
            for s in spaces:
                if made == self.most or tries == 600:
                    return
                tries += 1
                if self.wall(w, s, 80):
                    made += 1
                    break

    def some(self, all):
        step = max(1, len(all) // self.most)
        return all[::step][: self.most]

    def areas(self):
        """The areas and sizes `look` gives, against IfcOpenShell's volumes."""
        for s in self.some([s for s in self.seen["spaces"] if s["area"]]):
            t = self.file.by_guid(s["globalId"])
            m = measured(self.file, [t]).get(s["globalId"])
            if m:
                area = m[0] / (m[3] - m[2])
                check(abs(area - s["area"]) <= 1e-3 * area, f"the space {s['number']} has {area} m2, not {s['area']}")
                self.counts["areas of spaces agree"] += 1

    def all(self):
        self.areas()
        for s in self.some(self.seen["spaces"]):
            self.one({"RenameSpace": {"space": s["globalId"], "longName": "Küche «2», l'altra"}})
            self.one({"UseSpace": {"space": s["globalId"], "use": "Study"}})
        try:
            self.walls()
        except Wrong as e:
            self.wrong.append(f"MoveWall: {e}")
        fills = [s for s in self.seen["fills"] if s["globalId"]]
        for class_ in ("Window", "Door"):
            for s in self.some([s for s in fills if s["kind"] == class_]):
                gid = s["globalId"]
                how = {"drawing": "Stretch"} if s["drawing"] == "shared" else {}
                drawn = how.get("drawing")
                for by in (100, -60):
                    self.one({"Widen": {"element": gid, "byMm": by, **how}}, (gid, "width", by, drawn))
                self.one({"Widen": {"element": gid, "byMm": 50, "about": "Start", "drawing": "Leave"}}, (gid, "width", 50, "Leave"))
                self.one({"RaiseHead": {"element": gid, "byMm": -70, **how}}, (gid, "height", -70, drawn))
                if class_ == "Window":
                    # Its sill higher by 80 mm: the window is so much lower.
                    self.one({"RaiseSill": {"window": gid, "byMm": 80, **how}}, (gid, "height", -80, drawn))
                else:
                    self.one({"SwingDoor": {"door": gid, "swing": "SingleRight"}})


def main():
    p = argparse.ArgumentParser()
    p.add_argument("program")
    p.add_argument("files", nargs="+")
    p.add_argument("--most", type=int, default=8)
    p.add_argument("--out")
    a = p.parse_args()
    failed, results = 0, {}
    for path in a.files:
        with tempfile.TemporaryDirectory() as work:
            j = Judge(pathlib.Path(a.program).resolve(), path, a.most, work)
            one, wrong = j.one, []
            j.wrong = wrong

            def told(change, resized=None):
                try:
                    one(change, resized)
                except Wrong as e:
                    wrong.append(f"{json.dumps(change)}: {e}")

            j.one = told
            try:
                j.all()
            except Wrong as e:
                wrong.append(str(e))
            name = pathlib.Path(path).name
            sizes = {"bytes": len(j.data), "records": len(j.records[0]), "schema": j.seen["version"], "spaces": len(j.seen["spaces"]), "fills": len(j.seen["fills"]), "measured": sum("width" in s for s in j.seen["fills"]), "kept": len(j.seen["kept"])}
            results[name] = {**sizes, "done": dict(j.counts), "refused": dict(j.refusals), "uncertain": dict(j.uncertain), "wrong": wrong}
            failed += len(wrong)
            print(f"{name}: {json.dumps(results[name], indent=1, ensure_ascii=False)}", flush=True)
    if a.out:
        pathlib.Path(a.out).write_text(json.dumps(results, indent=1, ensure_ascii=False) + "\n")
    print("ok" if not failed else f"{failed} edits are wrong")
    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main())
