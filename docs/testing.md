# Testing

Run everything with `cargo test --workspace && (cd lean && lake build) && scripts/check-ir-agreement.sh`.

| Kind | Where | What it guarantees |
| --- | --- | --- |
| Unit tests | `crates/*/src` | Names, articles, the emitter |
| Language tests | `crates/model/tests/tuml.rs` | Parse, canonical printing, round trip, error messages and positions |
| Fixtures | `model/fixtures/*.ir.json`, `crates/model/tests/fixtures.rs` | IR decodes and is canonical; `shop.tuml` parses to its fixture |
| Documentation tests | `crates/model/tests/docs.rs` | Every ```` ```tuml ```` example in the docs and README parses and is canonical |
| Cross-language | `scripts/check-ir-agreement.sh` | Rust and Lean encode the IR identically |
| Proofs | `lean/`, `lake build` | Checks match their specifications; `sorry` fails the build |
| Coverage | `scripts/coverage.py`, `model/self/coverage.measure`, the `coverage` job of CI | Lines of the Rust workspace that a test reaches, per crate (tests apart): a crate may not fall below its floor |
| CI | `.github/workflows/ci.yml` | All of the above, plus format, clippy and schema drift |

## Code coverage (step 65j)

The `coverage` job of CI runs the Rust tests instrumented (`cargo llvm-cov`), then the
proofs of agreement (`scripts/check-agreement.sh`: CBMC, Yosys and z3 run on
the instrumented `qed`), whose code no unit test reaches, then the gates that only run qed
(`scripts/check-qed-gates.sh`: formats, grammars, generated documents, the
architecture baseline); `scripts/coverage.py` reads the result: lines and lines reached per crate, the
files with the most lines no test reaches, and the change since the floor in
`model/self/coverage.measure`. A crate whose share falls by more than 0.3
points below its floor fails; a change that has to lower a floor writes it
again (`scripts/coverage.py COVERAGE.json --bless`), so the diff shows it to the
reviewer. A number is never the aim: the list of what is not reached says where a
test is missing or the code is not needed.

Planned:
- property-based round-trip tests (random IR, then print, then parse)
- grammar conformance (random sentences from the EBNF)
- fuzzing the parser
- golden tests for every cartridge: the committed `generated/` output is
  regenerated in CI (`qed gen ... --check`)
- every model's generated Rust is rustfmt-clean (`crates/cartridges/rust-axum/tests`),
  compiles and passes clippy (`scripts/check-generated-services.sh`)
- end to end: the shop service runs with Docker Compose and its API behaves
  as the model says (`scripts/e2e-local.sh`)
- embedded C: the generated code compiles under strict warnings, a hand-written
  C program checks the pump's behaviour, and cppcheck's MISRA C:2012 checker
  finds nothing beyond the documented deviations (`scripts/check-embedded.sh`);
  unsafe models are refused (`crates/cartridges/c-embedded/tests`)
- hardware: the generated SystemVerilog lints without warnings (Verilator
  `-Wall`), a hand-written testbench simulates the pump with assertions
  enabled, and Yosys synthesises it (`scripts/check-hardware.sh`); its
  ranges, rules, encodings and casts are proved by k-induction and every
  transition is covered, with a mutation that must make the proof fail
  (`scripts/check-formal.sh`)
- `no_std` Rust: rustfmt, `clippy::pedantic`, a hand-written behaviour test
  with a random walk over all events, and a Cortex-M build
  (`scripts/check-embedded.sh`)
- WebAssembly: the component builds for `wasm32-wasip2` and a wasmtime host
  with an empty linker runs the pump scenarios through the WIT interface
  (`scripts/check-wasm.sh`)
- target models: canonical form, the grammar, Rust/Lean JSON agreement, the
  target gate on every model and golden diagnostics for a broken one
  (`model/fixtures/targets/`), and byte-identical cartridge output
- the self-hosting fixed point
- housekeeping: no source file above 1000 lines (`scripts/check-file-sizes.py`,
  exceptions with a ceiling in `scripts/file-sizes.allow`), changelog
  fragments well formed (`scripts/changelog.py --check`), published schemas
  up to date (`qed schema --dir docs/reference --check`)
