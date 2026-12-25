"""The plain-Python parts of the store generated for the Observatory fixture
(model/fixtures/observatory.tuml, profile `firestore`): the checks of writes,
the paths, the roles and the tenants. Needs python3 only, no Firestore and no
emulator: `scripts/check-firestore.sh` runs it everywhere.
"""

from datetime import date, datetime, timedelta, timezone
from pathlib import Path

from observatory_firestore import access, contract, model, paths
from observatory_firestore.contract import ConflictError, DeniedError, InvalidError
from observatory_firestore.model import Campaign, Exposure, Note, Telescope

# The times every campaign and note holds.
DAY = date(2026, 12, 24)
AT = datetime(2026, 12, 24, 9, 30, tzinfo=timezone.utc)

DIGEST = "ab" * 32


def refused(what, call):
    try:
        call()
    except (InvalidError, ConflictError, DeniedError) as e:
        return str(e)
    raise AssertionError(f"not refused: {what}")


def exposure(**changes):
    values = dict(
        digest=DIGEST,
        band="Red",
        seconds=30,
        seeing=1.25,
        tags=("m31",),
        instrument="instruments/CAM-1",
    )
    values.update(changes)
    return Exposure(**values)


def documents():
    data = contract.document(model.EXPOSURE, exposure())
    assert data == {
        "digest": DIGEST,
        "band": "Red",
        "seconds": 30,
        "seeing": 1.25,
        "comment": None,
        "tags": ["m31"],
        "instrument": "instruments/CAM-1",
    }, data
    assert contract.key_of(model.EXPOSURE, exposure()) == DIGEST
    # Initial values of the model; a version for classes that keep one.
    t = Telescope(code="T-01", name="North 1", site="North", aperture=800)
    assert t.active is True and t.reflectivity == 0.9
    c = Campaign(code="C-07", title="Andromeda", opened=DAY)
    assert (c.status, c.priority) == ("Planned", 3)
    note = contract.document(
        model.NOTE, Note(author="ann", body="seeing poor", written=AT)
    )
    assert note["_version"] == 1 and note["pinned"] is False, note
    assert contract.key_of(model.NOTE, Note(author="a", body="b", written=AT)) is None
    stored = {**data, "instrument__kind": "Camera"}
    back = contract.value_of(model.EXPOSURE, Exposure, stored)
    assert back == exposure(), back


def bounds():
    E = model.EXPOSURE
    cases = {
        "range": (exposure(seconds=0), "from 1 to 3600 seconds"),
        "whole": (exposure(seconds=2.5), "whole number"),
        "boolean is not a number": (exposure(seconds=True), "number"),
        "decimals": (exposure(seeing=1.255), "more than 2 decimals"),
        "decimal range": (exposure(seeing=10.01), "from 0.1 to 10"),
        "choice": (exposure(band="Purple"), "one of Red, Green, Blue, Infrared"),
        "list size": (exposure(tags=("a", "b", "c", "d", "e")), "more than 4"),
        "length in a list": (exposure(tags=("x" * 21,)), "more than 20 characters"),
        "optional length": (exposure(comment="x" * 201), "more than 200"),
        "key format": (exposure(digest="AB" * 32), "digest is not written as Digest"),
        "exact length": (exposure(digest="ab" * 31), "fewer than 64 characters"),
        "fewest values": (exposure(tags=()), "needs at least 1 values"),
        "fewest characters in a list": (exposure(tags=("",)), "fewer than 1 char"),
        "reference": (exposure(instrument="telescopes/T-01"), "path of a document"),
        "required": (exposure(instrument=None), "required"),
    }
    for what, (value, message) in cases.items():
        reason = refused(what, lambda v=value: contract.document(E, v))
        assert message in reason, (what, reason)
    # A campaign's key follows its format, which the profile repeats, and
    # has the lengths the format fixes (4 to 8 characters).
    reason = refused(
        "campaign key",
        lambda: contract.document(
            model.CAMPAIGN, Campaign(code="X1-0", title="t", opened=DAY)
        ),
    )
    assert reason == "code is not written as CampaignCode", reason
    reason = refused(
        "short campaign key",
        lambda: contract.document(
            model.CAMPAIGN, Campaign(code="X1", title="t", opened=DAY)
        ),
    )
    assert reason == "code has fewer than 4 characters", reason
    # The fewest characters of a text.
    short = Telescope(code="T-01", name="N", site="North", aperture=800)
    reason = refused("short name", lambda: contract.document(model.TELESCOPE, short))
    assert reason == "name has fewer than 2 characters", reason
    reason = refused(
        "short name update",
        lambda: contract.changes(model.TELESCOPE, {"name": "N"}),
    )
    assert reason == "name has fewer than 2 characters", reason
    # A decimal's range may exclude a bound: 0 is outside, 1 inside.
    dark = Telescope(
        code="T-01", name="North", site="North", aperture=800, reflectivity=0
    )
    reason = refused("excluded bound", lambda: contract.document(model.TELESCOPE, dark))
    assert reason == "reflectivity must be greater than 0 and at most 1", reason
    full = Telescope(
        code="T-01", name="North", site="North", aperture=800, reflectivity=1
    )
    assert contract.document(model.TELESCOPE, full)["reflectivity"] == 1
    # A range with one bound: the seeing is greater than 0, with no maximum.
    blurred = Telescope(code="T-01", name="North", site="North", aperture=800, seeing=0)
    reason = refused("one bound", lambda: contract.document(model.TELESCOPE, blurred))
    assert reason == "seeing must be greater than 0", reason
    wide = Telescope(code="T-01", name="North", site="North", aperture=800, seeing=1e6)
    assert contract.document(model.TELESCOPE, wide)["seeing"] == 1e6


