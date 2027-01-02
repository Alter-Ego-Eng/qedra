//! `qed ask-for` and `qed read-answer` (step 55): what the rules of a checked
//! model still wait for, as questions to a person, and the reading of what
//! they answer. The work is `qed_evaluate`'s; here it is put in the words of
//! the contract.

use qed_evaluate::answering::{self, Answer};
use qed_evaluate::{Waited, World};
use qed_model::library::{Inquiry, Misfit};
use serde_json::Value;

use crate::contract::{self, Run};
use crate::evaluating::{Options, Prepared};
use crate::gate::Tools;
use crate::report::Format;
use crate::{Error, Result};

/// What the rules wait for on some facts.
#[derive(Debug, Clone, Default)]
pub struct Inquired {
    /// The facts that do not fit the model.
    pub misfits: Vec<Misfit>,
    pub waited: Waited,
}

/// The questions of a model on facts, a JSON text; of a model with errors,
/// none. To be called on a thread with a large stack
/// ([`crate::evaluating::STACK`]).
pub fn inquire(
    prepared: &Prepared,
    facts: &str,
    closed: bool,
    options: Options,
) -> Result<Inquired> {
    let Some(program) = &prepared.program else {
        return Ok(Inquired::default());
    };
    let world = World::of_facts(program, facts, closed).map_err(Error::Misuse)?;
    Ok(Inquired {
        waited: world.inquire(options),
        misfits: world.misfits().to_vec(),
    })
}

/// What was answered, or why it cannot be read; nothing of a model with
/// errors.
pub type Read = Option<std::result::Result<Answer, String>>;

pub fn answer(prepared: &Prepared, class: &str, feature: &str, text: &str) -> Read {
    let program = prepared.program.as_ref()?;
    Some(answering::read(program, class, feature, text))
}

fn value<T: serde::Serialize>(v: &T) -> Result<Value> {
    serde_json::to_value(v).map_err(|e| Error::Fault(e.to_string()))
}

impl Inquired {
    /// As `qed ask-for` prints it.
    pub fn render(
        &self,
        prepared: &Prepared,
        file: &str,
        format: Format,
        tools: &Tools<'_>,
    ) -> Result<String> {
        let mut run = Run::new("ask-for", file);
        if format == Format::Json {
            run.set("misfits", value(&self.misfits)?);
            run.set("inquiries", value(&self.waited.inquiries)?);
            run.set("others", value(&self.waited.others)?);
            return Ok(contract::text(&prepared.found.result(&run, tools.lexicon)));
        }
        if prepared.program.is_none() {
            return Ok(prepared.found.render(format, &run, tools.lexicon));
        }
        let mut out = String::new();
        for m in &self.misfits {
            out += &crate::evaluating::misfit(m);
        }
        for (i, q) in self.waited.inquiries.iter().enumerate() {
            out += &inquiry(i + 1, q);
        }
        for r in &self.waited.others {
            let of = match (&r.object, &r.feature) {
                (Some(o), Some(f)) => format!("the {f} of {o}: "),
                _ => String::new(),
            };
            out += &format!("no one answer gives {of}{}\n", r.text);
        }
        if self.waited.inquiries.is_empty() && self.waited.others.is_empty() {
            out += "no rule waits for a value\n";
        }
        if !prepared.found.passes() {
            out += "qed: the model is not checked, there is no gate\n";
        }
        Ok(out)
    }
}

/// A question, what the model says of the value, why it is asked, and what
/// it decides.
fn inquiry(place: usize, q: &Inquiry) -> String {
    let mut out = format!("{place}. {}\n", q.question);
    for line in q.description.iter().flat_map(|d| d.lines()) {
        out += &format!("   {line}\n");
    }
    if q.reason != "not given" {
        out += &format!("   It is not settled: {}.\n", q.reason);
    }
    let decides: Vec<String> = q
        .decides
        .iter()
        .map(|d| {
            let what = if d.weight.is_some() {
                "preference"
            } else {
                "rule"
            };
            format!("the {what} \"{}\" of {} {}", d.name, d.class_name, d.object)
        })
        .collect();
    out + &format!("   It decides {}.\n", decides.join(", "))
}

/// As `qed read-answer` prints it.
pub fn render(
    read: &Read,
    prepared: &Prepared,
    file: &str,
    format: Format,
    tools: &Tools<'_>,
) -> Result<String> {
    let mut run = Run::new("read-answer", file);
    if format == Format::Json {
        let (fact, said, refusal) = match read {
            Some(Ok(a)) => (Some(&a.fact), Some(&a.said), None),
            Some(Err(why)) => (None, None, Some(why)),
            None => (None, None, None),
        };
        run.set("fact", value(&fact)?);
        run.set("said", value(&said)?);
        run.set("refusal", value(&refusal)?);
        return Ok(contract::text(&prepared.found.result(&run, tools.lexicon)));
    }
    Ok(match read {
        Some(Ok(a)) => format!("{}\n{}\n", a.said, a.fact),
        Some(Err(why)) => format!("it cannot be read: {why}\n"),
        None => prepared.found.render(format, &run, tools.lexicon),
    })
}
