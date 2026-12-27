# Hardware targets

The `hardware` profile turns a model into synthesisable SystemVerilog for an
FPGA or an ASIC. It is the same language and the same gate as for
[embedded C](embedded.md): the infusion pump of `model/domain/pump.tuml`
becomes firmware with one command and a circuit with another.

```sh
qed check model/domain/pump.tuml
qed gen hardware --model model/domain/pump.tuml
# writes generated/hardware/pump/verilog/pump_pkg.sv and pump.sv
```

## From the model to registers

- A package, `pump_pkg`, holds the enumerations: the model's own (`alarm_t`),
  the states of each state machine (`pump_therapy_t`), the events of each
  class (`pump_event_t`) and the result of an event (`pump_status_t`).
- Each class becomes a module with one register per attribute, exactly as
  wide as its range needs: `rate: integer from 0 to 1200` is
  `logic [10:0]`; a range with negative values gives a signed register
  (`from negative 40 to 125` is `logic signed [7:0]`). Booleans are one bit.
- Reset (synchronous, active high) loads the initial values and the initial
  state. Every attribute without an initial value is refused, so a register
  is never undefined after reset.
- One event per clock cycle, chosen by the `ev` input (`PUMP_EV_NONE` when
  there is none). Each parameter is a signed 32-bit input named
  `<event>_<parameter>` (`tick_dose`), checked against its range.
- The `status` output gives the result of the last event: `PUMP_OK`,
  `PUMP_OUT_OF_RANGE`, `PUMP_NOT_ALLOWED`, `PUMP_REFUSED` or
  `PUMP_RULE_BROKEN`. On any result but `PUMP_OK`, no register changes.

```systemverilog
pump_pkg::PUMP_EV_TICK: begin
    if ((tick_dose < 32'sd1) || (tick_dose > 32'sd100)) begin
        status_d = pump_pkg::PUMP_OUT_OF_RANGE;
    end else if ((therapy == pump_pkg::PUMP_THERAPY_RUNNING) && (($signed(32'(remaining)) > 32'sd100) && ...)) begin
        // Pump.Therapy[Running->Running on tick]
        remaining_d = 13'($signed(32'(remaining)) - tick_dose);
```

The next values are computed in 32-bit signed arithmetic and truncated to the
register width. Both steps are safe because the gate proved them: no
calculation overflows 32 bits (`R.Overflow`), and every value set fits its
range, hence its register (`R.EffectRange`). Package names are qualified
(`pump_pkg::PUMP_OK`) rather than imported, because some synthesis tools do
not support imports.

## Lists

SystemVerilog has no loop that synthesises into one clock cycle over data of
varying length, so the hardware target model unrolls lists
(`Emulated: lists unrolled` in
[`model/targets/systemverilog.tuml`](../../model/targets/systemverilog.tuml)).
A list of at most N is N registers and a count. `model/domain/sampler.tuml`
keeps a window of at most 8 readings:

```systemverilog
output logic [3:0] readings_count, // the number of the readings (from 0 to 8)
output logic [9:0] readings_0, // position 0 of the readings, held when the count is above 0 (from 0 to 1000)
...
output logic [9:0] readings_7, // ...
```

- `the sum of the readings` adds the positions that are held:
  `((32'sd0 < $signed(32'(readings_count))) ? $signed(32'(readings_0)) : 32'sd0) + ...`.
- `there is a reading of the readings such that ...` is an `or` over the
  positions, each guarded by the count; `for each ...` an `and`.
- `add the value to the readings` writes the position equal to the count,
  then the count plus one; `clear the readings` writes a count of 0.
- A position's range is checked only while it is held.
- A query of a list is a mask output with one bit per position, computed in
  the same cycle from the registers, and its parameters are inputs. The
  `_out_of_range` output says a parameter is outside its range, and then no
  bit is set:

```systemverilog
input  logic signed [31:0] high_readings_floor, // floor of the query `high readings`, from 0 to 1000
output logic [7:0] high_readings, // query `high readings`: bit i is set when position i of the readings is selected
output logic high_readings_out_of_range,
```

The rewrite is the same for every printer that asks for it
(`qed_cartridge_api::rewrite`); the SystemVerilog printer only spells
counts, positions and choices. The gate's proofs carry over: `R.ListFull`
shows there is room before an addition, so the count never passes N, and
`R.Aggregate` bounds the sum. The cast of each stored value is checked by
the formal proofs, as for attributes.

