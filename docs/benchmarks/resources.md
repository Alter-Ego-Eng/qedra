# Resources of the generated code

The code qed generates must use no more than the model needs: memory, code
size, stack, hardware area. `scripts/measure-resources.sh` measures, for each
embedded model, how close the generated C and SystemVerilog come to the least
the model needs (results: `results/resources.json`; CI puts the table in the
job summary on every push):

- **least bits**: what the state must hold at least: each ranged integer in
  exactly the bits of its range, each enumeration and the current state in
  the bits of their number of values, each list its values and its count;
- **least bytes**: the same with each value in the smallest whole number of
  bytes (what a processor reads without shifting and masking);
- the **C state** and the **no_std Rust state** on the target, a Cortex-M4
  (`arm-none-eabi-gcc -Os`; `size_of`, `opt-level = "s"`), with their
  padding; the **flip-flops** of the synthesised circuit (yosys);
- the **code size** (`.text`) of the C on the host and on the Cortex-M4, and
  of the Rust on the Cortex-M4; the **deepest stack frame** of any C function
  (`-fstack-usage`); the **cells** after synthesis.

| Model | Least bits | Least bytes | C state | Rust state | Flip-flops | C `.text` host | C `.text` M4 | Rust `.text` M4 | Deepest C frame | Cells |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| pump | 46 | 9 | 10 | 10 | 49 | 1663 | 984 | 992 | 48 | 1576 |
| sampler | 120 | 25 | 26 | 26 | 113 | 1059 | 842 | 846 | 64 | 3547 |
| probe | 111 | 20 | 20 | 22 | — | 1009 | 778 | 614 | 80 | — |

(Bytes; the probe's operation is not generated for hardware. gcc 13 on
x86-64, arm-none-eabi-gcc 13, yosys 0.33. On 2026-12-12 the sampler gained a
`peak`, the largest reading of the window: 10 more bits, and on hardware its
8 readings compared in a tournament, which accounts for most of its cells. On
2026-12-14 the probe gained a `drift`, the last sample minus the first: 13 more
bits. The history below has the sizes of each time.)

**What this shows.** The C state is the least number of bytes, rounded up to
the alignment of its widest member. The circuit holds exactly the least
bits plus three: the three are the registered `status` output, the result
of the last event (five values: done, out of range, not allowed, refused,
rule broken), which is part of the interface, not of the model's state
(46 + 3 = 49 for the pump). Each integer
has the smallest fixed-width type of its range (`uint16_t` for 0 to 5000,
`int8_t` for −40 to 125), and the C members are ordered by alignment, widest
first, so the structure has no padding between them; on the Arm embedded ABI
enumerations take one byte. Ordering the members took the probe from 20 to
18 bytes and the sampler from 26 to 24, and made the code smaller (the
pump: 1767 to 1663 bytes on the host). In Rust, a list kept its count in a
`usize` (4 bytes on the Cortex-M4); it is now the smallest unsigned type that
holds the largest list's maximum (`u8` for these models): the sampler's state
went from 28 to 24 bytes, the probe's from 24 to 20. rustc orders fields
itself and stores small enumerations in a byte.

The Rust code of the list models was larger than their C because each
condition over a list (`there is a reading such that …`, `for each …`, the
range check of the elements, the sum) went through iterator adapters
(`.iter().copied().map(i32::from).any(…)`), and rustc emitted a copy of
`fold` or `try_fold` for every closure, 30 to 40 bytes each, which `opt-level
= "s"` does not inline. The list now has `any_int`, `all_int` and `sum`
written as plain `for` loops: the sampler went from 1002 to 794 bytes, the
probe from 672 to 576 (below its C, 726).

Two more changes took the sampler to 700 bytes and the probe to 524. Each
event kept its result through `commit(next)`, which took the 24-byte state
by value: a copy more at every event; it now takes a reference. And each
transition set its new state after its effects, so two transitions that
differ only in their target (`Collecting` becomes `Collecting` or `Full` on
`sample`, with the same sum and the same push) had different tails; setting
the state first makes the tails the same, and LLVM shares them (the effects
read `self`, never the new state). The same order made gcc's C larger (the
sampler 668 → 676, the pump 984 → 1012), so the C keeps its order. The
Rust keeps its checked conversions (`fit`) where the C casts a value the gate
proved in range: a defect in the generator or the gate is then refused, not
silently truncated.

The probe's Rust state is 20 bytes, 2 more than the least: its list of five
`u16` keeps its count in the same struct (10 + 1 bytes, padded to 12), where
the C stores the count with the other one-byte fields.

## Services

The end-to-end check of the generated shop (`scripts/e2e-local.sh`, CI job
`services`) also reports, with `QED_RESOURCES=FILE`, the image size of the
service (a release build on a distroless base), its memory after the checks
and after a load, and the latency (p50, p95, p99) of a health check, an
insert and a list through the API, one client, 300 requests each
(`scripts/measure_service.py`). CI puts it in the job summary.

## Next

- The rest of the gap between the sampler's Rust and its C (700 against 668
  bytes), and the probe's 2 bytes of padding.
- Comparison with C written by hand, and by an LLM, from the same
  requirements (`docs/benchmarks/plan.md`).
