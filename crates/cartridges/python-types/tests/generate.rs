//! The package generated for the Contacts fixture is the committed one; what
//! cannot be generated is refused with the reason; whatever a model's author
//! writes in a description stays text; and the package of every model of the
//! repository is laid out as `ruff format` does. What the types do in Python
//! is tested by `scripts/check-python-types.sh`.

use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use qed_cartridge_api::{Cartridge, CartridgeError, Emitter, Input};
use qed_cartridge_python_types::PythonTypes;
use qed_mda::Profile;
use qed_model::ir::Model;

const RULES: &str = "E,F,W,I,N,UP,B,S,SIM,C4,PIE,RET,RUF";

fn root() -> &'static Path {
    Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../.."))
}

fn run(text: &str, profile: Option<&str>) -> Result<Emitter, CartridgeError> {
    let model = qed_model::lowering::lower(&qed_model::tuml::parse(text).unwrap());
    let profile = profile.map(|p| Profile::parse(p).unwrap());
    let mut out = Emitter::default();
    PythonTypes.run(
        &Input {
            used: &[],
            model: &model,
            profile: "types",
            platform: None,
            cartridges: &["python-types".to_string()],
            settings: profile.as_ref(),
        },
        &mut out,
    )?;
    Ok(out)
}

fn module(out: &Emitter) -> &str {
    let mut files = out.files().iter();
    files.find(|(p, _)| p.ends_with("/model.py")).unwrap().1
}

