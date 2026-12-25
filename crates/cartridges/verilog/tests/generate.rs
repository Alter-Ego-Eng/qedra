//! The `verilog` cartridge: deterministic output matching the committed
//! files, register widths from ranges, and refusals of what hardware cannot
//! hold. Lint, simulation and synthesis run in `scripts/check-hardware.sh`.

use std::path::Path;

use qed_cartridge_api::{Cartridge, CartridgeError, Emitter, Input};
use qed_cartridge_verilog::Verilog;

fn root() -> &'static Path {
    Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../.."))
}

fn generate_text(text: &str) -> Result<Emitter, CartridgeError> {
    let model = qed_model::tuml::parse(text).unwrap();
    let mut out = Emitter::default();
    Verilog.generate(
        &Input {
            used: &[],
            model: &model,
            profile: "hardware",
            platform: None,
            cartridges: &["verilog".to_string()],
            settings: None,
        },
        &mut out,
    )?;
    Ok(out)
}

fn generate(path: &str) -> Emitter {
    generate_text(&std::fs::read_to_string(root().join(path)).unwrap()).unwrap()
}

#[test]
fn output_is_deterministic_and_committed() {
    for model in ["pump", "sampler"] {
        let a = generate(&format!("model/domain/{model}.tuml"));
        let b = generate(&format!("model/domain/{model}.tuml"));
        assert_eq!(a.files(), b.files());
        assert_eq!(
            a.files().keys().cloned().collect::<Vec<_>>(),
            [format!("{model}.sv"), format!("{model}_pkg.sv")]
        );
        for (name, text) in a.files() {
            let committed = std::fs::read_to_string(
                root()
                    .join(format!("generated/hardware/{model}/verilog"))
                    .join(name),
            )
            .unwrap();
            assert_eq!(
                &committed, text,
                "generated/hardware/{model}/verilog/{name} is stale: run `qed gen hardware --model model/domain/{model}.tuml`"
            );
        }
    }
}

/// A list of at most N is N registers and a count
/// (`model/targets/systemverilog.tuml`): sums, quantifiers, additions and
/// queries read or write the N positions, each guarded by the count.
#[test]
fn lists_are_unrolled_into_registers() {
    let sv = generate("model/domain/sampler.tuml");
    let m = &sv.files()["sampler.sv"];
    for port in [
        "output logic [3:0] readings_count",
        "output logic [9:0] readings_7",
        "input  logic signed [31:0] high_readings_floor",
        "output logic [7:0] high_readings",
    ] {
        assert!(m.contains(port), "missing `{port}`");
    }
    assert!(!m.contains("readings_8"), "one register per position");
    // A position is read only when held, and written only at the count.
    assert!(
        m.contains("((32'sd7 < $signed(32'(readings_count))) ? $signed(32'(readings_7)) : 32'sd0)")
    );
    assert!(m.contains("if ($signed(32'(readings_count)) == 32'sd7) begin"));
    assert!(m.contains("readings_count_d = 4'($signed(32'(readings_count)) + 32'sd1);"));
    // Clearing the list stores a count of 0.
    assert!(m.contains("readings_count_d = 4'd0;"));
    // A position's range holds only when it is held.
    assert!(m.contains("(($signed(32'(readings_count_d)) <= 32'sd3) || (($signed(32'(readings_3_d)) <= 32'sd1000)))"));
    assert!(m.contains("high_readings[2] = !high_readings_out_of_range && ((32'sd2 < $signed(32'(readings_count))) && ($signed(32'(readings_2)) > high_readings_floor));"));
}

#[test]
fn register_widths_come_from_the_ranges() {
    let out = generate_text(
        "Model Probe, version 1.\n\nA Probe has:\n  - bit: integer from 0 to 1, initially 0\n  - small: integer from 0 to 255, initially 0\n  - medium: integer from 0 to 256, initially 0\n  - temperature: integer from negative 40 to 125, initially 20\n  - wide: integer from negative 1 to 0, initially 0\n  - ok: boolean, initially true\n",
    )
    .unwrap();
    let m = &out.files()["probe.sv"];
    for port in [
        "output logic [0:0] bit_,",
        "output logic [7:0] small,",
        "output logic [8:0] medium,",
        "output logic signed [7:0] temperature,",
        "output logic signed [1:0] wide,",
        "output logic ok,",
    ] {
        assert!(m.contains(port), "missing `{port}` in:\n{m}");
    }
    assert!(m.contains("temperature <= 8'sd20;"), "{m}");
    // A bound that the register width already guarantees is not checked.
    assert!(!m.contains("$signed(32'(small_d)) <="), "{m}");
    assert!(m.contains("(32'(temperature_d) >= -32'sd40)"), "{m}");
}

