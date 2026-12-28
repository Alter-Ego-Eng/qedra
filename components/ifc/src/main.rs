//! `qedra-ifc`: edits of a building in its own IFC file, from the command line.

use std::io::Write;
use std::process::ExitCode;

use qed_ifc::format::Version;
use qed_ifc::{Building, NAME, edit, look};

const USAGE: &str = "\
  look FILE.ifc                                   the spaces, windows and doors, with their sizes
  edit FILE.ifc --edits E.json --out NEW.ifc [--report R.json]
  grammar IFC2X3|IFC4|IFC4X3                      the grammar files of that version are read by";

fn run(args: &[String]) -> Result<(), String> {
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let read = |path: &str| std::fs::read(path).map_err(|e| format!("{path}: {e}"));
    let write =
        |path: &str, data: &[u8]| std::fs::write(path, data).map_err(|e| format!("{path}: {e}"));
    let json = |v: &serde_json::Value| serde_json::to_string_pretty(v).map_err(|e| e.to_string());
    match args.as_slice() {
        ["look", file] => {
            let b = Building::read(&read(file)?).map_err(|e| format!("{file}: {e}"))?;
            let seen = look(&b).map_err(|e| format!("{file}: {e}"))?;
            say(&(json(&seen)? + "\n"))
        }
        ["edit", file, rest @ ..] => {
            let (mut edits, mut out, mut report) = (None, None, None);
            for pair in rest.chunks(2) {
                match pair {
                    ["--edits", v] => edits = Some(*v),
                    ["--out", v] => out = Some(*v),
                    ["--report", v] => report = Some(*v),
                    other => return Err(format!("unexpected {}", other.join(" "))),
                }
            }
            let (Some(edits), Some(out)) = (edits, out) else {
                return Err(
                    "name the changes and the new file: --edits E.json --out NEW.ifc".into(),
                );
            };
            let change =
                serde_json::from_slice(&read(edits)?).map_err(|e| format!("{edits}: {e}"))?;
            let done = edit(&read(file)?, &change).map_err(|e| format!("{file}: {e}"))?;
            write(out, &done.building.bytes())?;
            let told = json(&done.report)? + "\n";
            match report {
                Some(path) => write(path, told.as_bytes()),
                None => say(&told),
            }
        }
        ["grammar", version] => {
            let v = Version::named(version).ok_or("IFC2X3, IFC4 or IFC4X3")?;
            say(&qed_model::grammar::printing::to_ebnf(&v.grammar()?))
        }
        _ => Err(format!("usage:\n{USAGE}")),
    }
}

fn say(text: &str) -> Result<(), String> {
    match std::io::stdout().lock().write_all(text.as_bytes()) {
        // Whoever reads may stop when it has enough.
        Err(e) if e.kind() == std::io::ErrorKind::BrokenPipe => Ok(()),
        done => done.map_err(|e| e.to_string()),
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match run(&args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(why) => {
            eprintln!("{NAME}: {why}");
            ExitCode::FAILURE
        }
    }
}
