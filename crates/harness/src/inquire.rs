//! `qed ask-for MODEL FACTS.json` and `qed read-answer MODEL CLASS.VALUE
//! ANSWER` (step 55): questions to a person, and what they answer.

use qed_core::report::Format;
use qed_core::{Workspace, evaluating, inquiring};

use crate::tools::{or_refused, tools};
use crate::{Rejected, Result};

fn format(value: Option<&&str>) -> Result<Format> {
    match value {
        Some(&"json") => Ok(Format::Json),
        Some(&"text") => Ok(Format::Text),
        _ => Err("--format needs text or json".into()),
    }
}

pub fn ask_for(model: &str, facts: &str, rest: &[&str]) -> Result<()> {
    let (mut closed, mut shape) = (false, Format::Text);
    let mut it = rest.iter();
    while let Some(a) = it.next() {
        match *a {
            "--closed" => closed = true,
            "--format" => shape = format(it.next())?,
            other => return Err(format!("qed ask-for: unexpected argument {other:?}").into()),
        }
    }
    let facts = std::fs::read_to_string(facts).map_err(|e| format!("{facts}: {e}"))?;
    let prepared = evaluating::prepare(&Workspace::on_disk(), model, &tools());
    let prepared = or_refused("ask-for", model, shape, prepared)?;
    let options = evaluating::Options::default();
    let work = || inquiring::inquire(&prepared, &facts, closed, options);
    let inquired = std::thread::scope(|s| {
        std::thread::Builder::new()
            .stack_size(evaluating::STACK)
            .spawn_scoped(s, work)
            .map(std::thread::ScopedJoinHandle::join)
    })?
    .map_err(|_| "the evaluator panicked")??;
    print!("{}", inquired.render(&prepared, model, shape, &tools())?);
    if prepared.program.is_some() && inquired.misfits.is_empty() {
        Ok(())
    } else {
        Err(Rejected.into())
    }
}

pub fn read_answer(model: &str, value: &str, answer: &str, rest: &[&str]) -> Result<()> {
    let shape = match rest {
        [] => Format::Text,
        ["--format", f] => format(Some(f))?,
        _ => return Err(format!("qed read-answer: unexpected arguments {rest:?}").into()),
    };
    let (class, feature) = value
        .split_once('.')
        .ok_or("say of what the answer is: CLASS.VALUE, such as Parcel.weight")?;
    let prepared = evaluating::prepare(&Workspace::on_disk(), model, &tools());
    let prepared = or_refused("read-answer", model, shape, prepared)?;
    let read = inquiring::answer(&prepared, class, feature, answer);
    print!(
        "{}",
        inquiring::render(&read, &prepared, model, shape, &tools())?
    );
    match read {
        Some(Ok(_)) => Ok(()),
        _ => Err(Rejected.into()),
    }
}
