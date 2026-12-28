//! The `c-embedded` cartridge: the generated C compiles without a warning
//! under strict flags and behaves as the model says (a hand-written test
//! program), output is deterministic, and what it cannot generate safely is
//! refused with the element at fault.

use std::path::{Path, PathBuf};
use std::process::Command;

use qed_cartridge_api::{Cartridge, CartridgeError, Emitter, Input};
use qed_cartridge_c_embedded::CEmbedded;

fn root() -> &'static Path {
    Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../.."))
}

fn generate_text(text: &str) -> Result<Emitter, CartridgeError> {
    generate_model(&qed_model::tuml::parse(text).unwrap())
}

fn generate_model(model: &qed_model::ir::Model) -> Result<Emitter, CartridgeError> {
    let mut out = Emitter::default();
    CEmbedded.generate(
        &Input {
            used: &[],
            model,
            profile: "embedded",
            platform: None,
            cartridges: &["c-embedded".to_string()],
            settings: None,
        },
        &mut out,
    )?;
    Ok(out)
}

fn generate(path: &str) -> Emitter {
    generate_text(&std::fs::read_to_string(root().join(path)).unwrap()).unwrap()
}

/// The warnings the generated code must not trigger.
const FLAGS: &[&str] = &[
    "-std=c11",
    "-Wall",
    "-Wextra",
    "-Wpedantic",
    "-Wconversion",
    "-Wsign-conversion",
    "-Wshadow",
    "-Wcast-qual",
    "-Wstrict-prototypes",
    "-Wmissing-prototypes",
    "-Wundef",
    "-Werror",
];

fn has_gcc() -> bool {
    Command::new("gcc").arg("--version").output().is_ok()
}

fn write_out(out: &Emitter, dir: &Path) {
    std::fs::create_dir_all(dir).unwrap();
    for (name, text) in out.files() {
        std::fs::write(dir.join(name), text).unwrap();
    }
}

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("qed-c-embedded-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    dir
}

