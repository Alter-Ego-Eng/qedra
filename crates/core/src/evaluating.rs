//! `qed evaluate`: the rules of a model that passes the gate, on facts a
//! program supplies. The work is `qed_evaluate`'s; here the model is read
//! and checked once ([`prepare`]), and the results are put in the words of
//! the contract.

pub use qed_evaluate::{Options, STACK};
use qed_evaluate::{Program, World};
use qed_model::library::{Finding, Judgement, Misfit, Outcome, Relation};

use crate::checking::{self, Gated};
use crate::contract::{self, Run};
use crate::gate::Tools;
use crate::report::Format;
use crate::{Error, Found, Result, Workspace};

/// A model ready to be asked, or what is wrong with it.
#[derive(Debug)]
pub struct Prepared {
    pub found: Found,
    /// The model, once no error is found in it.
    pub program: Option<Program>,
}

/// Read and check the model in the text called `file`, once for any number
/// of [`evaluate`].
pub fn prepare(ws: &Workspace, file: &str, tools: &Tools<'_>) -> Result<Prepared> {
    let gated = checking::gated(ws, file, tools)?;
    Ok(match gated {
        Gated::Unread(found) => Prepared {
            found,
            program: None,
        },
        Gated::Asked(found, model) => Prepared {
            program: found.no_error().then(|| Program::new(*model)),
            found,
        },
    })
}

/// What facts give on the rules of a model.
#[derive(Debug, Clone, Default)]
pub struct Evaluated {
    /// The facts that do not fit the model.
    pub misfits: Vec<Misfit>,
    pub judgements: Vec<Judgement>,
}

/// Every rule and preference on each object of the facts, a JSON text; of a
/// model with errors, nothing. To be called on a thread with a large stack
/// ([`STACK`]).
pub fn evaluate(
    prepared: &Prepared,
    facts: &str,
    closed: bool,
    options: Options,
) -> Result<Evaluated> {
    let Some(program) = &prepared.program else {
        return Ok(Evaluated::default());
    };
    let world = World::of_facts(program, facts, closed).map_err(Error::Misuse)?;
    Ok(Evaluated {
        judgements: world.judge(options),
        misfits: world.misfits().to_vec(),
    })
}

impl Evaluated {
    /// Whether every fact fits the model and no rule fails; a preference may.
    pub fn passes(&self) -> bool {
        let broken = |j: &Judgement| j.weight.is_none() && j.outcome == Outcome::Fails;
        self.misfits.is_empty() && !self.judgements.iter().any(broken)
    }

    /// As `qed evaluate` prints it.
    pub fn render(
        &self,
        prepared: &Prepared,
        file: &str,
        format: Format,
        tools: &Tools<'_>,
    ) -> Result<String> {
        let mut run = Run::new("evaluate", file);
        if format == Format::Json {
            let value = |v: serde_json::Result<_>| v.map_err(|e| Error::Fault(e.to_string()));
            run.set("misfits", value(serde_json::to_value(&self.misfits))?);
            run.set("judgements", value(serde_json::to_value(&self.judgements))?);
            return Ok(contract::text(&prepared.found.result(&run, tools.lexicon)));
        }
        if prepared.program.is_none() {
            return Ok(prepared.found.render(format, &run, tools.lexicon));
        }
        Ok(self.text(prepared.found.passes()))
    }

    fn text(&self, checked: bool) -> String {
        let mut out = String::new();
        for m in &self.misfits {
            out += &misfit(m);
        }
        for j in &self.judgements {
            let says = match j.outcome {
                Outcome::Fails if j.weight.is_some() => "does not meet",
                Outcome::Fails => "breaks",
                Outcome::Undecided => "is undecided on",
                Outcome::Holds | Outcome::NotApplicable => continue,
            };
            out += &format!("{} {} {says} \"{}\"\n", j.class_name, j.object, j.name);
            for f in &j.findings {
                out += &format!("  {}\n", finding(f));
            }
            for r in &j.reasons {
                let of = match (&r.object, &r.feature) {
                    (Some(o), Some(f)) => format!("the {} of {o}: ", words(f)),
                    _ => String::new(),
                };
                out += &format!("  for {of}{}\n", r.text);
            }
        }
        for (what, weighed) in [("rules", false), ("preferences", true)] {
            let of: Vec<&Judgement> = self
                .judgements
                .iter()
                .filter(|j| j.weight.is_some() == weighed)
                .collect();
            if of.is_empty() && weighed {
                continue;
            }
            let count = |o: Outcome| of.iter().filter(|j| j.outcome == o).count();
            out += &format!(
                "{what}: {} hold, {} fail, {} undecided",
                count(Outcome::Holds),
                count(Outcome::Fails),
                count(Outcome::Undecided)
            );
            if weighed {
                out += &format!(", {} not applicable", count(Outcome::NotApplicable));
            }
            out.push('\n');
        }
        if !checked {
            out += "qed: the model is not checked, there is no gate\n";
        }
        out
    }
}

/// A fact that does not fit, in a line.
pub(crate) fn misfit(m: &Misfit) -> String {
    let at = match &m.feature {
        Some(f) => format!("{}.{f}", m.object),
        None => m.object.clone(),
    };
    format!("{at}: error[{}]: {}\n", m.rule, m.message)
}

fn words(name: &str) -> String {
    qed_model::tuml::names::words(name)
}

/// A finding in a line: `the tread is at least 28 (s1): it is 26.5
/// centimetres, 1.5 from it`.
fn finding(f: &Finding) -> String {
    let mut out = f.condition.clone();
    if !f.path.is_empty() {
        out += &format!(" ({})", f.path.join(", "));
    }
    if f.hidden {
        out += ": the values are not shown";
    } else if let Some(m) = &f.measured {
        let unit = f.unit.as_ref().map(|u| format!(" {u}")).unwrap_or_default();
        out += &format!(": it is {m}{unit}");
        if let (Some(b), Some(d)) = (&f.bound, &f.difference) {
            let side = match f.relation {
                Some(Relation::Less | Relation::AtMost) => "over",
                Some(Relation::More | Relation::AtLeast) => "under",
                _ => "from",
            };
            out += &format!(", {d} {side} {b}");
        } else if let Some(b) = &f.bound {
            out += &format!(", against {b}");
        }
    }
    for w in &f.ways {
        out += &format!(" (choice {}, way {})", w.choice, w.way);
    }
    out
}
