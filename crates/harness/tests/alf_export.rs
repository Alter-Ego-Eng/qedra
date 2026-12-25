//! `qed export --alf` (steps 42k, 54c): the Alf written reads back with
//! Alf's own grammar (`model/grammar/alf.ebnf`), independent of the printing
//! grammar that wrote it; what cannot be written yet is refused with its
//! element.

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

fn alf_language() -> qed_model::grammars::PrintingGrammar {
    parse_ebnf(
        "alf",
        &std::fs::read_to_string(format!("{ROOT}/model/grammar/alf.ebnf")).unwrap(),
    )
    .unwrap()
}

/// The models of a directory, each exported as Alf that reads back, or
/// refused with what the export cannot write yet (the gaps of roadmap step
/// 54c) or Alf cannot say (times), never with a malformed result. How many export.
fn export_all(dir: &str) -> usize {
    let language = alf_language();
    let mut files: Vec<_> = std::fs::read_dir(format!("{ROOT}/{dir}"))
        .unwrap()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "tuml"))
        .collect();
    files.sort();
    let mut exported = 0;
    for f in files {
        let rel = f.strip_prefix(ROOT).unwrap_or(&f).display().to_string();
        let out = run(&rel);
        if out.status.success() {
            let alf = String::from_utf8(out.stdout).unwrap();
            recognize(&language, "namespace", &alf).unwrap_or_else(|e| panic!("{rel}: {e}\n{alf}"));
            exported += 1;
        } else {
            let err = String::from_utf8_lossy(&out.stderr);
            assert!(
                err.contains("no mapping makes")
                    || err.contains("this export does not make yet")
                    || err.contains("for which Alf has no type"),
                "{rel}: {err}"
            );
        }
    }
    exported
}

#[test]
fn domain_models_export_or_name_what_they_lack() {
    // A ratchet: raise it as gaps are filled (all 7 on 2026-12-20).
    let exported = export_all("model/domain");
    assert!(exported >= 7, "only {exported} domain models export");
}

#[test]
fn every_fixture_exports_or_names_what_it_lacks() {
    // A ratchet, as above (11 of 16 on 2026-12-20; 9 on 2026-12-21, when
    // queries were first exported rather than left out: bom's are sorted
    // or follow an association end again and again, and one of
    // deliveries' sums over an association).
    let exported = export_all("model/fixtures");
    assert!(exported >= 9, "only {exported} fixtures export");
}

#[test]
fn the_structure_of_a_model() {
    let alf = export("model/domain/house.tuml");
    for text in [
        "package House {",
        "  public enum Use {\n    Living, Kitchen, Bedroom, Bath, Hall, Court\n  }",
        "  public assoc Contains {\n    public house : House[1..1];\n    public rooms : Room[0..*];\n  }",
    ] {
        assert!(alf.contains(text), "{text:?} not in\n{alf}");
    }
}

#[test]
fn a_state_machine_is_the_behaviour_of_an_active_class() {
    let alf = export("model/domain/pump.tuml");
    for text in [
        "  public active class Pump {",
        "    /** Where the object is in Therapy. */\n    public therapy : Therapy[1..1] = Therapy::Idle;",
        "    public receive signal tick {\n      dose : Integer[1..1];\n    }",
        "  } do {\n    while (true) {\n      accept (received : program) {",
        // Parameters are read from the signal and checked against their ranges.
        "      } or accept (received : tick) {\n        let dose : Integer = received.dose;\n        let valid : Boolean = true;\n        if (dose < 1 || dose > 100) {\n          valid = false;\n        }",
        // The first transition whose source and guard hold fires; values
        // are computed before they are written.
        "        if (valid && this.therapy == Therapy::Running && this.remaining > 100 && this.delivered <= 4900) {\n          let remainingNext : Integer = this.remaining - dose;\n          let deliveredNext : Integer = this.delivered + dose;\n          this.remaining = remainingNext;\n          this.delivered = deliveredNext;\n          this.therapy = Therapy::Running;\n        } else if (",
        // Entering a final state ends the behaviour.
        "          this.therapy = Therapy::OutOfService;\n          break;\n",
        "  /** The states of Therapy, the state machine of Pump. */\n  public enum Therapy {\n    Idle, Programmed, Running, Paused, Alarmed, Done, OutOfService\n  }",
    ] {
        assert!(alf.contains(text), "{text:?} not in\n{alf}");
    }
}