def formats():
    # The contract carries the format's name and its pattern, as
    # cartridge-api/src/pattern.rs writes it, with the lengths.
    code = model.CAMPAIGN.field("code")
    assert (code.format, code.pattern) == ("CampaignCode", "C-[0-9]{2,6}"), code
    digest = model.EXPOSURE.field("digest")
    assert digest.format == "Digest" and digest.pattern == "[0-9abcdef]{64}", digest
    assert (digest.min_length, digest.length) == (64, 64), digest
    tags = model.EXPOSURE.field("tags")
    assert (tags.fewest, tags.capacity, tags.min_length) == (1, 4, 1), tags
    assert model.TELESCOPE.field("name").min_length == 2
    # The lengths the format fixes, when the model states none.
    assert (code.min_length, code.length) == (4, 8), code
    reason = refused("C-1", lambda: contract.check(code, "C-1"))
    assert reason == "code has fewer than 4 characters", reason
    # The whole text matches, never a part of it.
    for bad in ["C-12345a", "c-07", " C-07", "C-07\n", "XC-07", "C-0a"]:
        reason = refused(repr(bad), lambda b=bad: contract.check(code, b))
        assert reason == "code is not written as CampaignCode", (bad, reason)
    for good in ["C-07", "C-123456"]:
        contract.check(code, good)


def updates():
    assert contract.changes(model.CAMPAIGN, {"priority": 5, "status": "Observing"}) == {
        "priority": 5,
        "status": "Observing",
    }
    for what, shape, given, message in [
        ("immutable", model.EXPOSURE, {"band": "Red"}, "never updated"),
        ("key", model.CAMPAIGN, {"code": "C-08"}, "never changes"),
        ("unknown", model.CAMPAIGN, {"colour": 1}, "has no colour"),
        ("empty", model.CAMPAIGN, {}, "at least one"),
        ("range", model.CAMPAIGN, {"priority": 6}, "from 1 to 5"),
    ]:
        reason = refused(what, lambda s=shape, g=given: contract.changes(s, g))
        assert message in reason, (what, reason)
    # Optimistic concurrency: the token read must be the current one.
    contract.check_token(model.NOTE, 3, 3)
    assert "changed since" in refused(
        "stale", lambda: contract.check_token(model.NOTE, 2, 3)
    )
    assert "gives the token" in refused(
        "no token", lambda: contract.check_token(model.CAMPAIGN, None, "t")
    )


def path_building():
    assert paths.telescope_path("T-01") == "telescopes/T-01"
    assert (
        paths.exposure_path("T-01", "C-07", DIGEST)
        == f"telescopes/T-01/campaigns/C-07/exposures/{DIGEST}"
    )
    assert paths.note_path("T-01", "C-07", "n1").endswith("/notes/n1")
    for bad in ["a/b", "", ".", "..", "__x__", True, 1.5]:
        reason = refused(repr(bad), lambda b=bad: paths.telescope_path(b))
        assert "document id" in reason or "text or a whole number" in reason, reason
    # Keys follow the profile's pattern in paths as in writes, with the same error.
    # A key with a format: the format is its pattern (the profile gives
    # none for the exposure, and the campaign's own repeats it).
    reason = refused("campaign key", lambda: paths.campaign_path("T-01", "X1"))
    assert reason == "campaign is not written as CampaignCode", reason
    reason = refused("digest", lambda: paths.exposure_path("T-01", "C-07", "AB" * 32))
    assert reason == "exposure is not written as Digest", reason
    write = refused(
        "campaign write",
        lambda: contract.key_of(
            model.CAMPAIGN, Campaign(code="X1", title="t", opened=DAY)
        ),
    )
    assert write == "code is not written as CampaignCode", write
    # A pattern without a format keeps its own message.
    reason = refused("pattern", lambda: contract.check_key("x", "k", "[0-9]+"))
    assert reason == "k does not match [0-9]+", reason


