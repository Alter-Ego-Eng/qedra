# Who may change what

That a patch reads and passes the gate says that the model is well made. It does
not say that whoever wrote the patch may make the change. A project can say
that too: which parts of its models somebody answers for, and what a change of
them needs before it is accepted. It is optional. A project without a policy works as
before.

The policy is a model, `owners.tuml`, in the directory where qed runs:

```tuml
Model Owners, version 1, uses Ownership.
> Who may change what in the models of the clinic.

The Person Ada has:
  - account: "ada"

The Person Ben has:
  - account: "ben"

The Person Carla has:
  - account: "carla"

The Person Checker has:
> A program that reads each change.
  - account: "model-checker[bot]"
  - agent: true

The Team Clinicians has:
  - members: Ada, Ben and Carla

The Team Reviewers has:
  - members: Ada, Ben, Carla and Checker

The Area Dosing has:
> Everything that keeps a treatment safe.
  - model: "Infusion"
  - requirements: "SYS-1 safe delivery"
  - teams: Clinicians

The Area Everything has:
  - teams: Reviewers

The Need TwoForDosing has:
> Two clinicians read a change of what keeps a patient safe.
  - areas: Dosing
  - matters: AnyMeaning and RequirementChange
  - approvals: 2
  - persons only: true

The Need OneForMeaning has:
  - areas: Everything
  - matters: AnyMeaning

The Policy Ours has:
  - teams: Clinicians
  - enforcement: Refuses
```

It is a model of [instances](instances.md), like the units and the kinds of text that qed
brings, and no language of its own: whoever reads a model reads it, and the
gate, patches, `qed diff` and the review work on it. Its words come from `Ownership`,
which qed brings, so there is no file to copy.
[`model/fixtures/owners`](../../model/fixtures/owners) is a whole project with a policy.

## A change, from one end to the other

Ben lets weak drugs run faster:

```text
$ qed may model/infusion.tuml --patch faster.tpatch --by ben
the area Dosing (TwoForDosing) needs 2 approvals of people, not agents: 2 more, from ada or carla
  - Infusion: change the attribute rate of Treatment: "300" becomes "400"
the area Everything (OneForMeaning) needs 1 approval of those who answer for it: 1 more, from ada, carla or model-checker[bot]
  - Infusion: change the attribute rate of Treatment: "300" becomes "400"
not accepted yet
change: 5d0c…
```

The rate is in `Dosing` because the requirement `SRS-1`, which refines `SYS-1`, names it. He
proposes the change, and two others approve it:

```sh
qed propose model/infusion.tuml --patch faster.tpatch --approvals faster.tuml \
  --by ben --because "Weak drugs may run faster"
qed approve model/infusion.tuml --patch faster.tpatch --approvals faster.tuml \
  --by ada --because "Read with the pharmacy"
qed approve model/infusion.tuml --patch faster.tpatch --approvals faster.tuml --by carla
qed apply model/infusion.tuml faster.tpatch --approvals faster.tuml
```

If Ben edits the patch after that, `apply` refuses it: the approvals are of another change.

## The words of a policy

| Written | Means |
| --- | --- |
| `Person` | an `account`, the name somebody has where identities are checked (a login of GitHub), and `agent: true` for a program. Capitals make no difference |
| `Team` | its `members`; one person may be a team |
| `Area` | a part of the models, and the `teams` that answer for it |
| `Need` | what a change needs: in which `areas` (none: all), about which `matters`, how many `approvals` (1), of `persons only` or of agents too, and from which `teams` (none: those that answer for the area) |
| `Policy` | exactly one: the `teams` that approve a change of the policy itself and how many `approvals` that takes, the `enforcement` of `qed apply` (`Warns`, or `Refuses`), and `writes unapproved` for `qed change` |

Every need that applies holds. A change in no area, or about nothing that a need names, is
accepted.

### Areas

An area without a `model` is the whole project. With a model, it is that model, or

- the `elements` it lists, each with its parts, by identifier (`"Treatment.rate"`,
  `"Treatment.Course"`) or by name (`"Treatment.a strong drug runs slowly"`);
