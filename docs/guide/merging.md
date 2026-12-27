# Merging models

Two people, or two agents, change one model at the same time. Git merges their files line
by line: it stops where two people each add an attribute at the end of a class,
which contradicts nothing, and accepts two changes far apart that break a rule
together. `qed merge` merges what the model says:

```sh
qed merge base.tuml ours.tuml theirs.tuml --path model/shop.tuml > merged.tuml
```

`base` is the model both started from. `--path` is where the model belongs, so that the
models it uses are found beside it. The gate checks the result, and the exit status is 0
only if nothing has to be asked and the gate passes.

## What merges

The unit is an element, or a property of it. One side changes the range of an attribute,
the other its description: both are kept. How each property merges comes from qed's
own [metamodel](self-hosting.md), not from a list of cases:

| Kind of property | Example | Merges |
| --- | --- | --- |
| parts with an identity | attributes, rules, states, transitions, the values of an instance | each part by itself; new ones of both sides are kept |
| names and references | synonyms, what meets a requirement | what either side adds is added, what either removes is removed |
| any other value | a range, a type, a condition, the effects of a transition, the parameters of an operation | whole: if both sides change it differently, qed asks |

- **Renames are followed.** One side renames `Order` to `Purchase`, the other adds a rule for
  an `Order`: the rule comes out for a `Purchase`, and qed says so. An element
  is taken as renamed when one is gone, a new one like it is there, and no
  other could be meant. An attribute moved to another class is not followed: if the
  other side changed it, qed asks.
- **Words are kept.** Each part stays as its author wrote it, layout included. Where
  both sides changed one sentence in different properties, that sentence is
  printed in the canonical form.
- **Order does not depend on who came first.** New parts of both sides at the same place go
  by name.

## What is asked

qed never chooses between two intentions. A conflict is told in a sentence, with the
element as it was and as each side has it:

| Rule | When |
| --- | --- |
| `M.Property` | both change one property, differently (its name too) |
| `M.Removed` | one removes an element that the other changes or uses |
| `M.Name` | both give one name to two different elements |
| `M.Order` | both put the parts of an element in another order |
| `M.Together` | each side passes the gate alone, and both together do not |

For `M.Together` qed names the smallest set of changes it finds that breaks the rule: none of
it can be left out. It tries subsets of the changes with the gate, at most 200 of them.

The text then holds both sides of each declaration in question, between the marks Git
uses. No model reads with them, so a conflict cannot be forgotten. Write the
declaration as it should be, remove the marks, and run `qed check`.

### Deciding

For each conflict qed tries what could be taken, with the gate, and offers what brings no new
problem: `ours`, `theirs`, or for two ranges `wider`, the one that holds both.

```sh
qed merge base.tuml ours.tuml theirs.tuml --take Order.quantity=wider --take Order.note=ours
```

If what is meant is none of these, write the element yourself.

Merging asks nobody's permission: `qed may` says of the merged models, against the branch they
go to, [whose approval they need](ownership.md).

What merges can still deserve a look: one side widens a range that a condition of the other
side reads. The gate accepts both, but their authors have not seen them together.
These are warnings, `M.Surprising`.

`--format json` prints the conflicts as data
([the JSON contract](../reference/json-contract.md)), and the
[library](library.md#several-writers) has the same operation, `merge`, and `apply_all` and `rebase` for
patches. A
[patch that says what it was written against](patches.md#what-a-patch-was-written-against)
is applied by the same merge.

## With Git

```sh
qed setup git          # asks Git to merge models with qed, in this repository
qed setup git --check  # says whether it does
```

This writes two lines in `.gitattributes`, to commit, and settings in the clone's
own configuration, which Git does not share: each clone runs it once. Where `qed` is not
on `PATH`, Git is told where the `qed` you ran is; if it is not found later, Git merges the
lines and says so. In a clone that has not run it, Git merges the lines as before. `qed`
never does this unasked.

`git merge`, `git rebase` and `git cherry-pick` then call `qed merge` for each
`.tuml` file changed on both sides, and stop where something is asked. Two limits:

- Git merges one file at a time. A model that uses others is read with them as they
  are in the working tree at that moment; if they are changed by the same merge, run
  `qed check` on the directory afterwards.
- Target models, transformations and texts that do not read are merged by lines.

## Generated files

Generated files are never merged: they are made again from the merged model. The
driver of `generated/` keeps ours and says so, so that Git does not stop there:

```text
qed: generated/local/shop/sql-postgres/schema.sql is generated: not merged; when the models are, make it again with qed gen local --model MODEL (of shop)
```

Run that command before you commit the merge. `qed gen … --check` in CI finds a file nobody made again.