## Assertions

Ranges and rules also become SystemVerilog assertions, outside synthesis
(`` `ifndef SYNTHESIS ``), checked in every cycle after reset:

```systemverilog
// Pump.neverMoreThanProgrammed: rule "never more than programmed"
rule_never_more_than_programmed: assert property (@(posedge clk) disable iff (rst) (...));
```

The gate proves these properties for the model; the assertions check them on
the design itself, in simulation.

## Formal proofs

The design is also proved, for every input sequence of any length, not only
for the scenarios of a testbench. A formal section (`` `ifdef FORMAL ``, never
synthesised nor simulated) states, from reset:

- **invariants**: every range and rule holds in every cycle, and every
  enumerated register (the alarm, the state, the status) holds a declared
  value;
- **lossless casts**: wherever a computed value is narrowed to its register,
  the 32-bit value and the register agree. This is the gate's `R.EffectRange`
  proof, checked on the hardware: the truncation in `13'(...)` never loses a
  bit. The transactional rollback cannot hide a wrap here, because the check
  is made where the value is computed;
- **what each event does**: for every event, register and argument, the
  transition that applies (its state, its condition, and none of the
  conditions tried before it), the value it gives each register, and every
  other register unchanged; the status of an event out of range, refused
  or not allowed, which changes nothing; and with no event, nothing changes.
  These are written from the procedure, apart from the logic that does it.
  Where the class has a rule on a list, the assertions let a broken rule
  take the event back, and still check what it computed (`f_next_…`, the
  values before that);
- **queries**: each bit of the mask;
- **covers**: every transition can happen and is kept (no rule undoes it),
  the hardware counterpart of the gate's reachability rule.

```systemverilog
remaining_d = 13'($signed(32'(remaining)) - tick_dose);
`ifdef FORMAL
if (!rst) assert ($signed(32'(remaining_d)) == ($signed(32'(remaining)) - tick_dose)); // the value fits remaining
`endif
```

`scripts/check-formal.sh` proves them with Yosys and `yosys-smtbmc` (the
engine SymbiYosys drives) and an SMT solver (z3 by default,
`QED_SMT_SOLVER`): the base case from reset, then k-induction, which makes the
proof hold for runs of any length, then the covers. For the pump, the 157
assertions are proved by induction (they are 1-inductive: one step from any
registers that keep them), and the 14 transitions are reached
within 30 cycles (the deepest is the ninth alarm, which puts the pump out of
service).

The script ends with a self-test: it weakens the condition of a tick (only 50
left instead of more than 100), and the proof must fail. It does, on the
lossless cast of `remaining`, which the rollback would otherwise have hidden.
One fault shows only that the proof is not empty. `qed-bench proofs --target
hardware` makes 323 of them in the logic of the pump and the sampler, of every kind, and
the proof finds each one that changes what the circuit does
([Faults and proofs](../benchmarks/proofs.md)).

**What the proofs do not say.** The assertions are about the next value of
each register (`rate_d`); that the clock then loads it is one line a
register, checked in simulation, as are the values after reset beyond the
ranges and the rules. A rule left out of the check that takes a broken event
back is found only where some event can break it. And the assertions come from the same
printer as the logic. `qed agree` proves the registers themselves, after the
clock and after a reset, against the model, and so that the circuit does what the C
does ([The C and the circuit do the same](agreement.md)).

## Checks

`scripts/check-formal.sh`, run in CI, proves the design (above).

`scripts/check-hardware.sh`, run in CI:

- **Verilator lint** with every warning (`--lint-only -Wall`): no warnings;
- **simulation**: hand-written testbenches, with assertions enabled
  (`crates/cartridges/verilog/tests/sv/`). The pump's runs the same scenarios
  as the embedded C test: ranges, refusals, a whole infusion, the alarm
  limit. The sampler's fills its window of eight readings, checks the sum,
  the query mask before and after the window is full, the alarm, and a
  reset that empties the list;
- **synthesis** with Yosys: no warnings. The pump synthesises to 49
  flip-flops: exactly the register widths the ranges ask for (11 + 13 + 13 +
  2 + 4 bits, plus 3 for the state and 3 for the status).

The same models are refused as for embedded C, for the same reasons: an
integer without a range, a value without an initial value, a list without a
maximum, decimals, text, references, associations and class hierarchies.
Calls to library operations are refused too (a module cannot bind them yet).
