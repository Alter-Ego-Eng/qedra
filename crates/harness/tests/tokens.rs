//! Design tokens lifted from DTCG files (`qed lift --tokens`, step 51): the
//! model of instances, and the checks of aliases, cycles, colours and
//! contrast. The gate's own check of the lifted models needs Lean; it is
//! skipped without it.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const ROOT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");

fn fixture(name: &str) -> String {
    format!("{ROOT}/model/fixtures/tokens/{name}")
}

fn qed(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_qed"))
        .args(args)
        .output()
        .unwrap()
}

fn text(o: &Output) -> String {
    String::from_utf8_lossy(&o.stdout).to_string() + &String::from_utf8_lossy(&o.stderr)
}

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("qed-tokens-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// `qed check` on a lifted model, when the Lean gate is built.
fn gate(model: &Path) -> Option<String> {
    let gate = format!("{ROOT}/lean/.lake/build/bin/qed-check");
    if !Path::new(&gate).exists() {
        return None;
    }
    let out = Command::new(env!("CARGO_BIN_EXE_qed"))
        .args(["check", model.to_str().unwrap()])
        .env("QED_CHECK", &gate)
        .output()
        .unwrap();
    Some(text(&out))
}

#[test]
fn a_token_file_lifts_into_a_model_of_instances() {
    let out = qed(&["lift", "--tokens", &fixture("harbour.tokens.json")]);
    assert!(out.status.success(), "{}", text(&out));
    let model = String::from_utf8(out.stdout.clone()).unwrap();
    assert!(
        model.starts_with("Model HarbourTokens, version 1, uses Design.\n"),
        "{model}"
    );
    // An alias chain: link, then accent, then the palette's blue.
    assert!(model.contains("The Token ColorLightLink has:\n  - path: \"color.light.link\"\n  - kind: Colour\n  - theme: Light\n  - target: ColorLightAccent\n"), "{model}");
    assert!(
        model.contains("  - target: PaletteHarbourBlue\n"),
        "{model}"
    );
    // A colour in the object form, written canonically with its channels.
    assert!(
        model.contains("  - value: \"#e6f2ff\"\n  - red: 230\n  - green: 242\n  - blue: 255\n"),
        "{model}"
    );
    assert!(
        model.contains("  - value: \"Atkinson Hyperlegible, system-ui, sans-serif\"\n"),
        "{model}"
    );
    assert!(model.contains("  - value: \"1.5rem\"\n"), "{model}");
    assert!(model.contains("  - value: \"120ms\"\n"), "{model}");
    // Each pair in each theme, with its ratio in hundredths.
    assert!(
        model.contains("The ContrastPair LightColorInkOnColorPaper has:\n  - ratio: 1480\n"),
        "{model}"
    );
    assert!(
        model.contains(
            "The ContrastPair DarkColorLinkOnColorPaper has:\n  - large: true\n  - minimum: 300\n"
        ),
        "{model}"
    );
    assert!(text(&out).contains("the design tokens pass the checks"));
    // Deterministic.
    let again = qed(&["lift", "--tokens", &fixture("harbour.tokens.json")]);
    assert_eq!(out.stdout, again.stdout);
}

#[test]
fn a_lifted_model_is_canonical_and_passes_the_gate() {
    let dir = scratch("harbour");
    let model = dir.join("harbour.tuml");
    let out = qed(&[
        "lift",
        "--tokens",
        &fixture("harbour.tokens.json"),
        "--theme",
        &format!("high-contrast={}", fixture("harbour.high-contrast.json")),
        "--out",
        model.to_str().unwrap(),
    ]);
    assert!(out.status.success(), "{}", text(&out));
    assert!(
        dir.join("design.tuml").exists(),
        "the design classes are written beside the model"
    );
    let written = std::fs::read_to_string(&model).unwrap();
    // A theme given as a file: its tokens and pairs.
    assert!(
        written.contains("The Token HighContrastColorInk has:"),
        "{written}"
    );
    assert!(
        written
            .contains("The ContrastPair HighContrastColorInkOnColorPaper has:\n  - ratio: 2100\n"),
        "{written}"
    );
    let fmt = qed(&["fmt", "--check", model.to_str().unwrap()]);
    assert!(fmt.status.success(), "{}", text(&fmt));
    if let Some(g) = gate(&model) {
        assert!(g.contains("passes the gate"), "{g}");
    }
}

#[test]
fn a_pair_below_the_contrast_minimum_is_reported_with_a_fix() {
    let dir = scratch("faded");
    let model = dir.join("faded.tuml");
    let out = qed(&[
        "lift",
        "--tokens",
        &fixture("faded.tokens.json"),
        "--out",
        model.to_str().unwrap(),
    ]);
    let t = text(&out);
    assert!(!out.status.success(), "{t}");
    assert!(t.contains("faded.tokens.json:4:5: error[DT.Contrast] org.qedra.contrast[0]: color.caption on color.surface: contrast 2.61:1, below the 4.5:1 that normal text needs"), "{t}");
    assert!(
        t.contains("hint: make color.caption #767676 (contrast 4.54:1)"),
        "{t}"
    );
    // The model is written, and the gate rejects the pair again.
    let written = std::fs::read_to_string(&model).unwrap();
    assert!(written.contains("  - ratio: 261\n"), "{written}");
    if let Some(g) = gate(&model) {
        assert!(
            g.contains("I.Rule") && g.contains("text is readable on its background"),
            "{g}"
        );
    }
}

#[test]
fn aliases_cycles_and_colours_are_checked() {
    let out = qed(&[
        "lift",
        "--tokens",
        &fixture("broken.tokens.json"),
        "--check",
    ]);
    let t = text(&out);
    assert!(!out.status.success(), "{t}");
    assert!(t.contains("error[DT.Alias] color.button: the alias {color.brand-bleu} names no token\n  hint: did you mean {color.brand-blue}?"), "{t}");
    assert!(t.contains("error[DT.Cycle] color.ebb: the aliases form a cycle: color.ebb → color.flow → color.tide → color.ebb"), "{t}");
    assert_eq!(
        t.matches("DT.Cycle").count(),
        1,
        "a cycle is reported once: {t}"
    );
    assert!(
        t.contains("error[DT.Colour] color.rust: not a valid color: \"#12345\" has 5 digits"),
        "{t}"
    );
    assert!(
        t.contains(
            "error[DT.Alias] org.qedra.contrast[0]: the pair's {color.paper} names no token"
        ),
        "{t}"
    );
    // Nothing is written when an alias names nothing.
    assert!(!t.contains("Model "), "{t}");
    let json = qed(&[
        "lift",
        "--tokens",
        &fixture("broken.tokens.json"),
        "--check",
        "--format",
        "json",
    ]);
    let items: serde_json::Value = serde_json::from_slice(&json.stdout).unwrap();
    let first = items
        .as_array()
        .unwrap()
        .iter()
        .find(|d| d["element"] == "color.button")
        .unwrap();
    assert_eq!(first["rule"], "DT.Alias");
    assert_eq!(first["severity"], "Error");
    assert_eq!(first["element"], "color.button");
    assert!(first["location"]["line"].as_u64().unwrap() > 1);
}
