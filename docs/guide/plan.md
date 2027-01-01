# What a change will do

`qed plan` says what a change will do before it is made: to the models, to the generated files, to
what is stored and to who calls the system, whose approval is missing, and what must be verified
again. It writes nothing.

```sh
qed plan model/domain/pump.tuml faster.tpatch
qed plan model/domain/pump.tuml faster.tpatch --out faster.json   # keep it
qed apply faster.json                                             # do what it says
```

It is for the change of a model what Terraform's *plan* is for infrastructure. Nothing in it is a new
analysis: it puts together what the gate, [`qed diff`](review.md) with its hazards, the generators
and [`qed may`](ownership.md) find.

## The summary

A plan starts with a few sentences for a person who has one minute. The infusion pump, with a lower
maximum rate, one alarm fewer before it goes out of service, and a lock:

```text
The condition of the transitions "on occlusion, Running becomes OutOfService" and "on air detected,
Running becomes OutOfService" of Pump is weaker, and lets more through.
Stored data may not fit the attribute "rate" of Pump: "from 0 to 1200" becomes "from 0 to 900".
Callers must follow what changes in the transitions "on program, Idle becomes Programmed" and "on
adjust, Running becomes Running" of Pump.
The condition of the transitions "on occlusion, Running becomes Alarmed" and "on air detected,
Running becomes Alarmed" of Pump is stricter, and lets less through.
The gate accepts this change, which also adds the attribute "lock" of Pump.
Seven generated files are written: three for "embedded", one for "hardware" and three for "wasm".
Other code is built against two of them: "generated/embedded/pump/c-embedded/pump.h" and
"generated/wasm/pump/wasm-component/wit/pump.wit".
qed does not know what is stored now, nor who calls the system or reads its data.
Three requirements are concerned, and must be verified again: "SRS-2 rate within limits", "SRS-3
stop on alarm" and "SRS-4 service after repeated alarms".
Run again the conformance tests of "embedded" and "wasm", the proofs that the code does what the
model says of "embedded" and "hardware", the proofs of the C contracts of "embedded" and the proofs
of the circuit of "hardware".
```

The most serious comes first: a change that is refused, a rule or a condition that no longer
protects, stored data that is lost, callers that must follow. Then what the change does otherwise,
the generated files, who must still approve it, and what must be verified again. In
[the clinic](ownership.md) of who may change what, somebody lets a clerk read treatments, takes a mark away
and weakens a rule:

```text
The attribute "patient name" of Treatment is less protected than before.
Somebody may be able to do more than before, by the new right "A Clerk may read a Treatment" of
Clerk.
The rule "a strong drug runs slowly" of Treatment changes and may be weaker.
The gate accepts this change.
Two generated files are written for "types".
It cannot be applied yet. It needs approval: two for Dosing (ada, ben or carla), one for Everything
(carla or dora) and one for Everything (ada, ben, carla or two more).
One requirement is concerned, and must be verified again: "SRS-1 strong drugs".
```

A change that cannot be made has a plan too:

```text
This change is refused: the gate finds one error in the model it leaves.
It is about "Pump.Therapy[Running->Running on bolus]", where this must hold: every value set to a
ranged attribute lies within its range, whenever the transition can happen (R.EffectRange).
```

A model may be right and yet too much for a target. Here a text is added to a pump without a heap:

```text
Nothing can be generated any more for the profiles "embedded", "hardware" and "wasm": their files
stay as they are.
The gate accepts this change, which adds the attribute "patient" of Pump.
```

- **qed writes it, without an LLM.** The same plan gives the same words. A
  [transformation](../../model/transformations/plan-summary.tuml) chooses, groups, counts and orders the facts
  of the plan, and a [grammar](../../model/grammar/summary.print.ebnf) says them.
- **It says no more than the lists below it.** Every name and number in it is in the plan. A hazard is
  told, or counted (`Two more things to check are in the list below.`). At most six kinds of hazard are
  told, three groups of elements in each, and up to three names of a group.
- **What qed does not know is said.** Whether a value is stored that the new range refuses, who calls an
  interface, whether the tests will pass: the plan names them, and guesses nothing.
- **What people wrote stands in quotes**, cut when it is long: the name of a rule cannot pass for a sentence
  of qed. Descriptions and reasons are not in the summary at all.

Nothing in a summary says that a change is right. The gate says that the model is well made, and
whether it is what somebody wanted is for whoever reads it.

## The lists

A change that hurts nobody is one sentence: `The gate accepts this change, which adds the class Lid.`

