"""The conformance suite of the store generated for the Observatory fixture,
against the Firestore emulator only.

It runs when FIRESTORE_EMULATOR_HOST names a running emulator (host:port) and
is skipped otherwise; it never reaches production: the project is a `demo-`
project, which Google Cloud never serves, the credentials are anonymous, and
the suite refuses to start without the emulator variable. It clears the
emulator's documents before each test. Needs `google-cloud-firestore`
(`pip install 'google-cloud-firestore>=2.16,<3'`); `scripts/check-firestore.sh`
runs it: `python3 -m unittest test_emulator`.
"""

import os
import unittest
import urllib.request
from datetime import date, datetime, timezone

# The times every campaign and note holds.
DAY = date(2026, 12, 24)
AT = datetime(2026, 12, 24, 9, 30, tzinfo=timezone.utc)

EMULATOR = os.environ.get("FIRESTORE_EMULATOR_HOST")
PROJECT = "demo-qed-observatory"
DATABASES = ["(default)", "team-a"]
DIGEST = "ab" * 32
OTHER = "cd" * 32


def clear() -> None:
    for database in DATABASES:
        url = (
            f"http://{EMULATOR}/emulator/v1/projects/{PROJECT}"
            f"/databases/{database}/documents"
        )
        with urllib.request.urlopen(urllib.request.Request(url, method="DELETE")):
            pass


