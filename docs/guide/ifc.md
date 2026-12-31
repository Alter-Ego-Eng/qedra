# Edits of a building in its IFC file

`components/ifc` changes a building in the IFC file its architect exported, and leaves the
rest of the file alone. It is for programs that let people change a plan and then hand back
*the same file*, not a new export that has lost what the program did not understand.

It is a package of its own, `qedra-ifc`, and you need nothing of qed to use it:

```sh
pip install qedra-ifc      # for Python 3.10 or later
cargo install qedra-ifc    # the command, and the crate for Rust
```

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
| `MoveWall` | `wall`, `toward` (a space beside it, which becomes smaller), `byMm`; `awayFrom` (the space on its other side, which becomes larger); `wholeWall` and `outerWall`, `true` where [that is meant](#which-wall-is-meant) |

`Start` is the end met first along the x axis of the wall's placement.

### Which records change

| Edit | Changed | Told as uncertain |
| --- | --- | --- |
| `RenameSpace` | the `IfcSpace` | properties of the space whose value is the old name; another space with the new name |
| `UseSpace` | the space's `ObjectType`; its property `OccupancyType`, if it has one, and the one you name | other properties that still say the old use, or may, each with [how to name it](#the-use-of-a-space); its classification |
| `Widen`, `RaiseSill`, `RaiseHead` | the body of the opening; `OverallWidth` or `OverallHeight`; the body of the window or door; the quantities named Width, Height, Area, Perimeter and Volume; the wall's NetSideArea and NetVolume | the type, whose name often says a size; properties equal to the old size; space boundaries; drawings in plan; quantities that were not what the old size gives; [what stands at the part of the hole](#what-is-beside-under-and-on-it) that is new or closed now |
| `SwingDoor` | `OperationType`, where the file says it: of the door's type (`IfcDoorStyle` in IFC2X3), else of the door | drawings that show the leaf |
| `SplitWall` | the wall, shortened to its part at the start; a new wall, the rest, of the same type, with the same material, properties and place in the building; the holes (and the windows and doors in them) of the part they are in; what says the wall is in the storey, has a type, properties or a material | the quantities of the wall (they are those of the whole); the name, tag and properties of the new wall, which are those of the whole; space boundaries, connections to other walls and parts of the wall (`IfcRelAggregates`) that stay with the first part |
| `MoveWall` | the wall's placement, and through it its openings, windows and doors; the length of the walls that end at it; the outlines of the spaces beside it; [the floors, ceilings and roof plates that end at it](#floors-ceilings-and-roof-plates); the areas, perimeters and volumes of these and of the spaces | [everything else that touches the place](#what-is-beside-under-and-on-it) where the wall was, is or passed: beams, columns, stairs, furniture, slabs that did not follow, walls that ended level with it; space boundaries; the quantities and axes of the walls made longer or shorter; properties equal to an old length, area or volume; for an outer wall, the quantities of the storey and the building |

**What others share is copied first.** Programs write a number once and use it for many things: one
profile for twenty windows, one property set for a floor of rooms, one door type for a
house. The edit changes the twenty-first copy, made for the thing you named. So a door
that swings the other way leaves its type, and gets a copy of it for itself.

**Quantities are computed again only when they were right.** If the area in the file is what
the old width and height give, the new one is written; if not, someone measured otherwise (with
the frame, without it, rounded up), and the quantity is listed instead.

### Which wall is meant

People mean the wall between two rooms. A wall in the file is often longer: it goes on past them, along
other rooms or the outside, and it moves as a whole. So a wall is moved only where
that changes nothing that was not asked for:

- `toward` alone is enough for a wall between two spaces. Name both, `toward` and `awayFrom`, and
  the edit is refused when that wall is not between them.
- Where the wall borders **other rooms** too, the edit is refused, and says which. `"wholeWall": true` says
  that all of it is meant; each of the others is then in the report.
- Where it has **no space of the file** on its other side, or more than 100 mm of it have none, it is refused
  too: that is the outside, or a room nobody described. `"outerWall": true` says that the
  outline of the building is to change.

A part of a wall is moved only after the wall is cut there: [`SplitWall`](#cutting-a-wall) makes the part a wall of its own.

### Cutting a wall

`SplitWall` takes `wall` and `atMm`, the distance from the start of the wall to the cut: the end met
first along the x axis of its placement (along its y axis for a wall that runs across it). The part at
the start keeps the identity of the wall. The rest is a new wall made from it, with an identity of its own
(made from the file and the edit, so the same edit gives the same file), the same type, material,
properties and place in the building. Each window and door goes with its hole to the part it stands in.

It is refused where a part would be less than 100 mm long, where a hole is cut by the cut, and where the
wall is not one plain box (as for `MoveWall`). Nothing moves: a wall that runs past two rooms is cut where
the rooms end, and then a part can be moved with `MoveWall`. What the wall's drawing shares with others
is copied first.

### Moving a stretch of a wall

`MoveWall` with `"stretchOnly": true` moves only the stretch of the wall that borders the room it goes
`toward`, where the wall runs past other rooms. It is the cut of `SplitWall` and the move of `MoveWall`
(with `wholeWall` for the stretch) made together, so that nothing is left half done:

1. The stretch is where the room's side begins and ends along the wall; where `awayFrom` is given too, it is the border the two rooms share. A room whose side runs past the stretch (the big room beside two small ones) has corners added to its outline where the stretch begins and ends, so that only the part along the stretch moves; this is made for outlines drawn as a polyline (or an indexed polyline), and for a room drawn as a rectangle, which is then drawn as the polygon it is (a profile of its own in the place of the rectangle). A room under a clip, a roof that slopes over it (`IfcBooleanClippingResult` over its extrusion), moves its outline in the extrusion below the clip: the clip stays where it is, and the volumes that were written for the room are told, not changed, since the clip takes from it. Where a wall stands across at
   an end, it stays where it is, with its foot: the cut is made where the room's side ends (at the near face of
   that wall), and a room that takes the stretch does not take the foot of the wall across, so that no two
   rooms touch after the move that did not touch before. Where the stretch reaches an end of the wall there is
   no cut there.
2. The wall is cut once or twice, as `SplitWall` does, and the part in the middle of the cuts is moved.
3. The wall in line with the stretch, where it was cut, stays. The two meet at a step, and still touch as long
   as the stretch moves by no more than the wall is thick. Farther, there is a gap between them at the cut.
   A wall across there closes it where it spans the gap (the wall across of step 1, on the side the stretch
   moves toward, or the foot of one at the end of the stretch). Where none does, the wall in line is cut at the thickness of the wall from the
   cut, and that piece is made wider across, on the side of the stretch, to meet it: a short piece of the wall,
   with the type, material and place of the wall, and a body as wide as the move. It is as long as the wall is thick, or shorter where a window or door of the wall in line begins nearer to the cut (it must be at least 100 mm long: else the move is refused, saying which). It is told in the report as a
   second part of the wall in line, and its body is the box that closes the gap.

Everything else is as for `MoveWall`: the rooms that change besides the two named are refused unless
`awayFrom` or the options say they are meant, and a wall that is not one plain box is refused. A window or
door goes with the stretch it is in; a cut across one is refused (it is `SplitWall`'s refusal).

### Floors, ceilings and roof plates

Many files draw them room by room. One that ends at the wall ends at it again, wherever the wall
goes: at its face, or somewhere under it. It follows when all of this holds; else it stays and is listed, with
the first of these that does not:

1. It is a slab, a roof or a covering, drawn as one plain extrusion that lies flat, with sides along the wall and at
   right angles to it, and it touches the wall's height.
2. The edge is within the wall, or at most 30 mm beside it, and goes no farther than the wall and the walls it
   ends at.
3. Nothing that stays has a side at that edge or stands along it: a wall of the storey above or below, a room
   there.
4. The file does not say otherwise: it is no part of a stair, and is not said to cover, bound or be in a
   space that is not beside the wall.
5. A hole in it is not where the edge goes, and at least 100 mm of it are left.

So geometry finds what follows, and what the file says can only stop it: a relation that is missing, as most are, stops nothing.

### What is beside, under and on it

**Everything whose body touches the place that changed, and was not changed, is in the report**, with one exception
below. For a wall, that is the place where it was, where it is, and all between; where the walls that end at
it, the rooms and the floors became larger or smaller; for a window or a door, the part of the hole that is new or
closed now. Touching is 5 mm; before a hole, whatever stands less than 100 mm in front of it counts too.

The exception is what **goes on past the place and is the same all along it**, in the direction of the move: a floor slab
under both rooms, a beam across the wall, the wall it ends at. The wall slides along it, and
they meet as before. As soon as such a thing has an edge, an end, a corner or a hole there, or a side that runs along the
wall, it is listed. So a slab that goes through is not listed at every move, and one that ends under the wall is, or follows.

The reason says what is wrong: *it stands where the wall is now*, *it was in the wall, which has moved
away*, *it lies on the wall that moved*. Where a body is no plain extrusion (faces, curves, cuts), only how far
it reaches is known, never less than it does: it may be listed though it touches nothing, and the reason says so. Where not even that is
known, the box the file gives serves; without one it is listed as not measured, when it is on the
same storey, the next above, or none that the file names.

Not looked for, so not in the report:

- what does not touch: the wall of the storey above that stood in line, with a slab between; whether
  a beam or a slab still bears what it bore;
- the space that a door swings through;
- things without a body: rooms' labels, dimensions, grids and other drawings in plan of things that did not
  change, and a stair or a railing of which the file only says that it is there.

### The use of a space

`UseSpace` writes the use to the space's `ObjectType`. Many programs keep it in a property of their own as well, or only there, and
read that first: then the old use wins for them. The report lists each property that still says the old
use, and each whose name suggests a use (*kind*, *function*, *category*), with the words to put into the
edit: `"property": "Rooms.Kind"`. Name it, and both are changed.

### Drawings with no number for their size

The holes of windows are boxes in nearly every file. The windows and doors in them often are not: a
frame, a sash, a pane, a handle, drawn once and shared by all of a type. No number in there is *the width*.
Such an edit is refused, unless `drawing` says what to do:

- `"Stretch"`: the shared drawing is stretched where this one window uses it
  (`IfcCartesianTransformationOperator3DnonUniform`), so it fills its new hole exactly.
  Its frame is stretched too: 25% wider for a window 25% wider.
- `"Leave"`: the drawing keeps its old size, and the report says so. For programs that
  read `OverallWidth` and draw windows themselves.

That refusal is a question, and says what may answer it as data, so that nobody reads it from the
words: a refusal has `choices`, a list of `{field, values}` (`{"field": "drawing", "values": ["Stretch",
"Leave"]}`; only `"Leave"` where the drawing cannot be stretched). In Rust it is `Refused::choices`; in
Python, `qedra_ifc.Refused.choices`, a list of `Choice(field, values)`. A refusal that is no question has
none.

## The report

```json
{
  "format": "qedra.ifc.report.v1",
  "version": "IFC4",
  "done": [ { "said": "the window 'Window 1' (#143) made wider by 300 mm", "number": "#143", "globalId": "2WIH…",
              "oldFacts": [ { "name": "width in mm", "value": "1200" } ], "newFacts": [ { "name": "width in mm", "value": "1500" } ] } ],
  "changed": [ { "number": "#127", "oldText": "#127=IFCRECTANGLEPROFILEDEF(.AREA.,$,#126,1400.,1200.);", "newText": "…" } ],
  "added": [ { "number": "#267", "text": "…", "copyOf": "#121" } ],
  "uncertain": [ { "number": "#114", "type": "IFCWINDOWTYPE", "globalId": "0Yq…", "name": "1200 x 1400", "why": "the type of the window …" } ],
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

- an opening that is no upright box, or is drawn as several bodies that are not one box: a boundary
  representation (`IfcFacetedBrep`), a tessellation, a clipped body, an arc. Several bodies are one box
  where they are rectangles on the same axes, the same along width and height, that touch or overlap along
  the depth (the same rectangle extruded from one plane each way, as ArchiCAD draws a hole): the change is
  made to each of them;
- a size the wall has no room for: past its end or its top, into another of its holes, or into a wall that meets it
  there from inside a room;
- a window in no opening, an opening with two things in it, a hole in a roof or a floor that is not
  upright;
- a wall to be moved that is not one plain box, or that a slanted wall meets; a room beside it that is not one plain body or has a side
  aslant to it; a wall that would run into another, no longer reach the one it ends at, or end in a window of it;
- a wall that borders other rooms than the two, or the outside, when [that is not said to be meant](#which-wall-is-meant);
- a door whose file says nothing of how it opens, in IFC2X3;
- a name that fits nothing, or two things.

To measure *whether there is room*, the wall itself has to be a plain or clipped extrusion. When it
is not, the edit is made and the wall is listed as uncertain. A wall along the whole of its wall, a lining, does not stop a window: it
is listed.

After each edit the hole, the wall, the rooms and the floors are measured again in the new file, by the same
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
computes are those asked for, that everything whose mesh touches the place that changed was changed or is in the
report, that the GlobalIds are those of before, and that the opposite edit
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

A file is read whole, once for each edit and once after it. 13 MB take half a second to a
second and some 100 MB of memory. The figures are in [the results](../benchmarks/ifc.md).

A file in another encoding than UTF-8 (IFC asks for ASCII; some programs write Latin 1) is kept byte for byte
too. New texts are written in IFC's own escapes (`Caff\X2\00E8\X0\`).
IFC-XML, zipped files (`.ifcZIP`) and files with several data sections are not read.

## How it is made

The format is described, not programmed: a [metamodel](own-cartridge.md) of forty kinds of records, a grammar of STEP
files, and a grammar of each version's records. qed's reader of such formats
([`qedra-records`](own-cartridge.md#reading-a-file)) reads and edits a file by them, one record at a
time, and keeps every kind nobody described as it is written. What the edits do to a building is code: some four
thousand lines, the geometry they need included. It is not a general library of
geometry on purpose: only shapes whose size *is* a number in the file are changed.

The descriptions are our own. IFC is [buildingSMART International's](https://technical.buildingsmart.org/standards/ifc/),
whose specification is the reference; *IFC* and *buildingSMART* are their trademarks, and they have no part in this package.
