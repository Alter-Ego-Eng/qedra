# Actors and rights: who may do what (2026-12-25)

A downstream web application keeps projects owned by a Team or by a user's
PersonalSpace (docs/research/exclusive-owners.md). A team has members, each
a user with a role in the team (owner, editor, viewer). Until now the model
said nothing about who may do what: the Firestore store either trusted its
caller or checked roles a profile listed per class (`[firestore.roles]`),
which cannot say "an editor of *this* team". This note records the first
increment of roadmap step 36 (docs/roadmap/36-use-cases-and-roles.md): the
declaration of actors with their inheritance, their rights, the gate's
rules, and the enforcement in the Firestore store.

## Spelling

```tuml
Model Teams, version 1.
> Teams and their projects.

A TeamRole is one of: Owner, Editor, Viewer.
> What a member may do in their team.

A Member has:
> A user's membership of one team.
  - user: text of at most 40 characters
  - role: TeamRole, initially Viewer

A Team has:
> A group of users sharing projects.
  - code: text of exactly 20 characters
  - members: list of Member

A Project has:
> A piece of work of a team.
  - title: text of at most 80 characters

Association TeamProjects:
  - team: Team
  - projects: list of Project

A Viewer is an actor, held by:
> Reads the projects of a team.
  - the user of each member of the members of a Team such that the role of the member is equal to Viewer

An Editor is an actor and a kind of Viewer, held by:
> Writes the projects of a team.
  - the user of each member of the members of a Team such that the role of the member is equal to Editor

A User is an actor, held by:
> Anyone signed in.
  - every caller

An Administrator is an actor.
> Named by the caller's credentials.

A Viewer may read a Project of its team.

An Editor may create, change and delete a Project of its team.
> The members who write.

A Viewer may read a Team.

A User may create a Team.

An Administrator may create, read, change and delete a Team.
```

- **Actors.** `A Viewer is an actor.` is UML's actor: a role a caller
  plays. `An Editor is an actor and a kind of Viewer.` is UML's actor
  generalization: the Editor has every right of the Viewer. The roadmap
  wrote it `An Editor is a kind of Viewer.`; that sentence is a class's
  (`A Car is a kind of Vehicle.`), and the parser would have to know every
  actor before reading it. Saying `actor` first keeps one reading per
  sentence, without backtracking.
