# Edits of a building in its IFC file

`components/ifc` changes a building in the IFC file its architect exported, and leaves the
rest of the file alone. It is for programs that let people change a plan and then hand back
*the same file*, not a new export that has lost what the program did not understand.

It is a package of its own (working name `qedra-ifc`), for Python and for the command line, and is not
published yet. You need nothing of qed to use it.

```python
import qedra_ifc

with open("house.ifc", "rb") as f:
    data = f.read()

done = qedra_ifc.edit(data, [
    {"RenameSpace": {"space": "05kehLYmAcQmZPcPVAXpF$", "longName": "Study"}},
    {"Widen": {"element": "2WIHwL1QU_KvjmJCUfP1Rj", "byMm": 300}},
])
done.data      # the new file, as bytes
done.report    # what was done, as data
```

```sh
qedra-ifc edit house.ifc --edits edits.json --out new.ifc --report report.json
```

where `edits.json` holds `{"edits": [ … ]}`. All the edits are made, in their order, or none is:
then `edit` raises `Refused`, whose `reasons` are sentences for a person.

## What stays

- **Every byte the report does not name.** The changed records keep their place and their number, and
  within them only the changed values are written again. New records go to the end of the data.
- **Every GlobalId.** A copy made for one thing gets a new one, made by a rule from the file, the edit and the GlobalId
  it is copied from. No clock and no chance: the same file and the same edits give the same bytes.
- **The file's own unit and way of writing numbers.** Sizes are asked in millimetres and
  written in metres, feet or whatever the file uses, added in exact decimals: `4.834999999999996` made
  0.3 larger is `5.134999999999996`.
- **The owner history** (`IfcOwnerHistory`) and the header: the file does not say who edited it. Say it where
  you keep the file.

## The edits

A thing is named by its GlobalId, or by its number in the file (`#148`).