#[test]
fn pump_compiles_cleanly_and_behaves_as_modelled() {
    if !has_gcc() {
        eprintln!("gcc not found: skipping the C build");
        return;
    }
    let dir = scratch("pump");
    write_out(&generate("model/domain/pump.tuml"), &dir);
    let test = root().join("crates/cartridges/c-embedded/tests/c/pump_test.c");
    let exe = dir.join("pump_test");
    for opt in ["-O0", "-O2"] {
        let status = Command::new("gcc")
            .args(FLAGS)
            .arg(opt)
            .arg("-I")
            .arg(&dir)
            .arg(dir.join("pump.c"))
            .arg(&test)
            .arg("-o")
            .arg(&exe)
            .status()
            .unwrap();
        assert!(
            status.success(),
            "the generated C does not compile cleanly ({opt})"
        );
        let run = Command::new(&exe).output().unwrap();
        assert!(
            run.status.success(),
            "the pump test fails ({opt}):\n{}",
            String::from_utf8_lossy(&run.stdout)
        );
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn output_is_deterministic_and_committed() {
    let a = generate("model/domain/pump.tuml");
    let b = generate("model/domain/pump.tuml");
    assert_eq!(a.files(), b.files());
    for (name, text) in a.files() {
        let committed =
            std::fs::read_to_string(root().join("generated/embedded/pump/c-embedded").join(name))
                .unwrap();
        assert_eq!(
            &committed, text,
            "generated/embedded/pump/c-embedded/{name} is stale: run `qed gen embedded --model model/domain/pump.tuml`"
        );
    }
}

#[test]
fn storage_types_come_from_the_ranges() {
    let out = generate_text(
        "Model Probe, version 1.\n\nA Probe has:\n  - small: integer from 0 to 255, initially 0\n  - medium: integer from 0 to 256, initially 0\n  - signed: integer from negative 128 to 127, initially 0\n  - wide: integer from negative 40000 to 40000, initially 0\n  - huge: integer from 0 to 70000, initially 0\n  - ok: boolean, initially true\n",
    )
    .unwrap();
    let h = &out.files()["probe.h"];
    for field in [
        "uint8_t small;",
        "uint16_t medium;",
        "int8_t signed_;",
        "int32_t wide;",
        "uint32_t huge;",
        "bool ok;",
    ] {
        assert!(h.contains(field), "missing `{field}` in:\n{h}");
    }
}

fn refused(text: &str) -> (String, String) {
    match generate_text(text) {
        Err(CartridgeError::Unsupported { element, reason }) => (element, reason),
        other => panic!("expected a refusal, got {other:?}"),
    }
}

#[test]
fn unsafe_models_are_refused_with_the_element() {
    let head = "Model M, version 1.\n\nA Box has:\n";
    let (e, r) = refused(&format!("{head}  - count: integer, initially 0\n"));
    assert_eq!(e, "Box.count");
    assert!(r.contains("needs a range"), "{r}");

    let (e, r) = refused(&format!("{head}  - count: integer from 0 to 9\n"));
    assert_eq!(e, "Box.count");
    assert!(r.contains("initial value"), "{r}");

    let (e, r) = refused(&format!("{head}  - weight: decimal, initially 0\n"));
    assert_eq!(e, "Box.weight");
    assert!(r.contains("decimal"), "{r}");

    // Times: no clock or calendar on a fixed-size target.
    let (e, r) = refused(&format!("{head}  - opened: moment\n"));
    assert_eq!(e, "Box.opened");
    assert!(
        r.contains("is a moment or a date: C targets have no clock"),
        "{r}"
    );

    let (e, r) = refused(&format!(
        "{head}  - count: integer from 0 to 9, initially 0\n\nState machine Life for a Box:\n  - states: On (initial)\n  - on add with n (integer), On becomes On, then set the count to the n\n"
    ));
    assert_eq!(e, "Box.Life[On->On on add]");
    assert!(r.contains("parameter n needs a range"), "{r}");

    // A finder selects stored objects: a fixed-size target has none.
    let (e, r) = refused(&format!(
        "{head}  - count: integer from 0 to 9, initially 0\n\nQuery full boxes:\n  each Box such that the count is equal to 9.\n"
    ));
    assert_eq!(e, "query.fullBoxes");
    assert!(r.contains("query a list of a class instead"), "{r}");
}

/// MISRA C:2012 rule 3.1: no `//` or `/*` inside a block comment (ACSL
/// contracts are block comments). cppcheck checks it in CI; this checks it
/// without cppcheck.
#[test]
fn block_comments_hold_no_comment_markers() {
    for model in ["pump", "sampler", "probe"] {
        let out = generate(&format!("model/domain/{model}.tuml"));
        for (name, text) in out.files() {
            let mut rest = text.as_str();
            while let Some(at) = rest.find("/*") {
                let body = &rest[at + 2..];
                let end = body.find("*/").expect("a closed comment");
                let inside = &body[..end];
                assert!(
                    !inside.contains("//") && !inside.contains("/*"),
                    "{model}/{name}: a comment marker inside a block comment:\n{inside}"
                );
                rest = &body[end + 2..];
            }
        }
    }
}

/// Operations whose parameters are named like the generated code's own
/// names (`result`, `sum`, `found`): the functions, their contracts, the
/// header and the copies at a call all use `_arg`, and the C compiles.
#[test]
fn parameters_named_like_the_code_s_own_names() {
    let probe = std::fs::read_to_string(root().join("model/domain/probe.tuml")).unwrap();
    let text = probe
        .replace(
            "Operation median with values (list",
            "Operation median with result (list",
        )
        .replace(
            "A Probe has:\n",
            "Operation scaled with sum (integer from 0 to 4095) and found (integer from 0 to 10) gives integer from 0 to 4095 or refuses:
> A reading scaled down.
  - refuses if the found is equal to 0
  - the sum if the found is equal to 1
  - 0 otherwise

Operation saturated with raw (integer from 0 to 4095) and result (integer from 0 to 3) gives boolean:
> Whether a reading is at the top of the range.
  - true if the raw is greater than 4000
  - false otherwise

A Probe has:
  - clipped: boolean, initially false
    > Whether the last reading was at the top of the range.
",
        )
        .replace(
            "and set the temperature to the result of celsius with (the filtered)",
            "and set the temperature to the result of celsius with (the filtered) and set the filtered to the result of scaled with (the filtered, 1) or refuse and set the clipped to the result of saturated with (the filtered, 0)",
        );
    assert_ne!(text, probe);
    let out = generate_text(&text).unwrap_or_else(|e| panic!("{e:?}"));
    let source = out
        .files()
        .iter()
        .find(|(n, _)| n.ends_with("probe.c"))
        .map(|(_, t)| t.to_string())
        .unwrap();
    for named in [
        "requires 0 <= sum_arg <= 4095;",
        "static bool probe_saturated(int32_t raw, int32_t result_arg)",
        "int32_t median_result_arg[5];",
    ] {
        assert!(source.contains(named), "{named} is not in the source");
    }
    if !has_gcc() {
        eprintln!("gcc not found: skipping the C build");
        return;
    }
    let dir = scratch("names");
    write_out(&out, &dir);
    let status = Command::new("gcc")
        .args(FLAGS)
        .arg("-c")
        .arg(dir.join("probe.c"))
        .arg("-o")
        .arg(dir.join("probe.o"))
        .status()
        .unwrap();
    assert!(status.success(), "the generated C does not compile cleanly");
    let _ = std::fs::remove_dir_all(&dir);
}

/// A loop inside another: each has a function of its own, the inner one
/// numbered first, and the C compiles (two `there is` used to share a
/// name, so the outer function was lost).
#[test]
fn a_loop_inside_another_has_its_own_function() {
    let sampler = std::fs::read_to_string(root().join("model/domain/sampler.tuml")).unwrap();
    let text = sampler.replacen(
        "Query high readings",
        "Query isolated readings for a Sampler with gap (integer from 0 to 1000):
  each reading of the readings such that there is an other of the readings such that there is a third of the readings such that the third is greater than the other plus the gap or the reading is equal to the other.
> Nested quantifiers.

Query high readings",
        1,
    );
    assert_ne!(text, sampler);
    let out = generate_text(&text).unwrap_or_else(|e| panic!("{e:?}"));
    let source = out
        .files()
        .iter()
        .find(|(n, _)| n.ends_with("sampler.c"))
        .map(|(_, t)| t.to_string())
        .unwrap();
    for named in [
        "static bool sampler_exists_3(const sampler_t *self, int32_t gap, int32_t reading, int32_t other)",
        "static bool sampler_exists_4(const sampler_t *self, int32_t gap, int32_t reading)",
        "if (sampler_exists_4(self, gap, reading)) {",
    ] {
        assert!(source.contains(named), "{named} is not in the source");
    }
    if !has_gcc() {
        eprintln!("gcc not found: skipping the C build");
        return;
    }
    let dir = scratch("nested");
    write_out(&out, &dir);
    let status = Command::new("gcc")
        .args(FLAGS)
        .arg("-c")
        .arg(dir.join("sampler.c"))
        .arg("-o")
        .arg(dir.join("sampler.o"))
        .status()
        .unwrap();
    assert!(status.success(), "the generated C does not compile cleanly");
    let _ = std::fs::remove_dir_all(&dir);
}

/// A postcondition that restates an earlier branch's sum calls the same
/// helper function, not a copy named after the later transition.
#[test]
fn a_restated_sum_calls_the_earlier_branch_s_function() {
    let text = "Model Basket, version 1.

A Basket has:
  - items: list of at most 8 integer from 0 to 50
  - heavy: integer from 0 to 8, initially 0

State machine Filling for a Basket:
  - states: Open (initial), Closed
  - on prune with cap (integer from 0 to 400), Open becomes Open if (the sum, for each item of the items, of the item) is greater than the cap, then set the heavy to 0, afterwards the heavy is equal to 0
  - on prune with cap (integer from 0 to 400), Open becomes Closed, then set the heavy to 1, afterwards the heavy is equal to 1
";
    let out = generate_text(text).unwrap();
    let c = out.files()["basket.c"].as_str();
    assert_eq!(c.matches("static int32_t basket_sum_of_").count(), 1, "{c}");
    assert!(
        c.contains("!\\old(basket_sum_of_1(self) > cap)) ==> ((int32_t)self->heavy == 1)"),
        "{c}"
    );
}

/// Compile a generated file with the strict warnings.
fn compiles(out: &Emitter, name: &str, file: &str) {
    if !has_gcc() {
        eprintln!("gcc not found: skipping the C build");
        return;
    }
    let dir = scratch(name);
    write_out(out, &dir);
    let status = Command::new("gcc")
        .args(FLAGS)
        .arg("-c")
        .arg(dir.join(file))
        .arg("-o")
        .arg(dir.join("out.o"))
        .status()
        .unwrap();
    assert!(status.success(), "the generated C does not compile cleanly");
    let _ = std::fs::remove_dir_all(&dir);
}

/// A sum inside a quantifier's condition: its function takes the
/// quantifier's element, and the argument of the event it reads.
#[test]
fn a_sum_inside_a_loop_takes_the_loop_s_element() {
    let text = "Model Rack, version 1.

A Rack has:
  - loads: list of at most 6 integer from 0 to 40
  - limits: list of at most 4 integer from 0 to 300

Rule \"some limit with room\" for a Rack:
  (the number of the limits is equal to 0) or (there is a limit of the limits such that (the sum, for each load of the loads, of the load plus the limit) is at least 0).

State machine Use for a Rack:
  - states: Ready (initial)
  - on place with weight (integer from 0 to 40), Ready becomes Ready if the number of the loads is less than 6 and (for each limit of the limits, (the sum, for each load of the loads, of the load plus the weight) is at most the limit plus 300), then add the weight to the loads
";
    let out = generate_text(text).unwrap();
    let c = out.files()["rack.c"].as_str();
    for wanted in [
        "static int32_t rack_sum_of_1(const rack_t *self, int32_t limit)",
        "found = (rack_sum_of_1(self, limit) >= 0);",
        "static int32_t rack_sum_of_2(const rack_t *self, int32_t weight)",
        "every = (rack_sum_of_2(self, weight) <= (limit + 300));",
    ] {
        assert!(c.contains(wanted), "{wanted} is not in:\n{c}");
    }
    compiles(&out, "sum-in-loop", "rack.c");
}

/// A quantifier whose condition does not read its element declares none:
/// an unused local is dead code (MISRA C:2012 rule 2.2).
#[test]
fn an_element_the_condition_does_not_read_is_not_declared() {
    let text = "Model Tray, version 1.

A Tray has:
  - cells: list of at most 4 integer from 0 to 9
  - full: boolean, initially false

Rule \"something or full\" for a Tray:
  the full is equal to false or (there is a cell of the cells such that the full is equal to true).
";
    let out = generate_text(text).unwrap();
    assert!(!out.files()["tray.c"].contains("cell ="));
    compiles(&out, "unread-element", "tray.c");
}

/// A sum inside a query's condition: its function takes the query's
/// element and argument, and is named after the query.
#[test]
fn a_sum_inside_a_query_takes_the_element_and_the_argument() {
    let text = "Model Rack, version 1.

A Rack has:
  - loads: list of at most 6 integer from 0 to 40

Query scaled loads for a Rack with weight (integer from 0 to 3):
  each load of the loads such that (the sum, for each other of the loads, of the other times the weight plus the load) is at most 900.
";
    let out = generate_text(text).unwrap();
    let c = out.files()["rack.c"].as_str();
    for wanted in [
        "/* query.scaledLoads: a sum over Rack.loads. */",
        "static int32_t rack_sum_of_1(const rack_t *self, int32_t weight, int32_t load)",
        "rack_sum_of_1(self, weight, load) <= 900",
    ] {
        assert!(c.contains(wanted), "{wanted} is not in:\n{c}");
    }
    compiles(&out, "sum-in-query", "rack.c");
}

/// A loop, a sum or rounds inside a sum: each has its own function, called
/// by the sum's with the sum's element.
#[test]
fn folds_inside_a_sum_have_their_own_functions() {
    let text = "Model Tray, version 1.

A Tray has:
  - cells: list of at most 4 integer from 0 to 9
  - full: boolean, initially false

Rule \"square\" for a Tray:
  (the sum, for each cell of the cells, of (the sum, for each other of the cells, of the other times the cell)) is at most 900.

Rule \"some pair\" for a Tray:
  (the sum, for each cell of the cells, of (1 if there is an other of the cells such that the other is greater than the cell, otherwise 0)) is at most 4.

State machine Use for a Tray:
  - states: Open (initial)
  - on put with value (integer from 0 to 9), Open becomes Open if the number of the cells is less than 4 and (the sum, for each cell of the cells, of (the sum, for each other of the cells, of the other plus the value)) is at most 400, then add the value to the cells
  - on clear, Open becomes Open, then clear the cells and set the full to false
";
    let out = generate_text(text).unwrap();
    let c = out.files()["tray.c"].as_str();
    for wanted in [
        "static int32_t tray_sum_of_1(const tray_t *self, int32_t cell)",
        "sum += tray_sum_of_1(self, cell);",
        "static bool tray_exists_1(const tray_t *self, int32_t cell)",
        "static int32_t tray_sum_of_4(const tray_t *self, int32_t value)",
        "sum += tray_sum_of_4(self, value);",
    ] {
        assert!(c.contains(wanted), "{wanted} is not in:\n{c}");
    }
    compiles(&out, "folds-in-sum", "tray.c");
}

/// An object that belongs to one of two owners is linked to them: refused
/// with the reason of associations, naming the class and its owners.
#[test]
fn an_object_of_one_of_two_owners_is_refused() {
    let text = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../../model/fixtures/site.tuml"
    ))
    .unwrap();
    let (element, reason) = refused(&text);
    assert_eq!(element, "Load");
    assert!(
        reason.starts_with("the Load, which belongs to a Floor or a Wall, needs storage for links"),
        "{reason}"
    );
}

