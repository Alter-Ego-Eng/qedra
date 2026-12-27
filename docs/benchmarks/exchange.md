# Data files read and edited by their grammar

What `qed read` and `qed edit` cost ([guide](../guide/own-cartridge.md#reading-a-file)),
measured on 2026-12-27 on exchange files in the format of `examples/exchange`. Half of the
records are of kinds the metamodel does not describe; most name one or more others.
`scripts/measure-exchange.sh 1 10 50` makes the files and the figures: instructions counted
by valgrind on the release build, the most memory held, and the CPU time on a shared
machine, to read as a size only.

| MB | Work | Million instructions | Instructions per byte | Most memory (MB) | CPU (s) |
| --- | --- | --- | --- | --- | --- |
| 1 | read, positions only | 437 | 437 | 14 | 0.04 |
| 1 | read into JSON | 855 | 855 | 14 | 0.09 |
| 1 | read one record and who refers to it | 287 | 287 | 15 | 0.03 |
| 1 | edit three records | 554 | 554 | 17 | 0.05 |
| 10 | read, positions only | 4090 | 409 | 31 | 0.36 |
| 10 | read into JSON | 8004 | 800 | 31 | 1.38 |
| 10 | read one record and who refers to it | 2669 | 266 | 32 | 0.23 |
| 10 | edit three records | 5165 | 516 | 49 | 0.47 |
| 50 | read, positions only | 20122 | 402 | 108 | 1.83 |
| 50 | read into JSON | 39206 | 784 | 108 | 3.81 |
| 50 | read one record and who refers to it | 12672 | 253 | 107 | 1.20 |
| 50 | edit three records | 25586 | 511 | 188 | 2.35 |

- The work grows as the text does: 250 instructions a byte to know every record, its
  place and its references, some 800 to write all of it as JSON. At 50 MB that is one
  to four seconds.
- The memory is the text twice (the file and its index) and what is written: 108 MB for 50 MB,
  188 MB for an edit, which holds the new text beside the old. A file of 4 GB is
  the most there is a place for; a text of the library, 64 MB.
- A grammar and its metamodel are checked each time the command runs: 0.13 s of CPU for 30 kinds
  of records of 12 attributes, 21 s for 300, of which 17 are the Lean gate on the grammar,
  whose work grows with the square of its rules. Describe the kinds you use, and leave the others to the last
  alternative; the library checks once for a workspace.

## A cartridge kept outside qed

What reading and checking the parts at each run costs, on the largest cartridge there is:
the transformation and the grammar of `c-embedded`, as built into qed and as kept outside it by a profile. The files
are the same byte for byte (a test, `crates/core/tests/outside.rs`). Million instructions of
`qed gen`, the gate's own process apart:

| Model | The model alone | Built in | Kept outside |
| --- | --- | --- | --- |
| `pump` | 19 | 307 | 1,889 |
| `probe` | 18 | 252 | 1,829 |

Making and printing cost the same: both interpret the same transformation with the same grammar.
The rest, 1,600 million, reads and checks 1,400 lines of parts, whatever the model. Before the check of a grammar stopped looking through all its rules
for each one, and a grammar that prints two files was checked twice, it was 4,300.
