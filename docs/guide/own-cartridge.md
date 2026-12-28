# A cartridge of your own, in qed

A generator can be written in qed itself: a model of what it makes, a
transformation that makes it, a grammar that prints it. Built-in
cartridges such as `c-embedded` and `python-types` are made so. Yours can live in your own
repository, open or closed. A profile names its parts, and qed reads and checks them
each time it generates. Nothing is compiled, nothing of qed is copied, and nothing
of yours runs as code.

The same grammar also [reads](#reading-a-file) a file of the format, and
[edits](#editing-without-loss) one with every other byte left as it is.

The example of this page is
[`examples/exchange`](../../examples/exchange/README.md):
numbered records that refer to each other, as many exchange files hold.

## When to write one in qed, and when in code

| The generator | Write it as |
| --- | --- |
| turns what a model says into a text: code, configuration, a data file | a cartridge in qed (this page) |
| computes: geometry, layout, a solver, a formatter that must be run; or writes images and other bytes | a [command cartridge](commands.md), any language, its own process |
| is code the generated program calls | a library of yours, behind the operations the model declares |

A transformation joins, chooses, sorts and looks up; it adds no numbers but
one less another and has no loop without a list. Where that is too little, a
command cartridge is the way, and a profile may name both kinds.

## The profile

```toml
name = "exchange"
cartridges = ["catalogue"]

[outside.catalogue]
metamodels = ["metamodels/catalogue.tuml", "metamodels/options.tuml"]
copy = { "FORMAT.txt" = "fixed/FORMAT.txt" }

[outside.catalogue.settings]
release = 1
title = "The market's stock"

[[outside.catalogue.steps]]
name = "catalogue"
transformation = "transformations/to-catalogue.tuml"
inputs = ["model", "settings"]

[[outside.catalogue.files]]
path = "{model}.cat"
grammar = "grammars/catalogue.print.ebnf"
```

```sh
qed gen --profile-file exchange.toml --model models/market.tuml --out generated
qed gen --profile-file exchange.toml --model models/market.tuml --out generated --check
qed check models/market.tuml --profile-file exchange.toml
```

| Setting | Says |
| --- | --- |
| `metamodels` | the models of what the steps read and make, and the packages they use, all of them. qed's own are found by name: `Qed` (the model), `Bounded`, `Procedure`, `Profile`, `Target`, and those of the languages it writes: `C`, `Rust`, `Python`, `TypeScript`, `SystemVerilog`, `Sql` |
| `target` | a [target model](targets.md): one of qed's (`"c"`), or your own (`"targets/plc.tuml"`) |
| `settings` | your own, an instance of the metamodel the transformation names for them; `tray_width` is the attribute `tray width` |
| `protects` | `["personal", "secret"]`: the marks of values whose promises your files keep. A model with another mark is refused, as by any cartridge |
| `copy` | texts written as they are: the output's path, then your file's |
| `[[…data]]` | `name`, `file`, `metamodel`, and `grammar` unless the file is JSON: a data file a step reads |
| `[[…steps]]` | `name`, `transformation`, `inputs`, and `entry`, the label of the mapping to start from. Steps run in order, each with what earlier ones made |
| `[[…files]]` | `path`, `grammar`, `of` (a step; the last by default), `rule` (the grammar's first by default), and `each`, a list of what the step made: a file for each element |

A step has one input for each metamodel its transformation names, in order:

| Input | Is |
| --- | --- |
| `model` | the model, with what it uses, as generators read it: derived values and calls written out, its instances included |
| `bounded`, `procedures` | the [bounded view](embedded.md) and what each event does, for the `target` |
| `target`, `profile` | the target model and the profile |
| `settings` | your settings |
| a name | what an earlier step made, or a data file |

In a file's `path`, `{model}` is the model's name in snake case, and any other
name in braces an attribute of what is printed: with `each = "sheets"`,
`"sheets/{code}.txt"` is a file for each sheet.

Every path starts from the directory of the profile's file and stays in it:
one with `..`, an absolute one, and a link that leads out are refused.

## The parts

**The metamodel** says what a file holds, whatever its syntax
([the language](language.md)):

```tuml
Model Tags, version 1.

A Sheet has:
> A page of price tags.
  - title: text
  - tags: list of Tag

A Tag has:
  - name: text
  - cents: optional integer
```

**The transformation** makes it from the model
([Model transformations](transformations.md)). What the format cannot hold
is refused with the element of the model, which `qed check
--profile-file` then shows in the editor's place:

```text
Refuse an Instance if the instance has no name slots: "a record needs a name".
```

**The grammar** writes it ([Printing from a
grammar](../reference/grammar.md#exports-for-constrained-decoding)): what each
rule prints, and the layout.

```text
sheet returns Sheet = "SHEET" title=STRING ? newline ? { tags+=tag ? newline ? } "END" ? newline ? ;
tag returns Tag = name=STRING ( cents=INTEGER | cents=ABSENT "$" ) ;
```

## What is checked

Before anything is made: every metamodel by the gate of models, the target
model by the target gate, each transformation against the metamodels of its
inputs, each grammar by the grammar gate and against the metamodel it prints,
the settings and the data against theirs. A problem is told where it is
written, in your file:

```text
qed: transformations/to-catalogue.tuml:52:5: Make Supplier from Instance: Supplier has no attribute "town"
grammars/catalogue.print.ebnf:30:1: supplier: a Supplier has no attribute town
```

What a transformation makes is written whole or not at all: a grammar that cannot print
a value refuses it, rather than leave it out.

## Its test

```sh
qed cartridge-test --profile-file exchange.toml --model models/market.tuml
```

```text
catalogue: every part passes its checks (2 files, two runs identical)
```

It checks all the above, runs the cartridge twice from nothing and compares
the files, and warns of parts nothing uses: a metamodel no step reads, a
mapping no value asks for, a rule no file is printed with, a kind of object
no rule prints. `--format json` gives `qed.cartridge-test.v1` for a
program. Run it in your CI, with `qed gen … --check`.

## Limits

The parts are inputs, as models are, and are read as such: sentences nest at
most 300 deep, brackets of a grammar 64, derived attributes 64; a run makes at
most 2 GB of texts and lists and takes at most five minutes (in the
[library](library.md), the time of its calls). No clock, no network, no
environment: the same parts and the same model give the same bytes on every
machine.

What qed does not do yet: a transformation cannot use the mappings of another, a
class of words that needs an escape of its own cannot be defined (qed has
`STRING`, `SQL_STRING`, `STEP_STRING` and those of its languages), and files are UTF-8
texts.

## Reading a file

The grammar that prints a format reads it too:

```sh
qed read data/stock.cat --grammar grammars/catalogue.print.ebnf --metamodel metamodels/catalogue.tuml
```

gives the instance of the metamodel, in canonical JSON. `--record '#10'` gives
one record, its line, and who refers to it; `--positions` the place of every
record.

To be read, a grammar says before its first rule what its texts are made of:

```text
? comment from "/*" to "*/" ?
? comment from "//" ?
? class TAG written as "#" then one or more digits ?
? identifiers TAG ?
? changes follow Product.parts ?
```

| Line | Says |
| --- | --- |
| `? comment from … to … ?` | a comment, allowed between any two words; without `to`, it ends with its line |
| `? class NAME written as PATTERN ?` | a class of words, by a [text format](text-formats.md). It is written as it is, and one that does not match is refused |
| `? identifiers NAME ?` | the class that names a record (an attribute of type `identifier`) and refers to one (a `reference to`) |
| `? changes follow KIND.attribute, … ?` | the references that carry a change ([below](#what-a-change-reaches)) |

Classes every grammar has: `WORD` (letters, digits and `_`), `NATURAL`,
`INTEGER`, `DECIMAL` (a text, exact), `STRING` (`"…"` with backslashes),
`SQL_STRING` (`'…'`, a quote doubled), `STEP_STRING` (`'…'` of a STEP file, whose
escapes such as `\X2\00E9\X0\` are read as the characters they stand for, and written
for what is not ASCII) and `ENCLOSED`, a part in brackets taken as it is written.

Read, layout marks mean nothing: spaces and line breaks may be anywhere
between words. A choice is made by the next words, six at most; a list goes on
while the next word begins an element. A grammar where they do not decide is
refused, with the rule and what cannot be told apart. No decision is undone, so
a text is read in time proportional to its length.

### Records nobody described

A format may have hundreds of kinds of records and your metamodel thirty. The
others are read by a last alternative that keeps them as they are written:

```text
other returns Other = number=TAG "=" type=TYPE content=ENCLOSED ";" ;
```

```text
#31=SHELF_PLAN((#20, #21), $, {row: #32});
```

qed still knows that this is record `#31` and that it refers to `#20`, `#21` and
`#32`: a word of the class of `identifiers` within an `ENCLOSED` part is a
reference (one in a text in quotes is not). So `#32` cannot be removed while the
plan stands.

### Files of others

A file nobody checked is read all the same. What is wrong in it is told, as warnings, and never
guessed at:

- a record of a kind that has a rule, but which its rule does not read (an attribute too many, a
  value of another sort), is read by the last alternative, as those nobody described: kept as it is
  written, found by its number, known by its references. It is not edited: a change of it is
  refused, with the reason and the place. The rest of the file is edited as ever;
- when two records have one number, neither is found by it. References to it lead nowhere, and an
  edit that names it is refused;
- a reference to a number that no record has stays as it is.

Where the text is no record at all (a bracket or a quote never closed), the file is
refused, with the places of the first twenty problems. So it is with a record that does not fit in a
grammar without such an alternative.

### Large files

Only the text is kept, with some 40 bytes for each record and 8 for each
reference; a record is made into an instance when it is asked for. The figures
are in [the results](../benchmarks/exchange.md): 50 MB in one to four seconds of
CPU and 108 MB of memory. A grammar of 300 kinds of records takes 20 seconds to check
at each run of the command, one of 30 a tenth of a second.

## Editing without loss

```sh
qed edit data/stock.cat --grammar grammars/catalogue.print.ebnf --metamodel metamodels/catalogue.tuml \
  --edits edits.json --out stock.cat --report report.json
```

```json
{
  "set": { "#21": { "price": 800, "computed": false } },
  "copy": [ { "of": "#10", "as": "?set lid", "set": { "name": "lid of the set" }, "for": ["#40"] } ],
  "add": { "records": [ { "Part": { "number": "?handle", "name": "handle", "quantity": 1 } } ] },
  "remove": ["#22"],
  "text": { "title": "Ben's stock" }
}
```

| Key | Does |
| --- | --- |
| `set` | gives a record new values, by attribute, as `qed read` writes them |
| `copy` | copies a record under a new identifier, with other values if asked, and makes the records of `for` refer to the copy |
| `add` | adds records at the end of a list; what is left out is absent |
| `remove` | removes records, with their lines when nothing else is on them |
| `text` | gives the file itself new values, outside its records |

Only what changes is written again: a value in place of the old one, or the
record when its shape changes. Comments, spaces, records nobody described, and
the values beside the changed one keep every byte. An edit is all or nothing,
and refused with every reason when a value does not fit the metamodel, a
reference would lead nowhere or to a record of a class it may not refer to, or a removed record is still
referred to:

```text
qed: data/stock.cat: #10 cannot be removed: it is still referred to by #20, #21, #40
```

**New identifiers.** One that begins with `?` stands for a free number: the
greatest in the file, plus one, plus two, in the order of the edits (the copies,
then the lists by name). Numbers that are only referred to count too, and none is used
again. The report says which it gave. No clock and no chance take part: the same
file and the same edits give the same bytes.

**Shared records.** Many records may refer to one, so a change of it changes them
all. `qed read --record '#10'` says who they are and how many
(`referrerCount`); to change it for some, `copy` it `for` them.

### What a change reaches

A record that refers to a changed one, directly or through others, may no
longer hold: a total, a drawing, an approval. qed does not know, so it says which
to look at, in the report:

```json
{
  "affected": [ { "id": "#40", "class": "Product", "through": "Product.parts", "to": "#12" } ],
  "unknown": [ { "id": "#31", "class": "Other", "through": null, "to": "#21" } ],
  "followed": ["Product.parts"],
  "passedOver": { "Product.supplier": 2 }
}
```

- `affected`: reached by the references the grammar names in `? changes follow
  … ?`; by every one when it names none.
- `unknown`: reached through a part nobody described. Nothing can be said of
  these, and they are never left out in silence.
- `passedOver`: references to these records that the grammar does not follow,
  counted by attribute, so a mark that is missing can be seen.

A record in neither list was not reached; qed says of none that it is up to
date.

## From a program

The [library](library.md) does the same without the command, on texts in
memory: `read_data`, `read_records`, `edit_data`, and `generate` for the
cartridge.

```python
import json
import qedra

workspace = qedra.Workspace({
    "tags.tuml": """Model Tags, version 1.

A Sheet has:
  - title: text
  - tags: list of Tag

A Tag has:
  - number: identifier
  - name: text
  - cents: optional integer
""",
    "tags.print.ebnf": """
? class TAG written as "#" then one or more digits ?
? identifiers TAG ?
sheet returns Sheet = "SHEET" title=STRING ? newline ? { tags+=tag ? newline ? } "END" ;
tag returns Tag = number=TAG name=STRING ( cents=INTEGER | cents=ABSENT "$" ) ;
""",
    "may.txt": """SHEET "May"
  #1  "jug"   $
  #2  "bowl"  700
END
""",
})
names = ("may.txt", "tags.print.ebnf", "tags.tuml")
read = workspace.read_data(*names)
assert json.loads(read.json)["tags"][0] == {"cents": None, "name": "jug", "number": "#1"}

edited = workspace.edit_data(*names, json.dumps({
    "set": {"#1": {"cents": 1250}},
    "add": {"tags": [{"number": "?new", "name": "cup"}]},
}))
assert edited.text == """SHEET "May"
  #1  "jug"   1250
  #2  "bowl"  700
#3 "cup" $
END
"""
assert json.loads(edited.json)["named"] == {"?new": "#3"}
```

The package for IFC files, [`components/ifc`](ifc.md), is made of such parts.

In Rust, the crate `qedra-records` (`qed_records::Reader`, `Document`) is the same, a
record at a time. It stands on qed's grammars and models alone, and nothing of
those depends on it.