- everything the `requirements` it lists trace to: each requirement, those that refine it, and the
  elements that meet them.

A change touches an area when

- it changes, renames, moves or removes one of these, or adds a part to one. An element is known by
  its name before the change, so a rename leaves no area;
- it changes something that one of these reads: an attribute, a computed value, an enumeration, in
  the same model or in one that it uses. `qed may` says so: `(Treatment.aStrongDrugRunsSlowly reads
  it)`;
- it is a transition that sets one of these, or a right or an association on one;
- it changes which models are used, so that words may mean something else.

A new rule or query that only reads an element of an area does not touch it.

### Matters

What a change is about comes from the comparison that [`qed diff`](review.md) shows:

| Matter | The change |
| --- | --- |
| `AnyChange` | any, of a description too |
| `AnyMeaning` | any but one of wording only |
| `SafetyRule` | changes or removes a rule; weakens what protected ([a safety hazard](review.md#hazards)); changes a definition that a rule or a condition reads |
| `RequirementChange` | is of a requirement, its words included |
| `RightChange` | is of an actor or a right |
| `PersonalData` | is of an attribute or a kind of text marked `personal data` or `secret`, before or after; or a right, a query or a computed value that gives one |
| `StoredData` | makes stored values need converting, or loses them |
| `InterfaceChange` | changes what callers see, or what another model of the directory reads |
| `WiderRange` | lets an attribute hold what it could not |
| `Behaviour` | is of a state machine, an operation or a query |
| `Removal` | removes an element |

## What is wrong with a policy

`qed check owners.tuml` runs the gate on it; `qed may .` also reads it against the models of the
directory:

| Rule | Says |
| --- | --- |
| `W.Model`, `W.Element` | an area names what does not exist |
| `W.Account` | two people have one account |
| `W.Approvers` | nobody can meet a need: two approvals from a team of one, or people from a team of agents |
| `W.Proposer` (warning) | a need asks for everybody who may approve, so none of them can propose |
| `W.Needless` (warning) | nothing is needed for an area |
| `W.Repeated` (warning) | two needs are about the same |
| `W.Policy` | there is no `Policy`, or more than one |

An area whose names are wrong holds more, never less: the whole model, or all models. A change
that renames what the policy names is accepted only if it changes the policy too.

## Where it is asked

| Way in | What happens |
| --- | --- |
| `qed may OLD (NEW \| --patch PATCH)` | says what is needed; models or whole directories; exit status 0 accepted, 4 an approval is missing, 1 the policy or a model is wrong. `--format json`: [the contract](../reference/json-contract.md) |
| [`qed plan`](plan.md) | says which approvals are missing with all else that a change will do; exit status 4 while one is |
| `qed apply` | after the gate: says what is needed, and with `enforcement: Refuses` changes nothing and ends with 4. Several patches are judged together |
| `qed change` | a patch that passes the gate and lacks an approval ends the loop, with 4: the model is unchanged and the patch is printed. With `writes unapproved: true` the model is written, and the status is still 4 |
| agents | the tool `may` tells an agent early that a change needs a person; `apply`, `apply_all` and `review` say it too. No tool takes an approval |
| a pull request | [below](#on-github) |

Text editors, `qed merge`, `qed fix` and Git change files without asking: only what is asked of the
branch protects it.

## The decision

It is one function (`qed_core::owning::decide`) of the project before, the project after, who
proposed the change and who approved it:

- **The policy before the change judges it.** What the change makes of the policy counts for the
  changes after it. A change of the policy needs the approval of people it names today, and an
  agent's never counts. Removing the policy is a change of it. The first policy of a project is
  judged by nobody.
- **The two states are compared as wholes**, not patch by patch: a mark of personal data removed by
  one patch and a right given by another are one change.
- **Nobody approves what they proposed**, whoever else approved, and one person counts once.
- **An approval is of one change.** It carries the digest (SHA-256) of the models that
  change, before and after, and of the policy. Any edit of them that is not layout makes another
  change, and so does a new state of what it is compared with, or a version of qed that writes models
  otherwise.
- What a description, a reason or a comment says decides nothing. Neither reasons nor descriptions are
  shown with the decision.
- What cannot be compared is not accepted.

## What it protects against

**A name in a file proves nothing, and neither does the author of a commit.** Whoever can write
`faster.tuml` can write that Ada approved. `--by` is whatever is typed. On a developer's machine
the policy is a help: it says early whose eyes a change needs, to people and agents who want to know. It
is not a protection against somebody who wants to go around it, and neither is `enforcement:
Refuses`: the file can be edited by hand.

It protects where all of these hold:

1. identities are authenticated by somebody else: GitHub, whose reviews qed reads;
2. the decision runs where the author of the change cannot change it, with the policy of the
   branch the change is for;
3. the branch takes no change without it.

Even then it says who approved, not that they read. And an agent that works through a person's
account is that person for GitHub and for qed: give agents accounts of their own.

### On GitHub

Two workflows, to copy into `.github/workflows/` of the default branch:
[`qed-may.yml`](../../integrations/github/qed-may.yml), which decides, and
[`qed-reviewed.yml`](../../integrations/github/qed-reviewed.yml), which wakes it after a review. Write
into the first the version of qed and the digest of its archive. It takes the merge that GitHub made
of the pull request, compares it with the branch as it is now, reads the reviews of the last commit,
and reports the status `qed may`. An approval of an earlier commit does not count. Who opened the
pull request, and the accounts GitHub links to its commits, count as proposers.

On a public repository GitHub refuses `pull_request_target` unless the repository's Actions policy allows it
(Settings, Actions, General); without it the run ends at once as a *startup failure*, with that said in its
annotation. The workflow must also be on the default branch: one on another branch is not run.
Tried once on GitHub with such a policy (event restriction active, `pull_request_target` allowed): both recipes ran on a pull request, `qed plan` kept its one comment and `qed may` reported its status.

GitHub keeps a status for a commit, not for a pull request. The same commit can be offered to
several branches at once, one of them without a policy, so the workflow judges every open pull
request of the commit and reports the worst answer.

Rules that the branch needs, in the settings of the repository (qed changes none):

- a pull request is required, the status `qed may` is required, and nobody may bypass them;
- branches must be up to date before merging, so that what was judged is what is merged;
- "require approval of the most recent reviewable push": GitHub knows who pushed, and the
  commits only say who wrote them, which anybody can write;
- a `CODEOWNERS` file that names people for `/.github/` and for itself, with "require review from code
  owners".

The limit to know: who may push branches to the repository can run a workflow of their own there, and
GitHub lets any workflow report a status called `qed may`. So this check holds for contributions from
forks, and against mistakes. Against a collaborator who wants to go around it, use what GitHub
itself enforces: a required workflow in a ruleset of an organisation, or `CODEOWNERS` on the models
too.

The policy is about models. Profiles, target models, transformations and the code around are files
like others: name them in `CODEOWNERS`.

## The record

`qed propose` and `qed approve` write a small model beside the change, to commit with it: who, why, and
the digest of what they saw.

```tuml
Model Faster, version 1, uses Ownership.

The Proposal Proposed has:
  - change: "9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08"
  - accounts: "ben"
  - because: "Weak drugs may run faster"

The Approval ByAda has:
  - change: "9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08"
  - account: "ada"
  - because: "Read with the pharmacy"
```

`qed approve` refuses whoever proposed the change, whoever the policy does not know, and a
change that is not the one proposed. `qed propose` on an edited change starts the record anew and says how many
approvals it dropped. The record is no part of what is approved: committing it changes no digest.
On GitHub, the reviews are what counts; the record is for whoever reads the history without
GitHub.

## Limits

- Models that are skipped are not judged: where somebody works, those in hidden directories,
  `target` and `node_modules`; links everywhere. `qed may OLD NEW` on two directories reads all others.
- qed does not follow a rename into the policy by itself: the change that renames also changes
  the policy, and needs its keepers.
- Each change is judged against what it is merged into. A plan spread over months is not seen as one.