#[test]
fn lists_and_associations_are_alf_sequences_and_links() {
    let sampler = export("model/domain/sampler.tuml");
    for text in [
        // A sum is 0 for an empty list; Alf's reduction names its behaviour.
        "(this.readings->isEmpty() ? 0 : this.readings->reduce IntegerFunctions::'+')",
        "this.readings->isEmpty() ? 0 : this.readings->reduce IntegerFunctions::Max",
        "this.readings->exists reading (reading > this.limit)",
        "this.readings->forAll reading (reading <= this.limit)",
    ] {
        assert!(sampler.contains(text), "{text:?} not in\n{sampler}");
    }
    // `the blocked of the customer`: the far end of an association.
    let shop = export("model/domain/shop.tuml");
    assert!(shop.contains("this.customer.blocked == false"), "{shop}");
}

#[test]
fn expressions_have_parentheses_only_where_precedence_needs_them() {
    let sampler = export("model/domain/sampler.tuml");
    // A conditional within a sum keeps its parentheses.
    assert!(sampler.contains(
        "let totalNext : Integer = (this.readings->isEmpty() ? 0 : this.readings->reduce IntegerFunctions::'+') + value;"
    ));
    let dial = export("model/fixtures/dial.tuml");
    assert!(dial.contains("} else if (n * 7 <= this.day) {"), "{dial}");
}

#[test]
fn a_single_write_needs_no_local() {
    let pump = export("model/domain/pump.tuml");
    let expected = "        if (valid && this.therapy == Therapy::Running) {\n          this.rate = newRate;\n          this.therapy = Therapy::Running;\n        }";
    assert!(pump.contains(expected), "{expected:?} not in\n{pump}");
}

#[test]
fn a_call_that_may_refuse_guards_the_writes() {
    let alf = export("model/domain/probe.tuml");
    let expected = "          let filteredNext : Integer[0..1] = median(this.samples);\n          if (filteredNext->notEmpty()) {\n            this.drift = driftNext;\n            this.samples->clear();\n            this.filtered = filteredNext;\n            this.reading = Reading::Converting;\n          }";
    assert!(alf.contains(expected), "{expected:?} not in\n{alf}");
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
    recognize(&alf_language(), "namespace", &alf).unwrap();
}

#[test]
fn negative_values_are_negations() {
    // Alf has no negative literals: `-18` is a negation, and a range or
    // the value of an empty list below 0 is written the same way.
    let file = model_file(
        "cold",
        "Model Cold, version 1.\n\nA Freezer has:\n  - target: integer from negative 40 to 10, initially negative 18\n  - readings: list of at most 8 integer from negative 50 to 50\n\nOperation margin with t (integer from negative 40 to 10) gives integer from negative 50 to 50:\n  - negative 1 if the t is less than negative 30\n  - the t minus 2 otherwise\n\nState machine Cooling for a Freezer:\n  - states: Idle (initial), On\n  - on adjust with value (integer from negative 40 to 10), Idle becomes On, then set the target to the value\n  - on check, On becomes Idle if the smallest of the readings is less than the target\n",
    );
    let alf = export(&file);
    for text in [
        "    public target : Integer[1..1] = -18;",
        "        if (value < -40 || value > 10) {",
        "    if (t < -30) {\n      return -1;\n    } else {\n      return t - 2;\n    }",
        "(this.readings->isEmpty() ? 50 : this.readings->reduce IntegerFunctions::Min)",
    ] {
        assert!(alf.contains(text), "{text:?} not in\n{alf}");
    }
    recognize(&alf_language(), "namespace", &alf).unwrap();
}