def roles_and_tenants():
    assert access.allowed(frozenset({"observer"}), "Exposure", "read")
    assert not access.allowed(frozenset({"observer"}), "Exposure", "write")
    assert access.allowed(frozenset({"astronomer"}), "Note", "read")
    assert not access.allowed(frozenset({"nobody"}), "Telescope", "read")
    assert access.resolve(None) == access.Tenant("(default)")
    assert access.resolve("team-a") == access.Tenant("team-a")
    assert access.resolve(access.Tenant(roles=frozenset())).database == "(default)"
    tenant = access.Tenant("team-a", frozenset({"observer"}))
    access.authorize(tenant, "Campaign", "read")
    refused("write", lambda: access.authorize(tenant, "Campaign", "write"))
    access.authorize(access.Tenant("team-a"), "Campaign", "write")


def times():
    # A moment is a datetime in UTC, stored as it is (a Firestore timestamp);
    # a date is stored as its ISO 8601 text and read back as a date.
    at, day = AT, DAY
    note = contract.document(model.NOTE, Note(author="ann", body="clear", written=at))
    assert note["written"] is at, note
    c = Campaign(code="C-07", title="Andromeda", opened=day)
    data = contract.document(model.CAMPAIGN, c)
    assert data["opened"] == "2026-12-24", data
    assert contract.value_of(model.CAMPAIGN, Campaign, data) == c
    assert contract.changes(model.CAMPAIGN, {"opened": day}) == {"opened": "2026-12-24"}
    plus_two = timezone(timedelta(hours=2))
    for what, value, message in [
        ("naive", datetime(2026, 12, 24, 9, 30), "a moment in UTC"),
        ("another zone", datetime(2026, 12, 24, 9, 30, tzinfo=plus_two), "in UTC"),
        ("a date for a moment", day, "a moment in UTC"),
        ("a text for a moment", "2026-12-24T09:30:00Z", "a moment in UTC"),
    ]:
        reason = refused(
            what, lambda v=value: contract.changes(model.NOTE, {"written": v})
        )
        assert reason.startswith("written must be") and message in reason, reason
    for what, value in [
        ("a moment for a date", at),
        ("a text for a date", "2026-12-24"),
    ]:
        reason = refused(
            what, lambda v=value: contract.changes(model.CAMPAIGN, {"opened": v})
        )
        assert reason == "opened must be a date", reason


class Snap:
    """A document found, as a query merged from several reads it."""

    def __init__(self, updated):
        self.updated = updated

    def get(self, field):
        assert field == "updated", field
        return self.updated


def merging_and_chunks():
    # The `in` values: each once, sorted, at most 30 a query.
    paths_ = [f"teams/{i:02}" for i in range(65)]
    chunks = contract.chunks(paths_ + paths_[:5])
    assert [len(c) for c in chunks] == [30, 30, 5], chunks
    assert [p for c in chunks for p in c] == paths_
    assert contract.chunks([]) == []
    assert contract.chunks(["b", "a"], 1) == [["a"], ["b"]]
    # Each document once (by path), ordered by the key, then by path.
    found = {
        "projects/c": Snap(5),
        "projects/a": Snap(7),
        "projects/b": Snap(5),
        "projects/d": Snap(9),
    }
    newest = contract.merged(found, "updated", True)
    assert [s.updated for s in newest] == [9, 7, 5, 5]
    assert newest[2] is found["projects/b"] and newest[3] is found["projects/c"]
    oldest = contract.merged(found, "updated", False)
    assert oldest[:2] == [found["projects/b"], found["projects/c"]]
    assert contract.merged(found, None, False) == [found[p] for p in sorted(found)]


