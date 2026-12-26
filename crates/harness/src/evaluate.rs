//! `qed evaluate MODEL FACTS.json` (step 60b): the rules of a checked model
//! on facts, as the library gives them.

use qed_core::report::Format;
use qed_core::{Workspace, evaluating};

use crate::tools::{or_refused, tools};
use crate::{Rejected, Result};

pub fn run(model: &str, facts: &str, rest: &[&str]) -> Result<()> {
    let mut options = evaluating::Options::default();
    let (mut closed, mut format) = (false, Format::Text);
    let mut it = rest.iter();
    while let Some(a) = it.next() {
        match *a {
            "--closed" => closed = true,
            "--personal" => options.personal = true,
            "--steps" => {
                options.steps = it
                    .next()
                    .and_then(|n| n.parse().ok())
                    .filter(|n| *n > 0)
                    .ok_or("--steps needs a whole number")?;
            }
            "--format" => {
                format = match it.next() {
                    Some(&"json") => Format::Json,
                    Some(&"text") => Format::Text,
                    _ => return Err("--format needs text or json".into()),
                }
            }
            other => return Err(format!("qed evaluate: unexpected argument {other:?}").into()),
        }
    }
    let facts = std::fs::read_to_string(facts).map_err(|e| format!("{facts}: {e}"))?;
    let ws = Workspace::on_disk();
    let prepared = evaluating::prepare(&ws, model, &tools());
    let prepared = or_refused("evaluate", model, format, prepared)?;
    let work = || evaluating::evaluate(&prepared, &facts, closed, options);
    let evaluated = std::thread::scope(|s| {
        std::thread::Builder::new()
            .stack_size(evaluating::STACK)
            .spawn_scoped(s, work)
            .map(std::thread::ScopedJoinHandle::join)
    })?
    .map_err(|_| "the evaluator panicked")??;
    print!("{}", evaluated.render(&prepared, model, format, &tools())?);
    if prepared.program.is_some() && evaluated.passes() {
        Ok(())
    } else {
        Err(Rejected.into())
    }
}
