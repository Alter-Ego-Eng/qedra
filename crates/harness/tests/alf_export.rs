//! `qed export --alf` (steps 42k, 54c): every domain model exports, and the
//! Alf written reads back with Alf's own grammar (`model/grammar/alf.ebnf`),
//! independent of the printing grammar that wrote it.

use std::process::Command;

use qed_model::grammar::{printing::parse_ebnf, recognize::recognize};

const ROOT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");

fn run(model: &str) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_qed"))
        .args(["export", "--alf", model])
        .current_dir(ROOT)
        .output()
        .unwrap()
}

fn export(model: &str) -> String {
    let out = run(model);
    assert!(
        out.status.success(),
        "{model}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).unwrap()
}

/// A model written to a file of its own for the test.
fn model_file(name: &str, text: &str) -> String {
    let dir = std::env::temp_dir().join(format!("qed-alf-export-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join(format!("{name}.tuml"));
    std::fs::write(&file, text).unwrap();
    file.display().to_string()
}

#[test]
fn every_domain_model_exports_as_alf_that_reads_back() {
    let language = parse_ebnf(
        "alf",
        &std::fs::read_to_string(format!("{ROOT}/model/grammar/alf.ebnf")).unwrap(),
    )
    .unwrap();
    let mut models: Vec<_> = std::fs::read_dir(format!("{ROOT}/model/domain"))
        .unwrap()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "tuml"))
        .collect();
    models.sort();
    assert!(models.len() > 5);
    for m in models {
        let rel = m.strip_prefix(ROOT).unwrap_or(&m).display().to_string();
        let alf = export(&rel);
        recognize(&language, "namespace", &alf).unwrap_or_else(|e| panic!("{rel}: {e}\n{alf}"));
    }
}

#[test]
fn the_shop_exports_its_structure() {
    let alf = export("model/domain/shop.tuml");
    for line in [
        "package Shop {",
        "  public enum Currency {\n    EUR, USD\n  }",
        "    /** A blocked customer cannot place orders. */\n    public blocked : Boolean[1..1] = false;",
        "    public creditLimit : Real[1..1] = 1000;",
        "  public active class Order {",
        "  public assoc Places {\n    public customer : Customer[1..1];\n    public orders : Order[0..*];\n  }",
    ] {
        assert!(alf.contains(line), "{line:?} not in\n{alf}");
    }
}

#[test]
fn initial_values_are_alf_literals() {
    let file = model_file(
        "tank",
        "Model Tank, version 1.\n\nA Status is one of: Idle, Filling.\n\nA Tank has:\n  - level: measure in metres with 1 decimals from 0 to 10, initially 2.5\n  - label: text, initially \"main\"\n  - status: Status, initially Idle\n  - count: integer from 0 to 9, initially 3\n",
    );
    let alf = export(&file);
    for line in [
        "    public level : Real[1..1] = 2.5;",
        "    public label : String[1..1] = \"main\";",
        "    public status : Status[1..1] = Status::Idle;",
        "    public count : Integer[1..1] = 3;",
    ] {
        assert!(alf.contains(line), "{line:?} not in\n{alf}");
    }
    let language = parse_ebnf(
        "alf",
        &std::fs::read_to_string(format!("{ROOT}/model/grammar/alf.ebnf")).unwrap(),
    )
    .unwrap();
    recognize(&language, "namespace", &alf).unwrap();
}

#[test]
fn a_negative_initial_value_is_refused_with_its_element() {
    let file = model_file(
        "cold",
        "Model Cold, version 1.\n\nA Freezer has:\n  - temperature: integer from negative 40 to 10, initially negative 18\n",
    );
    let out = run(&file);
    assert!(!out.status.success());
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(
        err.contains("Freezer.temperature: a negative initial value"),
        "{err}"
    );
}

#[test]
fn operations_of_the_library_are_activities() {
    let alf = export("model/domain/probe.tuml");
    for text in [
        "  public activity median(in values : Integer[0..5]) : Integer[0..1];",
        "  public activity celsius(in raw : Integer[1..1]) : Integer;",
        "  public activity classify(in raw : Integer[1..1]) : Status {\n    if (((raw < 50) || (raw > 4000))) {\n      return Status::Faulty;\n    }\n    return Status::Stable;\n  }",
        "    if ((raw < 2050)) {\n      return (raw - 50);\n    }\n    return (4000 - raw);",
        "  /**\n   * The median of the values, from the DSP library; it refuses when there are\n   * fewer than three values.\n   */",
    ] {
        assert!(alf.contains(text), "{text:?} not in\n{alf}");
    }
}

#[test]
fn what_cannot_be_written_yet_is_refused_with_its_element() {
    for (model, expected) in [
        ("model/fixtures/dial.tuml", "an operation of a class"),
        ("model/fixtures/pool.tuml", "an operation of a class"),
    ] {
        let out = run(model);
        assert!(!out.status.success(), "{model}");
        let err = String::from_utf8_lossy(&out.stderr);
        assert!(err.contains(expected), "{model}: {err}");
    }
}