def pages():
    from datetime import datetime, timedelta, timezone

    assert (contract.page_size(None, 50), contract.page_size(7, 50)) == (50, 7)
    integer = contract.Value(name="at", kind="integer")
    moment = contract.Value(name="at", kind="moment")
    text = contract.Value(name="at", kind="text")
    now = datetime(2026, 12, 25, 9, 30, 1, 250, tzinfo=timezone.utc)
    path = "projects/p/runs/r"
    for v, key in ((integer, 5), (moment, now), (text, 'a "b" \u00e8/\u4e2d')):
        after = contract.cursor(key, path)
        assert contract.position(v, "runs", "projects/p", after) == (key, path)
        assert contract.position(v, "runs", None, after) == (key, path)
    good = contract.cursor(5, path)
    naive = contract.cursor(now.replace(tzinfo=None), path)
    for v, collection, parent, after in (
        (text, "runs", "projects/p", good),
        (moment, "runs", "projects/p", good),
        (moment, "runs", "projects/p", naive),
        (integer, "runs", "projects/p", contract.cursor(True, path)),
        (integer, "runs", "projects/p", contract.cursor(now, path)),
        (integer, "edits", "projects/p", good),
        (integer, "runs", "projects/q", good),
        (integer, "runs", None, contract.cursor(5, "runs")),
        (integer, "runs", None, contract.cursor(5, "projects//runs/r")),
        (integer, "runs", None, ""),
        (integer, "runs", None, "not base64!"),
        (integer, "runs", None, "W10="),
        (integer, "runs", None, "W" * 20000),
        (integer, "runs", None, 7),
    ):
        try:
            contract.position(v, collection, parent, after)
        except contract.InvalidError:
            continue
        raise AssertionError(f"{after!r} was taken for a cursor")
    assert timedelta(0) == now.utcoffset()


def compiles():
    # The modules that import Firestore: compiled, not imported.
    store = Path(model.__file__).with_name("store.py")
    compile(store.read_text(), str(store), "exec")
    from workspaces_firestore import model as workspaces

    store = Path(workspaces.__file__).with_name("store.py")
    compile(store.read_text(), str(store), "exec")


def rights_tables():
    # The Workspaces model's actors and rights (docs/research/roles.md).
    from workspaces_firestore import access as rights

    assert rights.SPECIFIC["Viewer"] == {"Viewer", "Editor", "Owner"}
    assert rights.SPECIFIC["Owner"] == {"Owner"}
    team = rights.HOLDERS["Editor"][0]
    assert (team.cls, team.parts, team.user) == ("Team", "members", "user")
    assert team.values == (("role", "Editor"),)
    assert rights.HOLDERS["User"] == (rights.Holder(cls=None),)
    assert rights.HOLDERS["Administrator"] == ()
    project = rights.RIGHTS[("Project", "change")]
    assert rights.Right("Editor", on="Team", via="team") in project
    members = rights.RIGHTS[("Member", "create")]
    assert members == (rights.Right("Owner", on="Team", up=1),)
    # A part's right goes through the object it is in, however far up.
    comment = rights.RIGHTS[("Comment", "read")]
    assert rights.Right("Viewer", on="Team", via="team", up=2) in comment
    # No actor held on a class has a right "everywhere".
    for given in rights.RIGHTS.values():
        for right in given:
            held = [h for a in rights.SPECIFIC[right.actor] for h in rights.HOLDERS[a]]
            assert right.on or not held or any(h.cls is None for h in held), right
    assert ("Project", "approve") not in rights.RIGHTS
    asked = rights.QUERY_RIGHTS["visible_projects"]
    assert asked == (rights.QueryRight("User", caller="wanted"),)
    # The server is named on purpose; a missing caller is refused.
    assert rights.identify("ada") == "ada"
    assert rights.identify(rights.SERVER) is None
    for nobody in (None, "", 7):
        try:
            rights.identify(nobody)
        except contract.DeniedError:
            raise AssertionError("another package's error") from None
        except PermissionError:
            continue
        raise AssertionError(f"{nobody!r} was taken for a caller")
    # What moves a right is checked before and after the change.
    assert rights.moves("Project", {"team": None})
    assert not rights.moves("Project", {"title": "x"})
    assert rights.moves("PersonalSpace", {"user": "eve"})


for check in [
    documents,
    bounds,
    formats,
    times,
    updates,
    path_building,
    roles_and_tenants,
    merging_and_chunks,
    pages,
    rights_tables,
    compiles,
]:
    check()
    print("ok:", check.__name__)
print("the pure parts of the generated store hold")
