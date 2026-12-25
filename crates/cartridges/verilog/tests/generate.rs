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

/// Every model of the repository and every example of the documentation.
fn every_model() -> Vec<(String, String)> {
    fn walk(dir: &Path, ext: &str, out: &mut Vec<std::path::PathBuf>) {
        for e in std::fs::read_dir(dir).unwrap() {
            let p = e.unwrap().path();
            if p.is_dir() {
                walk(&p, ext, out);
            } else if p.extension().is_some_and(|x| x == ext) {
                out.push(p);
            }
        }
    }
    let mut files = Vec::new();
    for dir in ["model/domain", "model/fixtures", "model/sessions"] {
        walk(&root().join(dir), "tuml", &mut files);
    }
    let mut docs = vec![root().join("README.md")];
    walk(&root().join("docs"), "md", &mut docs);
    files.sort();
    docs.sort();
    let mut out: Vec<(String, String)> = files
        .into_iter()
        .map(|p| {
            (
                p.display().to_string(),
                std::fs::read_to_string(&p).unwrap(),
            )
        })
        .collect();
    for d in docs {
        let text = std::fs::read_to_string(&d).unwrap();
        let mut block: Option<String> = None;
        for (i, line) in text.lines().enumerate() {
            match &mut block {
                None if line.trim() == "```tuml" => block = Some(String::new()),
                Some(b) if line.trim() == "```" => {
                    out.push((format!("{}:{}", d.display(), i + 1), std::mem::take(b)));
                    block = None;
                }
                Some(b) => {
                    b.push_str(line);
                    b.push('\n');
                }
                None => {}
            }
        }
    }
    out
}

/// The same text; else the first line that differs.
fn same(made: &str, by_hand: &str, at: &str) {
    for (i, (a, b)) in made.lines().zip(by_hand.lines()).enumerate() {
        assert_eq!(a, b, "{at}, line {}", i + 1);
    }
    assert_eq!(made, by_hand, "{at}");
}

/// The transformation `model/transformations/verilog.tuml` writes the
/// package and the ports of the modules as the hand-written builder of this
/// crate does, byte for byte, for every model of the repository and example
/// of the documentation the cartridge accepts: the builder is its oracle.
#[test]
fn the_transformation_writes_what_the_hand_written_builder_writes() {
    let mut compared = 0;
    for (at, text) in every_model() {
        let Ok(model) = qed_model::tuml::parse(&text) else {
            continue;
        };
        // What the builder refuses, the transformation is not asked for; what
        // it accepts, the cartridge must write.
        let Ok(files) = qed_cartridge_verilog::hand_written(&model) else {
            continue;
        };
        let out = generate_text(&text).unwrap_or_else(|e| panic!("{at}: {e}"));
        assert_eq!(out.files().len(), files.len(), "{at}");
        for (name, text) in files {
            same(&out.files()[&name], &text, &format!("{at}: {name}"));
        }
        compared += 1;
    }
    assert!(compared >= 20, "only {compared} models compared");
}

/// Widths at their edges, reserved words, signs, notes of several lines: the
/// models of the repository hold few of these.
#[test]
fn ports_at_the_edges_agree_with_the_builder() {
    let mut text = String::from(
        "Model Edges, version 1.\n\nA Logic is one of: Wire, Reg.\n\nA Shade is one of: Dim, Half, Full.\n\nA Gate has:\n> The first line.\n> The second.\n",
    );
    for (i, (min, max)) in [
        ("0", "0"),
        ("0", "1"),
        ("0", "2"),
        ("0", "255"),
        ("0", "256"),
        ("3", "2147483647"),
        ("0", "1073741823"),
        ("0", "1073741824"),
        ("negative 1", "0"),
        ("negative 2", "1"),
        ("negative 2", "2"),
        ("negative 128", "127"),
        ("negative 129", "0"),
        ("negative 1073741824", "0"),
        ("negative 1073741825", "0"),
        ("negative 2147483648", "2147483647"),
        ("negative 9", "negative 5"),
    ]
    .iter()
    .enumerate()
    {
        let name = char::from(b'a' + u8::try_from(i).unwrap());
        text += &format!("  - edge{name}: integer from {min} to {max}, initially {max}\n");
        if i % 3 == 0 {
            text += "    > A note.\n    > Its second line; assign x = 1;\n";
        }
    }
    text += "  - status: integer from 0 to 9, initially 0\n  - module: boolean, initially false\n  - wire: Logic, initially Reg\n  - shade: Shade, initially Dim\n";
    text += "  - signs: list of at most 3 integer from negative 4 to 4\n  - flags: list of at most 2 boolean\n  - wires: list of at most 4 Logic\n";
    text += "\nRule \"low or wired\" for a Gate:\n  the edgen is at least negative 1073741824 or (the wire is equal to Reg and not (the module is equal to true)).\n\nRule \"less\" for a Gate:\n  the edgeq minus negative 3 is at most the number of the signs.\n";
    text += "\nState machine Always for a Gate:\n  - states: Idle, Begin (initial), Done\n  - on end with reg (integer from negative 3 to 3), Begin becomes Done\n  - on end with reg (integer from negative 3 to 3), Idle becomes Begin\n  - on start, Done becomes Idle\n  - on case with low (integer from negative 5 to 2147483647) and tint (Shade) and wide (integer from negative 2147483648 to 2147483647) and high (integer from 0 to 9), Begin becomes Begin if the high is greater than 3 and the tint is not equal to Dim, then set the edgeb to 1 and set the edgel to the high minus 9 and set the shade to Full and add the high to the signs, afterwards the edgeb is at least the edgeb before the event\n  - on case with low (integer from negative 5 to 2147483647) and tint (Shade) and wide (integer from negative 2147483648 to 2147483647) and high (integer from 0 to 9), Done becomes Idle\n";
    text += "\nQuery begin for a Gate with floor (integer from negative 2 to 2) and top (integer from negative 2147483648 to 2147483647):\n  each sign of the signs such that the sign is greater than the floor and the sign is at most the top.\n\nQuery every sign for a Gate:\n  each sign of the signs.\n";
    let model = qed_model::tuml::parse(&text).unwrap_or_else(|e| panic!("{e}"));
    let files = qed_cartridge_verilog::hand_written(&model).unwrap();
    let out = generate_text(&text).unwrap();
    for (name, text) in files {
        same(&out.files()[&name], &text, &name);
    }
    let gate = &out.files()["gate.sv"];
    assert!(gate.contains(" module_"), "{gate}");
    assert!(
        gate.contains(" status_,") && gate.contains(" wire_,"),
        "{gate}"
    );
    assert!(!gate.contains("assign x"), "{gate}");
    for reset in [
        "signs_count <= 2'd0;",
        "signs_2 <= 4'sd0;",
        "wire_ <= edges_pkg::LOGIC_REG;",
    ] {
        assert!(gate.contains(reset), "missing `{reset}`:\n{gate}");
    }
}
