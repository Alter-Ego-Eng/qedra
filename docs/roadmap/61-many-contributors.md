# Many people and agents at once (step 61)

Asked by the maintainer on 2026-12-26: qed must accept contributions from several
agents and people at once: merge their patches, find the conflicts, help resolve
them, and whatever else working together needs.

**Status: planned.** Nothing is built.

## What happens today

- **A change can be lost without a word.** Ada and Ben start from the same `Shop`.
  Ada's patch raises the largest quantity from 99 to 500. Ben's replaces the same
  class to allow longer notes, with the quantity as he read it. Applied one after
  the other, both pass the gate, and the quantity is 99 again (tried on
  2026-12-26). The version in a patch's header does not help: it changes only
  when someone changes it.
- **Git merges lines, not meaning.** Two people who each add an attribute at the
  end of a class get a conflict where there is none. Two changes far apart merge
  cleanly and can contradict each other: one narrows a range, the other adds an
  effect that leaves it.
- **Generated files make most of the noise.** Every change of a model changes them,
  so two branches almost always conflict there, where nothing has to be decided.
- **qed's own work shows it.** On 2026-12-26 several agents worked on qed at once.
  At each merge the generated files were made again and the recorded sessions
  blessed again; one agent wrote over another's script; and who worked on what was
  kept in a text by hand.

What helps already: patches name the elements they change; the gate judges the whole
model; `qed diff` finds renames and moves and says when only the wording changed;
traces say which generated code comes from which element; changelog fragments are one
file for each change.

## Principles

1. **Merge meaning, not lines.** The unit is an element of the model, or a property
   of it: two people may change the same class, and even the same attribute, when
   they change different properties.
2. **Nothing is lost silently.** What a patch replaces or removes is what its author
   had read. If it has changed since, that is a conflict, never an overwrite.
3. **The gate has the last word.** A merge that reads well is a proposal. It is
   accepted only if the merged model passes the gate.
4. **The same result for everyone.** A merge is a function of the base and the
   patches. Where two patches can be applied in either order, the result is the
   same, and qed checks it.
5. **qed never chooses between two intentions.** It resolves what has one answer.
   For the rest it asks, in sentences, with the reason each author gave.
6. **People and agents by the same rules.** The same checks and the same records,
   whoever writes. What differs is what each may accept, which the project says.

## Kinds of conflict

| Kind | Example | What qed does |
| --- | --- | --- |
| None | two attributes added to one class; one changes a range, the other the description | merges, in an order that does not depend on who came first |
| Same change | both rename `item count` to `quantity` | keeps one, says so |
| Same property | both change the range of `quantity`, differently | asks: the two sentences, the base, the reasons |
| Changed and removed | one adds a rule on `note`, the other removes `note` | asks, and shows what depends on it |
| Name | both add a class `Address` with different attributes | asks: one class, or two names |
| Renamed meanwhile | one renames `Order`, the other adds a rule to `Order` | follows the rename, says so |
| Together wrong | each passes the gate alone, both do not | names the rule broken and the smallest set of changes that breaks it |
| Together surprising | one changes the range that the other's guard reads; the gate accepts it | merges, and points it out in the review |
| Out of the model | two patches change the same profile, target or recorded hand edit | the same treatment, by key |

The last two kinds on models are what no merge of lines can find. They need what qed
has: the gate, and who reads and writes each element.

## Steps

- **61a. No lost change.** First, because it is a fault today. A patch records what
  it was written against: the identity of the model it read (a hash of its canonical
  IR), and for each element it replaces, changes or removes, that element's own.
  `qed apply` on another model compares: untouched elements apply as they are;
  a touched one is a conflict, shown as base, theirs and yours. How it is written
  must not burden who writes by hand: tools fill it in (`qed context` gives it,
  `apply` over MCP takes it), a patch without it is accepted with a warning, and a
  project may require it.
- **61b. Merge of models.** `qed merge BASE OURS THEIRS`, on the IR by element and
  property, following renames and moves (the matching of `qed diff`), keeping each
  author's wording. The conflicts are data as well as sentences (the JSON contract,
  the library of step 60), so that an agent or an editor can work on them. Installed as
  Git's merge driver for `.tuml` (`qed setup git`, asked for, never done unasked).
  Tested by its laws: merging with nothing changes nothing, both orders give the same
  model, merging a change with itself gives that change.
