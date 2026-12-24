"""The plain-Python parts of the store generated for the Observatory fixture
(model/fixtures/observatory.tuml, profile `firestore`): the checks of writes,
the paths, the roles and the tenants. Needs python3 only, no Firestore and no
emulator: `scripts/check-firestore.sh` runs it everywhere.
"""

from pathlib import Path

from observatory_firestore import access, contract, model, paths
from observatory_firestore.contract import ConflictError, DeniedError, InvalidError
from observatory_firestore.model import Campaign, Exposure, Note, Telescope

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
    assert t.active is True
    c = Campaign(code="C-07", title="Andromeda")
    assert (c.status, c.priority) == ("Planned", 3)
    note = contract.document(model.NOTE, Note(author="ann", body="seeing poor"))
    assert note["_version"] == 1 and note["pinned"] is False, note
    assert contract.key_of(model.NOTE, Note(author="a", body="b")) is None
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
        "key pattern": (exposure(digest="AB" * 32), "does not match"),
        "reference": (exposure(instrument="telescopes/T-01"), "path of a document"),
        "required": (exposure(instrument=None), "required"),
    }
    for what, (value, message) in cases.items():
        reason = refused(what, lambda v=value: contract.document(E, v))
        assert message in reason, (what, reason)
    # A campaign's key follows the profile's pattern.
    reason = refused(
        "campaign key",
        lambda: contract.document(model.CAMPAIGN, Campaign(code="X1", title="t")),
    )
    assert "does not match" in reason, reason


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
    reason = refused("campaign key", lambda: paths.campaign_path("T-01", "X1"))
    assert reason == "campaign does not match C-[0-9]{2,6}", reason
    reason = refused("digest", lambda: paths.exposure_path("T-01", "C-07", "AB" * 32))
    assert reason.startswith("exposure does not match"), reason
    write = refused(
        "campaign write",
        lambda: contract.key_of(model.CAMPAIGN, Campaign(code="X1", title="t")),
    )
    assert write == "code does not match C-[0-9]{2,6}", write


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


def compiles():
    # The module that imports Firestore: compiled, not imported.
    store = Path(model.__file__).with_name("store.py")
    compile(store.read_text(), str(store), "exec")


for check in [documents, bounds, updates, path_building, roles_and_tenants, compiles]:
    check()
    print("ok:", check.__name__)
print("the pure parts of the generated store hold")
