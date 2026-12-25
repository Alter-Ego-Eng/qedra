# Use cases, roles and authorization (step 36)

Asked by the maintainer on 2026-12-13, after step 35, in the manner of
AndroMDA (actors on use cases, roles on services). Today a service has one
rule: every operation but the health check needs a caller identity. Who
may do what is not in the model.

Plan:

- **36a. Actors are roles.** `An Administrator is an actor.` declares a
  role; `A Member is a kind of Visitor.` makes one role part of another,
  with UML's meaning: the more specific actor has every right of the
  general one (Administrator, a kind of Member, a kind of Visitor, the
  anonymous caller). Cycles are refused by the gate, as for classes.
- **36b. Use cases.** `A Member may place an Order.`, `A Visitor may list
  the products.`, `An Administrator may cancel an Order.`: what a role may
  do, on a class's collection and objects, on events of life cycles and on
  queries; optionally restricted to the caller's own objects (`… may read
  an Order that they placed`), the association read as a verb (step 31).
  Each use case has a description, as every element.
- **36c. Diagrams.** The review draws a use-case diagram: actors with
  their inheritance, use cases grouped by class, the before/after diff of
  a patch that grants or removes a right.
- **36d. Lowering.** The lowering (written in qed, step 34) gives each
  operation of the PSM the roles allowed to call it, inherited rights
  included; the profile maps roles to the identity provider's claims
  (OIDC groups or scopes) or to tokens. Cartridges only print the checks
  (axum extractors, Kubernetes and gateway policies).
- **36e. Gates.** The model gate: every role is used or refused, no use
  case names a missing class, event or query. The platform gate: every
  operation but the health check has a role; an operation open to the
  anonymous caller only when a use case says so; no role reaches a right
  through two paths with different restrictions without saying which
  wins. Seeded faults: an operation without a role, a right granted to
  Visitor by mistake, a restriction dropped by lowering.
- **36f. Tests.** Conformance tests derived from the use cases: each
  allowed call succeeds, each other call is refused with 403, for every
  role, in the end-to-end services test.

Authentication itself (how a caller proves who they are, second factors
included) is step 39; this step is who may do what.

Kept out: permissions computed at run time from data other than
ownership, and roles defined outside the model.

## Done: actors and rights, enforced by Firestore stores (2026-12-25)

A first increment ([docs/research/roles.md](../research/roles.md)):
actors with their generalization (`An Editor is an actor and a kind of
Viewer.`, a deviation from 36a's spelling, which is a class's), who holds
each (`held by:` a text attribute, a membership in a composed list with a
condition, every caller, or the caller's credentials: memberships are
data, a deviation from "kept out"), and rights (`An Editor may create,
change and delete a Project of its team.`, `A Viewer may query the team
projects.`), in place of 36b's use cases. The gate's rules `S.Actor`,
`S.Holder`, `S.Right` (36e, model side). The Firestore store checks every
call against them; Rust services and MCP servers refuse a model with
rights. Open: 36c, 36d, the platform side of 36e, 36f, rights checked by
services and MCP servers, Firestore rules derived from rights.