- **61c. Merge of patches.** `qed apply MODEL PATCH…` with several patches from one
  base: which are independent, which depend on another, which conflict. Independent
  ones are applied together and the gate runs once. When the whole fails, the
  smallest failing set is found by trying subsets, so one bad patch does not hold up
  the others. `qed rebase PATCH` rewrites a patch for the model of today, or says why
  it cannot.
- **61d. Resolving.** For each conflict: the base, the two sentences, the two reasons
  (`--because`, the requirements each serves), and the candidates qed can make that
  pass the gate (one, the other, both under two names, the wider range). A choice is
  itself a patch, checked and recorded, so the same conflict met again is resolved the
  same way. An agent may propose; what needs a person is said by the project (61f).
- **61e. Generated files.** Never merged: made again from the merged model. A merge
  driver that does so, or says it must be done, for `generated/`; an option to
  keep generated files out of the repository and build them, for projects that
  prefer it; recorded sessions that replay on the model they were recorded on, whatever
  happens to it later.
- **61f. Who may change what.** Areas of a model with people or teams that answer for
  them (as CODEOWNERS, by element and not by file); changes that need a review, two, or
  a person rather than an agent (a safety rule, a right, personal data, a stored type,
  an interface others use); all of it a model, checked by the gate, and enforced where
  changes come in. Who proposed, who approved and why is kept with each change.
- **61g. Working at the same time.** Telling others what one is about to change:
  `qed claim` on elements or areas, a hint with an end, never a lock that blocks. Asking
  what others are changing before starting, and being told while working that something
  one reads has changed. For agents through MCP: `claim`, `changes since`, `conflicts`.
- **61h. The queue.** A change that passed yesterday may not pass after today's. One
  place that takes proposals in turn, tries each on the latest model, or several
  together, runs the gate, regenerates and accepts, or sends it back with the
  reason. First as a command and a CI recipe on Git (GitHub's merge queue where there
  is one); a service that holds a model for many writers only if a project needs it.
- **61i. Splitting work.** For who coordinates several agents: how the elements of a
  request depend on each other, which parts can be given out separately, and the
  context each needs (`qed context` of a slice). It lowers conflicts before they exist.
- **61j. Seen in the review.** A review page for a merge: what came from whom, what
  merged by itself, what was decided and by whom, what is together surprising. In
  the editor, conflicts as diagnostics with their choices as quick fixes. History by
  element: who last changed this rule, in which patch, and why (`qed blame`).

## Across models

Large systems are several models (step 32). A change to a model that others use must say
who is affected before it is merged: the gate runs on every model that uses it, a
breaking change is marked as such, and the version of the model changes with it. A
rename in one is followed in the others in the same change.

## Trust

- A contribution is a text from outside: size and nesting limits, and no program of
  its author run (step 60's limits).
- An agent does not approve its own change where the project asks for another's eyes.
- Descriptions and reasons written by one agent are read by another: they are
  data, shown as quoted text, never instructions.
- Several changes, each harmless, may together open a right or publish personal data: the
  review compares the merged model with the base, never patch by patch only.

## Measured

- On qed's own history: how many merges Git stops that 61b does by itself, and how many
  Git accepts that the gate refuses.
- On made conflicts of every kind in the table: found, wrongly reported, resolved.
- With agents, offline on recorded sessions: two to eight writers on one model; changes
  lost (must be zero), rounds and tokens to a merged model, against text files in Git.

## Order

61a first, since it repairs a fault. Then 61b and 61c, on which the others stand, with
61e, which removes most of today's conflicts and is cheap. 61d and 61j next. 61f to 61i
as projects with several writers ask for them. Anti-patches (40a) and renames as
operations (40b) help 61b and 61c, and could come with them.

## Open questions

- Where a patch keeps what it was written against: in its header, readable but long, or
  beside it.
- Whether a list whose order matters (states, transitions with priorities, the
  arguments of an operation) merges by position or always asks.
- Whether the version in a model's header should go on being written by hand, or come
  from the changes since the last.
- To read before building: three-way and operation-based merging of models, how Git's
  drivers and queues behave on GitHub, and what tools for editing together do. Notes go
  to `docs/research/`.
