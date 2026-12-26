//! The package generated for the Contacts fixture is the committed one; what
//! cannot be generated is refused with the reason; the settings of a profile
//! choose the types; whatever a model's author writes in a description stays
//! text. That the types compile, are laid out as `prettier` does and do what
//! they say is tested by `scripts/check-typescript-types.sh`, on every model.

use std::path::Path;

use qed_cartridge_api::{Cartridge, CartridgeError, Emitter, Input};
use qed_cartridge_typescript_types::TypeScriptTypes;
use qed_mda::Profile;

fn root() -> &'static Path {
    Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../.."))
}

fn run(text: &str, profile: Option<&str>) -> Result<Emitter, CartridgeError> {
    let model = qed_model::lowering::lower(&qed_model::tuml::parse(text).unwrap());
    let profile = profile.map(|p| Profile::parse(p).unwrap());
    let mut out = Emitter::default();
    TypeScriptTypes.run(
        &Input {
            used: &[],
            model: &model,
            profile: "types",
            platform: None,
            cartridges: &["typescript-types".to_string()],
            settings: profile.as_ref(),
        },
        &mut out,
    )?;
    Ok(out)
}

fn file<'a>(out: &'a Emitter, name: &str) -> &'a str {
    &out.files()[&format!("src/{name}.ts")]
}

#[test]
fn contacts_are_as_committed() {
    let text = std::fs::read_to_string(root().join("model/fixtures/contacts.tuml")).unwrap();
    let profile = std::fs::read_to_string(root().join("profiles/types.toml")).unwrap();
    let out = run(&text, Some(&profile)).unwrap();
    // The profile says the defaults.
    assert_eq!(out.files(), run(&text, None).unwrap().files());
    let base = root().join("generated/types/contacts/typescript-types");
    for (path, body) in out.files() {
        let file = base.join(path);
        if std::env::var_os("QED_BLESS").is_some() {
            std::fs::create_dir_all(file.parent().unwrap()).unwrap();
            std::fs::write(&file, body).unwrap();
        }
        let committed = std::fs::read_to_string(&file).unwrap_or_default();
        assert!(committed == *body, "{path} differs: QED_BLESS=1 records it");
    }
}

const BOXES: &str = r#"Model M, version 1.

A Lid is abstract.

A Cap is a kind of Lid and has:
  - kind of cap: integer from 0 to 9

A Box has:
  - inner lid: Lid
  - level: integer from 0 to 9, initially 0
  - weight: integer

Rule "not full" for a Box:
  the level is less than 9.
"#;

/// The settings of the profile, one by one.
#[test]
fn settings_choose_the_types() {
    let with = |settings: &str| {
        let profile = format!("name = \"types\"\ncartridges = []\n[types]\n{settings}\n");
        run(BOXES, Some(&profile)).unwrap()
    };
    let plain = with("");
    let model = file(&plain, "model");
    for said in [
        "export interface Box extends CheckedObject<\"Box\"> {",
        "  readonly id: BoxId;\n",
        "  readonly kind: \"Cap\";\n",
        "  innerLid: keyed(\"inner_lid\", Lid),\n",
        "\"Box.notFull\": (it) => isLess(it.level, 9),",
        // A range a `number` holds, and none.
        "  readonly level: number;\n",
        "  readonly weight: bigint;\n",
    ] {
        assert!(model.contains(said), "{said}: {model}");
    }
    assert!(!file(&with("identity = false"), "model").contains("BoxId"));
    let own = with("json = \"canonical\"");
    assert!(file(&own, "model").contains("  innerLid: Lid,\n"));
    assert!(file(&own, "codec").contains("const CANONICAL: boolean = true;"));
    let unchecked = with("checks = false");
    let model = file(&unchecked, "model");
    assert!(model.contains("export interface Box {"), "{model}");
    assert!(!model.contains("rules"), "{model}");
    assert!(file(&unchecked, "values").contains("const CHECKS: boolean = false;"));
    // A profile that generates from its own models may write some only.
    assert!(with("models = [\"Qed\"]").files().is_empty());
}

#[test]
fn what_it_cannot_say_is_refused() {
    let refused = |body: &str| match run(&format!("Model M, version 1.\n\n{body}"), None) {
        Err(e) => e.to_string(),
        Ok(out) => panic!("generated:\n{}", file(&out, "model")),
    };
    let secret = refused("A User has:\n  - code: text of at most 9 characters, secret\n");
    assert!(secret.contains("does not protect"), "{secret}");
    // What `data-types.tuml` refuses, for every language.
    let empty = refused("A Lid is abstract.\n\nA Box has:\n  - lid: Lid\n");
    assert!(empty.contains("without kinds"), "{empty}");
}

/// No text of a model leaves the comment or the literal it is written in.
#[test]
fn descriptions_and_names_never_become_code() {
    let text = include_str!("hostile.tuml");
    let out = run(text, None).unwrap();
    for (name, body) in out.files().iter().filter(|(n, _)| n.ends_with(".ts")) {
        let code = without_comments(body);
        assert!(
            !code.contains("throw new Error(\"PWN\")"),
            "{name}:\n{code}"
        );
        // A comment is read by the compiler when it begins with such a word.
        for directive in ["* @ts-", "* @deprecated", "* @internal"] {
            assert!(!body.contains(directive), "{name}: {directive}");
        }
    }
    assert!(file(&out, "model").contains("PWN"));
}

/// The text with its comments cut out, each to the first `*/`.
fn without_comments(text: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(at) = rest.find("/**") {
        out += &rest[..at];
        rest = rest[at..].split_once("*/").expect("a comment ends").1;
    }
    out + rest
}
