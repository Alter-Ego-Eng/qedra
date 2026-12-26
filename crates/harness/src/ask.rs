//! `qed ask MODEL [QUESTION]` (step 55): the arguments, and where the answer
//! of `qed_core::asking` goes.

use qed_core::asking;

use crate::{Format, Rejected, Result, Workspace, or_refused, tools};

pub fn run(file: &str, rest: &[&str]) -> Result<()> {
    let (mut question, mut format, mut complete) = (None, Format::Text, false);
    let mut limit = asking::LIMIT;
    let mut it = rest.iter();
    while let Some(a) = it.next() {
        match *a {
            "--format" => {
                format = match it.next() {
                    Some(&"json") => Format::Json,
                    Some(&"text") => Format::Text,
                    _ => return Err("--format needs text or json".into()),
                }
            }
            "--limit" => {
                limit = it
                    .next()
                    .and_then(|n| n.parse().ok())
                    .ok_or("--limit needs a whole number")?;
            }
            "--complete" => complete = true,
            a if question.is_none() && !a.starts_with("--") => question = Some(a),
            other => return Err(format!("qed ask: unexpected argument {other:?}").into()),
        }
    }
    let lines = match question {
        // Without a question: the forms one may have.
        None => Some(asking::forms().to_vec()),
        Some(q) if complete => Some(asking::goes_on(q)),
        Some(_) => None,
    };
    if let Some(lines) = lines {
        lines.iter().for_each(|l| println!("{l}"));
        return Ok(());
    }
    let ws = Workspace::on_disk();
    let asked = asking::ask(&ws, file, question.unwrap_or_default(), limit, &tools());
    let asked = or_refused("ask", file, format, asked)?;
    match (&asked.outcome, format) {
        (_, Format::Json) => print!("{}", asked.json()),
        (Ok(_), _) => print!("{}", asked.text()?),
        (Err(_), _) => eprint!("{}", asked.text()?),
    }
    match asked.outcome {
        Ok(_) => Ok(()),
        Err(_) => Err(Rejected.into()),
    }
}