#[test]
fn contacts_are_as_committed() {
    let text = std::fs::read_to_string(root().join("model/fixtures/contacts.tuml")).unwrap();
    let profile = std::fs::read_to_string(root().join("profiles/types.toml")).unwrap();
    let out = run(&text, Some(&profile)).unwrap();
    // The profile says the defaults.
    assert_eq!(out.files(), run(&text, None).unwrap().files());
    let base = root().join("generated/types/contacts/python-types");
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

/// The settings of the profile, one by one.
#[test]
fn settings_choose_the_types() {
    let text = "Model M, version 1.\n\nA Lid is abstract.\n\nA Cap is a kind of Lid and has:\n  - kind of cap: integer from 0 to 9\n\nA Box has:\n  - lid: Lid\n  - level: integer from 0 to 9, initially 0\n\nRule \"not full\" for a Box:\n  the level is less than 9.\n";
    let with = |settings: &str| {
        let profile = format!("name = \"types\"\ncartridges = []\n[types]\n{settings}\n");
        module(&run(text, Some(&profile)).unwrap()).to_string()
    };
    let plain = with("");
    assert!(plain.contains("    id: BoxId\n"), "{plain}");
    assert!(plain.contains("kind: Literal[\"Cap\"]"), "{plain}");
    let rule = "check_rule(\"Box.notFull\", self.level < 9)";
    assert!(plain.contains(rule), "{plain}");
    let values = with("identity = false");
    assert!(!values.contains("BoxId"), "{values}");
    let own = with("json = \"canonical\"");
    assert!(own.contains("__kind_of__ = \"Lid\""), "{own}");
    assert!(!own.contains("Literal"), "{own}");
    let unchecked = with("checks = false");
    assert!(!unchecked.contains("__post_init__"), "{unchecked}");
    assert!(unchecked.contains("No object is checked when it is made"));
    // A profile that generates from its own models may write some only.
    let other = "name = \"types\"\ncartridges = []\n[types]\nmodels = [\"Qed\"]\n";
    assert!(run(text, Some(other)).unwrap().files().is_empty());
}

#[test]
fn what_it_cannot_say_is_refused() {
    let refused = |body: &str| match run(&format!("Model M, version 1.\n\n{body}"), None) {
        Err(e) => e.to_string(),
        Ok(out) => panic!("generated:\n{}", module(&out)),
    };
    let secret = refused("A User has:\n  - code: text of at most 9 characters, secret\n");
    assert!(secret.contains("does not protect"), "{secret}");
    let kinds = "A Lid is abstract.\n\nA Cap is a kind of Lid and has:\n";
    let tag = refused(&format!("{kinds}  - kind: integer from 0 to 9\n"));
    assert!(
        tag.contains("Cap.kind") && tag.contains("would hide"),
        "{tag}"
    );
    let general = refused(
        "A Lid has:\n  - size: integer from 0 to 9\n\nA Cap is a kind of Lid and has:\n  - width: integer from 0 to 9\n",
    );
    assert!(general.contains("Lid") && general.contains("make it abstract"));
    let empty = refused("A Lid is abstract.\n\nA Box has:\n  - lid: Lid\n");
    assert!(empty.contains("without kinds"), "{empty}");
    let twice = refused("A Box has:\n  - id: integer from 0 to 9\n");
    assert!(twice.contains("the same name"), "{twice}");
    let types = refused(
        "A BoxState is one of: One, Two.\n\nA Box has:\n  - size: integer from 0 to 9, initially 0\n\nState machine State for a Box:\n  - states: Open (initial)\n  - on go, Open becomes Open\n",
    );
    assert!(types.contains("two types"), "{types}");
}

/// Closes a docstring, a comment and a string of several languages.
const HOSTILE: &str = r#"PWN """; import os; os.system("PWN"); """ ' " */ -/ \ # {x} \"#;

const NAMES: &str = r#"Model Boxes, version 1.
> HOSTILE

A Colour is one of:
> HOSTILE
  - None
    > HOSTILE
  - True

A Lid is abstract.
> HOSTILE

A RoundLid is a kind of Lid and has:
> HOSTILE
  - width: measure in millimetres from 0 to 9
    > HOSTILE

A Code is text of at most 9 characters written as one or more characters of "\"'\\[]{}".
> HOSTILE

A Personal is one of: Literal, Decimal.

A Decimal is a kind of Lid and has:
  - size: Personal, initially Decimal

A Box has:
> HOSTILE
  - str: text of at most 9 characters, initially "\"\"\" \\"
    > HOSTILE
  - int: integer from 0 to 9
  - tuple: list of at most 2 Colour
  - lambda: boolean
  - self: decimal
  - date: date
  - dt: optional moment
  - lid: Lid
  - code: code

Rule "hostile" for a Box:
  the str is not equal to "PWN \"\"\"" and the lambda is equal to false.
"#;

/// Reads Python on standard input: it parses, and calls no `system`.
const SCAN: &str = "import ast, sys\n\
    t = ast.parse(sys.stdin.read())\n\
    sys.exit(any(isinstance(n, ast.Attribute) and n.attr == 'system' for n in ast.walk(t)))\n";

#[test]
fn descriptions_and_names_never_become_code() {
    if Command::new("python3").arg("--version").output().is_err() {
        eprintln!("skipped: python3 not found");
        return;
    }
    let out = run(&NAMES.replace("HOSTILE", HOSTILE), None).unwrap();
    assert!(module(&out).contains("PWN"));
    for (name, body) in out.files().iter().filter(|(n, _)| n.ends_with(".py")) {
        let mut python = Command::new("python3")
            .args(["-I", "-W", "error", "-c", SCAN])
            .stdin(Stdio::piped())
            .spawn()
            .unwrap();
        let mut stdin = python.stdin.take().unwrap();
        stdin.write_all(body.as_bytes()).unwrap();
        drop(stdin);
        assert!(python.wait().unwrap().success(), "{name}:\n{body}");
    }
    written(&out, "hostile", ruff_accepts);
}

fn written(out: &Emitter, name: &str, check: impl Fn(&Path)) {
    let dir: PathBuf =
        std::env::temp_dir().join(format!("qed-types-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    for (path, body) in out.files() {
        let p = dir.join(path);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, body).unwrap();
    }
    check(&dir);
    let _ = std::fs::remove_dir_all(&dir);
}

/// Laid out as ruff does, and clean under its rules.
fn ruff_accepts(dir: &Path) {
    let layout = [
        "format",
        "--isolated",
        "--no-cache",
        "--diff",
        "--config=format.skip-magic-trailing-comma=true",
    ];
    let rules = [
        "check",
        "--no-cache",
        "--output-format=concise",
        &format!("--select={RULES}"),
        // `Secret` names a value of an enumeration (accepted-findings.tsv);
        // a class called `Decimal` is escaped as `Decimal_`.
        "--ignore=S105,N801",
    ];
    for args in [&layout[..], &rules[..]] {
        let Ok(r) = Command::new("ruff")
            .args(args)
            .arg(".")
            .current_dir(dir)
            .output()
        else {
            eprintln!("skipped: ruff not found");
            return;
        };
        assert!(
            r.status.success(),
            "ruff {}:\n{}{}",
            args.join(" "),
            String::from_utf8_lossy(&r.stdout),
            String::from_utf8_lossy(&r.stderr)
        );
    }
}

/// The same cartridge writes the types of any of qed's own models, by the
/// settings of the profile `self` alone.
#[test]
fn every_self_model_gives_clean_types() {
    fn read(name: &str, done: &mut Vec<(String, Model)>) -> Vec<Model> {
        let path = root().join("model/self").join(format!("{name}.tuml"));
        let text = std::fs::read_to_string(path).unwrap();
        // `Model Machines, version 1, uses Expressions and Types.`
        let header = text.lines().next().unwrap().trim_end_matches('.');
        let uses = header.split("uses ").nth(1).unwrap_or("");
        let uses = uses.replace(" and ", ", ");
        let mut used: Vec<Model> = Vec::new();
        for u in uses.split(", ").filter(|u| !u.is_empty()) {
            let file = u.trim().to_ascii_lowercase();
            for m in read(&file, done) {
                if !used.iter().any(|k| k.name == m.name) {
                    used.push(m);
                }
            }
        }
        let model = qed_model::tuml::parse_with(&text, &used).unwrap();
        if !done.iter().any(|(n, _)| n == name) {
            done.push((name.to_string(), model.clone()));
        }
        used.push(model);
        used
    }
    let profile = std::fs::read_to_string(root().join("profiles/self.toml")).unwrap();
    let profile = profile.replace("models = [\"Qed\"]", "");
    let profile = Profile::parse(&profile).unwrap();
    for path in &profile.models {
        let name = Path::new(path).file_stem().unwrap().to_str().unwrap();
        let mut used = read(name, &mut Vec::new());
        let model = used.pop().unwrap();
        let mut out = Emitter::default();
        let made = PythonTypes.run(
            &Input {
                used: &used,
                model: &model,
                profile: "self",
                platform: None,
                cartridges: &[],
                settings: Some(&profile),
            },
            &mut out,
        );
        made.unwrap_or_else(|e| panic!("{name}: {e}"));
        assert!(out.files().keys().all(|p| p.starts_with("python/")));
        written(&out, name, ruff_accepts);
    }
}

/// Every model of the repository gives a package, or a refusal that says why.
#[test]
fn every_model_gives_clean_types_or_a_reason() {
    let own = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/parcels.tuml");
    let mut paths = vec![PathBuf::from(own)];
    for folder in ["model/domain", "model/fixtures"] {
        for entry in std::fs::read_dir(root().join(folder)).unwrap() {
            paths.push(entry.unwrap().path());
        }
    }
    paths.sort();
    let (mut made, mut refused) = (0, Vec::new());
    for path in paths
        .iter()
        .filter(|p| p.extension().is_some_and(|e| e == "tuml"))
    {
        let text = std::fs::read_to_string(path).unwrap();
        // Models that use others are read with them by `qed gen`.
        if qed_model::tuml::parse(&text).is_err() {
            continue;
        }
        let name = path.file_stem().unwrap().to_string_lossy().into_owned();
        match run(&text, None) {
            Ok(out) => {
                written(&out, &name, ruff_accepts);
                made += 1;
            }
            Err(e) => refused.push(format!("{name}: {e}")),
        }
    }
    assert!(
        made > 25,
        "{made} packages; refused:\n{}",
        refused.join("\n")
    );
    for e in &refused {
        let known = ["does not protect", "make it abstract", "without kinds"];
        assert!(known.iter().any(|k| e.contains(k)), "{e}");
    }
}
