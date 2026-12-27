//! `qed read` and `qed edit` (step 50): a data file of a format of one's
//! own, by its grammar and its metamodel. The work is `qed_core::data`'s.

use std::io::Write;

use qed_core::{Workspace, data};
use qed_model::canonical;
use qed_records::Document;

use crate::{Result, tools};

/// The referrers of a record that are listed; their count is always told.
const REFERRERS: usize = 1000;

struct Asked<'a> {
    grammar: &'a str,
    metamodel: &'a str,
    edits: Option<&'a str>,
    out: Option<&'a str>,
    report: Option<&'a str>,
    records: Vec<String>,
    positions: bool,
}

fn asked<'a>(command: &str, args: &[&'a str]) -> Result<Asked<'a>> {
    let mut a = Asked {
        grammar: "",
        metamodel: "",
        edits: None,
        out: None,
        report: None,
        records: Vec::new(),
        positions: false,
    };
    let reads = command == "read";
    let mut it = args.iter();
    while let Some(flag) = it.next() {
        let mut value = || {
            it.next()
                .copied()
                .ok_or_else(|| format!("qed {command}: {flag} needs a value"))
        };
        match *flag {
            "--grammar" => a.grammar = value()?,
            "--metamodel" => a.metamodel = value()?,
            "--out" => a.out = Some(value()?),
            "--positions" if reads => a.positions = true,
            "--record" if reads => a.records.push(value()?.to_string()),
            "--edits" if !reads => a.edits = Some(value()?),
            "--report" if !reads => a.report = Some(value()?),
            other => return Err(format!("qed {command}: unexpected argument {other:?}").into()),
        }
    }
    if a.grammar.is_empty() || a.metamodel.is_empty() {
        return Err(format!(
            "qed {command}: name the grammar and the metamodel of the file: --grammar FILE.ebnf --metamodel MODEL.tuml"
        )
        .into());
    }
    Ok(a)
}

/// The file read, and on standard error what is worth a look.
fn document(file: &str, a: &Asked<'_>) -> Result<Document> {
    let reader = data::load(&Workspace::on_disk(), a.grammar, a.metamodel, &tools())?;
    let text = std::fs::read(file).map_err(|e| format!("{file}: {e}"))?;
    let text = String::from_utf8(text).map_err(|e| {
        let at = e.utf8_error().valid_up_to();
        let line = e.as_bytes()[..at].iter().filter(|b| **b == b'\n').count() + 1;
        format!("{file}: line {line} is not UTF-8: qed reads no other encoding")
    })?;
    Ok(data::document(&reader, file, text)?)
}

fn told(problems: &[serde_json::Value]) {
    for p in problems {
        eprintln!("qed: warning: {}", qed_core::outside::told(p));
    }
}

/// `qed read FILE --grammar G.ebnf --metamodel M.tuml`.
pub fn read(file: &str, args: &[&str]) -> Result<()> {
    let a = asked("read", args)?;
    let d = document(file, &a)?;
    told(&data::warnings(file, &d));
    let to: Box<dyn Write> = match a.out {
        Some(path) => Box::new(std::fs::File::create(path).map_err(|e| format!("{path}: {e}"))?),
        None => Box::new(std::io::stdout().lock()),
    };
    let mut to = std::io::BufWriter::new(to);
    if a.positions {
        to.write_all(canonical::to_string(&data::positions(&d))?.as_bytes())?;
    } else if !a.records.is_empty() {
        let found = data::records(&d, &a.records, REFERRERS)?;
        to.write_all(canonical::to_string(&found)?.as_bytes())?;
    } else {
        d.write_json(&mut to)?;
    }
    to.flush()?;
    // Freeing a large file piece by piece takes longer than the process.
    std::mem::forget(d);
    Ok(())
}

/// `qed edit FILE --grammar G.ebnf --metamodel M.tuml --edits E.json`.
pub fn edit(file: &str, args: &[&str]) -> Result<()> {
    let a = asked("edit", args)?;
    let path = a
        .edits
        .ok_or("qed edit: name the changes: --edits FILE.json")?;
    let text = std::fs::read_to_string(path).map_err(|e| format!("{path}: {e}"))?;
    let edits = data::edits(path, &text)?;
    let d = document(file, &a)?;
    let e = data::edit(&d, file, &edits)?;
    let text = e.document.text().as_bytes();
    match a.out {
        Some(path) => std::fs::write(path, text).map_err(|e| format!("{path}: {e}"))?,
        None => std::io::stdout().lock().write_all(text)?,
    }
    let report = canonical::to_string(&data::report(&e))?;
    match a.report {
        Some(path) => std::fs::write(path, report).map_err(|e| format!("{path}: {e}"))?,
        None => {
            for (what, all) in [
                ("may no longer hold", &e.affected),
                ("cannot be told whether it holds", &e.unknown),
            ] {
                for r in all.iter().take(20) {
                    let by = r.through.as_deref().unwrap_or("a part not described");
                    eprintln!(
                        "qed: {} ({}): {what}: it refers to {} by {by}",
                        r.id, r.class, r.to
                    );
                }
                if all.len() > 20 {
                    eprintln!("qed: and {} more: --report FILE lists them", all.len() - 20);
                }
            }
        }
    }
    Ok(())
}
