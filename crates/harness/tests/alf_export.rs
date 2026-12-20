//! `qed export --alf` (steps 42k, 54c): every domain model exports, and the
//! Alf written reads back with Alf's own grammar (`model/grammar/alf.ebnf`),
//! independent of the printing grammar that wrote it.

use std::process::Command;

use qed_model::grammar::{printing::parse_ebnf, recognize::recognize};

const ROOT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");

fn export(model: &str) -> String {
    let out = Command::new(env!("CARGO_BIN_EXE_qed"))
        .args(["export", "--alf", model])
        .current_dir(ROOT)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{model}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).unwrap()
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
        "    /** A blocked customer cannot place orders. */\n    public blocked : Boolean[1..1];",
        "  public active class Order {",
        "  public assoc Places {\n    public customer : Customer[1..1];\n    public orders : Order[0..*];\n  }",
    ] {
        assert!(alf.contains(line), "{line:?} not in\n{alf}");
    }
}