@unittest.skipUnless(EMULATOR, "FIRESTORE_EMULATOR_HOST is not set: no emulator")
class Emulator(unittest.TestCase):
    @classmethod
    def setUpClass(cls) -> None:
        assert EMULATOR and PROJECT.startswith("demo-")
        from google.auth.credentials import AnonymousCredentials
        from google.cloud import firestore
        from observatory_firestore import contract, model
        from observatory_firestore.access import Tenant
        from observatory_firestore.store import Store

        import observatory_tenancy

        def client(database: str) -> firestore.Client:
            return firestore.Client(
                project=PROJECT,
                database=database,
                credentials=AnonymousCredentials(),
            )

        cls.c = contract
        cls.m = model
        cls.Tenant = Tenant
        cls.tenancy = observatory_tenancy
        cls.store = Store(PROJECT, client_factory=client)

    def setUp(self) -> None:
        clear()
        self.tenancy.CURRENT.set(None)
        s, m = self.store, self.m
        s.telescopes.create(
            m.Telescope(code="T-01", name="North 1", site="North", aperture=800)
        )
        s.telescopes.create(
            m.Telescope(code="T-02", name="Auxiliary", site="South", aperture=200)
        )
        s.campaigns.create(
            "T-01", m.Campaign(code="C-07", title="Andromeda", opened=DAY)
        )
        s.instruments.create(m.Instrument(serial="CAM-1", kind="Camera"))
        s.instruments.create(m.Instrument(serial="SPEC-1", kind="Spectrograph"))

    def exposure(self, digest: str = DIGEST, **values):
        fields = dict(
            digest=digest,
            band="Red",
            seconds=30,
            seeing=1.25,
            tags=("m31",),
            instrument="instruments/CAM-1",
        )
        fields.update(values)
        return self.m.Exposure(**fields)

    def test_documents_and_subcollections(self) -> None:
        s = self.store
        read = s.campaigns.get("T-01", "C-07")
        self.assertEqual(read.path, "telescopes/T-01/campaigns/C-07")
        self.assertEqual((read.value.status, read.value.priority), ("Planned", 3))
        self.assertEqual([r.key for r in s.telescopes.list()], ["T-01", "T-02"])
        self.assertEqual([r.key for r in s.campaigns.list("T-02")], [])
        self.assertIsNone(s.campaigns.get("T-02", "C-07"))
        changed = s.campaigns.update(
            "T-01", "C-07", {"status": "Observing"}, token=read.token
        )
        self.assertEqual(changed.value.status, "Observing")
        self.assertTrue(s.telescopes.delete("T-02"))
        self.assertFalse(s.telescopes.delete("T-02"))

    def test_a_part_needs_its_whole(self) -> None:
        with self.assertRaises(self.c.NotFoundError):
            self.store.campaigns.create(
                "T-09", self.m.Campaign(code="C-01", title="x", opened=DAY)
            )

    def test_immutable_documents_are_created_once(self) -> None:
        s = self.store
        s.exposures.create("T-01", "C-07", self.exposure())
        with self.assertRaises(self.c.ConflictError):
            s.exposures.create("T-01", "C-07", self.exposure(band="Blue"))
        self.assertEqual(s.exposures.get("T-01", "C-07", DIGEST).value.band, "Red")
        self.assertFalse(hasattr(s.exposures, "update"))

    def test_writes_outside_the_model_write_nothing(self) -> None:
        s = self.store
        with self.assertRaises(self.c.InvalidError):
            s.exposures.create("T-01", "C-07", self.exposure(seconds=0))
        with self.assertRaises(self.c.InvalidError):
            s.campaigns.update("T-01", "C-07", {"priority": 9}, token=None)
        self.assertEqual(s.exposures.list("T-01", "C-07"), [])

    def test_moments_are_timestamps_and_dates_texts(self) -> None:
        s, m = self.store, self.m
        early = datetime(2026, 12, 24, 9, 0, tzinfo=timezone.utc)
        late = datetime(2026, 12, 24, 18, 0, tzinfo=timezone.utc)
        s.notes.create("T-01", "C-07", m.Note(author="ann", body="a", written=early))
        s.notes.create("T-01", "C-07", m.Note(author="bob", body="b", written=late))
        recent = s.notes.recent_notes(
            datetime(2026, 12, 24, 12, 0, tzinfo=timezone.utc)
        )
        self.assertEqual([r.value.author for r in recent], ["bob"])
        self.assertEqual(recent[0].value.written, late)
        s.campaigns.create(
            "T-02", m.Campaign(code="C-01", title="Early", opened=date(2026, 1, 5))
        )
        s.campaigns.create(
            "T-02", m.Campaign(code="C-02", title="Later", opened=date(2026, 11, 20))
        )
        early_ones = s.campaigns.early_campaigns(date(2026, 6, 1))
        self.assertEqual([r.key for r in early_ones], ["C-01"])
        self.assertEqual(early_ones[0].value.opened, date(2026, 1, 5))

    def test_formats_and_fewest_write_nothing(self) -> None:
        s, m = self.store, self.m
        refused = [
            lambda: s.exposures.create("T-01", "C-07", self.exposure(digest="AB" * 32)),
            lambda: s.exposures.create("T-01", "C-07", self.exposure(tags=())),
            lambda: s.campaigns.create(
                "T-01", m.Campaign(code="C-1", title="Short", opened=DAY)
            ),
            lambda: s.telescopes.create(
                m.Telescope(code="T-03", name="N", site="North", aperture=300)
            ),
        ]
        for write in refused:
            with self.assertRaises(self.c.InvalidError):
                write()
        self.assertEqual(s.exposures.list("T-01", "C-07"), [])
        self.assertEqual([r.key for r in s.campaigns.list("T-01")], ["C-07"])
        self.assertEqual([r.key for r in s.telescopes.list()], ["T-01", "T-02"])
        with self.assertRaises(self.c.InvalidError):
            s.exposures.get("T-01", "C-07", "AB" * 32)

    def test_optimistic_concurrency(self) -> None:
        s = self.store
        first = s.campaigns.get("T-01", "C-07")
        s.campaigns.update("T-01", "C-07", {"priority": 4}, token=first.token)
        with self.assertRaises(self.c.ConflictError):
            s.campaigns.update("T-01", "C-07", {"priority": 5}, token=first.token)
        note = s.notes.create(
            "T-01", "C-07", self.m.Note(author="ann", body="cloudy", written=AT)
        )
        self.assertEqual(note.token, 1)
        again = s.notes.update("T-01", "C-07", note.key, {"pinned": True}, token=1)
        self.assertEqual((again.token, again.value.pinned), (2, True))
        with self.assertRaises(self.c.ConflictError):
            s.notes.update("T-01", "C-07", note.key, {"body": "clear"}, token=1)

    def test_references_exist_and_copies_follow(self) -> None:
        s = self.store
        with self.assertRaises(self.c.NotFoundError):
            s.exposures.create(
                "T-01", "C-07", self.exposure(instrument="instruments/NONE")
            )
        s.exposures.create("T-01", "C-07", self.exposure())
        self.assertEqual(s.exposures.spectra(), [])
        cam = s.instruments.get("CAM-1")
        s.instruments.update("CAM-1", {"kind": "Spectrograph"}, token=cam.token)
        self.assertEqual([r.key for r in s.exposures.spectra()], [DIGEST])

    def test_list_queries_read_copies_kept_in_step(self) -> None:
        s, m = self.store, self.m
        s.campaigns.create("T-01", m.Campaign(code="C-08", title="Orion", opened=DAY))
        s.exposures.create("T-01", "C-07", self.exposure())
        s.exposures.create(
            "T-01", "C-07", self.exposure(OTHER, instrument="instruments/SPEC-1")
        )
        s.exposures.create(
            "T-01", "C-08", self.exposure(OTHER, instrument="instruments/SPEC-1")
        )
        # One campaign's subcollection, from the copy of the instrument's kind.
        spectra = s.campaigns.campaign_spectra("T-01", "C-07")
        self.assertEqual(
            [r.path for r in spectra], [s.exposures.get("T-01", "C-07", OTHER).path]
        )
        self.assertEqual(len(s.campaigns.campaign_spectra("T-01", "C-08")), 1)
        with self.assertRaises(self.c.NotFoundError):
            s.campaigns.campaign_spectra("T-01", "C-99")
        # Across parents: two equalities, no composite index.
        self.assertEqual(len(s.exposures.red_spectra()), 2)
        # The copies follow the instrument, in every campaign, in one write.
        cam = s.instruments.get("CAM-1")
        s.instruments.update("CAM-1", {"kind": "Spectrograph"}, token=cam.token)
        keys = [r.key for r in s.campaigns.campaign_spectra("T-01", "C-07")]
        self.assertEqual(sorted(keys), sorted([DIGEST, OTHER]))
        self.assertEqual(len(s.exposures.red_spectra()), 3)
        spec = s.instruments.get("SPEC-1")
        s.instruments.update("SPEC-1", {"kind": "Camera"}, token=spec.token)
        self.assertEqual(len(s.campaigns.campaign_spectra("T-01", "C-08")), 0)
        # Two equalities on a top-level collection.
        self.assertEqual([r.key for r in s.instruments.retired_cameras()], [])
        spec = s.instruments.get("SPEC-1")
        s.instruments.update("SPEC-1", {"retired": True}, token=spec.token)
        self.assertEqual([r.key for r in s.instruments.retired_cameras()], ["SPEC-1"])

    def test_deletes_keep_integrity(self) -> None:
        s = self.store
        s.exposures.create("T-01", "C-07", self.exposure())
        with self.assertRaises(self.c.RefusedError):
            s.instruments.delete("CAM-1")
        with self.assertRaises(self.c.RefusedError):
            s.campaigns.delete("T-01", "C-07")
        self.assertTrue(s.exposures.delete("T-01", "C-07", DIGEST))
        self.assertTrue(s.instruments.delete("CAM-1"))

    def test_queries(self) -> None:
        s, m = self.store, self.m
        s.exposures.create("T-01", "C-07", self.exposure(seconds=30))
        s.exposures.create(
            "T-01",
            "C-07",
            self.exposure(OTHER, seconds=600, instrument="instruments/SPEC-1"),
        )
        long = s.exposures.long_exposures("Red", 60)
        self.assertEqual([r.key for r in long], [OTHER])
        both = s.exposures.long_exposures("Red", 1)
        self.assertEqual([r.value.seconds for r in both], [600, 30])
        self.assertEqual([r.key for r in s.exposures.spectra()], [OTHER])
        # An object given as a parameter: its path, compared with the reference.
        s.exposures.create(
            "T-01", "C-07", self.exposure("ef" * 32, seconds=90)
        )
        taken = s.exposures.instrument_exposures("instruments/CAM-1")
        self.assertEqual([r.value.seconds for r in taken], [90, 30])
        spec = s.exposures.instrument_exposures("instruments/SPEC-1")
        self.assertEqual([r.key for r in spec], [OTHER])
        self.assertEqual(s.exposures.instrument_exposures("instruments/NONE"), [])
        with self.assertRaises(self.c.InvalidError):
            s.exposures.instrument_exposures("telescopes/T-01")
        self.assertTrue(s.exposures.delete("T-01", "C-07", "ef" * 32))
        self.assertEqual(list(s.exposures.bands_in_use()), ["Red"])
        with self.assertRaises(self.c.InvalidError):
            s.exposures.long_exposures("Purple", 1)
        cur = s.campaigns.get("T-01", "C-07")
        s.campaigns.update(
            "T-01", "C-07", {"status": "Observing", "priority": 5}, token=cur.token
        )
        self.assertEqual([r.key for r in s.campaigns.urgent_campaigns(4)], ["C-07"])
        self.assertEqual(
            [r.key for r in s.telescopes.active_telescopes()], ["T-02", "T-01"]
        )
        s.notes.create(
            "T-01", "C-07", m.Note(author="a", body="b", written=AT, pinned=True)
        )
        s.notes.create("T-01", "C-07", m.Note(author="a", body="c", written=AT))
        pinned = s.campaigns.pinned_notes("T-01", "C-07")
        self.assertEqual([r.value.body for r in pinned], ["b"])
        with self.assertRaises(self.c.NotFoundError):
            s.campaigns.pinned_notes("T-01", "C-99")

    def test_tenants_and_roles(self) -> None:
        s, m = self.store, self.m
        self.tenancy.CURRENT.set(self.Tenant("team-a"))
        s.instruments.create(m.Instrument(serial="CAM-9", kind="Camera"))
        self.assertIsNotNone(s.instruments.get("CAM-9"))
        self.tenancy.CURRENT.set(None)
        self.assertIsNone(s.instruments.get("CAM-9"))
        self.tenancy.CURRENT.set(self.Tenant(roles=frozenset({"observer"})))
        self.assertEqual(len(s.instruments.list()), 2)
        with self.assertRaises(self.c.DeniedError):
            s.notes.create("T-01", "C-07", m.Note(author="a", body="b", written=AT))


if __name__ == "__main__":
    unittest.main()
