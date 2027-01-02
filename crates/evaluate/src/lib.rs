//! The rules and preferences of a checked model evaluated on facts a program
//! supplies (roadmap step 60b): each holds, fails or is undecided. A value
//! may be unknown, with a reason; what the others settle is settled
//! whatever it is, and an undecided result says what it depends on.
//!
//! The meaning is the gate's (`Qed.InstanceGate.eval`), compared with it on
//! every model of the repository (`tests/gate.rs`). It is a second evaluator
//! beside the simulator's (`qed_sim::Sim`), and not that one made
//! three-valued: the simulator holds what a fixed-size target holds (whole
//! numbers of 64 bits, no links, texts, decimals or objects), and it
//! searches thousands of states a second, which the values here would slow.
//! `tests/simulator.rs` holds the two to the same answers.
//!
//! Its contract is `Judging` of `model/self/interpreters.tuml`, checked on
//! every call in debug builds ([`CONTRACT`]).

pub mod answering;
mod asking;
mod compare;
mod eval;
mod explain;
mod facts;
mod lists;
mod number;
mod program;
mod value;
mod world;

use qed_model::interpreters::{Judging, Truth as Answer};
use qed_model::ir::Expr;
use qed_model::library::{Cause, Judgement, Misfit, Outcome, Reason};
use qed_model::tuml::names::words;

pub use asking::Waited;
use eval::{Eval, Truth};
use explain::{Explain, Shown};
pub use program::Program;
use value::{CauseKey, Why};
use world::Reading;
pub use world::World;

/// The stack that holds the deepest value the evaluator goes into. Only what
/// is used of it takes memory.
pub const STACK: usize = 256 << 20;

/// How rules are evaluated.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Options {
    /// The most steps one rule may take on one object.
    pub steps: u64,
    /// Whether values that are personal data may be shown.
    pub personal: bool,
}

impl Default for Options {
    fn default() -> Self {
        Options {
            steps: 1_000_000,
            personal: false,
        }
    }
}

