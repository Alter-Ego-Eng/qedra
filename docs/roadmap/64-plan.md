# What a change will do, before it is made (step 64)

Asked by the maintainer on 2026-12-27: something like Terraform's *plan*, to see the impact of a
patch before it is applied.

**Status: 64a done (2026-12-28); 64b done (2026-12-31 for stored data and for clients of a service, 2027-01-01 for what a device saved); 64c done for PostgreSQL; 64e done for changes and hazards, open for approvals; the rest planned.**

## What there is

Each part of the answer has a command of its own: `qed apply --dry-run` (does the patch hold),
`qed diff` (what changes, with its hazards), `qed diff --impact` (which generated files change),
`qed may` (who must approve it). Nobody sees them together, and nothing says what happens to what
exists already: stored data, clients, devices in the field. A hazard warns that stored data is
affected; it does not say what is kept, converted or lost.

## Principles

1. **One plan, applied as it was read.** A plan can be kept in a file. `qed apply` of that file does
   exactly what it says, or refuses because the model, the policy, the profile or qed itself has
   changed since. It is tied to the change by the digest that approvals use (step 61f).
2. **Exact, or said to be otherwise.** Up to the generated files everything is computed, not
   guessed. What depends on the outside (a database, a client nobody told qed about) is named as
   not known, never left out.
3. **No second analysis.** The plan puts together what `diff`, `may`, the gate and generation
   find. It decides nothing by itself.
4. **A summary in sentences first, the lists as its evidence.** Written by qed from the plan, by a
   printing grammar as models and answers are ([questions](../guide/questions.md)), without an LLM:
   the same plan gives the same words. It leads with what can hurt, puts like things together,
   says nothing that the lists do not hold, and says when something is not known. Descriptions
   and reasons people wrote are quoted as theirs.
5. **What must be verified again.** The requirements a change touches, their evidence, and the
   proofs and tests to run again: what a safety engineer asks first.

## Steps

- **64a. `qed plan`.** The model of a plan (`model/self/plan.tuml`), made from what exists: the gate,
  the changes and hazards, the generated files for each profile, the approvals, the requirements and
  tests touched. As text with the summary first, as Markdown for a pull request, as JSON. `--out`
  keeps it, `qed apply` of a kept plan checks it. For agents a tool, for the library an operation.

  **Done** (2026-12-28; [guide](../guide/plan.md)), but for the library. The plan is
  [`plan.tuml`](../../model/self/plan.tuml), with the changes of the library and the decision of the
  policy as they are. Each hazard has a consequence, what of the element it is about, and what that was
  and is. The summary is made by a transformation and said by a grammar, without a word in Rust; what the
  transformation language could not say was a count in words, a name in quotes and an escaped
  line of Markdown, which are classes of words of the printer. A kept plan holds its patches; `qed apply` makes
  it again and compares, and writes models and generated files. The recipe for pull requests is
  [`qed-plan.yml`](../../integrations/github/qed-plan.yml). Left: the operation of the library, which has
  no generated files to compare with and would need them given; plans of several models that change
  together, which now take the models beside the new state; a plan of a whole directory.
- **64b. Stored data and callers, precisely.** For each stored element: added, kept, converted
  (how), lost, or refused by data that may exist (a range narrowed). For each interface: what old
  clients can still send and read. The same for state that a device saved with older firmware.

  **Done for stored data** (2026-12-31): each class, attribute, state, association end and value of an
  enumeration has one fate in the plan (`Fate` in [`plan.tuml`](../../model/self/plan.tuml)), found by
  `crates/review/src/stored.rs`; a test holds every hazard to stored data against it. **And for clients** (same day): each
  route of a generated service, with what an old client sends that may be refused and what it reads that is
  not as before (`CalledRoute`, `crates/review/src/callers.rs`). **And for
  what a device saved** (2027-01-01): the structure of each class in the generated C, before and after, field by
  field (`SavedObject`, `crates/core/src/planning/saved.rs`); a test holds it against the generated headers.
  The generated code saves nothing itself, so a plan says what the bytes would say, not whether they exist. Left: the
  functions of fixed-size targets, whose headers are told as interfaces that change.
- **64c. Migrations in the plan.** With step 40h: the migration and its reversal, and what
  cannot be reversed.

  **Done for PostgreSQL** (2027-01-01; [guide](../guide/plan.md#migration-of-the-database)): the two schemas as
  they are made for an empty database, compared (`crates/cartridges/sql-postgres/src/migration.rs`); each step
  holds its statements in both directions, typed by [`sql.tuml`](../../model/self/sql.tuml). What a person must
  decide stops the migration. `scripts/check-migrations.py` runs every one on a real PostgreSQL. Left: changes
  without downtime (expand and contract), other databases, a service that runs its migrations, and a
  version of the model that a patch can raise.
- **64d. Against what runs.** Which version of a model is deployed, read from where it runs (a
  database's own record of it, an endpoint), so that the plan is from there and not from the last commit.
  Reading only; running things is step 30.
- **64e. What qed says of a change, generated.** The declarations of a model, patches, refusals and the
  answers of `qed ask` are printed by grammars from models. What qed says *about* a change is not
  yet: the sentences of changes, hazards and missing approvals are written in Rust, and a hazard
  is known by its sentence only. Each gets a kind and its parts in a self model, and its
  sentence from a printing grammar; the texts of today are the oracle. Then one place says how qed
  speaks, the plan's summary can group and count what it says, and another language is another
  grammar.

  **Done for changes and hazards** (2026-12-28): their facts are
  [`telling.tuml`](../../model/self/telling.tuml), their sentences
  [`telling.print.ebnf`](../../model/grammar/telling.print.ebnf), byte for byte those Rust wrote, which are kept as
  the oracle of a test. Left: the sentences of missing approvals (`owning`), and the frame of the review
  page (its headings and the lines of its lists).

  **States inside others** (step 42a) are told too: states put inside one that held none, a state in another
  place, what a state does on entering and leaving.

## Measured

- Plans of the recorded sessions: every file that applying them changes is in the plan, and no
  other. `scripts/check-plans.sh`: 225 plans of patches, 594 files, and applying each kept plan gives the same project
  as applying the patch and generating again.
- The summaries: every name and number in one is in its plan (tested on every session); whether
  people see faster what matters is a question for readers, not for a test.
