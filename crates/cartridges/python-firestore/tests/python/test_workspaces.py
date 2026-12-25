"""The conformance suite of the store generated for the Workspaces fixture
(model/fixtures/workspaces.tuml, profile model/fixtures/workspaces.firestore.toml),
against the Firestore emulator only: projects owned by a team or a personal
space, and the projects a user can see, merged from several queries.

As test_emulator.py: it runs when FIRESTORE_EMULATOR_HOST names a running
emulator and is skipped otherwise; a `demo-` project, anonymous credentials,
and the emulator's documents cleared before each test.
`scripts/check-firestore.sh` runs it.
"""

import os
import unittest
import urllib.request

EMULATOR = os.environ.get("FIRESTORE_EMULATOR_HOST")
PROJECT = "demo-qed-workspaces"


def clear() -> None:
    url = (
        f"http://{EMULATOR}/emulator/v1/projects/{PROJECT}"
        "/databases/(default)/documents"
    )
    with urllib.request.urlopen(urllib.request.Request(url, method="DELETE")):
        pass


def code(i: int) -> str:
    return f"{i:020d}"


@unittest.skipUnless(EMULATOR, "FIRESTORE_EMULATOR_HOST is not set: no emulator")
class Workspaces(unittest.TestCase):
    @classmethod
    def setUpClass(cls) -> None:
        assert EMULATOR and PROJECT.startswith("demo-")
        from google.auth.credentials import AnonymousCredentials
        from google.cloud import firestore
        from workspaces_firestore import contract, model
        from workspaces_firestore.store import Store

        def client(database: str) -> firestore.Client:
            return firestore.Client(
                project=PROJECT,
                database=database,
                credentials=AnonymousCredentials(),
            )

        cls.c = contract
        cls.m = model
        cls.store = Store(PROJECT, client_factory=client)

    def setUp(self) -> None:
        clear()

    def project(self, title: str, updated: int, **owner: str):
        return self.store.projects.create(
            self.m.Project(title=title, updated=updated, **owner)
        )

    def test_an_owners_projects_newest_first(self) -> None:
        s, m = self.store, self.m
        s.teams.create(m.Team(code=code(1)))
        s.teams.create(m.Team(code=code(2)))
        self.project("old", 1, team=f"teams/{code(1)}")
        self.project("new", 9, team=f"teams/{code(1)}")
        self.project("other", 5, team=f"teams/{code(2)}")
        found = s.projects.team_projects(f"teams/{code(1)}")
        self.assertEqual([r.value.title for r in found], ["new", "old"])
        with self.assertRaises(self.c.InvalidError):
            s.projects.team_projects("projects/x")

    def test_the_projects_a_user_can_see(self) -> None:
        s, m = self.store, self.m
        # Ada is a member of 31 teams: two `in` queries of at most 30 paths.
        for i in range(31):
            s.teams.create(m.Team(code=code(i)))
            s.members.create(code(i), m.Member(user="ada"))
            self.project(f"team {i}", i, team=f"teams/{code(i)}")
        # Twice a member of one team: its projects come once.
        s.members.create(code(3), m.Member(user="ada"))
        s.teams.create(m.Team(code=code(99)))
        s.members.create(code(99), m.Member(user="bob"))
        self.project("bob's team", 50, team=f"teams/{code(99)}")
        mine = s.personal_spaces.create(m.PersonalSpace(user="ada"))
        self.project("notes", 40, space=mine.path)
        self.project("same time", 30, space=mine.path)
        theirs = s.personal_spaces.create(m.PersonalSpace(user="bob"))
        self.project("bob's notes", 60, space=theirs.path)
        seen = s.projects.visible_projects("ada")
        self.assertEqual(len(seen), 33)
        self.assertEqual(len({r.path for r in seen}), 33)
        updated = [r.value.updated for r in seen]
        self.assertEqual(updated, sorted(updated, reverse=True))
        self.assertEqual(seen[0].value.title, "notes")
        # Equal keys (a team's project and a personal one) by path.
        same = [r for r in seen if r.value.updated == 30]
        self.assertEqual(sorted(r.value.title for r in same), ["same time", "team 30"])
        self.assertEqual([r.path for r in same], sorted(r.path for r in same))
        self.assertEqual(
            [r.value.title for r in s.projects.visible_projects("bob")],
            ["bob's notes", "bob's team"],
        )
        self.assertEqual(s.projects.visible_projects("nobody"), [])
        with self.assertRaises(self.c.InvalidError):
            s.projects.visible_projects("x" * 41)


if __name__ == "__main__":
    unittest.main()
