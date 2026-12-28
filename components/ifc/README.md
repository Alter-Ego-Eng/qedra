# qedra-ifc

Edits of a building in its own IFC file: a room renamed or given another use, a window or a door
made wider, higher or lower, a door's swing, a wall moved between two rooms, with the
floors and ceilings that end at it. Only the
records that say so are written anew. Every other byte of the file stays as it was:
comments, spaces, the order and the numbers of the records, and all the kinds of records this package knows
nothing of.

What depends on a change and could not be changed with it is listed, with the reason: sizes said elsewhere, and
whatever touches the place that changed. What is not looked for (what a beam still bears, the way a door swings)
is [said in the guide](https://alter-ego-eng.github.io/qedra/guide/ifc.html#what-is-beside-under-and-on-it). An edit that cannot
be made exactly is refused in words, and the file is not touched.

IFC2X3, IFC4 and IFC4X3 in clear text (`.ifc`). For Python: `pip install qedra-ifc`; the command and the crate:
`cargo install qedra-ifc`.

```python
import qedra_ifc

done = qedra_ifc.edit(data, [{"Widen": {"element": "2WIHwL1QU_KvjmJCUfP1Rj", "byMm": 300}}])
done.data, done.report
```

```sh
qedra-ifc look house.ifc
qedra-ifc edit house.ifc --edits edits.json --out new.ifc --report report.json
```

[The guide](https://alter-ego-eng.github.io/qedra/guide/ifc.html) says what each edit does, refuses and leaves uncertain.

## What is where

| Part | Is |
| --- | --- |
| `metamodels/building.tuml` | the forty kinds of records an edit needs, with their attributes |
| `metamodels/edits.tuml` | what can be asked, and what is reported |
| `grammars/step.print.ebnf` | the text of a STEP file (ISO 10303-21), whatever it holds |
| `grammars/ifc*.print.ebnf` | the kinds of records: those written alike in all versions, and each version's own |
| `src/` | the edits, and the geometry they need |
| `python/` | the package for Python |
| `tests/make.py` | writes the test files |
| `tests/judge.py` | judges the edits with IfcOpenShell |

It is built on `qedra-records`, which reads and edits any text format of numbered records by
its grammar, and on nothing else of qed; qed does not depend on it. `scripts/check-ifc.sh` checks both, and
all the rest.

## Whose is what

The descriptions of the format are our own, made from what the files themselves show, in our
own words. IFC is defined by buildingSMART International: [the specification and its
documentation](https://technical.buildingsmart.org/standards/ifc/) are theirs, are licensed CC BY-ND 4.0, and nothing of
them is copied here. *buildingSMART* and *IFC* are trademarks of buildingSMART International, which has no part
in this package.
[IfcOpenShell](https://ifcopenshell.org) (LGPL-3.0-or-later) judges the edits in the tests, and is not
needed to use them.
