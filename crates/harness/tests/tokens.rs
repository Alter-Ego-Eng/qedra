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

/// The report on a file with these contents, and whether it passed.
fn told(name: &str, contents: &str) -> (bool, String) {
    let file = scratch(name).join("own.tokens.json");
    std::fs::write(&file, contents).unwrap();
    let out = qed(&["lift", "--tokens", file.to_str().unwrap(), "--check"]);
    (out.status.success(), text(&out))
}

/// Each mistake in the value of a token is told at the token, with what is
/// wrong: nothing is guessed, and nothing wrong goes through.
#[test]
fn a_value_that_does_not_fit_its_type_is_told() {
    for (n, (kind, value, said)) in [
        ("color", r#""red""#, "\"red\" is not a colour (#rrggbb)"),
        (
            "color",
            r##""#12345g""##,
            "has characters that are not hexadecimal digits",
        ),
        ("color", "7", "a colour is a string or an object"),
        (
            "color",
            "{}",
            "a colour object needs `colorSpace` and `components`",
        ),
        (
            "color",
            r#"{"colorSpace": "oklch", "components": [0.7, 0.1, 200]}"#,
            "the colour space \"oklch\" is read only with its `hex` fallback",
        ),
        (
            "color",
            r#"{"colorSpace": "srgb", "components": [0.5, 2, 0]}"#,
            "three components, each from 0 to 1",
        ),
        (
            "color",
            r#"{"colorSpace": "srgb", "components": [0, 0, 0], "alpha": 50}"#,
            "the alpha is not a number from 0 to 1",
        ),
        (
            "dimension",
            r#""16pt""#,
            "the unit \"pt\" is not one of px, rem",
        ),
        ("dimension", r#""16""#, "the unit is missing"),
        ("dimension", r#""widepx""#, "does not start with a number"),
        (
            "dimension",
            r#"{"value": "16", "unit": "px"}"#,
            "the value is not a number",
        ),
        ("dimension", "16", "it is no number with a unit"),
        (
            "duration",
            r#""2min""#,
            "the unit \"min\" is not one of ms, s",
        ),
        (
            "number",
            r#""7""#,
            "it is written otherwise than as a number",
        ),
        (
            "fontFamily",
            "[]",
            "a font family is a name or a list of names",
        ),
        (
            "fontWeight",
            "1001",
            "a font weight is a number from 1 to 1000 or a name",
        ),
        (
            "cubicBezier",
            "[0, 0, 1]",
            "a cubic Bézier curve is four numbers",
        ),
        (
            "cubicBezier",
            "[1.2, 0, 0.5, 1]",
            "the first and the third number of a curve are from 0 to 1",
        ),
        (
            "colour",
            r##""#123456""##,
            "the type \"colour\" is not a DTCG type",
        ),
    ]
    .into_iter()
    .enumerate()
    {
        let file = format!("{{\n  \"own\": {{ \"$type\": \"{kind}\", \"$value\": {value} }}\n}}\n");
        let (passed, t) = told(&format!("value-{n}"), &file);
        assert!(!passed && t.contains(said), "{kind} {value}: {t}");
        assert!(
            t.contains("own.tokens.json:2:3: error["),
            "{kind} {value}: {t}"
        );
    }
}

/// Every form in which a value may be written is read, and written in one.
#[test]
fn each_form_of_a_value_is_written_in_one() {
    for (n, (kind, value, written)) in [
        ("color", r##""#1af""##, "#11aaff"),
        ("color", r##""#1af8""##, "#11aaff88"),
        ("color", r##""#11AAFF80""##, "#11aaff80"),
        (
            "color",
            r##"{"colorSpace": "oklch", "components": [0.7, 0.1, 200], "hex": "#336699", "alpha": 0.5}"##,
            "#33669980",
        ),
        ("dimension", r#"{"value": 1.5, "unit": "rem"}"#, "1.5rem"),
        ("dimension", "0", "0px"),
        ("duration", r#""200 ms""#, "200ms"),
        ("number", "1.25", "1.25"),
        ("fontFamily", r#""Inter""#, "Inter"),
        ("fontWeight", r#""bold""#, "bold"),
        ("cubicBezier", "[0.2, -0.5, 1, 1.5]", "[0.2,-0.5,1,1.5]"),
    ]
    .into_iter()
    .enumerate()
    {
        let file = scratch(&format!("form-{n}")).join("own.tokens.json");
        let contents =
            format!("{{\"own\": {{\"$type\": \"{kind}\", \"$value\": {value}}}}}");
        std::fs::write(&file, contents).unwrap();
        let out = qed(&["lift", "--tokens", file.to_str().unwrap()]);
        let t = text(&out);
        assert!(out.status.success(), "{kind} {value}: {t}");
        let line = format!("  - value: \"{written}\"\n");
        assert!(t.contains(&line), "{kind} {value}: {t}");
    }
}

/// A file that is laid out otherwise, and pairs that say too little.
#[test]
fn groups_names_and_pairs_are_told() {
    let pairs = |list: &str| {
        format!(
            "{{\"$extensions\": {{\"org.qedra.contrast\": {list}}}, \"ink\": {{\"$type\": \"color\", \"$value\": \"#000\"}}, \"paper\": {{\"$type\": \"color\", \"$value\": \"#fff\"}}}}"
        )
    };
    let pair = |more: &str| {
        pairs(&format!(
            "[{{\"text\": \"{{ink}}\", \"background\": \"{{paper}}\"{more}}}]"
        ))
    };
    for (n, (contents, said)) in [
        ("[]".to_string(), "a DTCG file is a JSON object"),
        ("{".to_string(), "own.tokens.json: EOF"),
        (
            r#"{"own": 7}"#.to_string(),
            "error[DT.Value] own: neither a group nor a token",
        ),
        (pairs("7"), "the contrast pairs are not a list"),
        (
            pairs(r#"[{"text": "{ink}"}]"#),
            "a pair needs a `text` and a `background` token",
        ),
        (
            pair(", \"minimum\": 22"),
            "the minimum is not a ratio from 1 to 21",
        ),
        (
            pair(", \"minimum\": 3"),
            "the minimum 3:1 is below WCAG 2.2's 4.5:1 for normal text",
        ),
        (
            pair(", \"large\": true, \"minimum\": 2.5"),
            "the minimum 2.5:1 is below WCAG 2.2's 3:1 for large text",
        ),
    ]
    .into_iter()
    .enumerate()
    {
        let (passed, t) = told(&format!("layout-{n}"), &contents);
        assert!(!passed && t.contains(said), "{contents}: {t}");
    }
    // More than is needed may be asked for; black on white has the most.
    let (passed, t) = told("layout-more", &pair(", \"minimum\": 21"));
    assert!(passed, "{t}");
    // A name that an alias could not say is a warning.
    let dotted = r##"{"a.b": {"$type": "color", "$value": "#000"}}"##;
    let (passed, t) = told("layout-name", dotted);
    assert!(passed && t.contains("warning[DT.Name]"), "{t}");
    assert!(t.contains("rename it, for example \"a-b\""), "{t}");
}

/// Types that do not agree, and pairs in themes: what cannot be checked is
/// said, never passed over.
#[test]
fn types_and_themes_are_told() {
    let pair = |tokens: &str| {
        format!(
            r#"{{"$extensions": {{"org.qedra.contrast": [{{"text": "{{color.ink}}", "background": "{{color.paper}}"}}]}}, {tokens}}}"#
        )
    };
    let ink = |v: &str| format!(r#""ink": {{"$type": "color", "$value": "{v}"}}"#);
    let paper = |v: &str| format!(r#""paper": {{"$type": "color", "$value": "{v}"}}"#);
    for (n, (contents, passes, said)) in [
        (
            r#"{"own": {"$value": "1px"}}"#.to_string(),
            false,
            "the token has no type, and no group above it has one",
        ),
        (
            r##"{"blue": {"$type": "color", "$value": "#00f"}, "gap": {"$type": "dimension", "$value": "{blue}"}}"##
                .to_string(),
            false,
            "the alias has type dimension, the token it ends at (blue) has type color",
        ),
        // Of two themes, and the token that names it is of none.
        (
            format!(
                r#"{{"color": {{"light": {{{}}}, "dark": {{{}}}}}, "own": {{"$type": "color", "$value": "{{color.ink}}"}}}}"#,
                ink("#000"),
                ink("#fff")
            ),
            false,
            "names a token of several themes, and this token has none",
        ),
        // Readable in the light theme, and not in the dark one.
        (
            pair(&format!(
                r#""color": {{"light": {{{}, {}}}, "dark": {{{}, {}}}}}"#,
                ink("#000"),
                paper("#fff"),
                ink("#333"),
                paper("#000")
            )),
            false,
            "color.dark.ink on color.dark.paper in the dark theme: contrast 1.6",
        ),
        (
            pair(&format!(
                r#""color": {{"light": {{{}, {}}}, "dark": {{{}}}}}"#,
                ink("#000"),
                paper("#fff"),
                ink("#fff")
            )),
            true,
            "is not checked in the dark theme: a token is missing there",
        ),
        (
            pair(&format!(r#""color": {{{}, {}}}"#, ink("#000"), paper("#ffffff80"))),
            true,
            "the background color.paper is translucent",
        ),
        (
            pair(&format!(
                r#""color": {{{}, "paper": {{"$type": "dimension", "$value": "1px"}}}}"#,
                ink("#000")
            )),
            false,
            "color.ink or color.paper is not a valid colour",
        ),
    ]
    .into_iter()
    .enumerate()
    {
        let (passed, t) = told(&format!("themes-{n}"), &contents);
        assert!(passed == passes && t.contains(said), "{contents}: {t}");
    }
}
