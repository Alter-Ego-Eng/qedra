# What a change will do, before it is made (step 64)

Asked by the maintainer on 2026-12-27: something like Terraform's *plan*, to see the impact of a
patch before it is applied.

**Status: 64a started; the rest planned.**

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
- **64b. Stored data and callers, precisely.** For each stored element: added, kept, converted
  (how), lost, or refused by data that may exist (a range narrowed). For each interface: what old
  clients can still send and read. The same for state that a device saved with older firmware.
- **64c. Migrations in the plan.** With step 40h: the migration and its reversal, and what
  cannot be reversed.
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

## Measured

- Plans of the recorded sessions: every file that applying them changes is in the plan, and no
  other.
- The summaries: every name and number in one is in its plan (tested on every session); whether
  people see faster what matters is a question for readers, not for a test.
