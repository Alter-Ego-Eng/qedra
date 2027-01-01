# The model language

`.tuml` is a controlled natural language inspired by NRL (Natural Rule Language).
Its semantics are kept within OMG fUML, the semantics behind Alf, and its
conditions and values within a two-valued subset of OCL
([qed and OCL](ocl.md)). Three rules shape it:

- **One meaning per spelling.** Every construct has a canonical spelling,
  which `qed fmt` prints; a few common phrases are accepted for it
  ([Tolerant reading](#tolerant-reading)) and kept as written.
- **One reading per sentence.** `and` and `or` are never mixed without
  parentheses, and arithmetic follows the usual precedence.
- **Names are words.** `item count` in the model is `itemCount` in the IR. The
  reserved words `a an the is not and or plus minus times negative to if then with
  set on true false` cannot appear inside a name.

The formal grammar is in [Grammar](../reference/grammar.md).

## Markdown

Models and patches may be decorated with Markdown, which LLMs tend to write
and which renders well. The decoration is layout, like spaces: it changes
nothing in the model, and `qed fmt` removes it.

```markdown
# Model **Shop**, version 1.

## A **Currency** is one of: `EUR`, `USD`.

An **Order** has:
* **total**: decimal
* *item count*: integer
```

- `#` to `######` at the start of a line, then a space: a heading marker. The
  heading's text must be model text (a free title such as `## Orders` would be
  lost by `qed fmt`, so it is an error).
- `*` at the start of a line, then a space: a list item, the same as `-`.
- `*`, `**`, `***`, `_`, `__` or `` ` `` around whole words: emphasis or code.

qed never guesses. A marker inside a word (`item_count`, `Or**der`), a marker
that is not closed on its line, or a marker that stands alone is an error at
its exact position. Text in quotes is literal: `"**vip**"` keeps its stars;
`\"` writes a double quote inside it and `\\` a backslash.

## Descriptions

Every element can carry a description: free text for people, in lines that
start with `>`, right after the line of the element it describes. Like a UML
comment, a description never changes what the model means. The Lean gate
ignores it, and generators only copy it into comments (Rust `///`, Lean
`/-- -/`, SQL `COMMENT`) or tooltips.

```tuml
Model Shop, version 1.
> Orders and payments of the **web shop**.
>
> ## Scope
> Online sales only.

A Currency is one of:
> ISO 4217 codes.
  - EUR
    > The euro.
  - USD

An Order has:
> What a customer buys in one checkout.
  - total: decimal
    > Sum of the item prices, *taxes included*.
  - item count: integer

Rule "non negative total" for an Order:
  the total is at least 0.
> Refunds are separate orders, never negative totals.

State machine Lifecycle for an Order:
  - states:
    - Draft (initial)
      > Being filled in; the warehouse does not see it.
    - Placed
  - on place, Draft becomes Placed if the item count is greater than 0
    > Empty orders cannot be placed.
```

- **Where it goes:** a description follows the line that introduces its
  element:
  - the model header;
  - a class, enumeration, state machine or association head;
  - an attribute, transition or association end line.

  A rule's description follows its condition, because a description written
  between a rule head and its condition would read as part of the condition.
- **What it contains:** anything, including Markdown headings, lists and
  emphasis. The text is kept exactly as written, and the Markdown rules of the
  model language (see below) do not apply inside it.
- **States and values:** to describe a single state or enumeration value,
  write the list one item per line. `qed fmt` uses that long form only when one
  of the items has a description.

The text after `>` and one space is stored; trailing spaces and leading or
trailing blank lines are not. To see a model without its descriptions, or with
only their first sentence, use `qed context` (see [Command line](cli.md)).

## Model header

```tuml
Model Shop, version 1.

A Currency is one of: EUR, USD.
```

## Enumerations

`A Currency is one of: EUR, USD.` Values start with a capital letter.

## Classes and attributes

```tuml
Model Library, version 1.

A Book has:
  - title: text
  - pages: integer
  - subtitle: optional text
  - tags: list of text
  - authors: one or more references to Author

An Author has:
  - name: text
```

| Written | Multiplicity | |
| --- | --- | --- |
| `title: text` | exactly one | |
| `subtitle: optional text` | zero or one | |
| `tags: list of text` | zero or more | |
| `authors: one or more Author` | one or more | |
| `reference to Author` / `references to Author` | | points to an existing Author instead of containing one; plural after `list of` and `one or more` |

Built-in types: `text`, `integer`, `decimal`, `boolean`, `identifier`,
`moment` and `date` (an instant in UTC and a day of the calendar:
[Times](times.md)), and `measure in UNIT` for whole numbers of a unit
([Measures](measures.md)).

### Other names

Real projects call one thing by several names. A class, an attribute, an
association end, a state or an enumeration value may declare other names,
`also called`, after its own; each reads as the element wherever its name
would (types, rules, derived values, state machines, associations,
queries, requirements, objects):

```tuml
Model Shop, version 1.

A Customer, also called Client or Patron, has:
  - email, also called mail address: text of at most 80 characters
  - credit: integer from 0 to 1000, initially 0

Rule "short address" for a Client:
  the length of the mail address is at most 80.

An Order has:
  - total: integer from 0 to 1000, initially 0

Association Places:
  - patron: Patron
  - orders: list of Order

The Client Ann has:
  - mail address: "ann@example.org"
  - credit: 5
```

Ends take theirs as attributes do; states and values take theirs in
parentheses, a state after its marker:

```tuml
Model Homes, version 1.

A Mode is one of: Off, Eco (also called Economy), Comfort.

A House has:
  - mode: Mode, initially Economy

Rule "usable" for a House:
  for each room that the house contains, the area of the room is at least 4.

A Space has:
  - area: integer from 0 to 200, initially 12

Association Contains:
  - house: House
  - spaces, also called rooms: list of Space
  - the house contains the spaces

A Heater has:
  - level: integer from 0 to 5, initially 0

State machine Run for a Heater:
  - states: Idle (initial, also called Waiting), Running (also called Active)
  - on start, Waiting becomes Active
  - on stop, Running becomes Idle
```

- A class's, a state's and a value's other names are capitalised
  (`Client`, `Active`, `Economy`); an attribute's and an end's are
  lowercase words (`mail address`, `rooms`); several are joined by `or`.
- A name means one element: another name is refused when it is already a
  type's or an association's name, another class's other name, or the
  name or other name of an attribute or derived value of the same class;
  for a state, of another state of its machine; for a value, of another
  value of its enumeration; for an end, of an attribute of the class it
  is read from or of another end read from that class (`S.Synonym`). An
  enumeration itself has no other names.
- The IR keeps each element by its own name, with its other names
  (`synonyms`); `qed fmt` keeps the names as written, `qed fmt
  --canonical` and the review write the elements' own names.
- A patch may name the element it changes by another name (`Add: A
  Client has: …`, `Remove from a Client: - mail address`, a state or a
  value by its other name); the change is made to the element, which
  keeps its own name.
- With the word table turned on (`QED_LEXICON`, below), `qed check`
  points out likely duplicates as hints, never errors. These are two
  classes whose names share a sense in WordNet and that share at least
  half of the attributes of the smaller one (`Customer` and `Client`), or
  two attributes of one class whose names share a sense and whose types
  are the same (`phone` and `telephone`). The hint proposes merging them
  or declaring one name as the other's other name. Names already declared
  as other names, and classes that inherit from one another, are left
  alone.

### Ranges and initial values

An integer can have a **range**, and any value an **initial value**:

```tuml
Model Heater, version 1.

A Mode is one of: Off, Eco, Comfort.

A Heater has:
  - target: integer from 5 to 30, initially 20
  - offset: integer from negative 5 to 5, initially 0
  - mode: Mode, initially Off
  - locked: boolean, initially false
```

- `from MIN to MAX`: both bounds included, written after `integer`. Negative
  bounds are written `negative 5`. A `decimal` may have a range too, with
  bounds that have decimals, and may leave a bound out: `greater than 0 and
  at most 1`, `at least 0 and less than 0.2` ([ranges of
  decimals](measures.md#ranges-of-decimals)), or have one bound only:
  `at least 0`, `less than 1` ([ranges with one
  bound](measures.md#ranges-with-one-bound)).
- `, initially VALUE`: a number, text in quotes, `true`, `false` or an
  enumeration value, of the attribute's type and within its range.
- Event parameters can have ranges too: `on set with value (integer from 5 to
  30)`. A value outside the range is refused when the event arrives.

The gate proves that the ranges hold: every `set ... to ...` keeps a ranged
attribute within its range, using the ranges of the values it reads and the
comparisons of the transition's `if` condition. It also proves that no
calculation leaves 32-bit integers. See [Embedded targets](embedded.md).

### Bounded lists and texts

A list can state the most values it holds, and a text the most characters:

```tuml
Model Logger, version 1.

A Logger has:
  - readings: list of at most 8 integer from 0 to 100
    > The last readings, oldest first.
  - label: text of at most 20 characters, initially "probe"
  - total: integer from 0 to 1000, initially 0

Rule "some low reading" for a Logger:
  (there is a reading of the readings such that the reading is less than 10) or the number of the readings is equal to 0.

Rule "readings bounded" for a Logger:
  for each value of the readings, the value is at most 100.

State machine Life for a Logger:
  - states: Idle (initial)
  - on record with level (integer from 0 to 100), Idle becomes Idle if the number of the readings is less than 8, then set the total to the sum of the readings and add the level to the readings
  - on reset, Idle becomes Idle, then set the total to 0 and clear the readings
  - on rename with name (text of at most 20 characters), Idle becomes Idle if the name contains "p" and the length of the name is at least 3, then set the label to the name
```

| Written | Meaning |
| --- | --- |
| `list of at most 8 integer from 0 to 100` | at most 8 values (N at least 2; one value is `optional`), each in the range |
| `text of at most 20 characters` | a text of at most 20 characters (also for parameters) |
| `text of at least 3 and at most 20 characters`, `text written as a RunId` | fewest characters and formats: see [Text formats](text-formats.md) |
| `email address`, `person name`, `tax code` | a kind of text, with its length, format and mark: see [Kinds of text](kinds-of-text.md) |
| `the number of the readings` | how many values the list holds |
| `the sum of the readings` | the sum of a list of integers |
| `the largest of the readings`, `the smallest of the readings` | the largest (smallest) value of a list of integers with a range; with no values, the lowest (highest) value of the range |
| `the first of the readings`, `the last of the readings` | the first (last) value of a list of values, read only where a condition shows the list is not empty |
| `the length of the name` | the number of characters of a text |
| `the name contains "p"` | one text occurs in another |
| `there is a reading of the readings such that …` | true if the condition holds for some value |
| `for each value of the readings, …` | true if the condition holds for every value |
| `add the level to the readings`, `clear the readings` | effects on a list |

The condition after `for each …,` or `such that` runs to the end of the
condition around it: `for each value of the readings, the value is at most 5
or the total is 0` asks, for every value, whether it is at most 5 or the
total is 0. To end the quantifier earlier, put it in parentheses, as in
"some low reading" above; `qed fmt` prints them where they are needed.

A list with no values still has a largest and a smallest value, so that every
condition and effect means something in every state: the largest is then the
lowest value the range allows, the smallest the highest one. The gate follows
this, and reminds you of it when it matters:

```tuml
Model Probe, version 1.

A Probe has:
  - readings: list of at most 8 integer from 10 to 4000
  - spread: integer from 0 to 5000, initially 0

State machine Life for a Probe:
  - states: Sampling (initial)
  - on record with level (integer from 10 to 4000), Sampling becomes Sampling if the number of the readings is less than 8, then add the level to the readings
  - on summarise, Sampling becomes Sampling if the largest of the readings minus the smallest of the readings is at least 0, then set the spread to the largest of the readings minus the smallest of the readings
```

Without the condition, the gate refuses `summarise` (`R.EffectRange`): with
no readings, the spread would be 10 minus 4000.

An empty list has no first or last value, so `the first of` and `the last
of` are read only where a condition shows the list is not empty: the
transition's condition, an operation case's condition, the condition of a
conditional value, or the left side of `and` (of `or`, when it is false):

```tuml
Model Sensor, version 1.

A Sensor has:
  - readings: list of at most 8 integer from 0 to 100
  - latest: integer from 0 to 100, initially 0
  - first seen: integer from 0 to 100, initially 0

Rule "the latest is the last reading" for a Sensor:
  the number of the readings is equal to 0 or the latest is equal to the last of the readings.

State machine Life for a Sensor:
  - states: Watching (initial)
  - on read with value (integer from 0 to 100), Watching becomes Watching if the number of the readings is less than 8, then set the latest to the value and add the value to the readings
  - on note, Watching becomes Watching if the number of the readings is greater than 0, then set the first seen to the first of the readings
  - on peek, Watching becomes Watching, then set the first seen to (the first of the readings if the number of the readings is at least 1, otherwise 0)
```

Without its condition, the gate refuses `note` (**R.ListEnd**: the readings
may be empty there). `the first of the pair`, where the pair is an object
with an attribute `first`, still reads that attribute. Lists of objects
have no first or last element in the language yet. Services read
`first()` and `last()` of the list, and evaluate a conditional value that
reads one lazily. Embedded C reads the array only when the count is
between 1 and the capacity, and `no_std` Rust matches on the slice, so
neither can read outside the list even without the gate's proof (Frama-C
proves the C). Hardware targets refuse it, as they refuse lists read
without being unrolled. The simulator and OCL (`->first()`, `->last()`)
read it too.

In a quantifier, the element (`reading`, `value`) is read like a parameter,
with the list's type and range; its name may not be the name of an attribute
or parameter. Write a quantifier inside parentheses when it is combined with
`and` or `or`, as `qed fmt` does.

The gate proves that these bounds hold like ranges:

- **R.ListFull**: `add` never exceeds the maximum: the transition's condition
  must show there is room (`if the number of the readings is less than 8`).
- **R.EffectRange**: an added value lies within the range of the elements,
  as for `set`.
- **R.TextLength**: a text set to an attribute fits its length; so does an
  initial text.
- **R.ListEnd**: the first or last value of a list is read only where the
  list is shown not to be empty.
- **R.Aggregate**: a count, sum or length never leaves 32-bit integers (the
  sum of 8 values from 0 to 100 is between 0 and 800).

Services store lists as arrays and texts as `varchar(N)`
([lowering](lowering.md)); embedded targets store lists as fixed arrays with
a count ([embedded](embedded.md)). Hardware and WebAssembly targets, and texts
on embedded targets, refuse them with a clear message for now.

### Compact comparisons

A range or a choice of values can be written in one comparison:

```tuml
Model Pumping, version 1.

A Mode is one of: Idle, Running, Service, Off.

A Pump has:
  - level: integer from 0 to 9, initially 0
  - mode: Mode, initially Idle

Rule "a usable pump" for a Pump:
  the level is between 0 and 9 and the mode is one of Idle, Running, Off.

Rule "not in service while high" for a Pump:
  the level is not between 7 and 9 or the mode is not one of Service.
```

`is positive` means `is greater than 0`; `the readings is empty` means `the
number of the readings is equal to 0` for a list, and `the note is empty`
means `the length of the note is equal to 0` for a text; `is not positive`
and `is not empty` negate them.

`is between A and B` means `is at least A and … is at most B`; `is one of
A, B` means `is equal to A or … is equal to B`; `is not between` and `is not
one of` negate them. A comma continues the list only before a value written
as is (`Off`, `5`, `"text"`, `true`), so `if the mode is one of Idle, Off,
then …` ends before `then`. The model keeps these forms as written (`qed
fmt` too); `qed fmt --canonical` writes the comparisons they stand for.

### Shorter quantifiers and `its`

A quantifier may leave out its list when the element's name says which:
`for each place, …` is `for each place of the places, …` when the places
are the one list of the object whose elements are places (otherwise the
error lists the candidates). `there is no road such that …` negates `there
is a road such that …`. Inside a quantifier, `its length` is the length of
the element; outside any, `its home` is the object's own `the home`.

```tuml
Model Roads, version 1.

A Place has:
  - name: identifier

A Road has:
  - start: identifier
  - end: identifier
  - length: integer from 1 to 500

A Map has:
  - home: identifier
  - places: one or more Place
  - roads: list of Road

Rule "every place can be reached" for a Map:
  for each place, its name is reachable from the home through the roads from the start to the end.

Rule "roads are short" for a Map:
  there is no road such that its length is greater than 400.
```

`its` refers to the innermost quantifier, so in `for each place, there is a
road such that its start is equal to …` it is the road's start. The model
keeps these forms as written; `qed fmt --canonical` writes them out (`the
name of the place`).

### No two alike

`no two LIST have the same KEY` says that no two elements of a list of
objects share a value: names that must be unique, or two transitions that
would compete. Several keys are joined with `and the same`, and a key may be
read through another object (`the same name of the event`). A condition
after `such that` keeps only some elements; in it, the element is named
after its class (`the transition`) or `its`.

```tuml
Model Machines, version 1.

An Event has:
  - name: identifier

A State has:
  - name: identifier

A Transition has:
  - source: identifier
  - event: Event
  - guard: optional text of at most 40 characters

A Machine has:
  - states: list of State
  - transitions: list of Transition

Rule "state names are unique" for a Machine:
  no two states have the same name.

Rule "transitions are deterministic" for a Machine:
  no two transitions such that its guard is absent have the same source and the same name of the event.
```

Two elements are two places of the list: the same object listed twice is
two alike. The list must hold objects (`no two readings …` on a list of
integers is refused); identifiers stay the readable names the model gives,
never generated numbers. qed's own rule that transitions are deterministic
(`SM.Deterministic`) is written this way in `model/self/qed.tuml`.

### Powers of two

`2 to the power of N` is an integer: the range of a number of bits, a
capacity that doubles. It binds tighter than `times`, so `2 to the power of
the bits minus 1` is one less than the power; an exponent that is a sum is
written in parentheses.

```tuml
Model Bits, version 1.

A Word has:
  - bits: integer from 1 to 32, initially 8
  - max: integer from 0 to 4294967295, initially 255

Rule "the max fits" for a Word:
  the max is at most 2 to the power of the bits minus 1.
```

Only the base 2 is written. The gate's range of a power follows from the
range of its exponent (from 1 to 32 bits: from 2 to 4294967296), and a
negative exponent has no power. qed's own rule "a type holds what its bits
hold" is written this way. Services and fixed-size targets do not generate
powers yet.

### Values that are all distinct

`… are distinct` says that no value occurs twice in one or more lists,
joined by `followed by`. A part walks lists of objects from the class of the
rule (`the lines of the orders` collects the lines of every order) and ends
with the attribute compared, in the plural (`the codes of …`); a list of
values needs none (`the notes of the orders`).

```tuml
Model Shop, version 1.

A Line has:
  - code: text of at most 8 characters

An Order has:
  - code: text of at most 8 characters
  - lines: list of Line

A Shop has:
  - orders: list of Order

Rule "codes are unique" for a Shop:
  the codes of the orders followed by the codes of the lines of the orders are distinct.
```

All parts have one type. qed states its own rule "every element has its own
id" this way, over ten kinds of elements; `no two X have the same K`
compares within one list, `are distinct` across several.

### Each element and the next

`for each slot and the next slot of the slots, …` reads every element of a
list with the one after it: the first with the second, the second with the
third, and so on to the last pair. A list of fewer than two elements has no
pair, so the condition holds.

```tuml
Model Schedule, version 1.

A Slot has:
  - start: integer from 0 to 1440
  - end: integer from 0 to 1440

A Day has:
  - slots: list of Slot

Rule "slots are in order" for a Day:
  for each slot and the next slot of the slots, the end of the slot is at most the start of the next slot.
```

The next element is named `next` followed by the element's name. qed states
its own rule "spans are in order" of a trace this way (`X.Order`). Services
and fixed-size targets do not generate it yet.

### The words of a text

`for each word w of TEXT, …` reads the words of a text: the parts between
spaces that are not empty, in order. `there is a word w of TEXT such that …`
asks for one. The word is a text, named like an element (`the w`).

```tuml
Model Glossary, version 1.

A Term has:
  - spelling: text of at most 20 characters

A Glossary has:
  - terms: list of Term
  - motto: text of at most 80 characters

Rule "the motto uses the terms" for a Glossary:
  for each word w of the motto, there is a term of the terms such that the spelling of the term is equal to the w.

Rule "the motto names a term" for a Glossary:
  there is a word w of the motto such that the w is equal to "qed".
```

qed states its own rule that canonical phrases are made of words of the
language this way (`L.Canonical`). Services and fixed-size targets do not
generate it yet.

### Rules that take a value, and `is one of` what an object holds

A rule may take values from outside the object, written after its class as
the parameters of a query are: `Rule "…" for an Order with source
(Catalogue):`. The condition reads a parameter by its name, and the values of
an object parameter with `the name of the source`. `V is one of the codes of
the products of the source` holds when the value is one of the values
collected from that object; parts are joined by `followed by`, as for `are
distinct`, each read from the same object.

```tuml
Model Catalogue, version 1.

A Product has:
  - code: text of at most 8 characters

A Catalogue has:
  - name: text of at most 20 characters
  - products: list of Product

An Order has:
  - catalogue: text of at most 20 characters
  - code: text of at most 8 characters

Rule "an order is from its catalogue" for an Order with source (Catalogue):
  the catalogue is equal to the name of the source and the code is one of the codes of the products of the source.
```

`is one of` followed by a single value (`the code is one of the default
code`) is still `is equal to`; the values an object collects are read only
when the value is a list. An identifier compares with a text: every target
stores it as one. Rules with parameters relate the objects of two models:
qed states its own rules that a trace is of its model (`X.Model`) and that
every span is traced to an element of it (`X.Element`) this way. They have
no meaning for a stored object alone, so only the self cartridge generates
them; services, fixed-size targets, the simulator and the OCL export refuse
them.

### Optional values

An optional value (`nickname: optional text`) may be missing. `is present`
and `is absent` say whether it is given; a comparison that reads it, `is not
equal to` included, holds only when it is present:

```tuml
Model Contacts, version 1.

A Contact has:
  - name: text
  - nickname: optional text
  - age: optional integer
  - adult: boolean, initially false

Rule "adults are of age" for a Contact:
  the adult is equal to false or (the age is present and the age is at least 18).

Rule "a nickname is not the name" for a Contact:
  the nickname is absent or the nickname is not equal to the name.
```

Only an optional value, or an end of an association that may be empty, can
be present or absent. In a new object, an
optional value without an initial value is absent. Services generate these
conditions: a comparison reads `self.age.is_some_and(|given| given >= 18)`,
so it holds only when the value is given, and `not` around it holds when
the value is absent. They refuse a comparison of two optional values
(compare one of them after `is present`). Fixed-size targets refuse
optional values altogether, and SQL finders refuse them, since SQL's
`NULL` does not negate the same way.

So a rule can take back what `optional` gives. Here no room can be without a
level, and a service refuses to create one:

```tuml
Model Lofts, version 1.

A Loft has:
  - name: text
  - level: optional integer from 0 to 12

Rule "high up" for a Loft:
  the level is at least 3.
```

The gate warns of it (`R.Required`): leave out `optional` if every loft has a
level, or say what holds without one, `the level is absent or the level is at least 3`.
A rule of a class about a value that a class above it leaves optional is not
warned of: that is how a kind asks for more.

### Text tests

A text can be tested for its first letter and its characters:

```tuml
Model Catalogue, version 1.

A Product has:
  - code: text, initially "A100"
  - nickname: text

Rule "codes are identifiers" for a Product:
  the code starts with a capital letter and the code has only letters and digits.

Rule "nicknames start in lower case" for a Product:
  the nickname starts with a lowercase letter.
```

Letters and digits are ASCII ones, like those of the language's own names;
`has only letters and digits` holds for an empty text. The gate evaluates
these tests (a new product above has a valid code). Fixed-size targets
refuse them, as they refuse texts; services and OCL do not have them yet.
`starts with a digit` tests the first character for a digit.

### Reachability

`… is reachable from … through …` follows a list of objects as edges, each
from one of its attributes to another, in zero or more steps:

```tuml
Model Roads, version 1.

A Place has:
  - name: identifier

A Road has:
  - start: identifier
  - end: identifier

A Map has:
  - home: identifier
  - places: one or more Place
  - roads: list of Road

Rule "every place can be reached" for a Map:
  for each place of the places, the name of the place is reachable from the home through the roads from the start to the end.
```

The value, the origin and both ends of an edge have one type. The gate types
the condition; qed's own state machines use it ("every state is
reachable"). Services, fixed-size targets and OCL do not have it yet: the
generators and the OCL export refuse it with that reason.

### Attributes of contained objects

A class may hold other objects (`states: list of State`, `delay: Delay`).
`the X of the Y` reads an attribute of such an object: an element named in a
quantifier, or an attribute whose type is a class, and it chains:

```tuml
Model Machines, version 1.

A State has:
  - id: identifier
  - final: boolean

A Transition has:
  - source: identifier
  - delay: Delay

A Delay has:
  - milliseconds: integer from 0 to 1000

A Machine has:
  - states: list of State
  - transitions: list of Transition

Rule "no way out of a final state" for a Machine:
  for each transition of the transitions, for each state of the states, the id of the state is not equal to the source of the transition or the final of the state is equal to false.

Rule "short delays" for a Machine:
  for each transition of the transitions, the milliseconds of the delay of the transition is at most 500.
```

A list of a contained object is quantified the same way, naming the object
after the list:

```tuml
Model Charts, version 1.

A State has:
  - final: boolean

A Machine has:
  - states: list of State

A Chart has:
  - machines: list of Machine

Rule "every machine can finish" for a Chart:
  for each machine of the machines, there is a state of the states of the machine such that the final of the state is equal to true.
```

The gate checks that the attribute exists on the object's class (or a
superclass) and types it. A reference (`source: reference to State`) reads
as the identifier of the object it names: `the source of the transition is
equal to the id of the state`. It is not followed (`the final of the source of
the transition` is refused): that is navigation through associations. qed's own metamodels are written this way, and
their rules are meant to generate the gate's structural checks (roadmap,
step 28). Services and fixed-size targets do not generate these rules yet:
the generators refuse them with that reason.

## Inheritance and abstract classes

```tuml
Model Shapes, version 1.

A Shape is abstract and has:
  - label: text

A Circle is a kind of Shape and has:
  - radius: decimal

A Square is a kind of Shape.
```

### Contained objects and their kinds

An attribute whose type is a class, without `reference to`, holds one
object of that class: `- settings: Settings` (exactly one), `- pin:
optional PinPoint` (zero or one). The object has no identity of its own:
it is part of its owner, written and read with it (UML's composite
property). When the class is abstract, the object is one of its kinds: a
value of one of several shapes, each with attributes of its own.

```tuml
Model Projects, version 1.

A Project has:
  - code: identifier
  - settings: Settings
  - pin: optional PinPoint
  - elevation: Elevation

A Settings has:
  - level: integer from 0 to 9, initially 3

A PinPoint has:
  - latitude: integer from negative 90 to 90

An Elevation is abstract.
> Where the heights of a project come from.

An AutoElevation is a kind of Elevation.
> Computed from the terrain.

A NoElevation is a kind of Elevation.
> Not wanted.

A ListedElevation is a kind of Elevation and has:
  - heights: list of at most 8 integer from 0 to 9000

Rule "level shown" for a Project:
  the level of the settings is at least 1.

Rule "pins in the north" for a Project:
  the pin is absent or the latitude of the pin is at least 0.

Rule "listed heights are low" for a Project:
  not (the elevation is a ListedElevation) or for each height of the heights of the elevation, the height is at most 8000.
```

`the elevation is a ListedElevation` tests the kind of the object (`is an`
before a vowel); its negation is `not (…)`. An attribute that only one
kind has (`the heights of the elevation`) may be read only where a test has
shown that kind: on the right of `and` after the test, on the right of `or`
after `not (… is a K)`, or in a [conditional value](#conditional-values)
chosen by the test (`(the top of the elevation if the elevation is a
ListedElevation, otherwise 0)`, for a kind with a `top`). Elsewhere the gate refuses
the read (rule E.KindRead), so no rule reads an attribute the object does
not have. A test of a class that is not a kind of the value's class breaks
E.KindTest.

The gate also checks that every object contained exactly once can be made
(S.Containment): no class needs, through required contained objects, an
object of its own class, and an abstract class held where an object is
required has a kind that is not abstract. An optional object or a list
ends such a chain.

Each target stores them as nested values, the same tagged JSON everywhere
(`{"kind": "ListedElevation", "heights": [120]}`): a `jsonb` column in
PostgreSQL and a nested struct or a `kind`-tagged enum in Rust
[services](services.md), a map in [Firestore](firestore.md), a pydantic
model or a discriminated union in [MCP servers](mcp.md). Fixed-size
targets refuse them ("a contained object"). The design and its reasons:
`docs/research/contained-objects-and-unions.md`.

## Rules

```tuml
Model Shop, version 1.

An Order has:
  - total: decimal
  - item count: integer

Rule "small orders" for an Order:
  (the total is at most 100 and the item count is at most 3) or the total is equal to 0.
```

| Phrase | Meaning |
| --- | --- |
| `is equal to`, `is not equal to` | =, ≠ |
| `is greater than`, `is less than` | >, < |
| `is at least`, `is at most` | ≥, ≤ |
| `plus`, `minus`, `times`, `negative` | arithmetic; `times` binds tighter |
| `2 to the power of N` | a power of two (see [Powers of two](#powers-of-two)) |
| `and`, `or`, `not ( … )` | never mixed without parentheses |
| `the item count` | an attribute, or a parameter of the event |
| `the number of the L`, `the sum of the L`, `the length of T`, `T contains U` | lists and texts (see [Bounded lists and texts](#bounded-lists-and-texts)) |
| `EUR`, `12`, `2.50`, `"text"`, `true`, `false` | literals |
| `(A if C, B if D, otherwise E)` | a [conditional value](#conditional-values) |
| `the room` | a [derived value](#derived-values) |

Rule names are lowercase words in quotes.

## Derived values

A value computed from the others is named once and then read like an
attribute:

```tuml
Model Tank, version 1.

A Tank has:
  - level: integer from 0 to 100, initially 0
  - capacity: integer from 0 to 100, initially 100

The room of a Tank is the capacity minus the level.
> What can still be poured in.

The double room of a Tank is the room times 2.

Rule "room is never negative" for a Tank:
  the room is at least 0.
```

- A derived value uses the attributes of its class and the derived values
  written **before** it, so none depends on itself; a value used before it
  is written is refused with that reason.
- It is never set: `set the room to 0` is refused ("it is computed from the
  others, never set").
- Its name is not an attribute's name.
- Its value is any value of the language, a [conditional
  value](#conditional-values) included.

The model keeps the name, so it reads and prints as written. The gate and
every generator read each use as the value it stands for: the rules of the
gate (types, ranges, overflow, postconditions) apply to derived values
through their uses, and the gate checks on its own that each derived value
uses only the ones before it (`E.DerivedOrder`) and is well typed
(`E.DerivedType`). OCL export writes them as `derive:` clauses.

Patches add and replace them as declarations (`The room of a Tank is …`) and
remove them with `Remove from a Tank:` then `- the room`.

## State machines

```tuml
Model Shop, version 1.

An Order has:
  - total: decimal
  - paid amount: decimal

State machine Lifecycle for an Order:
  - states: Draft (initial), Paid, Cancelled (final)
  - on pay with amount (decimal), Draft becomes Paid if the amount is equal to the total, then set the paid amount to the amount
  - on cancel, Draft becomes Cancelled
```

A thing known by its states alone has no attributes, and says so:

```tuml
Model Crossing, version 1.

A Light has no attributes.
> Its colour is its state.

State machine Behaviour for a Light:
  - states: Red (initial), Green, Amber
  - on next, Red becomes Green
  - on next, Green becomes Amber
  - on next, Amber becomes Red
```

A transition is: `on <event> [with <parameter> (<type> [from MIN to MAX]) and …],
<Source> becomes <Target> [if <condition>] [, then set the <attribute> to <value>
and …]`. Exactly one state is `(initial)`. Lists also take `add <value> to the
<list>` and `clear the <list>`. The effects all read the values from before the
event. An attribute is set once: of two values one would be lost
(`E.AssignTarget`). A list that always holds a value (`one or more`, `list of
at least 2 …`) is cleared only by a transition that also adds as many values
as it must hold (`R.ListEmptied`).

### Conditional values

A value can depend on a condition. It is written in parentheses, its cases
in order, and ends with the value it takes when no condition holds:

```tuml
Model Tank, version 1.

A Tank has:
  - level: integer from 0 to 100, initially 0
  - fee: integer from 0 to 10, initially 0

State machine Use for a Tank:
  - states: Open (initial)
  - on drain with amount (integer from 1 to 20), Open becomes Open, then set the level to (the level minus the amount if the level is at least 20, otherwise 0)
  - on fill with amount (integer from 1 to 20), Open becomes Open, then set the fee to (5 if the amount is less than 5, 2 if the amount is less than 15, otherwise 0)
```

The first case whose condition holds gives the value. The parentheses keep
its `if` and its commas apart from a transition's condition and effects.
Both values of a case have the same type.

The gate reads each case knowing its condition: in `drain`, the level is at
least 20 where it subtracts the amount (at most 20), and the result is never
below 0. Written with `if the level is at least 10`, the gate refuses it:
`the level may become anything from negative 10 to 99, outside its range`.

On each target a conditional value becomes that target's own form: `?:` in C
and SystemVerilog, `core::hint::select_unpredictable` in Rust (the idiom
`choices as selections` of the [Rust target model](targets.md): both values
computed, without a branch, which the gate allows because it checks every
value each case computes), `CASE WHEN` in SQL, and `if … then … else … endif`
in OCL (`qed export --ocl`; `qed import --ocl` reads it back).

### Postconditions

A transition may end with `, afterwards <condition>`: what holds once it has
happened. In it, `the delivered` is the value after the event, and `the
delivered before the event` the value before it (OCL's `@pre`).

```tuml
Model Pump, version 1.

A Pump has:
  - remaining: integer from 0 to 5000, initially 0
  - delivered: integer from 0 to 5000, initially 0

State machine Therapy for a Pump:
  - states: Running (initial), Done (final)
  - on tick with dose (integer from 1 to 100), Running becomes Running if the remaining is greater than 100 and the delivered is at most 4900, then set the remaining to the remaining minus the dose and set the delivered to the delivered plus the dose, afterwards the delivered plus the remaining is equal to the delivered before the event plus the remaining before the event
  - on tick with dose (integer from 1 to 100), Running becomes Done if the remaining is at most 100 and the delivered is at most 4900, then set the delivered to the delivered plus the remaining and set the remaining to 0, afterwards the remaining is equal to 0 and the delivered is at most 5000
```

The gate proves each postcondition from the transition's condition, its
effects and the ranges, and refuses the model when it cannot (`P.Unproved`).
It proves sums and differences, which cancel (`the delivered plus the dose
plus the remaining minus the dose`), comparisons within the ranges that the
condition narrows, and the condition's own parts. A postcondition may read
the number and the sum of a list the transition changes. After `add the
value to the readings`, the number of the readings is one more and their sum
grows by the value; after `clear the readings`, both are 0:

```text
on reset, Full becomes Collecting, then set the total to 0 and clear the readings, afterwards the number of the readings is equal to 0
```

A postcondition may not yet read an attribute set by an operation's result,
a list the transition changes more than once, or a list through `there is`
or `for each` (`P.Unsupported`).

The generators carry postconditions into what they write: ACSL `ensures`
clauses in the embedded C, which Frama-C proves of the code; assertions on
the values a transition leaves in the SystemVerilog, which the formal check
proves; and a check after every step of the simulator and the tests derived
from the model (`qed conform`). `qed export --ocl` writes them as part of
the event's postcondition ([qed and OCL](ocl.md)).

### Rivals

Two transitions from the same state on the same event are **rivals**: at most
one may be able to happen. A transition without a condition may have no rival
(`SM.Deterministic`, an error). Rivals with conditions should exclude each
other visibly: a part of one compares a value with numbers the other part
rules out (`if the remaining is greater than 100` against `if the remaining
is at most 100`), names another value of an enumeration, or is `there is a
reading of the readings such that …` against `for each reading of the
readings, …` with the opposite comparison. Otherwise the gate warns
(`SM.Exclusive`) and suggests the opposite part to add.

### Time in state

A transition may happen after a time spent in its source state instead of
on an event:

```tuml
Model Alarm, version 1.

An Alarm has:
  - level: integer from 0 to 100, initially 0

State machine Lifecycle for an Alarm:
  - states: Quiet (initial), Raised, Silenced
  - on measure with value (integer from 0 to 100), Quiet becomes Raised if the value is greater than 80, then set the level to the value
  - on silence, Raised becomes Silenced
  - after 30 seconds, Raised becomes Quiet if the level is less than 90
  - after 2 minutes, Raised becomes Silenced
  - after 500 milliseconds, Silenced becomes Quiet
```

A duration is a whole number of `milliseconds`, `seconds`, `minutes` or
`hours` (the singular for 1: `after 1 minute`), at least 1 millisecond and at
most 100 hours; `qed fmt` writes it in the largest exact unit (`after 120
seconds` becomes `after 2 minutes`). A timed transition takes a condition and
effects like any other, but no parameters.

Entering a state, again or not, restarts its time. When several delays of a
state have passed, the shortest one whose condition holds is taken (in the
order written, for equal delays): above, after 2 minutes in `Raised` the
alarm is silenced only if it has not gone quiet after 30 seconds.

qed lowers timed transitions before the gate and the generators read the
model. The class gets an attribute `time in state` (milliseconds, from 0 to
twice the longest delay) and the state machine an event `time passes with
elapsed (integer from 1 to the longest delay)`, which the application sends
from its clock: a timer interrupt, a periodic task, the clock of a hardware
design. Each timed transition becomes a `time passes` transition under its
own name, guarded by `the time in state plus the elapsed is at least …` and
by "no earlier one applies"; every state also accepts time passing and counts
it, up to the longest delay. The gate then checks the lowered machine like
any other, and the generators emit it as one more event: `alarm_time_passes(self,
elapsed)` in C, `time_passes` in no_std Rust, `time-passes` in the WIT
interface, the `time_passes_elapsed` input in SystemVerilog. `time passes` and `time in
state` are therefore reserved in a machine with timed transitions. Services
(`local`, `cloud`) have no clock yet and refuse timed transitions.

### States inside other states

A state may hold others, for what an object does while it is in it. An
infusion pump primes its line, delivers or is paused, all while running; an
alarm stops it whatever it is doing:

```tuml
Model Infusion, version 1.

An Alarm is one of: None, Occlusion.

An Infuser has:
  - motor: boolean, initially false
  - alarm: Alarm, initially None
  - remaining: integer from 0 to 5000, initially 0

State machine Therapy for an Infuser:
  - states: Idle (initial), Running, Alarmed
  - inside Running: Priming (initial), Delivering, Paused, Emptied (final)
  - entering Running, set the motor to true
  - leaving Running, set the motor to false
  - on start with volume (integer from 1 to 5000), Idle becomes Running, then set the remaining to the volume
  - on primed, Priming becomes Delivering
  - on pause, Delivering becomes Paused
  - on resume, Paused becomes Delivering
  - on tick, Delivering stays if the remaining is greater than 100, then set the remaining to the remaining minus 100
  - on tick, Delivering becomes Emptied if the remaining is at most 100, then set the remaining to 0
  - on flush, Running stays and moves to Priming
  - when finished, Running becomes Idle
  - on occlusion, Running becomes Alarmed, then set the alarm to Occlusion
  - on acknowledge, Alarmed becomes Idle, then set the alarm to None
```

- `inside Running:` lists the states Running holds, one of them `(initial)`.
  They may hold others in turn. Each state has one name in the whole machine,
  used wherever it is meant. Like `states:`, the list takes one state a line
  when states are described.
- **A transition of Running happens in every state inside it**, unless the
  state inside has one of its own for the event whose condition holds: the
  innermost comes first.
- `entering Running, …` and `leaving Running, …` say what is done whenever
  Running is entered or left, by whatever transition: assignments and changes
  of lists, joined by `and`. Whatever stops the pump, the motor is off. States
  are left from the inside out, then the transition does what it says, then
  states are entered from the outside in; each reads what the one before it
  has set.
- `Delivering stays` does not leave Delivering, so nothing is done on leaving
  and entering it; `Delivering becomes Delivering` leaves it and enters it
  again. `Running stays and moves to Priming` changes only what is inside
  Running: the motor keeps turning.
- `when finished, Running becomes …` happens in the event that enters a final
  state inside Running. Above, the last `tick` empties the pump and brings it
  to Idle, motor off, all at once. A state that holds no others is finished as
  soon as it is entered, so `when finished` with conditions on it chooses
  where an event leads from the values it has set.
- `after 30 minutes, Running becomes Alarmed` counts the time since Running
  was entered, whatever happens inside.

These lines may come in any order after `states:`; `qed fmt` puts the states
inside others first, then what states do, then the transitions. A patch adds
them to a machine as it adds transitions, and removes them by what tells them
apart: `state Paused` (with the states inside it, and everything that names
them), `entering Running`, `on tick, Delivering stays`.

The state of an object, for its callers and in a database, is the innermost
one (`Delivering`). Every target gets the machine made flat, so nothing in
the generated code is new. [State machines: what they
mean](../reference/state-machines.md) gives the exact meaning, what the gate
checks and proves of it, and what changing the nesting does to stored
objects.

## Associations

```tuml
Model Shop, version 1.

A Customer has:
  - name: text

An Order has:
  - total: decimal

Association Places:
  - customer: Customer
  - orders: list of Order
```

### Following an association

A rule, a guard, an effect, a postcondition or a finder reads the object at
the other end of an association by the end's name, when that end holds one
object: on an order, `the customer` is its customer, and `the blocked of the
customer` an attribute of it. Ends chain: `the code of the country of the
customer`.

```tuml
Model Shop, version 1.

A Customer has:
  - blocked: boolean
  - credit limit: decimal, initially 1000

An Order has:
  - total: decimal
  - item count: integer from 0 to 50, initially 0

Rule "within credit" for an Order:
  the total is at most the credit limit of the customer.

State machine Lifecycle for an Order:
  - states: Draft (initial), Placed (final)
  - on place, Draft becomes Placed if the item count is greater than 0 and the blocked of the customer is equal to false

Association Places:
  - customer: Customer
  - orders: list of Order

Query orders of blocked customers:
  each Order such that the blocked of the customer is equal to true.
```

The gate checks the types of what is read, and knows the values of another
object as far as the model says: every object keeps its values within their
ranges (the gate proves it of each class's own effects), so a number read
from another object lies within that attribute's range, and a condition on
it narrows it further. Copying a customer's order limit (from 0 to 100) into
a quota from 0 to 100 is accepted; into a quota from 0 to 50 it needs a
condition, and the gate says which:

```tuml
Model Quotas, version 1.

A Customer has:
  - order limit: integer from 0 to 100, initially 20

An Order has:
  - quota: integer from 0 to 50, initially 0

State machine Flow for an Order:
  - states: Open (initial), Done (final)
  - on close, Open becomes Done if the order limit of the customer is at most 50, then set the quota to the order limit of the customer

Association Places:
  - customer: Customer
  - orders: list of Order
```

An event changes only its own object, so a postcondition may rely on another
object's values staying as they were (`afterwards the destination is equal
to the code of the country of the customer`). An end holding at most one
object is followed as one object.

An end holding a list (`the orders` of a customer) is read as a list of
objects: `the number of the orders`, `for each order of the orders, …` and
`there is an order of the orders such that …`, the order named in the
condition. `(the sum, for each order of the orders, of the total of the
order)` adds a value of each object, an integer or a decimal (0 when the end
holds none):

```tuml
Model Shop, version 1.

A Customer has:
  - credit limit: integer from 0 to 100000, initially 1000

An Order has:
  - total: integer from 0 to 100000, initially 0

Rule "few orders" for a Customer:
  the number of the orders is at most 10.

Rule "orders within credit" for a Customer:
  for each order of the orders, the total of the order is at most the credit limit.

Rule "all orders within credit" for a Customer:
  (the sum, for each order of the orders, of the total of the order) is at most the credit limit.

Association Places:
  - customer: Customer
  - orders: list of Order
```

Such a number or sum has no range: compare it
in a rule or a condition; an effect cannot store it in an attribute with a
range.

An end that may be empty (`assignee: optional Person`) is read as an
optional value: `is present` and `is absent` say whether the object is
there, and a comparison that reads it holds only when it is:

```tuml
Model Tasks, version 1.

A Person has:
  - away: boolean, initially false

A Task has:
  - urgent: boolean, initially false

Rule "urgent tasks have someone present" for a Task:
  the urgent is equal to false or (the assignee is present and the away of the assignee is equal to false).

State machine Progress for a Task:
  - states: Open (initial), Started (final)
  - on start, Open becomes Started if the assignee is present

Association Assigns:
  - assignee: optional Person
  - tasks: list of Task
```

Services read the objects a guard or an effect needs in the event's
transaction, by their foreign keys, before the event: `POST
/api/orders/{id}/place` loads the order's customer, then fires `place`. A
rule that reads another object is checked when its object is written, and
again when the other object changes: lowering a customer's credit limit
below the total of one of their orders is refused with the order's rule.
The two objects are locked in the same order, so concurrent changes wait
for each other rather than both passing. A rule that reads the objects of
an end holding a list (`the number of the orders`) is checked when its
object is written, and again when one of those objects is added, changed,
moved to another owner (both owners) or deleted: raising a customer's
orders above their order limit, or their total above the credit limit, is
refused with the customer's rule. A rule that reads through
several associations (`the open of the country of the customer`) is checked
again when any object on the way changes: closing a country checks the
deliveries of the customers who live there, found by walking the
associations back. A rule may read two objects of the same class (`the
open of the origin` and `the open of the border`), or one of its own class
(`the heaviest of the sponsor`); each is found again through its own
association, and the objects of one class a change locks are locked in the
order of their ids. A finder reads another object in SQL, by a subquery; a
query of a list (below) gets the objects it reads from its handler, which
loads them by their foreign keys and passes them to the class's method. An
end that may be empty gives services an object that may be missing
(`Option<&Person>`): `the assignee is present` tests it, `the away of the
assignee is equal to false` holds only when the assignee is there, and an
object reached through it (`the country of the assignee`) may be missing
too. A value that may be absent of an object that may be missing is read
when it is a number or a truth value; a text or a value of an enumeration
in that position is refused. Fixed-size targets refuse associations.

### Objects that belong to one of two owners

A class may say that each of its objects belongs to exactly one of two
owners, never both and never neither: `A Load belongs to a Floor or a Wall
and has:` (or `A Load belongs to a Floor or a Wall.` without attributes).
The model writes an association to each owner, the end at the owner
optional and the end at the class a list; the sentence is UML's `{xor}`
constraint between them:

```tuml
Model Site, version 1.

A Floor has:
  - level: integer from 0 to 20, initially 0

A Wall has:
  - height: measure in millimetres from 0 to 9000, initially 2700

A Load belongs to a Floor or a Wall and has:
  - weight: integer from 0 to 100000, initially 0

Rule "loads on high floors are light" for a Load:
  the floor is absent or the level of the floor is at most 10 or the weight is at most 500.

Association Supports:
  - floor: optional Floor
  - loads: list of Load

Association Carries:
  - wall: optional Wall
  - loads: list of Load

The Floor Ground has:
  - level: 0

The Load Pallet has:
  - weight: 800
  - floor: Ground
```

`the floor` of a load is read as any optional end is, and `the floor is
present` tests which owner holds it. The gate checks the sentence (S.Owners:
two distinct classes of the model, each related to the class by exactly one
such association) and that every instance is linked to exactly one owner
(I.Owner). Each target keeps the rule on every write: a `CHECK
(num_nonnulls("floor_id", "wall_id") = 1)` in PostgreSQL, a refusal before
the database in Rust [services](services.md), a refusal of the write in
[Firestore](firestore.md), whose repositories also list the objects of one
owner (`of_floor`), and a pydantic validator in [MCP servers](mcp.md). The
OCL export writes the invariant `self.floor->size() + self.wall->size() =
1`; the Alf export refuses it (Alf has no constraints), and fixed-size
targets refuse associations. The design and its reasons:
`docs/research/exclusive-owners.md`.

### Associations read as verbs

An association may declare how it reads as a verb, after its ends: `- the
house contains the spaces` is the subject end, the verb, then the object
end, each end by its name or in the singular. Rules, conditions, effects
and preferences may then name the object at either end by the verb, from
the object at the other:

```tuml
Model Site, version 1.

A House has:
  - storey height: measure in millimetres from 2000 to 4000, initially 2700

Rule "spaces are usable" for a House:
  for each space that the house contains, the target area of the space is at least 4.

Rule "no tiny space" for a House:
  there is no space that the house contains such that the target area of the space is less than 2.

Rule "fits the parcel" for a House:
  the storey height is less than the depth of the parcel that the house stands on.

A Parcel has:
  - depth: measure in millimetres from 1000 to 100000, initially 20000

A Space has:
  - target area: measure in square metres from 0 to 200, initially 12

Rule "in a house" for a Space:
  the storey height of the house that contains the space is at least 2000.

Association Contains:
  - house: House
  - spaces: list of Space
  - the house contains the spaces

Association SitedOn:
  - house: House
  - parcel: Parcel
  - the house stands on the parcel
```

| Written | Means |
| --- | --- |
| `the parcel that the house stands on` (on a house) | `the parcel` |
| `the house that contains the space` (on a space) | `the house` |
| `for each space that the house contains, …` | `for each space of the spaces, …` |
| `there is a space that the house contains such that …` | `there is a space of the spaces such that …` |
| `there is no space that the house contains such that …` | `not (there is a space of the spaces such that …)` |
| `for each space that is contained by the house, …` (on a house) | `for each space of the spaces, …` |

- The subject of `that the house …` is the object the rule is about, named
  by its end; one reading gives both directions (`that the house stands
  on`, `that stands on the parcel`).
- The verb agrees with its subject in number, by spelling: a reading
  declared `the spaces lie in the house` reads `the house that the space
  lies in` on a space, and `for each space that lies in the house, …` on a
  house.
- A reading is kept with its verb as a singular subject takes it, and the
  canonical form (`qed fmt --canonical`) names a list end that is the
  plural of its class in the singular: `the spaces lie in the house` and
  `the space lies in the house` are the same reading, printed the second
  way; a many-to-many reading prints as `the door opens onto the halls`.
- A reading reads in the passive from the object's side: `the space that
  is contained by the house`, `there is a bus that is stopped at by the
  house such that …`. A regular participle is formed by spelling
  (`contained`, `placed`, `carried`, `stopped`), an irregular one comes
  from qed's list of common verbs (`held`, `written`, `built`, `sent`); a
  participle qed does not know is refused, with the active form to write
  instead.
- A verb is lowercase words that cannot follow a value: not `is`, `are`,
  `has`, `have`, `and`, `or`, `plus`, `minus`, `times`, `such`, `the`,
  `that`, … (`holds in its garden`, not `has in its garden`). Two readings
  of one association may not share a subject and a verb.
- A clause that matches no reading is refused with the readings declared;
  one that names a list where one object is expected (`the spaces that
  the house contains`) is refused with the quantifier to use.
- With the word table turned on (`QED_LEXICON`, below), a
  clause whose verb matches no reading also gets a hint when its verb may
  mean a declared one: both verbs are members of one VerbNet class, so
  they take the same frames, WordNet gives them a common sense (or makes
  one a way of the other), and they are not antonyms. `the space that is
  held by the house`, with only `the house contains the spaces` declared,
  is refused with `hint: "hold" may mean "contain" (both in VerbNet class
  contain-15.4; …): use the verb "contain", or declare a reading with
  "hold"`. A hint never makes the clause valid: qed reads a model the
  same way with or without the table.

- A sentence the grammar refuses gets a hint when it names two objects of
  one association and a form of one of its verbs: the clause the
  language reads, written out. `for each space contained in the house,
  …` gets `hint: this may mean "for each space that the house contains,
  …" (the reading "the house contains the spaces" of Contains)`, and
  `the house in which the space lies` gets `the house that the space lies
  in`. Clauses without `that` (`the parcel the house stands on`), other
  tenses (`stood on`) and `there is a bus at which the house stops such
  that …` are fitted the same way. A preposition alone (`for each space in
  the house, …`) is read through the one reading whose verb ends with it
  (`the spaces lie in the house`); when no reading or several end with it
  (`the parcel under the house`), nothing is proposed. This needs no word
  table. A verb with no reading yet that takes an object (`for each space
  the house shelters, …`, `bought`) gets the reading to declare and the
  clause to write, from the verbs compiled into qed (below). With the
  table, a verb of the same class and sense as a declared one is fitted
  the same way. The sentence stays refused until
  it is rewritten.
- When that clause, written in place of the phrase, makes the line read,
  it is also offered as a fix: `fix: rewrite "for each space contained in
  the house" as "for each space that the house contains"`. It is listed
  first, in the JSON report with its edit, and in the editor as the
  preferred quick fix. It is never applied unasked (`qed fix` leaves it),
  since a fitted phrase may still not say what was meant.

qed's own verb lexicon, `model/lexicon/verbs.tuml`, is part of qed and
needs no installation. It is a model of instances: classes of verbs that
mean the same in models (`Control`: control, regulate, govern, command,
drive, operate; `Monitor`, `Connect`, `Supply`, `Deploy`, `Store`, `Face`,
…) with their frames, and the irregular past participles the passive
reads. Its classes are read before VerbNet's, and need no WordNet sense:
with only `the house contains the spaces` declared, `for each space the
house stores, …` is refused with the rewrite `for each space that the
house contains` (`store` and `contain` are both in its class `Store`). No
verb is ever refused for being absent from it. It is changed by patches,
like any model.

Two things of VerbNet and WordNet are compiled into qed, about 70 KB
searched in place, so they cost nothing when qed starts: which verbs take
an object (VerbNet 3.4) and the irregular forms of verbs (`bought`, from
Open English WordNet). `scripts/build-verbs.py` builds them,
`crates/model/data/verbs.tsv`, with the notices of both sources.

The full word table, for the hints that need word senses (duplicate names,
verbs of one meaning), is optional and **off by default**: speed comes
first. It is built from Open English WordNet (CC BY 4.0) and VerbNet 3.4
(VerbNet licence) by `scripts/fetch-lexicon.sh`, which fetches pinned
releases, checks their checksums and writes `lexicon.tsv` and the sources'
`NOTICE` into `~/.local/share/qed/lexicon` (or `$QED_LEXICON`). qed reads
it only when `QED_LEXICON` names that directory:

```sh
scripts/fetch-lexicon.sh
export QED_LEXICON=~/.local/share/qed/lexicon
```

The table is not part of qed's repository.
- A reading adds words, never a meaning: the IR holds the navigation and
  the quantifier, and the association its readings. `qed fmt` keeps the
  verbs as written; `qed fmt --canonical` writes the ends' names.

## Queries

A query asks a question about objects without changing them. It has a name,
parameters if it needs them, and what it selects. A **finder** selects the
stored objects of a class (`each Order`) that meet a condition; it can give
one attribute of each instead (`the currency of each Order`), and each value
once with `distinct`:

```tuml
Model Shop, version 1.

A Currency is one of: EUR, USD.

An Order has:
  - total: decimal
  - currency: Currency

Query large orders with minimum (decimal):
  each Order such that the total is at least the minimum.
> The orders worth at least the minimum, for follow-up by sales.

Query currencies in use:
  the distinct currency of each Order.
> The currencies customers have ordered in, each once.
```

A query **for a class** reads one of its lists. The element gets a name, as
in a quantifier (`there is a reading of the readings such that …`), and the
condition can read the element, the parameters and the object's values:

```tuml
Model Sampler, version 1.

A Sampler has:
  - readings: list of at most 8 integer from 0 to 1000

Query high readings for a Sampler with floor (integer from 0 to 1000):
  each reading of the readings such that the reading is greater than the floor.
> The readings of the window above the floor, oldest first.
```

The condition is read as a rule's is, on each object or element in turn;
its meaning is OCL's `select` (and `collect`, `asOrderedSet` for a
projection, [qed and OCL](ocl.md)). The gate checks that what a query
selects exists (`Q.Source`), that its condition is a true/false condition
there (`Q.Type`), and that a projection is a single-valued attribute
(`Q.Projection`).

Each target answers queries its own way:

| Target | A finder | A query for a class |
| --- | --- | --- |
| Services (`rust-axum`, `sql-postgres`) | SQL: the condition becomes the `WHERE` clause, ordered by id (by value with `distinct`); `GET /api/orders/queries/large-orders?minimum=100` | a method of the class over its list; `GET /api/samplers/{id}/queries/high-readings?floor=500` |
| `no_std` Rust | refused: no stored objects | a method giving an iterator, `Err(Refusal::OutOfRange)` outside the parameters' ranges |
| WebAssembly component | refused: no stored objects | a method of the resource, `high-readings: func(floor: s32) -> result<list<u16>, refusal>` ([components](wasm.md)) |
| Embedded C | refused | a function writing the matching values to the caller's array, with an ACSL contract |
| SystemVerilog | refused: no stored objects | a mask output, one bit per position of the list, computed in the same cycle from the registers; its parameters are inputs ([hardware](hardware.md#lists)) |

A finder's condition reads single values of the class; lists and
quantifiers in it are refused for SQL, with the reason. The condition of a
query of a list may read other objects (`the heaviest of the sponsor`, `the
number of the deliveries`), which services load before calling the method. Patches add and
replace queries like other declarations, and remove them with
`Remove query large orders.`; removing a class removes its queries.

### Ordered answers

`ordered by the KEY` after a query gives its answers in the order of an
integer, decimal or text attribute, the lowest first, or the highest first
with `highest first`. A query of a list orders its elements by themselves,
and `distinct` values are ordered by the attribute they are made of:

```tuml
Model Shop, version 1.

An Order has:
  - reference: text of at most 20 characters
  - total: decimal

A Sampler has:
  - readings: list of at most 8 integer from 0 to 1000

Query large orders with minimum (decimal):
  each Order such that the total is at least the minimum, ordered by the total, highest first.
> The orders worth at least the minimum, the largest first.

Query references:
  the distinct reference of each Order, ordered by the reference.
> Every reference once, in the order of its characters.

Query sorted readings for a Sampler:
  each reading of the readings, ordered by the reading.
> The readings of the window, the lowest first.
```

Equal keys keep the order the query has without an ordering (stored
objects by id), and texts are compared by their bytes (`Zeta` before
`apple`) on every target, so the answer does not depend on a database's
language settings. The gate checks that the key can be compared and that
`distinct` values are ordered by themselves (`Q.Order`). Services order in
SQL (`ORDER BY "total" DESC, "id"`, texts `COLLATE "C"`) and sort the
elements of a list; its meaning is OCL's `sortedBy`. Fixed-size targets
refuse an ordering: sorting needs room for the answers, which they do not
give.

A query that may have many answers gives them **in pages**, at the end of
its sentence:

```tuml
Model History, version 1.

A Run has:
  - tool: text of at most 40 characters
  - finished: integer from 0 to 4000000000

Query recent runs with wanted (text of at most 40 characters):
  each Run such that the tool is equal to the wanted, ordered by the finished, highest first, in pages of at most 50.
```

The number is the most answers a caller gets at once; the next page goes on
from where one ended. Pages need an order and give whole objects (`Q.Page`).
Firestore stores generate them ([Pages](firestore.md)); services and qed's
own metamodels refuse them, with the reason. The OCL export gives the whole
answer, with a comment.

A query may give, **beside each answer, the object it leads to**: the end of
an association that holds at most one object. The pairs may be ordered by a
value of that object:

```tuml
Model Uses, version 1.

A Run has:
  - finished: integer from 0 to 4000000000

A Use has:
  - code: text of at most 6 characters
  - version: integer from 1 to 999

Association UsedBy:
  - uses: list of Use
  - run: Run

Query runs using with wanted (text of at most 6 characters):
  each Use with its run such that the code is equal to the wanted, ordered by the finished of the run, highest first.
```

Two uses of one run give two answers, each with it. Where the end may be
empty, an answer stands alone, and comes last in such an order. It cannot be
in pages then, since every pair is read to be sorted (`Q.With`). Firestore
stores generate it ([Pairs](firestore.md)); services refuse it for now.

A list of objects, as qed's own metamodels have (`secrets: list of
Secret`), is ordered by an attribute of its elements (`each secret of the
secrets, ordered by the name`); the self cartridge generates it, and
services, which store lists of values only, refuse it.

### Objects as parameters

A query's parameter may be an object of a class (`wanted (Team)`), compared
with an end of the selected class that holds one object: `the team is equal
to the wanted`. With an ordering, it gives the objects of one owner in the
order the model asks, here a team's projects, the most recently updated
first:

```tuml
Model Workspaces, version 1.

A Team has:
  - code: text of exactly 20 characters

A PersonalSpace has:
  - user: text of at most 40 characters

A Project belongs to a Team or a PersonalSpace and has:
  - title: text of at most 80 characters
  - updated: integer from 0 to 4000000000, initially 0

Association TeamProjects:
  - team: optional Team
  - projects: list of Project

Association SpaceProjects:
  - space: optional PersonalSpace
  - projects: list of Project

Query team projects with wanted (Team):
  each Project such that the team is equal to the wanted, ordered by the updated, highest first.
> The projects of one team, the most recently updated first.
```

An end with no object (a personal project's `team`) is equal to no object
and differs from every one, as in OCL (`project.team = wanted`). The gate
types the comparison as any other: an object of another class (`wanted
(PersonalSpace)` compared with the team) is refused (`Q.Type`). Services
take the object's id (`?wanted=…`) and compare it with the end's foreign
key in SQL ([services](services.md)); Firestore takes its document's path
and filters the reference field by equality, with the composite index the
ordering needs ([Firestore](firestore.md#queries)). Fixed-size targets
refuse finders.

A finder's condition may also read the list of an object one end leads
to (`there is a member of the members of the team such that …`), and say
`or` between such reads: the projects a user can see, those of their
personal space and those of every team they are a member of:

```tuml
Model Workspaces, version 1.

A Member has:
  - user: text of at most 40 characters

A Team has:
  - code: text of exactly 20 characters
  - members: list of Member

A PersonalSpace has:
  - user: text of at most 40 characters

A Project belongs to a Team or a PersonalSpace and has:
  - title: text of at most 80 characters
  - updated: integer from 0 to 4000000000, initially 0

Association TeamProjects:
  - team: optional Team
  - projects: list of Project

Association SpaceProjects:
  - space: optional PersonalSpace
  - projects: list of Project

Query visible projects with wanted (text of at most 40 characters):
  each Project such that the user of the space is equal to the wanted or (there is a member of the members of the team such that the user of the member is equal to the wanted), ordered by the updated, highest first.
> The projects a user can see, the most recently updated first.
```

Its meaning is OCL's `Project.allInstances()->select(p | p.space.user =
wanted or p.team.members->exists(m | m.user = wanted))`, ordered; a
project without a space or without a team reads nothing there. Firestore
stores answer it with several queries merged
([Firestore](firestore.md#queries)); services refuse it for now (an
`EXISTS` over the members' table would answer it), and fixed-size targets
refuse finders. The members are a list of the team here; members related
to a team by an association cannot be read so yet.

### Queries that follow an association

A query for a class can follow an association of the class with itself
again and again: `each Part reachable through the components` selects
every part reached from the object in one or more steps (its components,
their components, and so on), each once. The condition is read on each part
reached, as a finder's is, and `the X of each …` gives one attribute of
each:

```tuml
Model Bom, version 1.

A Part has:
> A part of a product, made of other parts.
  - name: text of at most 40 characters
  - stock: integer from 0 to 10000, initially 0

Association Assembly:
> A part is made of its components; a component goes into at most one
> assembly.
  - assembly: optional Part
  - components: list of Part

Query missing parts for a Part with needed (integer from 1 to 100):
  each Part reachable through the components such that the stock is less than the needed.
> The parts at any depth below the part that lack stock for a build.

Query assemblies above for a Part:
  the name of each Part reachable through the assembly.
> The names of the assemblies the part goes into, up to the product.
```

Either end can be followed: `the components` goes down the tree,
`the assembly` goes up. The search ends even when the links go round in a
circle, because each object is taken once; an object on a circle reaches
itself, and is then part of the answer. The gate checks that every end of
the association is of the query's class (`Q.Through`), so every object
reached is again one of its objects.

Services answer such a query on one object
(`GET /api/parts/{id}/queries/missing-parts?needed=5`, not found when the
part does not exist) with a recursive SQL query (`WITH RECURSIVE … UNION`,
so each part once) over the column or the join table that stores the
links, ordered by id. Its meaning is OCL's `closure`. Fixed-size targets
(embedded C, `no_std` Rust, WebAssembly, SystemVerilog) refuse it: they have
no stored objects.

## Actors and rights

An actor is a role a caller plays (UML's actor); a right says what an actor
may do (docs/research/roles.md, roadmap step 36):

```tuml
Model Notebooks, version 1.
> Notebooks shared in groups.

A GroupRole is one of: Owner, Writer, Reader.
> What a member may do in their group.

A Member has:
> A user's membership of one group.
  - user: text of at most 40 characters
  - role: GroupRole, initially Reader

A Group has:
> Users sharing notebooks.
  - name: text of at most 40 characters
  - members: list of Member

A Notebook has:
> Notes of a group.
  - title: text of at most 80 characters

Association GroupNotebooks:
  - group: Group
  - notebooks: list of Notebook

A Reader is an actor, held by:
> Reads the notebooks of a group.
  - the user of each member of the members of a Group such that the role of the member is equal to Reader

A Writer is an actor and a kind of Reader, held by:
> Writes the notebooks of a group.
  - the user of each member of the members of a Group such that the role of the member is equal to Writer

A User is an actor, held by:
> Anyone signed in.
  - every caller

An Auditor is an actor.
> Named by the caller's credentials.

A Reader may read a Notebook of its group.

A Writer may create, change and delete a Notebook of its group.
> The members who write.

A Reader may read a Group.

A User may create a Group.

An Auditor may read a Notebook.
```

- `An Editor is an actor and a kind of Viewer.`: the Editor has every right
  of the Viewer (UML's actor generalization). The gate refuses cycles.
- `held by:` says where the caller's identity is found: a text attribute of a
  class (`the user of a PersonalSpace`), the text attribute of the elements of
  a list, with a condition on the element (a membership with its role), or
  `every caller`. An actor held by nothing is named by the caller's
  credentials (the identity provider's roles).
- `A Writer may create, change and delete a Notebook of its group.` grants
  actions (`create`, `read`, `change`, `delete`, or events of the class's
  state machine) on a class. `of its group` names the association end that
  leads to the object on which the actor is held; without it, the actor is
  held on the object itself, on a whole it is part of, or everywhere
  (credentials, every caller).
- A part reaches the ends of the wholes it is in, however many levels up. When
  a Notebook has pages (`pages: list of Page`), `A Reader may read a Page of
  its group.` means the group of the page's notebook; the nearest whole with
  an end of that name counts. An actor that can be held nowhere a right looks
  is refused (S.Right), never taken as held everywhere.
- `A Viewer may query the team projects.` grants a query: the caller holds
  the actor on the objects its parameters name. `with the caller as the
  wanted` makes a parameter the caller's own identity. A query about an
  object (`Query recent revisions for a Project`, or a parameter of its
  class) may name an end as a right on a class does: `A Viewer may query the
  recent revisions of its team.` When an object may have one of two owners,
  write one sentence for each.

An attribute may hold **who created the object**. It is the caller, never
someone they name, and it never changes:

```tuml
Model Reviews, version 1.

A Verdict has:
  - accepted: boolean
  - author: text of at most 128 characters, the caller who creates it
    > Who accepted or rejected, kept as evidence.
```

It is a single required text without an initial value (S.Creator), and needs no
actor: `the author of a Comment` under `held by:` is a separate choice, that
the author may do something.

Rights only add: a call is allowed when one right lets the caller. One
sentence per actor, class and end. Which targets enforce them, and how, is
in [Firestore stores](firestore.md#actors-and-rights); Rust services and MCP
servers refuse a model with rights until they check them.

### Personal data and secrets

A value may be marked by what it holds, at the end of its line (after
`initially …`, when there is one):

```tuml
Model Clinic, version 1.

A Patient has:
  - email: text of at most 254 characters, personal data
  - born: date, personal data
  - access code: text of at least 8 and at most 64 characters, secret
  - visits: integer from 0 to 100, initially 0
```

- **Personal data** is about a person. Generated code keeps it out of logs,
  traces and errors; the system works with it otherwise as with any value. The
  documentation page (`qed render`) lists it, with the queries that give it.
- **A secret** is a text only its owner knows. It is also never given back, and
  is stored only as a hash, against which a guess can be checked. Nothing in
  the model may read it or set it (R.Secret): it is given when the object is
  made or changed.

A mark is said of a value, not of an object it refers to: mark that object's
values (S.Sensitive). A parameter may be personal data too, `with wanted (text
of at most 254 characters, personal data)`, never a secret. A
[kind of text](kinds-of-text.md) brings its mark with it: an `email address`
is personal data. Removing a mark is a hazard in the review of a change.

qed protects what the model marks, and does not guess. A generator that
cannot keep a mark's promise **refuses the model**, naming the attribute:

| Target | `personal data` | `secret` |
| --- | --- | --- |
| `rust-axum`, `sql-postgres` | protected | protected |
| `python-firestore` | protected | refused yet |
| `c-embedded`, `verilog`, `wasm-component` | protected (they write no log or message) | refused |
| `rust-no-std` | protected (an object prints as its type alone, `Wearer { .. }`) | refused |
| `deploy-compose`, `deploy-k8s` | protected (they hold no value) | protected |
| `python-mcp` | protected ([MCP servers](mcp.md#personal-data)) | refused yet |
| `python-types`, `typescript-types` | protected: a type that is no text ([Types](types.md#personal-data)) | refused: an object of values gives back each of them |

A [command cartridge](cli.md) of your own receives the marks in the model
(`sensitivity`) and is not checked: it must honour them itself.

## Requirements

A requirement says in words what the model must meet, and names the
elements that meet it. Its name is the label people use for it; its words
are its description, which it must have. A system requirement can be
detailed by software requirements that refine it, written after it:

```tuml
Model Tank, version 1.

A Tank has:
  - level: integer from 0 to 100, initially 0

Rule "not full" for a Tank:
  the level is at most 100.

State machine Filling for a Tank:
  - states: Idle (initial), Full (final)
  - on fill, Idle becomes Full

Requirement "SYS-1 safe tank".
> The tank never overflows.

Requirement "SRS-2 level kept" for a Tank, refining "SYS-1 safe tank":
> The level stays within its range.
  - Rule "not full"
  - the level
  - on fill, Idle becomes Full
```

The items name a class, enumeration or association (`Tank`), an operation
(`operation median`) or a query (`query high readings`); with `for a
CLASS`, also that class's rules, attributes (`the level`), state machine
(`State machine Filling`), states (`state Full`) and transitions. A patch
adds items with `Add:` (repeating the requirement's first line), replaces a
requirement with `Replace:`, and removes it with `Remove requirement "SYS-1
safe tank".` A patch that removes or renames an element a requirement names
is refused until the requirement is updated too: no change leaves a
requirement pointing at nothing. [Requirements and
traceability](requirements.md) shows what qed does with them.

## Scenarios

A scenario says what happens to one object, step by step, in the words of
its state machine. It is an example that must come true: the gate runs it on
the model, and refuses a model on which it does not.

```tuml
Model Tank, version 1.

A Tank has:
  - level: integer from 0 to 100, initially 0
  - limit: integer from 1 to 100

State machine Filling for a Tank:
  - states: Open (initial), Closed
  - on fill with amount (integer from 1 to 50), Open becomes Open if the level plus the amount is at most the limit and the level is at most 50, then set the level to the level plus the amount
  - on close, Open becomes Closed

Requirement "SRS-1 no overflow" for a Tank:
> A tank never holds more than its limit.
  - on fill, Open becomes Open

Scenario "a tank that is full takes no more" for a Tank, checking "SRS-1 no overflow":
> What does not fit is refused, and the level stays.
  - given the limit is equal to 60
  - on fill with 40 as the amount, then it is Open and the level is equal to 40
  - on fill with 30 as the amount, then it is refused
  - on close, then it is Closed and the level is equal to 40
  - on fill with 1 as the amount, then it is refused
```

- **`checking`** names the requirements the scenario answers for. It may be
  left out.
- **`given`** sets attributes before the first step. The others have their
  initial value, and a list starts empty; an attribute with no initial value
  must be given one. The rules of the class hold of the object it starts with.
- **`on EVENT`** is written as in the state machine, with a value for each
  parameter by its name. `after 30 seconds` lets time pass.
- **`then`** says what is so after the step: `it is STATE`, `it is STATE and`
  a condition, a condition alone, or `it is refused`. Without `then`, the step
  must still be accepted.

`it is refused` means that no condition of the transitions holds, or that
nothing happens on the event in that state; the object is then unchanged. A
value outside its range, or a rule that would be broken, is an error of its
own, so a scenario never passes by accident. Values are written as they are, a
measure in the unit of its attribute.

A scenario that does not come true is an error with the step, what was expected
and what happens:

```text
SC.Holds: the scenario "a tank that is full takes no more" does not come true: step 3, "fill", is accepted, not refused; …
```

So a later change that contradicts an accepted scenario is refused, by its
name. A patch adds a scenario with `Add:`, replaces it with `Replace:`, and
removes it with `Remove scenario "a tank that is full takes no more".`

A scenario is about one object of a class with a state machine, without a
superclass, whose attributes are whole numbers, truth values, values of
enumerations, or lists of these with a most. Its condition cannot call an
operation. qed turns the scenarios of its own processes into Rust tests
([qed on itself](self-hosting.md)), and `qed conform` runs those of your model
on the generated C and Rust, or on code of your own
([requirements](requirements.md#scenarios-that-answer-for-a-requirement)).

## Examples

A scenario is about an object over time. Examples are about one answer: what an
operation gives for some values, or which texts are of a kind. They too must
come true: the gate runs them, and refuses a model on which one does not.

```tuml
Model Probes, version 1.

A RunId is text written as an uppercase letter then "-" then 2 digits.

Operation fault margin with raw (integer from 0 to 4095) gives integer from 0 to 2000:
> How far a reading is from the nearer fault limit.
  - 0 if the raw is less than 50 or the raw is greater than 4000
  - the raw minus 50 if the raw is less than 2050
  - 4000 minus the raw otherwise

Operation median with values (list of at most 5 integer from 0 to 4095) gives integer from 0 to 4095 or refuses.

Requirement "SRS-2 faults are seen early".
> The margin is zero outside the limits.

Examples of fault margin, checking "SRS-2 faults are seen early":
> Around both limits.
  - with 49 as the raw, it gives 0
  - with 51 as the raw, it gives 1
  - with 4001 as the raw, it gives 0

Examples of median:
  - with 3, 9 and 4 as the values, it gives 4
  - with 3 as the values, it refuses

Examples of a RunId:
  - "H-01" is one
  - "h-01" is not one
    > Its letter is a capital.
```

- Each line of an operation gives **a value to every parameter** by its name; a
  list takes several. Then `it gives` a value, or `it refuses`.
- Each line of a kind of text says that a text `is one` or `is not one`. Its
  length counts as well as how it is written.
- **`checking`** and the descriptions are those of a scenario.
- Values are written as they are, within the range of their parameter: whole
  numbers, measures with a fixed number of decimals, truth values, values of
  enumerations and texts. Plain decimals, which are approximate, are not read yet.

An example that does not come true is an error with what happens instead:

```text
EX.Holds: an example of "fault margin" does not come true: with 51 as the raw, it gives 1, not 2
```

The gate cannot run the examples of an operation that somebody else provides,
such as `median`, nor those of one whose cases read a list or an object. It checks
their names, types and ranges, and warns that it did not run them (`EX.Run`):
they say what whoever provides the operation must give. An operation of a class
has no examples: write a scenario of the class.

`qed conform` runs the examples of an operation on the generated C
([requirements](requirements.md#scenarios-that-answer-for-a-requirement)), and
says of each that it cannot run why.

All the examples of one operation or kind are written together. A patch adds them
with `Add:`, replaces them all with `Replace:`, and removes them with `Remove
examples of fault margin.` or `Remove examples of a RunId.`

## Tolerant reading

Every construct has one canonical spelling, and that is what `qed fmt`
prints. People and LLMs also write other common phrases. qed reads them in
one of two ways.

**Accepted phrases** (`is greater than or equal to`, `does not exceed`,
`is different from`, `equals`, …) read as their canonical phrase wherever
they stand, outside quotes and descriptions. The model keeps them as
written: `qed apply` and `qed change` do not reprint them, and a review of a
rewording says "meaning unchanged". When the canonical phrase is shorter,
`qed check` and editors give a hint, with a quick fix in editors:

```tuml
Model Tank, version 1.

A Tank has:
  - level: integer from 0 to 100, initially 0

Rule "not full" for a Tank:
  the level does not exceed 100 and the level is different from 101.
```

```text
tank.tuml:7:13: hint: "does not exceed" can be written "is at most", which is shorter
```

`qed fmt` lays a model out canonically and keeps its accepted phrases;
`qed fmt --canonical` writes the canonical phrases instead, and `qed fmt
--check --canonical` in CI makes a project use them throughout.

No text of the grammar contains an accepted phrase, so accepting it never
changes the meaning of a sentence that already reads; `equals` and
`exceeds` are reserved words, never parts of names.

**Other phrases** (`must be`, `the level at most 90`) need the context to
be read. qed rewrites these into the canonical phrase with an
automatic fix and reports each rewrite:

```text
qed: corrected the patch, line 5: write "must not be" as "is not"
```

- The grammar never accepts these phrases itself. A rewrite is kept only if
  the line then reads and every name on it resolves, so a phrase can never
  get a second meaning. `the level is Open` stays an error when `Open` is no
  value of the level.
- Rewrites may chain, and several phrases on one line are rewritten
  together, until the line reads: `the level must not be greater than 5`
  becomes `the level is not greater than 5`, whose accepted phrase stays.
  Text in quotes is never rewritten.
- `qed fix FILE` applies the rewrites to a model. `qed apply --fix`, the
  `apply` tool of the MCP server and `qed change` apply them to patches.
  Editors offer them as quick fixes.
- The table is part of the language model (`qed language`). The Lean
  language gate checks that each phrase is listed once and differs from its
  canonical phrase (`L.Tolerated`), that every canonical phrase is made of
  words of the language (`L.Canonical`), and that the canonical phrase of
  an accepted phrase is no tolerated phrase, so reading it never chains
  (`L.Accepted`).

| Written | Canonical | Accepted |
| --- | --- | --- |
| `is greater than or equal to` | `is at least` | yes |
| `is more than or equal to` | `is at least` | yes |
| `is less than or equal to` | `is at most` | yes |
| `is not greater than` | `is at most` | yes |
| `is not more than` | `is at most` | yes |
| `is not less than` | `is at least` | yes |
| `is no more than` | `is at most` | yes |
| `is no less than` | `is at least` | yes |
| `does not exceed` | `is at most` | yes |
| `is different from` | `is not equal to` | yes |
| `is more than` | `is greater than` | yes |
| `is higher than` | `is greater than` | yes |
| `is larger than` | `is greater than` | yes |
| `is above` | `is greater than` | yes |
| `is lower than` | `is less than` | yes |
| `is smaller than` | `is less than` | yes |
| `is fewer than` | `is less than` | yes |
| `is below` | `is less than` | yes |
| `exceeds` | `is greater than` | yes |
| `equals` | `is equal to` | yes |
| `must not be` | `is not` | no |
| `must be` | `is` | no |
| `should be` | `is` | no |
| `is not` | `is not equal to` | no |
| `is` | `is equal to` | no |
| `not equal to` | `is not equal to` | no |
| `equal to` | `is equal to` | no |
| `greater than` | `is greater than` | no |
| `less than` | `is less than` | no |
| `at least` | `is at least` | no |
| `at most` | `is at most` | no |

## Bridges: operations of libraries

A model can use what it does not define: a median filter of a DSP library,
the calibration of a board. An **operation** names it and states its
contract; qed never sees its code.

```tuml
Model Filter, version 1.

Operation median with values (list of at most 5 integer from 0 to 4095) gives integer from 0 to 4095 or refuses.
> The median of the values; it refuses when there are fewer than three.

A Probe has:
  - samples: list of at most 5 integer from 0 to 4095
  - filtered: integer from 0 to 4095, initially 0

State machine Reading for a Probe:
  - states: Sampling (initial), Filtering
  - on sample with raw (integer from 0 to 4095), Sampling becomes Filtering if the number of the samples is less than 5, then add the raw to the samples
  - on filter, Filtering becomes Sampling, then set the filtered to the result of median with (the samples) or refuse and clear the samples
```

- The ranges of the parameters are **preconditions**: the gate proves every
  call meets them (`B.Pre`), like any value set to a ranged attribute.
- The range of the result is the **postcondition**: the model relies on it,
  and the gate proves it fits the attribute the call sets (`B.Post`). A
  contract is bounded: every integer has a range, every text a length, every
  list a maximum (`B.Contract`).
- `or refuses` says that the operation may give no result. A call to such an
  operation ends with `or refuse`, and the event is then refused and changes
  nothing (`B.Refusal`).
- Calls are effects: they read the values from before the event, happen after
  the transition's other effects, and set one attribute each (`B.Call`).
  They are not values, so rules and conditions stay free of calls.

Each target binds operations its own way (`docs/guide/embedded.md`): a
function the integrator provides in C, a `Library` trait in `no_std` Rust.
Generated code checks every result against the contract, because a library
is not proved: a result outside it breaks a rule and changes nothing. Targets
that cannot bind operations yet refuse the model with a reason.

### Library operations

An operation can also be written in the model: a `:` instead of the period,
then its **cases**, each a value (or `refuses`) and when it applies. The
first case whose condition holds decides; the last says `otherwise`.

```tuml
Model Sensor, version 1.

A Status is one of: Stable, Faulty.

Operation fault margin with raw (integer from 0 to 4095) gives integer from 0 to 2000:
> How far a reading is from the nearer fault limit.
  - 0 if the raw is less than 50 or the raw is greater than 4000
  - the raw minus 50 if the raw is less than 2050
  - 4000 minus the raw otherwise

Operation classify with raw (integer from 0 to 4095) gives Status:
  - Faulty if the raw is less than 50 or the raw is greater than 4000
  - Stable otherwise
```

The gate proves that the body meets the contract (`L.Meets`): every value a
case gives is within the result's range, for every parameter within its
range, knowing that the case's own condition holds and that those of the
cases before it do not. Above, `the raw minus 50` is at most 1999 only
because the first case did not apply. A body sees only the operation's
parameters, each a single value (`L.Body`), and always decides (`L.Cover`).

A library operation is called exactly like a bridge, and the same rules
check its calls. Generated code runs the body itself, with no check of the
result: it is proved. People and LLMs read library operations through their
contracts: `qed context` shows bodies only at the full level.

A library operation that never refuses is also a **value**, anywhere a value
may be written: in a rule, a guard, a derived value or the body of another
operation.

```tuml
Model Sensor, version 1.

Operation fault margin with raw (integer from 0 to 4095) gives integer from 0 to 2000:
  - 0 if the raw is less than 50 or the raw is greater than 4000
  - the raw minus 50 if the raw is less than 2050
  - 4000 minus the raw otherwise

Operation safe margin with raw (integer from 0 to 4095) gives integer from 0 to 2000:
  - the result of fault margin with (the raw) if the raw is at least 100
  - 0 otherwise

A Probe has:
  - raw: integer from 0 to 4095, initially 100
  - margin: integer from 0 to 2000, initially 50

Rule "the margin is safe" for a Probe:
  the margin is at most the result of safe margin with (the raw).
```

An operation calls only those written before it, so calls always end; one
that calls itself states what decreases (see [Operations that call
themselves](#operations-that-call-themselves)). The gate checks every call first (`L.Call`): each value passed
must lie within its parameter's range and length (`L.CallPre`), in every
state where the call is evaluated. Inside a conditional value the condition
counts: `(the result of half with (the level) if the level is at most 100,
otherwise 0)` passes when `half` takes values up to 100, even if the level
goes higher. Then every call is replaced by the operation's cases, with the
arguments put for the parameters, as derived values are: the gate proves the
caller's ranges on what the operation really gives, not only on its
contract. The model keeps the calls as written.

Limits: a call is not yet an argument of another call (the gate cannot
bound it), calls are refused in postconditions and queries, and generated
code repeats the operation's cases at each call instead of calling the
function.

In a transition, a call as the whole new value is written in parentheses,
`set the weekday to (the result of weekday with (the day))`: without them,
`set the X to the result of …` is the call of a bridge, whose result the
event takes as it comes.

### Operations of a class

An operation can belong to a class. Its body then reads the attributes of
the class's objects, as a rule does:

```tuml
Model Pool, version 1.

A Pool has:
> A pool of slots, some of them reserved.
  - slots: integer from 0 to 1000, initially 0
  - reserved: integer from 0 to 1000, initially 0

Operation spare for a Pool gives integer from negative 1000 to 1000:
> The slots not reserved.
  - the slots minus the reserved otherwise

Rule "reservations fit" for a Pool:
  the result of spare is at least 0.

State machine Use for a Pool:
  - states: Open (initial)
  - on grow with amount (integer from 1 to 100), Open becomes Open if the slots is at most 900, then set the slots to the slots plus the amount
  - on reserve, Open becomes Open if the result of spare is at least 10 and the reserved is at most 990, then set the reserved to the reserved plus 10
```

`for a Pool` follows the operation's name. Only the class's own rules,
transitions, derived values and operations call it, with the same `the
result of …` as a library operation; the object is the one they are about.
Elsewhere the parser refuses the call, and the gate refuses it too
(`L.Call`) in a model that was not parsed from text. In a transition, the
attributes the body reads are as they were before the event, as everywhere
in an effect.

The gate checks the body like a library operation's (`L.Body`, `L.Cover`,
`L.Meets`), with the attributes within their ranges. It follows intervals,
so it does not relate two attributes: `the slots minus the reserved` may be
anything from negative 1000 to 1000 even where a rule says the reserved is
at most the slots, and the contract above says so. Calls are expanded as
library calls are, so every target that takes the expanded values takes
operations of a class. An operation of a class may also call itself, as
the next section describes.
The printer writes each operation of a class right after its class.

### Operations that call themselves

An operation may call itself when it says which of its parameters
decreases: `, decreasing the n` before the colon.

```tuml
Model Dial, version 1.

Operation remainder with n (integer from 0 to 1000) gives integer from 0 to 6, decreasing the n:
> What is left of n after taking away 7 as many times as possible.
  - the n if the n is less than 7
  - the result of remainder with (the n minus 7) otherwise

A Calendar has:
  - day: integer from 0 to 1000, initially 0
  - left: integer from 0 to 6, initially 0

State machine Days for a Calendar:
  - states: Open (initial)
  - on next, Open becomes Open if the day is less than 1000, then set the day to the day plus 1 and set the left to (the result of remainder with (the day plus 1))
```

The gate proves that the calls end: the parameter is an integer with a
range (`L.Measure`), every call the body makes of the operation passes a
smaller value for it (`the n minus 7`, compared by linear arithmetic, so
`the n` itself is refused), and that value stays within the range
(`L.CallPre`, which needs the case's condition here: `the n minus 7` is at
least 0 only because `the n is less than 7` does not hold). Each case is then
proved to meet the contract assuming the calls in it do (`L.Meets`), which
holds for every n by induction on it.

So the contract must survive one step: a range that the recursion widens
cannot be proved. `Operation triangle … gives integer from 0 to 5050` with
`the n plus the result of triangle with (the n minus 1)` is refused, because
from the contract alone the sum may reach 5150; results that stay within
their range, as a remainder, a digit or a clamp do, are proved.

Such an operation is never expanded into its callers. Services compute it
with a Rust function of their own; fixed-size targets refuse it (MISRA C
forbids recursion, hardware has no call stack: each target model says why,
`Refused: a recursive operation`). An operation may call only itself, not
another operation that calls it back.

An operation of a class calls itself the same way; its body also reads the
object's attributes, which stay the same from one call to the next:

```tuml
Model Dial, version 1.

A Calendar has:
  - day: integer from 0 to 1000, initially 0

Operation weeks for a Calendar with n (integer from 0 to 200) gives integer from 0 to 200, decreasing the n:
> The most whole weeks, up to n, that the days counted so far cover.
  - 0 if the n is equal to 0
  - the n if the n times 7 is at most the day
  - the result of weeks with (the n minus 1) otherwise

Rule "a week has seven days" for a Calendar:
  the result of weeks with (200) times 7 is at most the day.
```

Services make it a method of the class (`self.weeks(n - 1)`).

### Operations that walk objects

An operation may also decrease an object: a tree of objects whose kinds hold
one another, as the expressions of a model do. A case tests the kind of the
object (`if the n is a Leaf`) and then reads that kind's attributes; `the
parts of the n` are the objects of the same class it holds directly, single
or in lists:

```tuml
Model Walk, version 1.

A Node is abstract.
> A part of a tree.

A Leaf is a kind of Node and has:
  - value: integer from 0 to 100

A Pair is a kind of Node and has:
  - left: Node
  - right: Node

A Group is a kind of Node and has:
  - items: list of Node

Operation holds with n (Node) and v (integer from 0 to 100) gives boolean, decreasing the n:
> Whether the value v is in the tree.
  - true if the n is a Leaf and the value of the n is equal to the v
  - true if there is a part of the parts of the n such that the result of holds with (the part, the v) is equal to true
  - false otherwise

Operation leftmost with n (Node) and v (integer from 0 to 100) gives boolean, decreasing the n:
> Whether the leftmost leaf of the tree holds the value v.
  - true if the n is a Leaf and the value of the n is equal to the v
  - false if the n is a Leaf
  - the result of leftmost with (the left of the n, the v) if the n is a Pair
  - false otherwise
```

The gate checks that each case tests a kind of the object's class (`L.Body`)
and that every call the operation makes of itself passes one of the object's
parts: an attribute of the kind the case tests (`the left of the n`), or an
element of `the parts of the n` (`L.Measure`). An object holds finitely many
parts, so the calls end. A kind test is never the last case: the last is
`otherwise`.

This is how qed's own walks are written: `uses` in
`model/self/expressions.tuml` says whether an expression reads a parameter,
and the self cartridge generates it as a Rust function and as a Lean function
that Lean's kernel accepts as structural recursion (see [Self-hosting](self-hosting.md)).
Generators of services and of fixed-size targets refuse operations over
objects: their parameters are values.

### Values computed in rounds

A value can be computed in rounds, with a stated maximum number of rounds:

```tuml
Model Dial, version 1.

Operation remainder with n (integer from 0 to 1000) gives integer from 0 to 6:
> What is left of n after taking away 7 as many times as possible.
  - (starting at the n, the x becomes the x minus 7 until the x is less than 7, at most 150 times) otherwise
```

The integer named (`the x`) starts at the first value. Each round, it stays
as it is once the condition holds, otherwise it becomes the step. After the
stated number of rounds (1 to 10000), the value is the integer's. It is
always written in parentheses, and its name must not be one of an attribute
or parameter.

The gate follows the rounds one by one, with intervals. It starts from the
interval of the start (here 0 to 1000). Each round, it keeps the values for
which the condition holds (0 to 6) and steps the others (7 to 1000 become 0
to 993). When no value is left to step, the rounds end before the maximum,
which proves that the maximum is enough. Here 142 steps are needed. With
`at most 100 times`, the result may be anything from 0 to 300, and
`L.Meets` says so. The step and the condition are checked for overflow with
the integer in every interval it takes.

Every software target computes it with one bounded loop. Services and no_std
Rust write it as a `for` loop over the rounds. C writes a static function
with the loop, as MISRA C allows. Its ACSL contract requires the start's
interval, and its loop invariant is the interval the integer stays in, for
Frama-C to prove that the step never overflows. Hardware and WebAssembly
components refuse it for now (`Refused: a value computed in rounds`). Calls
of operations inside the step or the condition are refused (`L.Call`).

### Sums over a list

A sum adds a value computed for each element of a list:

```tuml
Model Crate, version 1.

A Crate has:
> Bottles in a crate by volume, and the deposit due for them.
  - bottles: list of at most 12 integer from 0 to 150
  - deposit: integer from 0 to 300, initially 0

State machine Return for a Crate:
  - states: Full (initial)
  - on count, Full becomes Full, then set the deposit to (the sum, for each bottle of the bottles, of (25 if the bottle is greater than 100, otherwise 15))
```

The element is named like a parameter (`the bottle`) inside the value, and
the sum of an empty list is 0. It is always written in parentheses. The value
may read the element, the object's attributes and the event's parameters,
and it may be any integer value: a conditional value counts the elements
that meet a condition. `the sum of the bottles` remains the short form when
the value is the element itself.

The gate bounds a sum by the number of elements times the interval of the
value for one element: here 0 to 12 times 15 to 25, 0 to 300. The value is
checked for overflow with the element anywhere in the list's range. Services
write it with an iterator, and no_std Rust with a function holding one loop.
C writes a static function with one loop. Its ACSL contract requires the
ranges of the elements, of the parameters and of the fields it reads. It
ensures the result's interval, and its loop invariant bounds the partial sum
by the position. Frama-C proves the conversions where the result is stored.
Hardware and WebAssembly components refuse sums for now.

### Texts made from texts

Four values make texts from texts (step 35e):

- `A followed by B` joins two texts.
- `the character I of X` is the character at position I, and `the
  characters I to J of X` those from I to J. Positions are counted from 1;
  those outside the text are left out, so `the character 0 of the name` is
  empty.
- `the lowercase of X` writes the capital letters A to Z in lowercase.
- `(the concatenation, for each character c at position i of X, of VALUE)`
  makes a text character by character. For each character of X, in
  order, VALUE is a text in which `the c` is that character and `the i` its
  position. The result is these texts one after the other.

A position is a number, `the NAME`, or any other value in parentheses,
because `of` follows it: `the character (the i minus 1) of the name`.

```tuml
Model Labels, version 1.

Operation initials with name (text of at most 40 characters) gives text of at most 80 characters:
> The capital letters of a name, each followed by a dot.
  - (the concatenation, for each character c at position i of the name, of (the c followed by "." if the c starts with a capital letter, otherwise "")) otherwise

Operation tag with name (text of at most 40 characters) gives text of at most 45 characters:
> `#` and the first three characters of the name in lowercase.
  - "#" followed by the lowercase of the characters 1 to 3 of the name otherwise

A Label has:
  - code: text of at most 20 characters
  - slug: text of at most 20 characters

Rule "the slug is the code in lowercase" for a Label:
  the slug is equal to the lowercase of the code.
```

The gate types these values and bounds their lengths. A text made of two
has at most the sum of their lengths, a slice or a lowercase text at most
the length of the text it reads, and a concatenation at most the number of
characters times the longest text made for one. So an operation that gives
`text of at most 80 characters` is proved to keep its promise
(`L.Meets`), and the same proof bounds what a rule sets. qed's own naming
conventions are written this way ([Self-hosting](self-hosting.md)). The
self cartridge generates them in Rust and Lean. Services, fixed-size
targets and OCL refuse them for now, with the element that uses one.

## What the gate finds in a model

Besides refusing models that break a rule, the gate points at what a model
says that cannot be meant. This model is accepted, with four warnings:

```tuml
Model Cistern, version 1.

A Cistern has:
  - level: integer from 0 to 100, initially 0
  - alarms: integer from 0 to 9

Rule "few alarms" for a Cistern:
  the alarms is greater than 9.

State machine Use for a Cistern:
  - states: Empty (initial), Filling, Blocked, Leaking, Closed (final)
  - on fill, Empty becomes Filling
  - on fill, Filling becomes Closed if the level is greater than 100
  - on jam, Filling becomes Blocked
  - on leak, Filling becomes Leaking
  - on leak, Leaking becomes Leaking if the level is at least 1
  - on close, Empty becomes Closed
```

- `R.Never`: the alarms never exceed 9, so no cistern meets the rule. Had
  the alarms an initial value, a new cistern would break the rule: that is
  an error (`R.InitialRule`). A new object's lists are empty, except those
  declared `one or more`, which the check leaves undecided: a rule `there is
  a state of the states such that …` needs `states: one or more State`.
  The objects at the ends of associations are linked after an object is
  made, so a rule that reads them (`there is a space that the house
  contains such that …`) is left undecided too; instances are checked
  against it (`I.Rule`).
- `SM.Never`: the level is at most 100, so the cistern never closes from
  Filling.
- `SM.Stuck`: Blocked has no way out and is not final.
- `SM.Progress`: from Leaking no final state can be reached.

Each warning is proved true, so it is worth reading even when the model is
accepted; see [diagnostics](../reference/diagnostics.md#rules).

## Models of existing code: the structure level

A model can stand for one module of an existing codebase. It names the
models it uses and the libraries it uses, and it declares the elements that
exist only in code. Each element is known by its kind (a type or an
operation) and its exact symbol in the code:

```tuml
Model Orders, version 1, uses Catalog, Pricing and the library Stripe.
> Taking and paying orders.

A Basket is defined in code.
> What a customer is about to buy.

Operation place order is defined in code.

Operation "get_or_create" is defined in code.
```

- **Libraries** stay abstract: the model only says that it uses them.
- **Operation names** follow the symbol: `place order` stands for
  `place_order`. A symbol that cannot be written as a name (a reserved word
  such as `or`, capitals, a leading underscore) is written in quotes. The
  printer chooses between the two forms, so each element has one spelling.
- **Making an element precise.** A patch that adds a class, an enumeration or
  an operation of the same name replaces the element defined in code. What
  refers to it does not change:

```tuml
Model Shop, version 1.

A Basket has:
  - items: integer from 0 to 50
```

`qed lift DIR --tuml OUT` writes such models for a whole Python codebase, one
per module ([Existing code](existing-code.md)).

## Models that use models

A large system is several models, one per file, each owned by a team.
`uses` brings the enumerations and classes of other models into scope:

```tuml
Model Catalog, version 1.

A Size is one of: Small, Large.

A Product has:
  - price: integer from 1 to 1000
  - size: Size
```

```text
Model Orders, version 1, uses Catalog.

An Order has:
  - lines: list of Product
  - wanted: Size

Rule "priced" for an Order:
  for each product of the lines, the price of the product is at least 1.
```

- **Where used models are found.** Among the `.tuml` files of the same
  directory, by the name after `Model`; two files declaring one name are an
  error. A used model that is not found brings nothing (models lifted from
  code name modules that may not be modelled yet), so a type of it is an
  unknown type.
- **What is in scope.** The types of the used models, and of the models
  they use. A name declared twice is an error that names both models.
- **What stays where it is declared.** Rules, derived values and the state
  machine of a class are written in the model that declares the class
  (`Product is declared by Catalog: write its rules … there`).
- **Forward declarations instead of cycles.** A model that only refers to
  a class of another, without using its attributes, names it before it is
  known: `An Attribute is defined in Qed.` It may then write `reference to
  Attribute`, nothing else, and does not use `Qed`, so the two models form
  no cycle. When both are read together, the class must exist in `Qed`.

```tuml
Model Expressions, version 1.

An Attribute is defined in Qed.

An Expr is abstract.

An AttrRef is a kind of Expr and has:
  - attr: reference to Attribute
```

- **Cycles.** Models that still use each other are read together, in
  passes: type names, then attributes, then everything. The assembly gate
  warns (`A.Cycle`): a dependency cycle is a quality problem to remove, with
  a common model or a forward declaration. Generated code imports only what
  a model holds by value.
- **Checking and generating.** `qed check FILE` and `qed gen PROFILE --model
  FILE` read the model with the types it uses; `qed check DIR` checks every
  model of a directory, then the assembly. For qed's own metamodels, the
  self cartridge writes one module per model, and a model re-exports the
  packages it holds by value, so `qed_model::ir::Expr` and `open Qed.IR` name
  a type wherever it is declared.

## Errors and completion

The parser never backtracks, so at every point it knows exactly which words,
symbols and kinds of names may come next. Error messages name them
(`expected "becomes", found "turns"`), and after an error the
parser resumes at the next item of the list it is in, or at the next line
that starts at column 1, so `qed check` reports every syntax error at
once. Editors use the same knowledge for
completion: `qed_model::tuml::expected_at` gives what may be written at a
cursor, and `qed_model::tuml::problems` every problem of a text.

## Planned extensions

These come from the research ([design report](../research/llm-model-driven-generation.md)):
- inline constraints on attributes beyond integer ranges (`- total: decimal, at least 0`)
- grouped transitions (`Draft or Placed becomes Cancelled`)
- navigation and quantifiers (`the name of the customer`, `every order …`)
- library operations shared by several models: with models that use models