/// What the contract of an event says of a list it changes: how many values
/// it holds, where each is added, and that the rest of the object is as it
/// was, whether the list is emptied first or not.
#[test]
fn a_contract_says_what_becomes_of_a_list() {
    let text = "Model Tray, version 1.

A Tray has:
  - cells: list of at most 4 integer from 0 to 9
  - level: integer from 0 to 9, initially 0

State machine Use for a Tray:
  - states: Ready (initial)
  - on pair with cell (integer from 0 to 9), Ready becomes Ready if the number of the cells is less than 3, then add the cell to the cells and add 0 to the cells
  - on restart with cell (integer from 0 to 9), Ready becomes Ready if the number of the cells is less than 4, then clear the cells and add the cell to the cells
";
    let out = generate_text(text).unwrap();
    let c = out.files()["tray.c"].as_str();
    for wanted in [
        "&& self->cells_count == \\old(self->cells_count) + 2",
        "&& self->cells[\\old(self->cells_count)] == cell",
        "&& self->cells[\\old(self->cells_count) + 1] == 0",
        "&& self->cells_count == 1",
        "&& self->cells[0] == cell",
        "*self == {\\old(*self) \\with .use = self->use, .cells_count = self->cells_count, .cells[0] = self->cells[0]};",
    ] {
        assert!(c.contains(wanted), "{wanted} is not in:\n{c}");
    }
    compiles(&out, "lists", "tray.c");
}