| Edit | Asks for |
| --- | --- |
| `RenameSpace` | `space`, and `name` (IFC's Name, often a number), `longName`, or both |
| `UseSpace` | `space`, `use`, and `property` (`"Set.Property"`) for a property of yours that says the use too |
| `Widen` | `element` (window or door), `byMm` (below zero: narrower), `about`: `Middle` (as when left out), `Start` or `End`, the end that stays; `drawing` |
| `RaiseSill` | `window`, `byMm`: its lower edge moves up, its upper edge stays; `drawing` |
| `RaiseHead` | `element`, `byMm`: its upper edge moves up, its lower edge stays; `drawing` |
| `SwingDoor` | `door`, `swing`: `SingleLeft`, `SingleRight`, `Double`, `SlidingLeft`, `SlidingRight`, `DoubleSliding` |
| `MoveWall` | `wall`, `toward` (a space beside it, which becomes smaller), `byMm` |

`Start` is the end met first along the x axis of the wall's placement.

> **`MoveWall` is not ready (2026-12-28).** Floors, ceilings, coverings and roofs beside a moved wall are neither
> changed nor listed yet, and a wall that runs past two rooms is moved whole. Do not use it on a file that
> matters. The other edits do not have this fault.

### Which records change

| Edit | Changed | Told as uncertain |
| --- | --- | --- |
| `RenameSpace` | the `IfcSpace` | properties of the space whose value is the old name; another space with the new name |
| `UseSpace` | the space's `ObjectType`; its property `OccupancyType`, if it has one, and the one you name | other properties with the old use; its classification |
| `Widen`, `RaiseSill`, `RaiseHead` | the body of the opening; `OverallWidth` or `OverallHeight`; the body of the window or door; the quantities named Width, Height, Area, Perimeter and Volume; the wall's NetSideArea and NetVolume | the type, whose name often says a size; properties equal to the old size; space boundaries; drawings in plan; quantities that were not what the old size gives |
| `SwingDoor` | `OperationType`, where the file says it: of the door's type (`IfcDoorStyle` in IFC2X3), else of the door | drawings that show the leaf |
| `MoveWall` | the wall's placement, and through it its openings, windows and doors; the length of the walls that end at it; the outlines of the spaces beside it; their floor areas, perimeters and volumes | space boundaries; the quantities and axes of the walls made longer or shorter; what stands in the rooms |

**What others share is copied first.** Programs write a number once and use it for many things: one
profile for twenty windows, one property set for a floor of rooms, one door type for a
house. The edit changes the twenty-first copy, made for the thing you named. So a door
that swings the other way leaves its type, and gets a copy of it for itself.

**Quantities are computed again only when they were right.** If the area in the file is what
the old width and height give, the new one is written; if not, someone measured otherwise (with
the frame, without it, rounded up), and the quantity is listed instead.

### Drawings with no number for their size

The holes of windows are boxes in nearly every file. The windows and doors in them often are not: a
frame, a sash, a pane, a handle, drawn once and shared by all of a type. No number in there is *the width*.
Such an edit is refused, unless `drawing` says what to do:

- `"Stretch"`: the shared drawing is stretched where this one window uses it
  (`IfcCartesianTransformationOperator3DnonUniform`), so it fills its new hole exactly.
  Its frame is stretched too: 25% wider for a window 25% wider.
- `"Leave"`: the drawing keeps its old size, and the report says so. For programs that
  read `OverallWidth` and draw windows themselves.

## The report

```json
{
  "format": "qedra.ifc.report.v1",
  "version": "IFC4",
  "done": [ { "said": "the window 'Window 1' (#143) made wider by 300 mm", "number": "#143", "globalId": "2WIH…",
              "oldFacts": [ { "name": "width in mm", "value": "1200" } ], "newFacts": [ { "name": "width in mm", "value": "1500" } ] } ],
  "changed": [ { "number": "#127", "oldText": "#127=IFCRECTANGLEPROFILEDEF(.AREA.,$,#126,1400.,1200.);", "newText": "…" } ],
  "added": [ { "number": "#267", "text": "…", "copyOf": "#121" } ],
  "uncertain": [ { "number": "#114", "type": "IFCWINDOWTYPE", "globalId": "0Yq…", "why": "the type of the window …" } ],
  "kept": []
}
```

- `changed` holds each record before and after: putting `oldText` back undoes the edits exactly.
- `uncertain` is the list to show a person, or to work through with what your program knows.
- `kept` lists records that are not written as their kind is in this version of IFC, and numbers
  used twice. Real files have them. They are left alone, and an edit that would need one is refused.

Its shape, with that of the edits, is the model
[`metamodels/edits.tuml`](https://github.com/Alter-Ego-Eng/qedra/blob/main/components/ifc/metamodels/edits.tuml).

## What is refused

Each with a sentence that names the thing and the reason:

- an opening that is no upright box, or is drawn as several bodies: a boundary representation
  (`IfcFacetedBrep`), a tessellation, a clipped body, an arc;
- a size the wall has no room for: past its end or its top, or into another of its holes;
- a window in no opening, an opening with two things in it, a hole in a roof or a floor that is not
  upright;
- a wall to be moved that is not one plain box, or that a slanted wall meets; a room beside it that is not one plain body or has a side
  aslant to it; a wall that would run into another, or no longer reach the one it ends at;
- a door whose file says nothing of how it opens, in IFC2X3;
- a name that fits nothing, or two things.

To measure *whether there is room*, the wall itself has to be a plain or clipped extrusion. When it
is not, the edit is made and the wall is listed as uncertain. A window made wider is not compared with the walls that
meet its wall from inside a room: if that matters, check the room, as you would for a hand-made plan.

After each edit the hole, the wall and the rooms are measured again in the new file, by the same
code. One that would not come out as asked is refused.

## Looking first

```python
seen = qedra_ifc.look(data)
seen["fills"][0]
# {'globalId': '2WIHwL1QU_KvjmJCUfP1Rj', 'kind': 'Window', 'name': 'Window 1', 'width': 1200.0, 'height': 1400.0,
#  'bottom': 1000.0, 'drawing': 'one body', 'opening': '…', 'wall': '…', 'number': '#143'}
```

`spaces` (with areas in square metres), `walls` (length and thickness) and `fills` (windows and doors) say what can be edited, and
`why` one has no size. Lengths are in millimetres. `drawing` is `shared` where `Widen` will ask what to do.

## What you can count on, and how it was tried

IfcOpenShell shares no code with this package, and judges it: `components/ifc/tests/judge.py` makes every
kind of edit on many things of each file, and for each result checks that the records not named are the same
bytes, that the file opens with no new finding of the validator, that the volumes and places IfcOpenShell
computes are those asked for, that the GlobalIds are those of before, and that the opposite edit
gives the old sizes back. The files and the figures are in [the results](../benchmarks/ifc.md).

Try it on your own files before you rely on it:

```sh
python3 components/ifc/tests/judge.py target/release/qedra-ifc your-file.ifc --most 5
```

## Comparing it with a program's own edits

A program that has its own model of a plan, reads IFC into it and edits it there can check that both
ways agree, on its own files:

1. Read the file into the plan, `P`. Make the edit there: `P'`.
2. Make the same edit here, and read the new file into a plan: `Q`.
3. Compare `P'` and `Q` by GlobalId: the same rooms, walls, openings; the same footprints, widths,
   heights and sills to a millimetre (rounded alike); the same names. Leave out what says where the plan came from: the digest
   of the file, and marks of who changed what.
4. Both refuse, or neither does. Where one refuses, its words say why; decide which is right.

The differences to expect: a program may move a window's middle when there is room on one side
only, which is `Widen` with `about` said; it may ask for distance from corners, which it has to check itself,
before; and it may know the use of a room by its own words, which `UseSpace` writes to the property it
names.

## Large files

A file is read whole, once for each edit and once after it. 13 MB take half a second and some
100 MB of memory. The figures are in [the results](../benchmarks/ifc.md).

A file in another encoding than UTF-8 (IFC asks for ASCII; some programs write Latin 1) is kept byte for byte
too. New texts are written in IFC's own escapes (`Caff\X2\00E8\X0\`).
IFC-XML, zipped files (`.ifcZIP`) and files with several data sections are not read.

## How it is made

The format is described, not programmed: a [metamodel](own-cartridge.md) of forty kinds of records, a grammar of STEP
files, and a grammar of each version's records. qed's reader of such formats
([`qedra-records`](own-cartridge.md#reading-a-file)) reads and edits a file by them, one record at a
time, and keeps every kind nobody described as it is written. What the edits do to a building is code: some two
thousand lines, the geometry they need included. It is not a general library of
geometry on purpose: only shapes whose size *is* a number in the file are changed.

The descriptions are our own. IFC is [buildingSMART International's](https://technical.buildingsmart.org/standards/ifc/),
whose specification is the reference; *IFC* and *buildingSMART* are their trademarks, and they have no part in this package.
