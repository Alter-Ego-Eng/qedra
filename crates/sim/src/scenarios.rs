//! The scenarios of a model (step 65h) as conformance tests: what the model
//! says happens to one object, step by step, run on the code. The model's
//! interpreter gives the line expected of each step, so the code is compared
//! in every value and not only in what the scenario names.

use std::process::Command;

use qed_cartridge_api::rust::snake;
use qed_cartridge_api::targets::Outcome;
use qed_model::ir::{Expr, Scenario, ScenarioStep, UnaryOp};

use crate::c::{Difference, first_difference_of};
use crate::{Object, Sim, Step, Val, show_val};

/// A scenario as the input of a driver, and the lines expected of it.
pub struct Case {
    /// The words between its quotes, in the model.
    pub name: String,
    /// The names of the requirements it checks.
    pub checking: Vec<String>,
    /// Whether it starts from values the model gives, and not from a new
    /// object: only a driver that can write an object runs it.
    pub given: bool,
    pub input: String,
    pub expected: Vec<String>,
}

/// What came of a scenario on the code.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Verdict {
    /// The code does what the model does on every step.
    Holds,
    Differs(Difference),
    /// It was not run, and why.
    NotRun(String),
}

/// A scenario run on the code.
#[derive(Debug, Clone)]
pub struct Ran {
    pub name: String,
    pub checking: Vec<String>,
    pub steps: usize,
    pub verdict: Verdict,
}

/// The scenarios of the class of a simulator. Refused when the model itself
/// does not do what one says: the gate refuses such a model.
pub fn cases(sim: &Sim<'_>) -> Result<Vec<Case>, String> {
    let class = &sim.class.class.id;
    let mine = sim.model.scenarios.iter().filter(|s| s.class == *class);
    mine.map(|s| case(sim, s)).collect()
}

fn case(sim: &Sim<'_>, s: &Scenario) -> Result<Case, String> {
    let said = qed_model::tuml::names::words(&s.name);
    let fault = |why: String| format!("scenario \"{said}\": {why}");
    let (first, mut obj) = sim.init();
    let mut input = String::from("init\n");
    let mut expected = vec![sim.show(first, &obj)];
    if !s.given.is_empty() {
        for g in &s.given {
            let i = sim
                .index(&g.target)
                .ok_or_else(|| fault(format!("no attribute {}", g.target)))?;
            obj.values[i] = value(sim, &g.value)
                .ok_or_else(|| fault(format!("what is given of {} is no plain value", g.target)))?;
        }
        if !sim.rules_hold(&obj) {
            return Err(fault("what is given breaks a rule of the class".into()));
        }
        input = start(&obj);
        expected = vec![sim.show(Outcome::Ok, &obj)];
    }
    let events = sim.events();
    let names: Vec<String> = events.iter().map(|(n, _)| snake(n)).collect();
    for (k, st) in s.steps.iter().enumerate() {
        let fault = |why: &str| fault(format!("step {}: {why}", k + 1));
        let step = step(sim, st).ok_or_else(|| fault("the model has no such event"))?;
        let (outcome, after, _) = sim.fire(&obj, &step);
        if !comes_true(sim, st, &outcome, &after) {
            return Err(fault(
                "the model does not do what it says (`qed check` says what it does instead)",
            ));
        }
        input.push_str(&crate::suite::line(&names, &step));
        expected.push(sim.show(outcome, &after));
        obj = after;
    }
    let named = |id: &String| {
        let r = sim.model.requirements.iter().find(|r| r.id == *id);
        r.map_or_else(|| id.clone(), |r| r.name.clone())
    };
    Ok(Case {
        checking: s.checking.iter().map(named).collect(),
        name: said,
        given: !s.given.is_empty(),
        input,
        expected,
    })
}

/// The driver's command that writes an object: `=object STATE VALUE…`, a list
/// as its count and its values.
fn start(obj: &Object) -> String {
    let mut s = format!("=object {}", obj.state);
    for v in &obj.values {
        s.push(' ');
        s.push_str(&show_val(v).replace(['[', ']'], ""));
    }
    s.push('\n');
    s
}

fn step(sim: &Sim<'_>, st: &ScenarioStep) -> Option<Step> {
    let event = sim.class.events.iter().position(|e| e.name == st.event)?;
    let args = sim.class.events[event].params.iter().map(|p| {
        let a = st.args.iter().find(|a| a.name == p.name)?;
        match value(sim, &a.value)? {
            Val::Int(n) => Some(n),
            Val::Bool(b) => Some(i64::from(b)),
            Val::Enum(i) => i64::try_from(i).ok(),
            Val::List(_) => None,
        }
    });
    Some(Step {
        event,
        args: args.collect::<Option<_>>()?,
        // The gate runs only a class whose operations the model answers.
        results: Vec::new(),
    })
}

/// A plain value, read without an object.
fn value(sim: &Sim<'_>, e: &Expr) -> Option<Val> {
    match e {
        Expr::IntLit { value } => Some(Val::Int(*value)),
        Expr::BoolLit { value } => Some(Val::Bool(*value)),
        Expr::EnumLit { literal } => sim.literal(literal).map(Val::Enum),
        Expr::Unary {
            op: UnaryOp::Neg,
            operand,
        } => match value(sim, operand)? {
            Val::Int(n) => n.checked_neg().map(Val::Int),
            _ => None,
        },
        _ => None,
    }
}

fn comes_true(sim: &Sim<'_>, st: &ScenarioStep, outcome: &Outcome, after: &Object) -> bool {
    if st.refused {
        return matches!(outcome, Outcome::Refused | Outcome::NotAllowed);
    }
    let here = &sim.machine().states[after.state].id;
    *outcome == Outcome::Ok
        && (st.states.is_empty() || st.states.contains(here))
        && st
            .holds
            .as_ref()
            .is_none_or(|e| sim.holds_expr(after, e) == Some(true))
}

/// Run each scenario on the code, in a process of its own, so that one that
/// differs says nothing of the others. `no_start`: why a scenario that
/// starts from given values cannot run on this code, where it cannot.
/// `seen`: a line of the model as this code can show it.
pub fn run(
    sim: &Sim<'_>,
    command: &dyn Fn() -> Command,
    no_start: Option<&str>,
    seen: &dyn Fn(&str) -> String,
) -> Result<Vec<Ran>, String> {
    let ran = |c: Case| {
        let steps = c.expected.len() - 1;
        let verdict = match no_start {
            Some(why) if c.given => Verdict::NotRun(why.to_string()),
            _ => {
                let expected = c.expected.iter().map(|l| seen(l)).collect();
                match first_difference_of(command(), &[(c.input, expected)])? {
                    None => Verdict::Holds,
                    Some(d) => Verdict::Differs(d),
                }
            }
        };
        Ok(Ran {
            name: c.name,
            checking: c.checking,
            steps,
            verdict,
        })
    };
    cases(sim)?.into_iter().map(ran).collect()
}
