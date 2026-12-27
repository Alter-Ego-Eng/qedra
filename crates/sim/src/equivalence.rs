//! Whether two versions of a model's procedures do the same (roadmap step
//! 62b): a deliberate fault that no proof and no test finds may be no fault
//! at all, and that is proved here, never assumed. Each event is written
//! twice in SMT-LIB, over the integers, from the same object and arguments,
//! and an SMT solver (z3) is asked for an object that keeps the ranges and
//! the rules and that the two versions treat differently; `unsat` is the
//! proof that there is none.
//!
//! What an event means is written by [`crate::meaning`], directly from the
//! procedures as the transformation gives them: it shares nothing with the
//! targets' rewrites, printers and contracts. The integrator's functions are
//! functions nothing is known of, but that equal arguments give equal
//! results.

use std::process::Command;
use std::time::Duration;

use qed_cartridge_api::bounded;
use qed_cartridge_api::procedure::Procedures;
use qed_model::ir::Model;

use crate::meaning::{Meaning, Numbers, Script, all};
use crate::process::run_within;

/// What the solver says of two versions.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Verdict {
    /// Proved to do the same.
    Same,
    /// Some object and arguments tell them apart.
    Differs,
    /// Neither, and why.
    Unknown(String),
}

impl Verdict {
    /// Differs when one part does, the same only when every part is.
    fn and(self, other: Verdict) -> Verdict {
        match (self, other) {
            (Verdict::Differs, _) | (_, Verdict::Differs) => Verdict::Differs,
            (Verdict::Unknown(w), _) | (_, Verdict::Unknown(w)) => Verdict::Unknown(w),
            _ => Verdict::Same,
        }
    }
}

/// Two versions of the procedures of a class compared, each part that a
/// caller can call apart: a circuit has no function that checks the rules.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Compared {
    /// The events, on objects that keep the ranges and the rules.
    pub events: Verdict,
    /// The function that checks the rules, on any object.
    pub rules: Verdict,
    /// The queries, on objects that keep the ranges and the rules.
    pub queries: Verdict,
}

/// Compare two versions of a model's procedures, before any rewrite.
pub fn compare(
    model: &Model,
    original: &Procedures,
    other: &Procedures,
) -> Result<Compared, String> {
    let classes =
        bounded::classes(model, qed_cartridge_api::targets::c()).map_err(|e| e.to_string())?;
    let mut out = Compared {
        events: Verdict::Same,
        rules: Verdict::Same,
        queries: Verdict::Same,
    };
    let everywhere = original.rules != other.rules || original.computations != other.computations;
    for class in &classes {
        let side = |procedures| Meaning {
            model,
            class,
            procedures,
        };
        let (one, two) = (side(original), side(other));
        for (e, _) in class.events.iter().enumerate() {
            if everywhere || one.procedure(e) != two.procedure(e) {
                let v = decided(event(&one, &two, e));
                out.events = out.events.and(v);
            }
        }
        if one.rules() != two.rules() {
            let v = decided(rules(&one, &two));
            out.rules = out.rules.and(v);
        }
        for (s, selection) in original.selections.iter().enumerate() {
            if selection.class == class.class.id && other.selections[s] != *selection {
                let v = decided(query(&one, &two, s));
                out.queries = out.queries.and(v);
            }
        }
    }
    Ok(out)
}

/// The solver's answer to a script that asks for a difference.
fn decided(script: Result<String, String>) -> Verdict {
    let script = match script {
        Ok(s) => s,
        Err(w) => return Verdict::Unknown(w),
    };
    let mut z3 = Command::new(std::env::var("QED_SMT_SOLVER").unwrap_or_else(|_| "z3".into()));
    z3.args(["-in", "-T:60"]);
    match run_within(z3, Some(script), Duration::from_secs(90), "z3") {
        Err(e) => Verdict::Unknown(e),
        Ok(out) => match String::from_utf8_lossy(&out.stdout).trim() {
            "unsat" => Verdict::Same,
            "sat" => Verdict::Differs,
            w => Verdict::Unknown(format!("z3: {}", w.lines().next().unwrap_or("no answer"))),
        },
    }
}

/// A script, and an object with the numbers it is made of.
fn started(one: &Meaning<'_>) -> (Script, crate::meaning::Object) {
    let mut s = Script::new(Numbers::Whole);
    let object = one.object(&mut s);
    (s, object)
}

/// One event of the two versions, from any object that keeps the original's
/// ranges and rules, with any arguments: a different answer or object.
fn event(one: &Meaning<'_>, two: &Meaning<'_>, e: usize) -> Result<String, String> {
    let (mut s, before) = started(one);
    let valid = one.keeps(&mut s, &before.fields)?;
    let (names, _, declared) = one.arguments(&mut s, e);
    s.line(&format!(
        "(assert (and {} {valid} {declared}))",
        before.declared
    ));
    one.externals(&mut s);
    let a = one.event(&mut s, &before.fields, &names, e)?;
    let b = two.event(&mut s, &before.fields, &names, e)?;
    let theirs = two.parts(s.numbers, &b.after);
    let theirs: Vec<String> = theirs.into_iter().map(|p| p.term).collect();
    let same = one.same(s.numbers, &a.after, &theirs);
    s.line(&format!(
        "(assert (not (and (= {} {}) {same})))\n(check-sat)",
        a.answer, b.answer
    ));
    Ok(s.text)
}

/// The check of the rules, on any object at all.
fn rules(one: &Meaning<'_>, two: &Meaning<'_>) -> Result<String, String> {
    let (mut s, object) = started(one);
    let a = one.keeps(&mut s, &object.fields)?;
    let b = two.keeps(&mut s, &object.fields)?;
    s.line(&format!("(assert (not (= {a} {b})))\n(check-sat)"));
    Ok(s.text)
}

/// Which values of its list a query gives.
fn query(one: &Meaning<'_>, two: &Meaning<'_>, k: usize) -> Result<String, String> {
    let (mut s, object) = started(one);
    let valid = one.keeps(&mut s, &object.fields)?;
    let queries = one.queries();
    let (_, q) = queries.iter().find(|(i, _)| *i == k).ok_or("no query")?;
    let (names, _, declared) = one.asked(&mut s, q);
    s.line(&format!(
        "(assert (and {} {valid} {declared}))",
        object.declared
    ));
    let a = one.query(&mut s, &object.fields, &names, k)?;
    let b = two.query(&mut s, &object.fields, &names, k)?;
    let pairs = a.positions.iter().zip(&b.positions);
    let same: Vec<String> = pairs.map(|(x, y)| format!("(= {x} {y})")).collect();
    s.line(&format!("(assert (not {}))\n(check-sat)", all(&same)));
    Ok(s.text)
}