Under the summary, everything it comes from: the problems, what to check first, every change, what becomes
of [stored data](#stored-data), every generated file, the approvals, the requirements, what to run again, what is not known, and what the plan
was made from. The end of those of the pump:

```text
Generated files:
- changed generated/embedded/pump/c-embedded/pump.c (+31 -29)
- changed generated/embedded/pump/c-embedded/pump.h (+4 -3), an interface
- changed generated/embedded/pump/rust-no-std/src/lib.rs (+21 -11)
- changed generated/hardware/pump/verilog/pump.sv (+74 -51)
- changed generated/wasm/pump/rust-no-std/src/lib.rs (+21 -11)
- changed generated/wasm/pump/wasm-component/src/lib.rs (+4 -0)
- changed generated/wasm/pump/wasm-component/wit/pump.wit (+5 -3), an interface

Requirements to verify again:
- SRS-2 rate within limits: the rate and 2 more; transitions to fire: 2; checked after every step
- SRS-3 stop on alarm: on occlusion, Running becomes Alarmed and 1 more; transitions to fire: 3;
checked after every step
- SRS-4 service after repeated alarms: on occlusion, Running becomes OutOfService and 1 more;
transitions to fire: 2; checked after every step

To run again:
- qed conform generated/embedded/pump --model model/domain/pump.tuml
- qed agree generated/embedded/pump --model model/domain/pump.tuml
- the proofs of the contracts of generated/embedded/pump/c-embedded (Frama-C)
- qed conform generated/embedded/pump/rust-no-std --model model/domain/pump.tuml
- qed agree generated/hardware/pump --model model/domain/pump.tuml
- the proofs of the circuit in generated/hardware/pump/verilog
- qed conform generated/wasm/pump/rust-no-std --model model/domain/pump.tuml

Not known:
- what is stored now
- who calls the system or reads its data
- whether the tests and the proofs will pass

Made from:
- qed 0.2.1, qed-check 0.2.1; change
259b4f36b8cc5433dba97aa69d9dbdf6d5310bfb26f79c7c7474af4b532f73e7
```

**Generated files.** qed generates the code of each profile in memory, for the model after the change,
and compares it with the files that are there. The list has every file that generating writes, and no other
(tested on every recorded session of qed's own repository, `scripts/check-plans.sh`).
Without `--profile`, the profiles are those whose files the project has under `generated/`, qed's own
profile included. Some things are worth knowing:

- `edited or out of date before`: the file holds something else than the model before the change gives.
  Whoever edited it loses the edit; [lift it](existing-code.md) first.
- `not because of this change`: it was out of date already.
- `removed`: nothing generates it any more. `qed gen` leaves such a file where it is; a plan that is
  applied removes it.
- A profile that can no longer take the model is told with the reason, and its files stay as they are.
- A profile that runs programs of its own (`[commands]`) runs them, as `qed gen` does.

**States inside others.** Objects are stored in innermost states only, so a new name for a state that holds
others is no hazard to them, and putting states inside one that held none is. An event that a state
around another takes over is not told as lost.

**Requirements.** Those that the change concerns, with what meets them (a state around the one that changes,
or a transition that enters a state which now does something else on entering, count too), how many transitions the
[conformance tests](requirements.md) must fire for each, and whether they check it after every step. `To run
again` has the tests and the proofs of the files that change, as far as qed knows them.

## A plan that is kept

`--out FILE` keeps the plan as canonical JSON, with the patches in it. `qed apply FILE` then writes
exactly what the plan lists, the models and the generated files, or nothing:

```text
$ qed apply p.json
qed: nothing is written: this is no longer what the plan says
qed: the model model/infusion.tuml has changed
qed: plan the change again
```

- **Nothing in the file is believed.** `qed apply` makes the plan again from the patches it holds, on the
  project as it is, with the gate, the generators and the policy, and compares the two. If they are the
  same, it writes what it has just computed. So a plan that somebody edited is refused, whatever the
  edit, and a plan can come from a colleague, a pull request or an agent.
- **It says what has changed**: a model, the policy, a profile, the generated files, the version of qed.
  Plan the change again, and read what is new.
- **It holds the patches, and does not point at them**, so that what was read is what is applied: a file
  beside it could change, or be somebody else's by then.
- **It writes the generated files too**, since they are in the plan. That is where it differs from `qed
  apply MODEL PATCH`, which writes the model only.
- **Approvals come later than plans.** The plan says what the policy asks for before anybody has approved.
  `qed apply FILE --approvals RECORD` counts [the approvals](ownership.md#the-record) given since: the
  digest of the change in the plan is the one they carry.

`--dry-run` says what would be written. A plan is applied once: after that the model is another one.

## Options and exit status

| Option | Means |
| --- | --- |
| `PATCH…` | one patch or several; those that do not hold with the others are told and left out |
| `NEW.tuml` instead | the plan from one state of the model to another. If it is in another directory, the models beside it are the new ones too |
| `--profile P` | compare the files of this profile; may be repeated |
| `--fix` | correct first what has one plausible correction |
| `--format text`, `markdown`, `json` | JSON is [the contract](../reference/json-contract.md), with the plan and the summary |
| `--out FILE` | keep the plan |

| Exit status | |
| --- | --- |
| 0 | the change can be made |
| 1 | it is refused, or one of several patches is left out |
| 3 | the patch is [an answer that says no](patches.md#saying-no) |
| 4 | an approval is missing |

## For agents

The tool `plan` of [`qed mcp`](agents.md) gives the same text. The instructions tell an agent to show the
summary as it is before it asks a person to decide, with what is not known, and not to write one of
its own.

## On a pull request

Copy [`qed-plan.yml`](../../integrations/github/qed-plan.yml) into `.github/workflows/` of the default
branch, and write the version of qed and the digest of its archive into it. It keeps one comment on the
pull request, with the plan of each model that changes, and renews it at every push. It goes beside the
[review](review.md#on-pull-requests), which shows the changed sentences and diagrams, and
[`qed may`](ownership.md#on-github), which decides.

The workflow runs as it is on the default branch and reads the models of the pull request as data. The
profiles, their programs and the generated files are those of the branch the change is for: nothing of the
pull request is run, and a change of a profile is not in the plan. In Markdown, what people wrote is
shown without mark-up, links or mentions.

On a public repository GitHub refuses `pull_request_target` unless the repository's Actions policy allows it
(Settings, Actions, General); without it the run ends at once as a *startup failure*, with that said in its
annotation. The workflow must also be on the default branch: one on another branch is not run.
Tried once on GitHub with such a policy (event restriction active, `pull_request_target` allowed): both recipes ran on a pull request, `qed plan` kept its one comment and `qed may` reported its status.

## Stored data

For each class, attribute, state, association end and value of an enumeration, the plan says what becomes of
what is stored of it (`stored` in the JSON, `Stored data` in the lists), those that lose most first:

| In the plan | In the list | When |
| --- | --- | --- |
| `Dropped` | lost | the element is gone |
| `Unfilled` | stored objects need a value for it | a new attribute that must have a value, without an initial one, of a class that was there |
| `Transformed` | must be converted | another type, unit or number of decimals; one value that becomes several; a secret, or one no more; a state that is gone, has a new name or now holds others; a value of an enumeration with a new name (both are stored by name); a class of which another one, or none, is the kind |
| `Doubtful` | kept where it is allowed now, and some may not be | a narrower range or length, a new format, fewer values, a value that must now be there, a value of an enumeration that is gone, a class with a new or changed rule |
| `Relabelled` | kept, under another name | a class, attribute or end with a new name, and nothing else that matters |
| `Created` | new, and nothing stored needs it | a new class; a new attribute that is optional or has an initial value |
| `Kept` | counted at the end | all that was allowed still is |

It is found in the two models alone. For a `Doubtful` one, whether a value is refused depends on the data, which
qed does not see. How a database gets there is its [migration](#migration-of-the-database).

## Migration of the database

For a profile with a PostgreSQL database the plan says how a database of the old model becomes one of the
new, and back (`migration` of the profile in the JSON, `Migration of the database` in the lists):

```text
Migration of the database:
- book.shelf is dropped with its values; going back does not restore it
- member is renamed (now reader)
- book.life has values with another name (Lost becomes Missing)
- book.language is a new column
- book.origin is a new column; to decide: which value of "origin" the rows of "book" that are there get
```

The JSON has the statements too, `forward` and `back`, each one transaction: all of it happens, or nothing.
Write them to files, read them, and run them with `psql`:

```sh
qed plan old.tuml new.tuml --profile local --out plan.json
jq -r '.profiles[0].migration.forward' plan.json > forward.sql
jq -r '.profiles[0].migration.back' plan.json > back.sql
```

- **A rename is a rename.** A class, an attribute, a state or a value with another name keeps its rows. qed
  finds renames as [the review](review.md) does; where two are possible it does not guess, and the old one is
  dropped. Read the list for that before you run anything.
- **Nothing is cut, rounded or made up.** A new attribute gets its initial value in the rows that are there.
  Without one, or where a row does not fit any more, the migration stops and the plan has a question
  (`to decide`). A change that no statement can make exactly, such as another unit, stops always, until
  somebody writes statements in the place of `RAISE EXCEPTION`.
- **Going back** gives the old schema. It restores the values too, unless the plan says that it does not. What
  was written into new tables and columns in the meantime is lost with them.
  Where the old schema needs a value that was dropped, such as the owner of an object, going back stops and
  changes nothing while there are rows without it.
- **The version.** A migration starts only from the version of the model it was made for. A patch does not
  change the version, and with the same number a service does not see that its database is an old one. The plan
  says so: write the new number in the first line of the model.

`scripts/check-migrations.py` runs them on a real PostgreSQL: after `forward` the database has the same tables,
checks, keys, indexes and comments as one made new, and after `back` those it had, with its rows. Not done
yet: a service does not run a migration by itself when it starts, and there is none without downtime, for
Firestore, or for data that is not in the database.

## Clients written before

For a profile that generates a service, the plan compares its API before and after, route by route
(`routes` of the profile in the JSON, `Clients written before` in the lists). A route is `Served` as before,
`Altered`, `Readdressed` (the same under a new address, after a new name), `Withheld` or `Offered` (new):

```text
Clients written before:
- POST /api/sales: there, and not as before; sending: fewer values of total are accepted (from 0 to 100
becomes from 0 to 50); sending: the field rate must be given
- GET /api/sales/{id}: there, and not as before; reading: the field note is not there any more
```

It follows what the service does: a field that it does not know is refused, one without an initial value
must be given to create an object, and the state of an object is only read. So a narrower range concerns
who sends, and a new value of an enumeration who reads. Not found: a rule of another class that reads this
one, the queries that answer with one value and not with objects, and interfaces that are no HTTP API (a C
header, a WIT world), which are in the list of generated files as interfaces.

## Saved by older firmware

The C that qed generates for a device saves nothing, but the firmware around it may: it copies the bytes of
a structure to its memory and reads them back after an update. For a profile that generates C the plan
compares the structure of each class before and after (`saved` of the profile in the JSON, `Saved by older
firmware` in the lists). The bytes of a class are `Legible` as they are, `Restricted` (they say what they said,
and a value may not be allowed any more), `Misread` (they must be converted first), `Abandoned` (the class
is gone) or `Unsaved` (it is new):

```text
Saved by older firmware:
- Tank: must be converted before it is read; the field level is at another place (byte 0 becomes byte
2); the field limit has another type (uint8_t becomes uint16_t); Fill of mode is another number (1
becomes 2)
```

Two small changes do this in silence. A structure has its widest fields first, so a range that needs a wider
type moves the fields beside it. Values of an enumeration and states are numbered in their order, so one put
between others gives those after it other numbers: put a new one last, and what was saved still holds.

It follows the generated header, and a test compares the two. Places are counted without the padding before
an enumeration, whose size is the choice of the compiler, so a field told as moved may be where it was. Not
told: whether the firmware saves anything, and other changes of a compiler or its options. The Rust for a
device is not compared, since Rust promises no order of the fields of a structure.

## Compared with Terraform

| Terraform | Here |
| --- | --- |
| The plan compares the configuration with what is deployed | It compares with the models and the files of the project. What really runs, and which version, qed does not read yet (step 64d) |
| It says what happens to each resource: created, changed in place, replaced, destroyed | It says it of each generated file. Of each stored element it says what becomes of it, of each route of a service what an old client meets, and of each class of a device whether what was saved can be read |
| `apply` changes the infrastructure | `apply` writes models and generated files. The statements that change a database, and those to go back, are in the plan; running them, and deploying, is not done by it |
| A saved plan is applied as it is, and refused when the state has moved on | The same. The file is computed again rather than trusted |
| Changes outside Terraform are found (drift) | Edits of generated files are found, and nothing outside the project |

## Limits

- Hazards are found in the models alone. `Stored data may not fit` is said whether or not anything is stored.
- Only qed's own tests and proofs are listed. Those that a project writes around the generated code are
  not known to qed.
- The plan is of one model, or of a [move](patches.md#moving-declarations) between two. Other models of
  the project that use it are read by the policy, not planned.
- A plan of a new state that came with other new models beside it can be kept, and is applied only once those
  models are in the project.
- Where all that is generated is of a profile that generates from its own models, as the types of qed's own data
  are, nothing stores objects: hazards to stored data are then counted in the summary, not told.
- `qed apply` of a plan compares, then writes. Do not change the project meanwhile.