/// A rule of the contract: its name in the model, and the generated check.
pub type ContractRule = (&'static str, fn(&Judging) -> bool);

/// What every answer meets.
pub const CONTRACT: &[ContractRule] = &[
    (
        "a failure says what failed",
        Judging::a_failure_says_what_failed,
    ),
    (
        "only a failure has findings",
        Judging::only_a_failure_has_findings,
    ),
    (
        "what is undecided says why",
        Judging::what_is_undecided_says_why,
    ),
    (
        "what is decided depends on nothing unknown",
        Judging::what_is_decided_depends_on_nothing_unknown,
    ),
    (
        "an unknown value is blamed only when one was met",
        Judging::an_unknown_value_is_blamed_only_when_one_was_met,
    ),
    (
        "a judging stays within its steps",
        Judging::a_judging_stays_within_its_steps,
    ),
];

impl<'p> World<'p> {
    /// The objects of facts written as JSON (`docs/guide/evaluate.md`), and
    /// what does not fit the model among them ([`World::misfits`]). With
    /// `closed`, the facts hold every link there is. An error when the text
    /// is no list of objects.
    pub fn of_facts(program: &'p Program, json: &str, closed: bool) -> Result<World<'p>, String> {
        let how = Reading {
            closed,
            initial: false,
        };
        Ok(World::read(program, facts::read(json)?, how))
    }

    /// The facts that do not fit the model; their values are unknown.
    pub fn misfits(&self) -> &[Misfit] {
        &self.misfits
    }

    /// Every rule, then every preference, on each object, in the order of
    /// the facts, then of the model. It recurses as deep as the values do,
    /// up to a limit of its own: call it on a thread with a large stack
    /// ([`STACK`]).
    pub fn judge(&self, options: Options) -> Vec<Judgement> {
        self.judge_why(options).into_iter().map(|j| j.0).collect()
    }

    /// As [`World::judge`], each with what it depends on when undecided.
    fn judge_why(&self, options: Options) -> Vec<(Judgement, Why)> {
        let model = self.program.model();
        let mut out = Vec::new();
        for at in 0..self.objects.len() {
            let class = self.objects[at].class;
            for c in self.program.lineage(class).iter().rev() {
                for r in &self.program.class(*c).invariants {
                    let asked = Asked {
                        element: &r.id,
                        name: &r.name,
                        weight: None,
                        applies: None,
                        condition: &r.expr,
                    };
                    out.push(self.judged(at, &asked, options));
                }
            }
            for p in &model.preferences {
                if self.program.conforms(class, &p.class) {
                    let asked = Asked {
                        element: &p.id,
                        name: &p.name,
                        weight: Some(p.weight),
                        applies: p.applies.as_ref(),
                        condition: &p.condition,
                    };
                    out.push(self.judged(at, &asked, options));
                }
            }
        }
        out
    }

    fn judged(&self, at: usize, asked: &Asked<'p>, options: Options) -> (Judgement, Why) {
        let eval = Eval::new(self, at, options.steps);
        let truth = |e| {
            eval.truth(&mut Vec::new(), e).unwrap_or_else(|_| {
                Truth::Maybe(self.reason(value::Reason {
                    cause: CauseKey::TooMuchWork,
                    object: None,
                    feature: None,
                    text: format!("more than {} steps", options.steps).into(),
                }))
            })
        };
        let answer = match asked.applies.map_or(Truth::Yes, truth) {
            Truth::No => None,
            Truth::Yes => Some(truth(asked.condition)),
            // It may not apply: only what fails or holds either way is said,
            // and nothing is both.
            maybe => Some(maybe),
        };
        let (mut findings, mut reasons) = (Vec::new(), Vec::new());
        let mut depends = Why::Nothing;
        let outcome = match answer {
            None => Outcome::NotApplicable,
            Some(Truth::Yes) => Outcome::Holds,
            Some(Truth::No) => {
                let mut explain = Explain {
                    eval: Eval::new(self, at, options.steps),
                    shown: Shown {
                        personal: options.personal,
                    },
                    findings: Vec::new(),
                    choices: 0,
                };
                // Out of steps, what was found so far stands.
                let _ = explain.why_not(&mut Vec::new(), asked.condition, true, &[]);
                findings = explain.findings;
                if findings.is_empty() {
                    findings.push(whole(asked.condition));
                }
                Outcome::Fails
            }
            Some(Truth::Maybe(why)) => {
                reasons = self.reasons_of(&why);
                depends = why;
                Outcome::Undecided
            }
        };
        let judgement = Judgement {
            object: self.objects[at].name.to_string(),
            class_name: self.program.class(self.objects[at].class).name.clone(),
            element: asked.element.to_string(),
            name: words(asked.name),
            weight: asked.weight,
            outcome,
            findings,
            reasons,
        };
        if cfg!(debug_assertions) {
            let call = self.judging(&judgement, eval.steps.get(), options.steps);
            let broken = broken(&call);
            assert!(
                broken.is_empty(),
                "the evaluator breaks its contract (model/self/interpreters.tuml): {} on {call:?}",
                broken.join("; ")
            );
        }
        (judgement, depends)
    }

    fn reasons_of(&self, why: &Why) -> Vec<Reason> {
        let mut out: Vec<Reason> = why
            .list()
            .into_iter()
            .filter_map(|r| self.told(r))
            .map(|r| Reason {
                cause: r.cause.cause(),
                object: r.object.map(|o| self.objects[o].name.to_string()),
                feature: r.feature.map(ToString::to_string),
                text: r.text.to_string(),
            })
            .collect();
        if out.is_empty() {
            // Of a model that no gate passed: its values are of no one type.
            out.push(Reason {
                cause: Cause::NoValue,
                object: None,
                feature: None,
                text: "values that cannot be compared".into(),
            });
        }
        out
    }

    /// A call as its contract writes it.
    fn judging(&self, j: &Judgement, steps: u64, most: u64) -> Judging {
        let size = |n: usize| i64::try_from(n).unwrap_or(i64::MAX);
        let blamed = |r: &&Reason| {
            matches!(
                r.cause,
                Cause::Unknown | Cause::Uncertain | Cause::NotGiven | Cause::Unfit
            )
        };
        Judging {
            rule: j.element.clone(),
            object: j.object.clone(),
            answer: match j.outcome {
                Outcome::Holds => Answer::Holds,
                Outcome::Fails => Answer::Fails,
                Outcome::Undecided => Answer::Undecided,
                Outcome::NotApplicable => Answer::Inapplicable,
            },
            findings: size(j.findings.len()),
            reasons: size(j.reasons.len()),
            blamed: size(j.reasons.iter().filter(blamed).count()),
            unknown: size(self.unknown()),
            steps: i64::try_from(steps).unwrap_or(i64::MAX),
            most: i64::try_from(most).unwrap_or(i64::MAX),
        }
    }
}

/// A rule or a preference.
struct Asked<'p> {
    element: &'p str,
    name: &'p str,
    weight: Option<i64>,
    applies: Option<&'p Expr>,
    condition: &'p Expr,
}

/// A condition of which only the whole can be said to fail.
fn whole(e: &Expr) -> qed_model::library::Finding {
    qed_model::library::Finding {
        condition: qed_model::tuml::condition_text(e)
            .unwrap_or_else(|_| "a condition that cannot be written".into()),
        path: Vec::new(),
        object: None,
        feature: None,
        measured: None,
        relation: None,
        bound: None,
        unit: None,
        difference: None,
        ways: Vec::new(),
        hidden: false,
    }
}

/// The rules of the contract a call breaks, by name.
pub fn broken(call: &Judging) -> Vec<&'static str> {
    CONTRACT
        .iter()
        .filter(|(_, holds)| !holds(call))
        .map(|(name, _)| *name)
        .collect()
}
