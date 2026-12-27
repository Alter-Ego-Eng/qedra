# Merging models (2026-12-26)

What was read before building the merge of models (roadmap step 61b), and what
qed takes from it. Own notes; links to open copies where there are any.

## What others found

- **Lines are the wrong unit.** diff3 merges texts by lines. S. Khanna, K. Kunal and
  B. Pierce, [A Formal Investigation of Diff3](https://www.cis.upenn.edu/~sanjeev/papers/fsttcs07_diff3.pdf)
  (FSTTCS 2007), examine the properties people expect of it, such as that
  edits far apart never conflict and that merging again is stable, and show that the
  simple forms of the first do not hold. A merge should have its laws written down and
  tested.
- **Models are merged by element.** B. Westfechtel,
  [Merging of EMF models](https://doi.org/10.1007/s10270-012-0279-3) (SoSyM), defines a
  three-way merge for the models of any metamodel, which keeps the result well formed,
  with ordered lists and moves. F. Schwägerl, S. Uhrig and B. Westfechtel treat
  [ordered collections](https://www.scitepress.org/Papers/2014/47021/) alone: order is
  the difficult part.
- **Merging later.** M. Barkowsky and H. Giese ([arXiv 2205.04198](https://arxiv.org/abs/2205.04198v2))
  keep many versions in one structure and watch for merge and consistency problems
  as they appear: nearer to steps 61g and 61h than to a merge command.
- **What an operation relies on.** G. Semenov and V. Aksenov,
  [Semantic Conflict Model for Collaborative Data Structures](https://arxiv.org/abs/2602.19231)
  (PaPoC 2026): an operation has premises, the earlier operations whose effects it
  relies on. Two operations conflict when one discards a premise of the other, not merely when they are
  concurrent or do not commute. Conflicting operations are rebased onto one that reconciles
  them, which a person may write.
- **The smallest failing set.** A. Zeller and R. Hildebrandt,
  [Simplifying and Isolating Failure-Inducing Input](https://www.st.cs.uni-saarland.de/papers/tse2002/tse2002.pdf)
  (IEEE TSE 28(2), 2002): `ddmin` reduces a failing input until no single part can be
  left out, in a number of tests quadratic at worst. Nothing says that no smaller set
  exists elsewhere.
- **Git.** A [merge driver](https://git-scm.com/docs/gitattributes) is a command given the
  base, ours and theirs as files; it writes the result over ours, and answers 0 (merged),
  1 to 128 (conflicts) or more (it failed). `.gitattributes` is committed and the command
  is configuration, which is not. Tried on 2026-12-26: an attribute that names a driver nobody configured
  falls back to the merge of lines, so committing the attribute harms no one.

## What qed takes

- The rules of merging come from the metamodel: what has an identity merges by property,
  a list of such parts by part, and any other value (a range, a condition) whole.
- Premises: a removed element that the other side uses is a conflict that names its
  users (`M.Removed`), and one that is only altered is pointed out (`M.Surprising`). A
  patch records the declarations it reads as well as those it changes, so that this is
  known when it is applied or rebased later. qed merges states and keeps no journal of
  operations, so nothing else of that model is taken.
- The laws are tests: merging with nothing, both orders, merging again.
- Edits are found by comparing states, not by recording operations: people edit
  models with any editor. Renames are found as the review finds them.
- `ddmin` for changes that are wrong only together, with the gate as its test.

Of Semenov and Aksenov, the model of section 3 was read; of the other papers only the
abstracts and summaries, whose definitions and proofs were not checked; and Git's manual page.
