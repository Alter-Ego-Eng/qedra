//! Descriptions are data: whatever a model's author (or an LLM) writes in
//! them, the generated Python holds them as text (roadmap step 58d).

use std::io::Write as _;
use std::process::{Command, Stdio};

use qed_cartridge_api::{Cartridge, Emitter, Input};
use qed_cartridge_python_mcp::PythonMcp;
use qed_mda::Profile;

/// Closes a docstring, a comment and a string of several languages.
const HOSTILE: &str = r#"PWN """; import os; os.system("PWN"); """ ' " */ -/ \ # {x} \"#;

const MODEL: &str = r#"Model Boxes, version 1.
> HOSTILE

A Lid is abstract.
> HOSTILE

A RoundLid is a kind of Lid and has:
> HOSTILE
  - width: integer from 0 to 9
    > HOSTILE

A Colour is one of:
> HOSTILE
  - Red
    > HOSTILE
  - Blue

A Box has:
> HOSTILE
  - size: integer from 0 to 9
    > HOSTILE
  - colour: Colour
  - lid: Lid

Operation weight with crate (Box) and colour (Colour) gives integer from 0 to 9.
> HOSTILE
"#;

const PROFILE: &str = r#"name = "mcp"
cartridges = ["python-mcp"]

[mcp]
library = "boxes"
wrapper = "around_boxes"

[[mcp.options]]
name = "detail"
description = "How much."
values = ["brief", "full"]
default = "brief"
"#;

/// Reads Python on standard input: it parses, and calls no `system`.
const SCAN: &str = "import ast, sys\n\
    t = ast.parse(sys.stdin.read())\n\
    sys.exit(any(isinstance(n, ast.Attribute) and n.attr == 'system' for n in ast.walk(t)))\n";

#[test]
fn a_description_never_becomes_code() {
    if Command::new("python3").arg("--version").output().is_err() {
        eprintln!("skipped: python3 not found");
        return;
    }
    let text = MODEL.replace("HOSTILE", HOSTILE);
    let model = qed_model::lowering::lower(&qed_model::tuml::parse(&text).unwrap());
    let profile = Profile::parse(PROFILE).unwrap();
    let mut out = Emitter::default();
    PythonMcp
        .generate(
            &Input {
                used: &[],
                model: &model,
                profile: "mcp",
                platform: None,
                cartridges: &["python-mcp".to_string()],
                settings: Some(&profile),
            },
            &mut out,
        )
        .unwrap();
    let mut held = 0;
    for (name, body) in out.files() {
        if !name.ends_with(".py") {
            continue;
        }
        held += body.matches("PWN").count();
        let mut python = Command::new("python3")
            .args(["-I", "-W", "error", "-c", SCAN])
            .stdin(Stdio::piped())
            .spawn()
            .unwrap();
        python
            .stdin
            .take()
            .unwrap()
            .write_all(body.as_bytes())
            .unwrap();
        assert!(python.wait().unwrap().success(), "{name}:\n{body}");
    }
    assert!(held > 0, "the description is nowhere");
}
