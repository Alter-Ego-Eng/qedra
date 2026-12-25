//! The generated package is in `ruff format` layout, and clean under its
//! rules, at the profile's line length (`[mcp] line_length`, 88 by
//! default): checked with ruff when it is installed, as in CI.

use std::path::{Path, PathBuf};
use std::process::Command;

use qed_cartridge_api::{Cartridge, Emitter, Input};
use qed_cartridge_python_mcp::PythonMcp;

const RULES: &str = "E,F,W,I,N,UP,B,S,SIM,C4,PIE,RET,RUF";

/// Objects, a union, an owner pair, and texts of many lengths.
const OBJECTS: &str = r#"Model Works, version 1.
> Loads on a site.

A Colour is one of: Red, Green, Blue.

A Lid is abstract.
> A cover, of one of its kinds.

A RoundLid is a kind of Lid and has:
  - width: integer from 0 to 9

A SquareLid is a kind of Lid and has:
  - side: integer from 0 to 9
  - colours: list of at least 1 and at most 4 Colour

A Box has:
> What is weighed, with a description long enough to be wrapped on two lines by the printer.
  - size: integer from 0 to 9
    > The size of the box, said at such a length that the field needs several lines.
  - lid: Lid
  - spare: optional Colour

A Floor has:
  - level: integer from 0 to 20, initially 0

A Wall has:
  - height: integer from 0 to 9000, initially 2700

A Load belongs to a Floor or a Wall and has:
  - weight: integer from 0 to 100000, initially 0

Association Supports:
  - floor: optional Floor
  - loads: list of Load

Association Carries:
  - wall: optional Wall
  - loads: list of Load

Operation weigh with load (Load) gives integer from 0 to 100000.
> The weight of a load.

Operation weight with crate (Box) and colour (Colour) gives integer from 0 to 9.
> Weighs a crate.

Operation count with name (text of at most 12 characters) gives integer from 0 to 9.
> Counts "crates" of a name; a description with quotes, long enough to be split in the table of tools and in the server.
"#;

fn root() -> &'static Path {
    Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../.."))
}

fn generate(model: &str, profile: &str, width: usize) -> Emitter {
    let profile = profile.replace("[mcp]\n", &format!("[mcp]\nline_length = {width}\n"));
    let profile = qed_mda::Profile::parse(&profile).unwrap();
    let model = qed_model::lowering::lower(&qed_model::tuml::parse(model).unwrap());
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
    out
}

fn written(out: &Emitter, name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("qed-mcp-layout-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    for (path, body) in out.files() {
        let p = dir.join(path);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, body).unwrap();
    }
    dir
}

fn ruff(args: &[String], dir: &Path) {
    let r = Command::new("ruff")
        .args(args)
        .arg(dir)
        .current_dir(dir)
        .output()
        .unwrap();
    assert!(
        r.status.success(),
        "ruff {}:\n{}{}",
        args.join(" "),
        String::from_utf8_lossy(&r.stdout),
        String::from_utf8_lossy(&r.stderr)
    );
}

#[test]
fn the_package_is_as_ruff_lays_it_out_at_every_width() {
    if Command::new("ruff").arg("--version").output().is_err() {
        eprintln!("skipped: ruff not found");
        return;
    }
    let read = |p: &str| std::fs::read_to_string(root().join(p)).unwrap();
    let calculator = read("model/fixtures/calculator.tuml");
    let models = [
        ("calculator", calculator.as_str(), read("profiles/mcp.toml")),
        (
            "objects",
            OBJECTS,
            "name = \"mcp\"\ncartridges = [\"python-mcp\"]\n\n[mcp]\nlibrary = \"works\"\n"
                .to_string(),
        ),
    ];
    for (name, model, profile) in &models {
        for width in [88, 100, 120] {
            let dir = written(&generate(model, profile, width), &format!("{name}-{width}"));
            // Magic trailing commas kept (ruff's default) and ignored: the
            // layout is ruff's own either way.
            for skip in ["false", "true"] {
                ruff(
                    &[
                        "format".into(),
                        "--isolated".into(),
                        "--no-cache".into(),
                        "--diff".into(),
                        format!("--line-length={width}"),
                        format!("--config=format.skip-magic-trailing-comma={skip}"),
                    ],
                    &dir,
                );
            }
            // With the generated pyproject: its width and first-party modules.
            ruff(
                &[
                    "check".into(),
                    "--no-cache".into(),
                    "--output-format=concise".into(),
                    format!("--select={RULES}"),
                ],
                &dir,
            );
            let _ = std::fs::remove_dir_all(&dir);
        }
    }
}
