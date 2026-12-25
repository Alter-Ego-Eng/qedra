"""The conformance suite of the store generated for the Workspaces fixture
(model/fixtures/workspaces.tuml, profile model/fixtures/workspaces.firestore.toml),
against the Firestore emulator only: projects owned by a team or a personal
space, the projects a user can see, merged from several queries, and who may
do what (the model's actors and rights, checked against memberships).

As test_emulator.py: it runs when FIRESTORE_EMULATOR_HOST names a running
emulator and is skipped otherwise; a `demo-` project, anonymous credentials,
and the emulator's documents cleared before each test.
`scripts/check-firestore.sh` runs it.
"""

import functools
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
        from workspaces_firestore import access, contract, model
        from workspaces_firestore.store import Store

        def client(database: str) -> firestore.Client:
            return firestore.Client(
                project=PROJECT,
                database=database,
                credentials=AnonymousCredentials(),
            )

        cls.c = contract
        cls.server = access.SERVER
        cls.m = model
        cls.store = Store(PROJECT, client_factory=client)

    def setUp(self) -> None:
        clear()

    def project(self, title: str, updated: int, caller=None, **owner: str):
        caller = self.server if caller is None else caller
        return self.store.projects.create(
            self.m.Project(title=title, updated=updated, **owner), caller=caller
        )

    def test_an_owners_projects_newest_first(self) -> None:
        s, m = self.store, self.m
        s.teams.create(m.Team(code=code(1)), caller=self.server)
        s.teams.create(m.Team(code=code(2)), caller=self.server)
        self.project("old", 1, team=f"teams/{code(1)}")
        self.project("new", 9, team=f"teams/{code(1)}")
        self.project("other", 5, team=f"teams/{code(2)}")
        found = s.projects.team_projects(f"teams/{code(1)}", caller=self.server)
        self.assertEqual([r.value.title for r in found], ["new", "old"])
        with self.assertRaises(self.c.InvalidError):
            s.projects.team_projects("projects/x", caller=self.server)

    def test_the_projects_a_user_can_see(self) -> None:
        s, m = self.store, self.m
        # Ada is a member of 31 teams: two `in` queries of at most 30 paths.
        for i in range(31):
            s.teams.create(m.Team(code=code(i)), caller=self.server)
            s.members.create(code(i), m.Member(user="ada"), caller=self.server)
            self.project(f"team {i}", i, team=f"teams/{code(i)}")
        # Twice a member of one team: its projects come once.
        s.members.create(code(3), m.Member(user="ada"), caller=self.server)
        s.teams.create(m.Team(code=code(99)), caller=self.server)
        s.members.create(code(99), m.Member(user="bob"), caller=self.server)
        self.project("bob's team", 50, team=f"teams/{code(99)}")
        mine = s.personal_spaces.create(m.PersonalSpace(user="ada"), caller=self.server)
        self.project("notes", 40, space=mine.path)
        self.project("same time", 30, space=mine.path)
        theirs = s.personal_spaces.create(
            m.PersonalSpace(user="bob"), caller=self.server
        )
        self.project("bob's notes", 60, space=theirs.path)
        seen = s.projects.visible_projects("ada", caller=self.server)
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
            [
                r.value.title
                for r in s.projects.visible_projects("bob", caller=self.server)
            ],
            ["bob's notes", "bob's team"],
        )
        self.assertEqual(s.projects.visible_projects("nobody", caller=self.server), [])
        with self.assertRaises(self.c.InvalidError):
            s.projects.visible_projects("x" * 41, caller=self.server)

    def test_who_may_do_what(self) -> None:
        s, m, c = self.store, self.m, self.c
        team = s.teams.create(m.Team(code=code(1)), caller=self.server).path
        for user, role in (("olga", "Owner"), ("eve", "Editor"), ("vic", "Viewer")):
            s.members.create(
                code(1), m.Member(user=user, role=role), caller=self.server
            )
        # An editor writes the team's projects; a viewer only reads them.
        p = self.project("plan", 1, caller="eve", team=team)
        with self.assertRaises(c.DeniedError):
            self.project("no", 2, caller="vic", team=team)
        with self.assertRaises(c.DeniedError):
            self.project("no", 2, caller="stranger", team=team)
        self.assertEqual(s.projects.get(p.key, caller="vic").value.title, "plan")
        with self.assertRaises(c.DeniedError):
            s.projects.get(p.key, caller="stranger")
        with self.assertRaises(c.DeniedError):
            s.projects.update(p.key, {"title": "mine"}, caller="vic")
        # An owner is a kind of editor.
        p = s.projects.update(p.key, {"title": "Plan"}, caller="olga", token=p.token)
        # Lists leave out what the caller may not read.
        bob = m.PersonalSpace(user="bob")
        theirs = s.personal_spaces.create(bob, caller="bob")
        self.project("bob's", 3, caller="bob", space=theirs.path)
        with self.assertRaises(c.DeniedError):
            self.project("not bob's", 3, caller="eve", space=theirs.path)
        seen = s.projects.list(caller="vic")
        self.assertEqual([r.value.title for r in seen], ["Plan"])
        self.assertEqual(len(s.projects.list(caller=self.server)), 2)
        # Moving a project to a team needs a right in both.
        with self.assertRaises(c.DeniedError):
            moved = {"team": None, "space": theirs.path}
            s.projects.update(p.key, moved, caller="eve", token=p.token)
        # Members are managed by owners; queries are asked by those allowed.
        with self.assertRaises(c.DeniedError):
            mal = m.Member(user="mal", role="Owner")
            s.members.create(code(1), mal, caller="eve")
        s.members.create(code(1), m.Member(user="ned"), caller="olga")
        self.assertEqual(len(s.projects.team_projects(team, caller="ned")), 1)
        with self.assertRaises(c.DeniedError):
            s.projects.team_projects(team, caller="stranger")
        self.assertEqual(len(s.projects.visible_projects("bob", caller="bob")), 1)
        with self.assertRaises(c.DeniedError):
            s.projects.visible_projects("bob", caller="eve")
        with self.assertRaises(c.DeniedError):
            s.projects.delete(p.key, caller="vic")
        self.assertTrue(s.projects.delete(p.key, caller="eve"))

    def test_a_part_is_its_projects_team(self) -> None:
        s, m, c, server = self.store, self.m, self.c, self.server
        for i, users in (
            (1, (("eve", "Editor"), ("vic", "Viewer"))),
            (2, (("mal", "Viewer"),)),
        ):
            s.teams.create(m.Team(code=code(i)), caller=server)
            for user, role in users:
                s.members.create(code(i), m.Member(user=user, role=role), caller=server)
        p = self.project("plan", 1, caller="eve", team=f"teams/{code(1)}").key
        r = s.revisions.create(p, m.Revision(note="first"), caller="eve").key
        note = s.comments.create(
            p, r, m.Comment(text="why?", author="vic"), caller="vic"
        ).key
        self.assertEqual(s.revisions.get(p, r, caller="vic").value.note, "first")
        self.assertEqual(s.comments.get(p, r, note, caller="eve").value.text, "why?")
        self.assertEqual(len(s.revisions.list(p, caller="vic")), 1)
        self.assertEqual(len(s.comments.list(p, r, caller="vic")), 1)
        # A viewer of another team sees none of it, at any depth.
        for call in (
            lambda: s.revisions.get(p, r, caller="mal"),
            lambda: s.comments.get(p, r, note, caller="mal"),
            lambda: s.revisions.create(p, m.Revision(note="x"), caller="mal"),
            lambda: s.comments.create(
                p, r, m.Comment(text="x", author="mal"), caller="mal"
            ),
            lambda: s.revisions.update(p, r, {"note": "x"}, caller="mal"),
            lambda: s.revisions.delete(p, r, caller="vic"),
            # Nor is anyone told whether a project exists.
            lambda: s.revisions.create("0" * 20, m.Revision(note="x"), caller="eve"),
        ):
            with self.assertRaises(c.DeniedError):
                call()
        self.assertEqual(s.revisions.list(p, caller="mal"), [])
        self.assertEqual(s.comments.list(p, r, caller="mal"), [])
        # Queries about a project, or a part of one, ask at its team too.
        found = s.projects.revisions_noted(p, "first", caller="vic")
        self.assertEqual([x.key for x in found], [r])
        self.assertEqual(len(s.revisions.comments_in_order(p, r, caller="eve")), 1)
        for call in (
            lambda: s.projects.revisions_noted(p, "first", caller="mal"),
            lambda: s.projects.revisions_noted("0" * 20, "first", caller="vic"),
            lambda: s.revisions.comments_in_order(p, r, caller="mal"),
        ):
            with self.assertRaises(c.DeniedError):
                call()
        # A comment is its author's: nobody writes in another's name, whatever
        # right lets them write, nor gives theirs away.
        with self.assertRaises(c.DeniedError):
            s.comments.create(p, r, m.Comment(text="x", author="vic"), caller="eve")
        said = s.comments.get(p, r, note, caller="vic")
        s.comments.update(p, r, note, {"text": "Why?"}, caller="vic", token=said.token)
        for who, change in (("eve", {"text": "x"}), ("vic", {"author": "eve"})):
            with self.assertRaises(c.DeniedError):
                s.comments.update(p, r, note, change, caller=who, token=said.token)
        with self.assertRaises(c.DeniedError):
            s.comments.delete(p, r, note, caller="eve")
        # The project moves: its parts' rights move with it.
        ada = s.personal_spaces.create(m.PersonalSpace(user="ada"), caller="ada")
        given = s.projects.get(p, caller=server)
        s.projects.update(
            p, {"team": None, "space": ada.path}, caller=server, token=given.token
        )
        self.assertEqual(s.revisions.get(p, r, caller="ada").value.note, "first")
        self.assertEqual(len(s.projects.revisions_noted(p, "first", caller="ada")), 1)
        with self.assertRaises(c.DeniedError):
            s.revisions.get(p, r, caller="vic")

    def pages(self, ask, limit: int) -> list[list[str]]:
        """Every page of a query, as titles, until there is none after."""
        out, after = [], None
        while True:
            page = ask(limit=limit, after=after)
            out.append([r.value.title for r in page.items])
            after = page.after
            if after is None:
                return out
            self.assertEqual(len(page.items), limit)
            self.assertLess(len(out), 50)

    def test_pages_neither_skip_nor_repeat(self) -> None:
        s, m, c, server = self.store, self.m, self.c, self.server
        s.teams.create(m.Team(code=code(1)), caller=server)
        s.teams.create(m.Team(code=code(2)), caller=server)
        for i in (1, 2):
            s.members.create(
                code(i), m.Member(user="ada", role="Editor"), caller=server
            )
        ada = s.personal_spaces.create(m.PersonalSpace(user="ada"), caller="ada")
        team = f"teams/{code(1)}"
        # Five projects changed at the same moment, around the page's end.
        for title, updated in [
            ("new", 9),
            *((f"tie{i}", 5) for i in range(5)),
            ("old", 1),
        ]:
            self.project(title, updated, caller="ada", team=team)
        whole = [r.value.title for r in s.projects.team_projects(team, caller="ada")]
        self.assertEqual((whole[0], whole[-1], len(whole)), ("new", "old", 7))
        recent = functools.partial(s.projects.recent_projects, team, caller="ada")
        for limit in (1, 2, 3, 4, 6, 7, 50):
            found = self.pages(recent, limit)
            self.assertEqual([t for page in found for t in page], whole, limit)
        self.assertEqual(len(recent().items), 7)
        self.assertIsNone(recent().after)
        # Merged from several queries: ties across owners too.
        for i in range(4):
            self.project(f"mine{i}", 5, caller="ada", space=ada.path)
            self.project(f"two{i}", 5, caller="ada", team=f"teams/{code(2)}")
        every = [
            r.value.title for r in s.projects.visible_projects("ada", caller="ada")
        ]
        self.assertEqual(len(every), 15)
        seen = functools.partial(s.projects.seen_projects, "ada", caller="ada")
        for limit in (1, 2, 4, 5, 7, 14, 15, 100):
            found = self.pages(seen, limit)
            self.assertEqual([t for page in found for t in page], every, limit)
        # A project that arrives meanwhile moves no page.
        first = recent(limit=3)
        self.project("newest", 99, caller="ada", team=team)
        rest = recent(limit=50, after=first.after)
        titles = [r.value.title for r in (*first.items, *rest.items)]
        self.assertEqual(titles, whole)
        # A page is asked for within its bounds, from where one ended.
        for wrong in (0, 51, True, "3"):
            with self.assertRaises(c.InvalidError):
                recent(limit=wrong)
        with self.assertRaises(c.DeniedError):
            s.projects.recent_projects(team, caller="mal", after=first.after)

    def test_pages_of_a_projects_parts(self) -> None:
        s, m, c, server = self.store, self.m, self.c, self.server
        s.teams.create(m.Team(code=code(1)), caller=server)
        s.members.create(code(1), m.Member(user="eve", role="Editor"), caller=server)
        team = f"teams/{code(1)}"
        p, q = (self.project(t, 1, caller="eve", team=team).key for t in "pq")
        for note in ("b", "a", "b", "b", "c"):
            s.revisions.create(p, m.Revision(note=note), caller="eve")
        ask = functools.partial(s.projects.revisions_by_note, p, caller="eve")
        notes, after = [], None
        while True:
            page = ask(limit=2, after=after)
            notes += [r.value.note for r in page.items]
            if page.after is None:
                break
            after = page.after
        self.assertEqual(notes, ["a", "b", "b", "b", "c"])
        # Where a page of one project ended is nowhere in another.
        with self.assertRaises(c.InvalidError):
            s.projects.revisions_by_note(q, caller="eve", after=after)

    def test_a_document_beside_each_answer(self) -> None:
        s, m, c, server = self.store, self.m, self.c, self.server
        s.teams.create(m.Team(code=code(1)), caller=server)
        s.members.create(code(1), m.Member(user="vic"), caller=server)
        p = self.project("plan", 1, caller=server, team=f"teams/{code(1)}").key
        path = {}
        for position, note in enumerate("abc"):
            r = m.Revision(note=note, position=position, author="ada")
            path[note] = s.revisions.create(p, r, caller=server).path
        # Two citations of one revision: two rows, each with it.
        for weight, note, origin in (
            (9, "b", "c"),
            (6, "b", None),
            (8, "b", None),
            (5, "b", None),
            (7, "a", "a"),
            (8, "c", None),
            (1, "c", "b"),
        ):
            s.citations.create(
                p,
                m.Citation(
                    weight=weight, revision=path[note], origin=origin and path[origin]
                ),
                caller=server,
            )
        rows = s.projects.cited_revisions(p, 5, caller="vic")
        notes = [row.revision.value.note for row in rows]
        self.assertEqual(notes, ["c", "b", "b", "b", "b", "a"])
        self.assertEqual({row.citation.value.weight for row in rows[1:5]}, {5, 6, 8, 9})
        for row in rows:
            self.assertEqual(row.revision.path, row.citation.value.revision)
        # Equal rows keep the order of the citations' paths.
        paths = [row.citation.path for row in rows[1:5]]
        self.assertEqual(paths, sorted(paths))
        # Nothing beside: last.
        origins = [
            row.origin and row.origin.value.note
            for row in s.projects.origins(p, caller="vic")
        ]
        self.assertEqual(origins, ["a", "b", "c", None, None, None, None])
        with self.assertRaises(c.DeniedError):
            s.projects.cited_revisions(p, 5, caller="mal")

    def test_the_creator_is_the_caller(self) -> None:
        s, m, c, server = self.store, self.m, self.c, self.server
        s.teams.create(m.Team(code=code(1)), caller=server)
        for user in ("eve", "ed"):
            s.members.create(code(1), m.Member(user=user, role="Editor"), caller=server)
        p = self.project("plan", 1, caller="eve", team=f"teams/{code(1)}").key
        # Left out, the store writes it; given, it is the caller.
        r = s.revisions.create(p, m.Revision(note="a"), caller="eve")
        self.assertEqual(r.value.author, "eve")
        s.revisions.create(p, m.Revision(note="b", author="ed"), caller="ed")
        with self.assertRaises(c.DeniedError):
            s.revisions.create(p, m.Revision(note="c", author="ed"), caller="eve")
        # Nobody changes it, not even to themselves.
        for who, name in (("ed", "ed"), ("eve", "ed"), ("eve", "eve")):
            with self.assertRaises(c.DeniedError):
                s.revisions.update(
                    p, r.key, {"author": name}, caller=who, token=r.token
                )
        changed = s.revisions.update(
            p, r.key, {"note": "z"}, caller="ed", token=r.token
        )
        self.assertEqual(changed.value.author, "eve")
        # The server says who it acts for, always.
        with self.assertRaises(c.InvalidError):
            s.revisions.create(p, m.Revision(note="d"), caller=server)
        d = s.revisions.create(p, m.Revision(note="d", author="ada"), caller=server)
        self.assertEqual(d.value.author, "ada")

    def test_personal_data_is_not_printed(self) -> None:
        s, m, c, server = self.store, self.m, self.c, self.server
        s.teams.create(m.Team(code=code(1)), caller=server)
        person = "ada@example.org"
        member = s.members.create(
            code(1), m.Member(user=person, role="Editor"), caller=server
        )
        read = s.members.get(code(1), member.key, caller=server)
        self.assertEqual(read.value.user, person)
        for printed in (repr(read), str(read.value), f"{[read]}"):
            self.assertNotIn(person, printed)
            self.assertIn("Editor", printed)
        # Nor is it in an error about it.
        with self.assertRaises(c.InvalidError) as refused:
            s.members.create(code(1), m.Member(user=person * 9), caller=server)
        self.assertNotIn(person, str(refused.exception))
        with self.assertRaises(c.InvalidError) as refused:
            s.members.get(code(1), person + "/", caller=server)
        self.assertNotIn(person, str(refused.exception))

    def test_a_caller_is_never_assumed(self) -> None:
        s, m, c = self.store, self.m, self.c
        ada = s.personal_spaces.create(m.PersonalSpace(user="ada"), caller="ada")
        plan = self.project("plan", 1, caller="ada", space=ada.path)
        # A missing identity is a user who is not signed in, not the server.
        for nobody in (None, ""):
            for call in (
                lambda: s.projects.get(plan.key, caller=nobody),
                lambda: s.projects.get("0" * 20, caller=nobody),
                lambda: s.projects.list(caller=nobody),
                lambda: s.projects.of_space(ada.path, caller=nobody),
                lambda: s.projects.visible_projects("ada", caller=nobody),
                lambda: s.projects.update(plan.key, {"title": "x"}, caller=nobody),
                lambda: s.projects.delete(plan.key, caller=nobody),
                lambda: s.personal_spaces.create(
                    m.PersonalSpace(user="ada"), caller=nobody
                ),
            ):
                with self.assertRaises(c.DeniedError):
                    call()
        # Nobody makes a space in another's name, nor gives them theirs.
        with self.assertRaises(c.DeniedError):
            s.personal_spaces.create(m.PersonalSpace(user="ada"), caller="eve")
        with self.assertRaises(c.DeniedError):
            s.personal_spaces.update(
                ada.key, {"user": "eve"}, caller="ada", token=ada.token
            )
        # A stranger is refused alike whether the team exists or not, and the
        # refusal repeats neither who asked nor what.
        with self.assertRaises(c.DeniedError) as refused:
            self.project("no", 2, caller="eve", team=f"teams/{code(7)}")
        self.assertEqual(
            str(refused.exception), "the caller may not create this Project"
        )


if __name__ == "__main__":
    unittest.main()