/// A value kept in 32 bits without a sign is compared as it is kept: cast to
/// `int32_t`, a damaged one of 2147483648 would pass for one below the
/// highest. Smaller types all fit in `int32_t`, and stay as they were.
#[test]
fn a_wide_value_is_compared_without_a_sign() {
    let text = "Model Meter, version 1.

A Meter has:
  - count: integer from 5 to 100000, initially 5
  - small: integer from 0 to 1000, initially 0
  - depth: integer from negative 100000 to 100000, initially 0
  - many: list of at most 3 integer from 0 to 100000

State machine Life for a Meter:
  - states: On (initial)
  - on add with amount (integer from 1 to 10), On becomes On if the count is at most 99990, then set the count to the count plus the amount
  - on keep with amount (integer from 1 to 9), On becomes On if the number of the many is less than 3, then add the amount to the many
";
    let out = generate_text(text).unwrap();
    let c = out.files()["meter.c"].as_str();
    for wanted in [
        "holds = holds && (self->count >= 5U);",
        "holds = holds && (self->count <= 100000U);",
        "holds = holds && ((int32_t)self->small <= 1000);",
        "holds = holds && ((int32_t)self->depth <= 100000);",
        "holds = holds && (self->many[position] <= 100000U);",
    ] {
        assert!(c.contains(wanted), "{wanted} is not in:\n{c}");
    }
    compiles(&out, "wide", "meter.c");
}
