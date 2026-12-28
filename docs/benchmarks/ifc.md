# Edits of IFC files

How the edits of `components/ifc` ([guide](../guide/ifc.md)) were tried on 2026-12-28, what the
files taught, and what an edit costs.

## Tried on

| Files | From | Written by |
| --- | --- | --- |
| 3 small flats, one a version | `components/ifc/tests/make.py` | us, in three ways of writing the same rooms |
| 2 houses with floors, ceilings, a roof, beams and furniture: room by room (IFC2X3), and slabs that go through (IFC4) | the same | us |
| 5 of a small scene (IFC2X3, IFC4, IFC4X3) and of the specification | [buildingSMART's sample files](https://github.com/buildingSMART/Sample-Test-Files), CC BY 4.0 | by hand and by tools |
| 1 wall with a window (IFC4) | [the community's sample files](https://github.com/buildingsmart-community/Community-Sample-Test-Files), CC BY 4.0 | by hand |
| *Duplex Apartment*, architecture and rooms (2.4 and 8.8 MB, IFC2X3), and *Medical-Dental Clinic* (13 MB, IFC2X3) | the same, CC BY 4.0, BSI (2020), buildingSMART International | Autodesk Revit |

The published files are fetched by commit and digest (`components/ifc/tests/samples.txt`) and never
committed. All of them are read whole; none has a record of a described kind that is not
written as its kind is.

## Judged

IfcOpenShell 0.9.0 opens each result, validates it, and measures it. For each edit it is checked that:
the records the report does not name, and the text between them, are the same bytes; the
validator finds nothing it did not find before; the hole, the window or door, the wall and the rooms
have the volume and the place asked for, and their neighbours those of before; [everything that touches the
place that changed](#what-touches-the-place) is changed or in the report; the GlobalIds are those of before and the ones
reported; the opposite edit gives the old sizes back.

| Edit | On our files | On published files | Not as asked |
| --- | --- | --- | --- |
| rename a space | 10 | 25 | 0 |
| say its use | 10 | 25 | 0 |
| widen or narrow a window or a door | 48 | 60 | 0 |
| raise or lower its head | 16 | 23 | 0 |
| raise a window's sill | 10 | 13 | 0 |
| change a door's swing | 5 | 11 | 0 |
| move a wall | 22 | 7 | 0 |
| **together** | **121** | **164** | **0** |

- In the large files, where the validator takes a minute, it looked at the first result of each kind of
  edit: 161 of the 285 in all. Every result was opened, measured and compared.
- Of 170 edits of a size, the wall lost exactly what the hole gained in all.
- Undone by the opposite edit, 95 files were the first file again byte for byte, and one the same but for how its numbers
  are written. The other 74, whose edit had copied something shared, had the old sizes, with
  the copies still there.
- Refused in the clinic: every size of one door, which is as wide as the short piece of wall it is
  in, so that the wall does not tell the width of the hole from its depth. In the apartment, nine sizes of windows and
  doors at a corner: the larger hole would reach the wall that meets theirs there.

Of the walls of the apartment, few can be moved: a
room whose side goes on past the end of the wall, a stair or a hallway drawn by its faces beside it, a
lining along it. In the clinic one could, of the two
walls that the judge gets to before it stops (600 pairs of a wall and a space); in the apartment six of thirty. Each is refused by its reason; none is moved in part.
Every one of the seven moved borders the outside or more than two rooms, and is refused until
that is said to be meant.

### What touches the place

A user found on 2026-12-28 that `MoveWall` left floors, ceilings, beams and stairs where they were and said nothing. The
judge of then did not see it: it asked whether what the report says is true, and never what it leaves out. It
now looks for itself. It takes IfcOpenShell's triangles of everything in the file, and the place that changed from the meshes
of the wall, the rooms and the holes before and after; what has a face there that does not run along the way of the change
is touched, and has to be changed or told. For a wall moved by 80 mm, with the program before and after:

| File | Wall | Touched and not changed | Told before | Told now | Followed now, floors and ceilings |
| --- | --- | --- | --- | --- | --- |
| rooms | South | 15 before, 6 now | 0 | 7 | 9 |
| rooms | North | 11, 2 | 0 | 3 | 9 |
| rooms | West | 6, 4 | 0 | 4 | 2 |
| rooms | East | 6, 4 | 0 | 4 | 2 |
| rooms | Middle | 13, 4 | 0 | 5 | 9 |
| slab | South | 7, 5 | 0 | 6 | 2 |
| slab | West, East | 5 each | 0 | 5 each | 0 |
| slab | Middle | 6 | (refused) | 6 | 0 |
| duplex | ground floor, first | 18 | 0 | 19 | 0 |
| duplex | ground floor, second | 17 | 0 | 20 | 0 |
| duplex | four of the roof | 7, 8, 7, 7 | 0 | 7, 9, 8, 9 | 0 |
| clinic | a partition of a corridor | 13 | (refused) | 26 | 0 |

Where two numbers stand, the first is before, when nothing followed. *Told* counts things with a body, once each, but for
the rooms that were changed, which the program of before told every time without a reason; the spaces that the wall borders besides the two named are among them (13 of the
26 in the clinic, whose other 13 are a door and twelve ceilings). The slab's house shows
the rule: a slab under both rooms follows or is told when the outer wall at its edge moves, and is neither when the
wall between the rooms does. At the holes of windows and doors, 69 things were touched in 170 edits, none was told before, and all are.

The apartment's 18 at the first wall are three foundations, four walls above, seven floors, two beams, a ceiling and a
bed. None of these floors follows: six are said to bound a room that is not beside the wall, and one ends at a
foundation that stays. No floor or ceiling of the published files did; those of our house and of ink's do.

A house written by ink, our first user, was tried too, and is not kept here. Its roof is room by room, to the
middle of the walls. Of its 29 walls three can be moved, since the others meet each other in steps or are
longer or shorter than the rooms beside them. For these three all roof plates follow, the slab on the ground stays
right or is told, and the beams and columns in the walls, which do not follow, are told: 7 to 9 things each.

`scripts/check-ifc.sh outside` repeats it, in CI too with fewer things of each file; the clinic only
with `LARGE=1`.

## What the files taught

- **Shared numbers are the rule.** In the clinic 5,324 records refer to one set of axes, and one record puts
  1,656 shared drawings in their places. An editor that changes a record where it
  finds it changes the house.
- **Nobody's window is a box.** All 350 windows and doors of the two Revit files are drawn by a shape
  that their type shares. Their holes are boxes, but for the skylights in the roof. So the question what to do with the drawing is asked of
  nearly every real file.
- **A placement places one thing in IFC2X3**, by an inverse attribute that nothing in the records shows. A
  first version gave a moved wall, its hole and its door one new placement; only the validator objected.
  Our own test file had the same mistake.
- **Texts are read differently.** A path that ends in `\S\'` is, by the standard, a text that is not closed there; IfcOpenShell
  refuses a file with a lone backslash that no escape begins. Such texts are read here as the standard has them, or kept as they are.
- **Numbers come with noise** (`4.834999999999997` for a width whose hole is `4.834999999999996`), so sizes are
  compared with a tolerance, and changed by adding, never by writing the size meant.

## Cost

Instructions counted by valgrind on the release build, the most memory held, and the CPU time on a shared
machine, to read as a size only.

| File | MB | Records | Work | Million instructions | Most memory (MB) | CPU (s) |
| --- | --- | --- | --- | --- | --- | --- |
| Duplex, architecture | 2.4 | 38,898 | look | 645 | 12 | 0.05 |
| | | | rename a space | 1,024 | 23 | 0.10 |
| | | | widen a window | 1,850 | 23 | 0.17 |
| | | | move a wall | 1,997 | 23 | 0.20 |
| Duplex, rooms | 8.8 | 155,212 | look | 1,834 | 34 | 0.17 |
| | | | rename a space | 3,820 | 71 | 0.36 |
| Clinic | 13.0 | 209,259 | look | 4,524 | 44 | 0.47 |
| | | | rename a space | 5,540 | 98 | 0.54 |
| | | | widen a window | 11,235 | 104 | 1.09 |

The file is read before the edit and again after it. Every further edit in the same call
costs one more reading. An edit of a size or a place also looks at how far every other thing of the building reaches: as much
work again (widening a window took 1,057 and 5,640 million instructions before it did).