#[test]
fn operations_of_the_library_are_activities() {
    let alf = export("model/domain/probe.tuml");
    for text in [
        "  public activity median(in values : Integer[0..5]) : Integer[0..1];",
        "  public activity celsius(in raw : Integer[1..1]) : Integer;",
        "  public activity classify(in raw : Integer[1..1]) : Status {\n    if (raw < 50 || raw > 4000) {\n      return Status::Faulty;\n    } else {\n      return Status::Stable;\n    }\n  }",
        "    } else if (raw < 2050) {\n      return raw - 50;\n    } else {\n      return 4000 - raw;\n    }",
        "  /**\n   * The median of the values, from the DSP library; it refuses when there are\n   * fewer than three values.\n   */",
    ] {
        assert!(alf.contains(text), "{text:?} not in\n{alf}");
    }
}

#[test]
fn operations_of_a_class_are_its_members() {
    let alf = export("model/fixtures/pool.tuml");
    for text in [
        "    public share(in extra : Integer[1..1]) : Integer {\n      if (this.slots >= 19) {\n        return 10;\n      } else if (this.slots >= 9) {",
        "    public spare() : Integer {\n      return this.slots - this.reserved;\n    }",
    ] {
        assert!(alf.contains(text), "{text:?} not in\n{alf}");
    }
    // A call of the class's own operation: Alf reads it as one on `this`.
    assert!(export("model/fixtures/dial.tuml").contains("        return weeks(n - 1);"));
}

#[test]
fn queries_are_operations_returning_sequences() {
    // A query of a class's list: an operation of the class, its element
    // named as the model names it.
    let alf = export("model/domain/sampler.tuml");
    assert!(
        alf.contains("    public highReadings(in floor : Integer[1..1]) : Integer[0..*] {\n      return this.readings->select reading (reading > floor);\n    }"),
        "{alf}"
    );
    // A finder: an activity selecting from the class extent, each object
    // asked the condition, which names its attributes as `this` does.
    let alf = export("model/domain/shop.tuml");
    for text in [
        "    public largeOrdersCondition(in minimum : Real[1..1]) : Boolean {\n      return this.total >= minimum;\n    }",
        "  public activity largeOrders(in minimum : Real[1..1]) : Order[0..*] {\n    return Order.allInstances()->select order (order.largeOrdersCondition(minimum));\n  }",
        "    return Order.allInstances()->select order (order.ordersOfBlockedCustomersCondition());",
        // Answers given once, in the order they first appear.
        "  public activity currenciesInUse() : Currency[0..*] {\n    let answers : Currency[] = Currency[]{};\n    for (order in Order.allInstances()) {\n      if (answers->excludes(order.currency)) {\n        answers->add(order.currency);\n      }\n    }\n    return answers;\n  }",
    ] {
        assert!(alf.contains(text), "{text:?} not in\n{alf}");
    }
    recognize(&alf_language(), "namespace", &alf).unwrap();
    // A projection without `distinct`, and a query of every element.
    let file = model_file(
        "stock",
        "Model Stock, version 1.\n\nA Bin has:\n  - label: text of at most 20 characters\n  - count: integer from 0 to 100\n\nQuery labels:\n  the label of each Bin.\n\nQuery bins:\n  each Bin.\n",
    );
    let alf = export(&file);
    for text in [
        "  public activity labels() : String[0..*] {\n    return Bin.allInstances()->collect bin (bin.label);",
        "  public activity bins() : Bin[0..*] {\n    return Bin.allInstances();",
    ] {
        assert!(alf.contains(text), "{text:?} not in\n{alf}");
    }
    recognize(&alf_language(), "namespace", &alf).unwrap();
}

#[test]
fn sorted_and_reachable_queries_are_refused() {
    let file = model_file(
        "parts",
        "Model Parts, version 1.\n\nA Part has:\n  - weight: integer from 0 to 100\n\nQuery heavy first:\n  each Part such that the weight is greater than 0, ordered by the weight, highest first.\n",
    );
    let out = run(&file);
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(
        !out.status.success() && err.contains("whose answers are sorted"),
        "{err}"
    );
}
