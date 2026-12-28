# Edits of IFC files

How the edits of `components/ifc` ([guide](../guide/ifc.md)) were tried on 2026-12-28, what the
files taught, and what an edit costs.

## Tried on

| Files | From | Written by |
| --- | --- | --- |
| 3 small flats, one a version | `components/ifc/tests/make.py` | us, in three ways of writing the same rooms |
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
have the volume and the place asked for, and their neighbours those of before; the GlobalIds are those of before and the ones
reported; the opposite edit gives the old sizes back.

RESULTS

Of the walls of the apartment, few can be moved: a
room whose side goes on past the end of the wall, a stair or a hallway drawn by its faces beside it, a
lining along it. Each is refused by its reason; none is moved in part.

`scripts/check-ifc.sh outside` repeats all of it but the clinic's larger numbers, in CI too.

## What the files taught

- **Shared numbers are the rule.** In the clinic one number `0.0` serves 5,324 placements and one placing of a
  drawing 1,656 windows, doors and pieces of furniture. An editor that changes a record where it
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
| | | | widen a window | 1,061 | 23 | 0.10 |
| Duplex, rooms | 8.8 | 155,212 | look | 1,834 | 34 | 0.17 |
| | | | rename a space | 3,820 | 71 | 0.36 |
| Clinic | 13.0 | 209,259 | look | 4,524 | 44 | 0.47 |
| | | | rename a space | 5,540 | 98 | 0.54 |
| | | | widen a window | 5,659 | 99 | 0.56 |

The file is read before the edit and again after it, which is most of the work. Every further edit in the same call
costs one more reading.
