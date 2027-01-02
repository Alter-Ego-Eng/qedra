# Examples: tables of tests said in a model (step 65k)

**Status: accepted 2027-01-01; done 2027-01-02, but for the decision on a third form (point 4).** The second form of test said in a model, after
[scenarios](65h-scenarios.md). A scenario says what happens to one object over time. An example says what
one operation gives for some values, or which texts a format takes.

## How it reads

For an operation (`model/domain/probe.tuml`):

```text
Examples of fault margin, checking "SRS-2 faults are seen early":
> Around both limits, and in the middle.
  - with 49 as the raw, it gives 0
  - with 50 as the raw, it gives 0
  - with 51 as the raw, it gives 1
  - with 4001 as the raw, it gives 0
```

For one that may refuse, and for a format of text:

```text
Examples of median:
  - with 3, 9 and 4 as the values, it gives 4
  - with 3 as the values, it refuses

Examples of a RunId:
  - "H-01" is one
  - "h-01" is not one
    > Its letter is a capital.
```

- A line is an example. It gives a value to every parameter, as the step of a scenario does.
- `it gives VALUE`, `it refuses`, `is one` and `is not one` are the only results.
- `checking` and the description are those of a scenario.

## What is done with them

| What the examples are of | The gate | A generated test |
| --- | --- | --- |
| an operation whose cases the model says | runs each; one that does not come true is refused | of the generated code |
| a format | runs each, the same way | of the generated check |
| an operation somebody else provides (`median`) | checks names, types and ranges only | of the library it is bound to |

The last row is a real difference, and `qed check` will say it: the model does not know what `median` gives,
so its examples are a contract for whoever provides it, not something proved.

## What it would change in qed's own tests

A count by pattern of the 1,102 hand-written tests it could read in the five families that wait for this
step (an estimate: a pattern does not understand a test):

| What the test does | Tests | As examples |
| --- | ---: | --- |
| a text is refused, with a reason | 182 | yes |
| a text is read and printed, and compared with a text | 69 | yes |
| what is written contains a text | 302 | some: many run a command on files |
| it looks inside what was read | 149 | no, or only once rewritten |
| something else | 400 | not known |

So about 250 tests, 18% of the 1,429 written by hand, are within reach of this form. Most of the others need
files and commands, which is a third form, or stay as they are.

qed's own parser is an operation that somebody else provides, in the sense of the table: `model/self/` would
declare operations such as `reading of a condition` (a text, giving the text it is printed as, or refusing), and
their examples would be tests of the Rust that does it.

## The order of the work

1. Operations with cases, and formats: grammar, parser, printer, patches, the gate, and tests in `qed conform`.
   This is the part useful to every model, and the gate proves it. **Done**, with these limits: plain
   decimals, which are approximate, are not read; the gate warns about cases that read a list, which it cannot
   run; `qed conform` runs the examples of operations on the generated C only.
2. Operations somebody else provides: a generated test of the library. **Done** for C: `qed conform DIR --model
   MODEL --library FILE.c` calls the functions of the file with the values of the examples.
3. qed's own: the tests of tolerant reading first, which are a table in Rust already. **Done** for these: 18
   examples of the operation `reading` in `model/self/language.tuml`, a generated table, and one test that takes each.
4. The measure of step 65g again, and a decision on the third form. **Measured 2027-01-02**, below.

## The measure again (2027-01-02)

`qed architecture` counts each example of an operation of qed as a case: 8 derived, 317 said (18%), 1,440 written by
hand (82%). Before scenarios and examples: 0, 264 (16%) and 1,425 (84%). Most of the new ones are recorded sessions.

## What the tests of the language are, read again

The estimate above counted checks. Counting the test functions of `crates/model/tests` by what they give qed (by
pattern again, with a few read), 110 of 361 check that something is refused:

| What the function gives qed | Functions |
| --- | ---: |
| a committed model with some words replaced | 36 |
| a whole model | 37 |
| a patch | 19 |
| one sentence in a fixed model | 18 |

Only the last row is an example in the sense of this step, and some of those look inside the error as well. So
the form is worth having for what it says of a user's model, and it will move fewer of qed's own tests than the
250 expected.

**Third form: proposed none for now.** A test that gives qed a whole model or a patch, and compares the error, is
already a recorded session (`model/sessions/`: a model, a patch, and the result or the problems) or a fixture of
the gate. What is left to move can go there, without a new kind of sentence that only qed would use.

## Questions of form, with the choice proposed

| Question | Proposed | Instead of |
| --- | --- | --- |
| The word | `Examples of` | `Table`, `Cases` (an operation already has cases) |
| The form | a sentence a line | columns, shorter for many values, and the only table in the language |
| A name | none: they are of one operation | a name for each group, as scenarios have |
| The reason of a refusal | not compared | a text it must contain, needed for 182 tests of qed: added in point 3 if so |