#[test]
fn unsafe_models_are_refused_with_the_element() {
    let refused = |text: &str| match generate_text(text) {
        Err(CartridgeError::Unsupported { element, reason }) => (element, reason),
        other => panic!("expected a refusal, got {other:?}"),
    };
    let head = "Model M, version 1.\n\nA Box has:\n";
    let (e, r) = refused(&format!("{head}  - count: integer, initially 0\n"));
    assert_eq!(e, "Box.count");
    assert!(r.contains("SystemVerilog types have a fixed width"), "{r}");
    let (e, r) = refused(&format!(
        "{head}  - count: integer from 0 to 9, initially 0\n\nQuery full boxes:\n  each Box such that the count is equal to 9.\n"
    ));
    assert_eq!(e, "query.fullBoxes");
    assert!(r.contains("a finder selects stored objects"), "{r}");
    let (e, r) = refused(&format!("{head}  - counts: list of integer from 0 to 9\n"));
    assert_eq!(e, "Box.counts");
    assert!(r.contains("write `list of at most N`"), "{r}");
    let (e, r) = refused(&format!("{head}  - label: text, initially \"x\"\n"));
    assert_eq!(e, "Box.label");
    assert!(r.contains("SystemVerilog targets do not store"), "{r}");
    let (e, r) = refused(&format!("{head}  - day: date\n"));
    assert_eq!(e, "Box.day");
    assert!(r.contains("is a moment or a date: SystemVerilog"), "{r}");
}

#[test]
fn the_formal_section_covers_every_transition_and_cast() {
    let model = qed_model::tuml::parse(
        &std::fs::read_to_string(root().join("model/domain/pump.tuml")).unwrap(),
    )
    .unwrap();
    let out = generate("model/domain/pump.tuml");
    let sv = &out.files()["pump.sv"];
    let transitions = model.classes[0]
        .statemachine
        .as_ref()
        .unwrap()
        .transitions
        .len();
    assert_eq!(sv.matches("cover (f_transition == ").count(), transitions);
    // One check per cast that narrows a computed value: 8 in the pump.
    assert_eq!(sv.matches("// the value fits ").count(), 8);
    assert!(sv.contains("initial assume (rst);"));
    // The formal section is never synthesised nor simulated.
    let formal = sv
        .find("`ifdef FORMAL\n    // Formal verification")
        .unwrap();
    let rest = &sv[formal..];
    assert!(rest.find("`else\n`ifndef SYNTHESIS").unwrap() < rest.find("assert property").unwrap());
}

/// Widths at their edges, reserved words, signs, notes of several lines:
/// `tests/back_to_back.rs` compares the whole of this model.
#[test]
fn names_and_notes_at_the_edges() {
    let out = generate("model/fixtures/hardware/edges.tuml");
    let gate = &out.files()["gate.sv"];
    for part in [
        " module_,",
        " status_,",
        " wire_,",
        "signs_count <= 2'd0;",
        "signs_2 <= 4'sd0;",
        "wire_ <= edges_pkg::LOGIC_REG;",
    ] {
        assert!(gate.contains(part), "missing `{part}`:\n{gate}");
    }
    // Only the first line of a description is in a note.
    assert!(!gate.contains("assign x"), "{gate}");
}

/// What hardware cannot hold is refused by the transformation, every element
/// at once.
#[test]
fn the_transformation_says_every_refusal() {
    for (path, elements) in [
        (
            "model/fixtures/basket.tuml",
            &[
                "Basket.Filling[Open->Open on weigh]",
                "Basket.aBasketIsLight",
            ][..],
        ),
        (
            "model/fixtures/ends.tuml",
            &[
                "Sensor.Life[Watching->Watching on note]",
                "Sensor.Life[Watching->Watching on peek]",
                "Sensor.theLatestIsTheLastReading",
            ],
        ),
    ] {
        let text = std::fs::read_to_string(root().join(path)).unwrap();
        let Err(CartridgeError::Transformation(lines)) = generate_text(&text) else {
            panic!("{path} is refused");
        };
        let refused: Vec<&str> = lines
            .lines()
            .map(|l| l.split(": ").next().unwrap())
            .collect();
        assert_eq!(refused, elements, "{lines}");
    }
}

/// Two elements whose names are the same in SystemVerilog are refused.
#[test]
fn a_name_used_twice_is_refused() {
    let text = "Model M, version 1.\n\nA Box has:\n  - marks: list of at most 2 boolean\n  - marks count: integer from 0 to 9, initially 0\n";
    let Err(CartridgeError::Unsupported { element, reason }) = generate_text(text) else {
        panic!("refused");
    };
    assert_eq!(element, "Box.marksCount");
    assert!(reason.contains("`marks_count"), "{reason}");
}