- **Who holds an actor.** `held by:` lists where the caller's identity (the
  subject their authentication gave) is found: a text attribute of a class
  (`the user of a PersonalSpace`: its user holds the actor on that space),
  the text attribute of the elements of a composed list, with an optional
  condition on the element (`the user of each member of the members of a
  Team such that the role of the member is equal to Editor`: a membership),
  or `every caller`. An actor without `held by` is named by the caller's
  credentials (OIDC claims, the tenant's roles): a role kept by the
  identity provider. The roadmap kept out "permissions computed at run
  time from data other than ownership"; memberships are exactly the data
  the downstream application needs, and they are written in the model, so
  this increment takes them in. A deviation, recorded here.
- **Rights.** `An Editor may create, change and delete a Project of its
  team.` grants the actions `create`, `read`, `change`, `delete` (fUML's
  create, read, update and destroy of an object), or events of the class's
  state machine, on a class. `of its team` names the association end that
  leads from the object to the place where the actor is held: an Editor
  of the project's team. Without it, the actor is held on the object
  itself, or, for a part of a composed list (a Member of a Team), on a
  whole it is in; an actor held by credentials or by every caller holds the
  right everywhere. A part also reaches the ends of its wholes (since
  2026-12-25): `A Viewer may read a Comment of its team.` is the team of the
  project whose revision the comment is on. The end is the nearest whole's
  that has one of the name, so the sentence needs no path: a downstream
  model has nine classes of parts, one or two levels under its projects, and
  the reader never has to know how many. An actor held on some class but on
  none the right can look at is refused by the gate (S.Right) and by the
  store's generator, whichever gate ran. A query is asked about the object it is `for`
  and its parameters: `A Viewer may query the recent revisions of its team.`
  looks at the same ends. The end is always written: following every end to a
  class where the actor is held would open an object to a second team the
  day the model gains a second association to Team.
- **In one's own name.** Rights only add, so no sentence can say "may create
  a Comment, but only as its author". An attribute that names a holder (`the
  author of a Comment`) therefore takes the caller's identity only, on every
  create and change, whichever right allowed it; the server
  (`access.SERVER`) may write any. Both cases met so far (a personal space, a
  comment) wanted this, and forgetting it lets anyone write as anyone.
  Attributes that name a person without holding an actor say so themselves:
  `- author: text …, the caller who creates it`. It takes the place of an
  initial value, because it is one: the value a new object has, which no
  caller may choose or change. The server must name someone, since an empty
  author would defeat the record. "Who changed it last" would read `, the
  caller who changes it`; no model needs it yet. `A Viewer may query the team projects.`
  grants a query: the caller holds the actor on each object its parameters
  name (`wanted (Team)`), and `with the caller as the wanted` makes a
  parameter the caller's own identity (a user may ask for their own
  projects only). One sentence per actor, class and end: a second one is
  refused, its actions are joined in the first.
- **Use cases.** The roadmap's use cases (`A Member may place an Order.`)
  are rights in this increment: the action is the verb, its object is the
  class. Use cases with their own name, steps and diagrams (36c) stay open.

## Semantics

A call is allowed when one of the rights of its class and action (or of
its query) lets the caller: the caller holds the right's actor, or one
that is a kind of it, where the right says. Rights only add: nothing is
allowed without one, and nothing refuses what another right allows (36e's
"two paths with different restrictions" cannot happen). A model without
actors has no rights, and its targets keep what they did before (a
trusted server, or the profile's roles).

## The gate

`lean/Qed/Gate/Actors.lean`, three rules of the catalogue
(`model/self/diagnostics.tuml`): `SActor` (names are unique and not those
of classes, a general actor is declared, the generalization has no cycle),
`SHolder` (the class is declared, the attribute a single text of it or of
the list's elements, the condition a boolean about the element) and
`SRight` (the actor and class are declared, each action is `create`,
`read`, `change`, `delete` or an event of the class's state machine, the
end leads from the class to a class where the actor is held, a query
right's parameters are those of the query, `caller` a text parameter).
The resolver reports the same faults with positions first; the gate is
the check that cannot be skipped.

## Enforcement

- **Firestore (`python-firestore`).** Every repository method takes a
  keyword-only `caller`: the identity, or `access.SERVER` for the server
  acting on its own. A missing identity is refused. The first version took
  `None` for the server, which would have given an unauthenticated user
  every right (an identity that is absent is `None` in most frameworks);
  changed in review on 2026-12-25, before any release. `access.py` gains
  the tables `HOLDERS`, `SPECIFIC` (an actor and those that are a kind of
  it), `RIGHTS` (per class and action) and `QUERY_RIGHTS`. A write checks
  inside its transaction, before writing: the document's own fields, the
  document a reference field leads to, or a subcollection of memberships
  (`teams/T/members` where `user == caller` and `role == "Editor"`, one
  read, `limit(1)`). A change checks the stored document, and the changed
  one when it may change who holds the right (a project moved to another
  team needs a right in both; a space keeps its user). Values copied from
  another document ask for the right to read it. A get refuses with `DeniedError`;
  a list and `of_<owner>` leave out what the caller may not read (each
  place read once). A query is refused before it runs unless a right lets
  the caller ask it with those parameters. Actors without holders are
  taken from the tenant's roles (the context function's `Tenant.roles`):
  the caller's credentials. A profile's `[firestore.roles]` and a model's
  actors are refused together: one source of rights. `firestore.rules`
  stays deny-all (`clients = "none"`): rules held through memberships need
  `get()`/`exists()` on paths the rules cannot always build (a reference
  field holds a path), so clients reading directly under rules
  (`clients = "read"`) are refused with a model that has rights. Open.
- **rust-axum.** Refused when the model has rights, with the reason: its
  handlers authenticate (static token or OIDC, step 39) but do not know the
  caller's memberships, and a service that ignored the rights would be
  open where the model says closed. Open: the check per handler, from the
  PSM (36d).
- **python-mcp.** Refused likewise: a tool's caller is the MCP client, and
  the server has no caller identity to check. Open: the identity from the
  MCP authorization flow, checked per tool.
- **Others.** Embedded C, SystemVerilog, no_std Rust, WebAssembly and SQL
  have no callers: the rights are ignored, as descriptions are. The
  reference (`qed rules`) lists the rules; the review prints the sentences.

## Open

- Rights per attribute. Two cases from a downstream project: a member's
  e-mail address only administrators may read (solved by moving it to a part
  of its own, with its own rights, which the model then shows), and a
  reviewer who may change the status of a hypothesis and nothing else
  (solved by letting them create a status change only). Both workarounds
  made the model clearer, so a sentence for attributes waits for a case they
  do not fit.
- Use cases with names, steps and a use-case diagram (36c); the lowering
  that gives each PSM operation its roles (36d); the platform gate (36e);
  conformance tests per right (36f).
- Restrictions to the caller's own objects by a verb association (`… an
  Order that they placed`); conditions on holders other than equalities of
  the element's values with literals (refused by the Firestore store).
- Rights on events in stores (the Firestore store has no state machines).
- Firestore security rules derived from the rights, for clients that read
  directly.
- Rust services and MCP servers that enforce rights.
