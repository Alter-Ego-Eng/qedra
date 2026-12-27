//! The generated C and the generated SystemVerilog proved to do what the
//! procedure model says, and so to agree with each other (roadmap step 62c,
//! `qed agree`).
//!
//! What an event means is written once ([`crate::meaning`]), as SMT-LIB. The
//! same text is then compared with what two other tools read in the
//! generated code: CBMC the C ([`c`]), Yosys the SystemVerilog
//! ([`circuit`]). Each writes the code as a formula, and an SMT solver (z3)
//! is asked for an object that the model allows and arguments from which the
//! code gives another answer or another object: `unsat` is the proof that
//! there are none. With the reset, which is compared too, one step from any
//! allowed object gives every run, of any length: an event leaves an
//! allowed object, so the next one starts from an allowed object.
//!
//! A proof could be empty: a formula that no run of the code satisfies is
//! `unsat` whatever is asked. So for every transition the solver is also
//! asked for a run of the code that takes it.

pub mod c;
pub mod circuit;
pub mod slips;

use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::Duration;

use qed_cartridge_api::bounded::{self, INT32_MAX, INT32_MIN, Kind, Range};
use qed_cartridge_api::procedure::{self, Procedures};
use qed_cartridge_api::rust::snake;
use qed_cartridge_api::targets;
use qed_model::ir::{Model, PrimType, Query, TypeRef};
use qed_model::target::Target;

use crate::meaning::{self, Meaning, Numbers, Script, all};
use crate::process::run_within;

/// What bounds a question: the solver's own count of its work, the same on
/// every machine, and, only as a guard, the time.
#[derive(Debug, Clone)]
pub struct Limits {
    /// The most work of the solver for one case of a question (z3's
    /// `rlimit`).
    pub work: u64,
    /// The most time for one case of a question.
    pub time: Duration,
    /// How many cases at once.
    pub jobs: usize,
    /// Whether to ask for a run through every transition.
    pub covers: bool,
    /// Whether one difference is enough: then the questions left are not
    /// asked, and are answered as not known.
    pub first: bool,
    /// Where to write each question, for another solver or for a reader.
    pub keep: Option<PathBuf>,
}

impl Default for Limits {
    fn default() -> Limits {
        Limits {
            work: 4_000_000_000,
            time: Duration::from_secs(1200),
            jobs: std::thread::available_parallelism().map_or(4, usize::from),
            covers: true,
            first: false,
            keep: None,
        }
    }
}

/// How a question ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    /// The code does what the model says, always.
    Proved,
    /// A case where it does not.
    Differs(String),
    /// Neither, and why: never to be read as proved.
    Unknown(String),
}

/// One thing asked of the code.
#[derive(Debug, Clone)]
pub struct Claim {
    /// `tick`, `reset`, `query high readings`, …
    pub what: String,
    pub outcome: Outcome,
    /// The solver's count of its work.
    pub work: u64,
    /// The most memory the solver used, in MB.
    pub memory: f64,
}

/// What was asked of one class in one target.
#[derive(Debug, Clone)]
pub struct Report {
    pub class: String,
    pub target: &'static str,
    pub claims: Vec<Claim>,
    /// The transitions a run of the code was found for, of how many.
    pub reached: usize,
    pub transitions: usize,
}

impl Report {
    pub fn proved(&self) -> bool {
        self.claims.iter().all(|c| c.outcome == Outcome::Proved)
    }

    pub fn work(&self) -> u64 {
        self.claims.iter().map(|c| c.work).sum()
    }

    pub fn memory(&self) -> f64 {
        self.claims.iter().map(|c| c.memory).fold(0.0, f64::max)
    }
}

/// The code to judge: the folder that holds it.
#[derive(Debug, Clone)]
pub enum Code {
    C(PathBuf),
    SystemVerilog(PathBuf),
}

/// The procedures of a model before any target rewrites them. Both targets
/// start from the same: `procedure::transformed` differs only in the name
/// of the target.
pub fn procedures(model: &Model) -> Result<Procedures, String> {
    procedure::transformed(model, targets::c()).map_err(|e| e.to_string())
}

/// Ask everything of the code of a model; one report for each class with a
/// state machine.
pub fn agree(model: &Model, code: &Code, limits: &Limits) -> Result<Vec<Report>, String> {
    let target = match code {
        Code::C(_) => targets::c(),
        Code::SystemVerilog(_) => targets::systemverilog(),
    };
    let procedures = procedures(model)?;
    let classes = bounded::classes(model, target).map_err(|e| e.to_string())?;
    let mut out = Vec::new();
    for class in classes.iter().filter(|c| c.machine.is_some()) {
        let meaning = Meaning {
            model,
            class,
            procedures: &procedures,
        };
        out.push(match code {
            Code::C(dir) => c::agree(&meaning, dir, limits)?,
            Code::SystemVerilog(dir) => circuit::agree(&meaning, dir, limits)?,
        });
    }
    if out.is_empty() {
        return Err("no class has a state machine".into());
    }
    Ok(out)
}

/// The meaning alone: that none of its calculations leaves 32 bits, from any
/// object the model allows. The meaning compared with the code is written
/// over 32 bits, the model over whole numbers: then they are the same.
pub fn fits(meaning: &Meaning<'_>, limits: &Limits) -> Result<Report, String> {
    let mut stories = Vec::new();
    for (e, event) in meaning.class.events.iter().enumerate() {
        let story = Story::event(meaning, e)?;
        stories.push((event.name.clone(), story.allowed.clone(), story));
    }
    for (k, q) in meaning.queries() {
        let story = Story::query(meaning, k, q)?;
        stories.push((format!("query {}", q.name), story.allowed.clone(), story));
    }
    // The rules are read of any object within its ranges, also one that
    // breaks another rule.
    let (story, within) = Story::holds(meaning)?;
    stories.push(("rules".into(), within, story));
    let claims = parallel(limits.jobs, &stories, |(what, given, story)| {
        let ask = format!(
            "(set-logic QF_AUFBV)\n{}(assert (and {} {}))\n(check-sat)\n",
            story.text,
            given,
            meaning::any(&story.overflows)
        );
        let a = ask_solver(
            &format!("{} model {what}", meaning.class.class.name),
            &ask,
            &[],
            limits,
        );
        a.claim(what.clone(), |_| {
            "a calculation of the model leaves 32 bits".into()
        })
    });
    Ok(Report {
        class: meaning.class.class.name.clone(),
        target: "model",
        claims,
        reached: 0,
        transitions: 0,
    })
}

/// A number of the question, and how to show it.
#[derive(Debug, Clone)]
struct Shown {
    label: String,
    /// The constant that holds it.
    name: String,
    /// The names of its values, for a state or a value of an enumeration.
    names: Vec<String>,
}

/// What a question is about, whatever the target: the numbers before, those
/// the code gives, and what the model says of both.
struct Story {
    text: String,
    overflows: Vec<String>,
    /// The object before, then the arguments.
    inputs: Vec<Shown>,
    /// How many of the inputs are the object's.
    of_object: usize,
    /// What the code gives: its answer, then the rest.
    outputs: Vec<Shown>,
    /// For each output: what the model says, or none where the model leaves
    /// it open for now (an element no list holds).
    expected: Vec<(String, Option<String>)>,
    /// Whether the model allows the inputs.
    allowed: String,
    /// Whether the outputs are what the model says.
    same: String,
    /// For each transition, whether the inputs take it.
    taken: Vec<(String, String)>,
    /// The count of each list before, and the most it can be.
    lists: Vec<(String, i64)>,
}

/// The names of the answers, by number; -1 is none of them.
const ANSWERS: [&str; 5] = [
    "ok",
    "out of range",
    "not allowed",
    "refused",
    "rule broken",
];

impl Story {
    fn started(m: &Meaning<'_>) -> Result<(Script, meaning::Object, String), String> {
        let mut s = Script::new(Numbers::Bits);
        let object = m.object(&mut s);
        let kept = m.keeps(&mut s, &object.fields)?;
        let allowed = format!("(and {} {} {kept})", object.declared, object.fits);
        Ok((s, object, allowed))
    }

    /// The code's numbers, compared with `after`, and its answer, a number
    /// going out.
    #[allow(clippy::too_many_arguments)] // each a part of the question
    fn finished(
        m: &Meaning<'_>,
        mut s: Script,
        object: Option<&meaning::Object>,
        given: &[(String, String, Vec<String>)],
        allowed: String,
        answer: &str,
        after: &meaning::Fields,
        taken: Vec<(String, String)>,
    ) -> Story {
        let names = part_names(m);
        s.note("what the code gives");
        let mut outputs = vec![Shown {
            label: "answer".into(),
            name: "code.answer".into(),
            names: ANSWERS.map(String::from).to_vec(),
        }];
        let mut expected = vec![(answer.to_string(), None)];
        for (p, names) in m.parts(s.numbers, after).into_iter().zip(&names) {
            outputs.push(Shown {
                name: format!("code.{}", p.label.replace(['[', ']'], ".")),
                label: p.label,
                names: names.clone(),
            });
            expected.push((
                s.numbers.widened(&p.term),
                p.held.map(|(n, i)| here(s.numbers, i, &n)),
            ));
        }
        for o in &outputs {
            s.line(&format!(
                "(declare-const {} {})",
                o.name,
                s.numbers.wide_sort()
            ));
        }
        let theirs: Vec<String> = outputs[1..].iter().map(|o| o.name.clone()).collect();
        let same = format!(
            "(and (= {answer} code.answer) {})",
            m.same(s.numbers, after, &theirs)
        );
        let mut inputs = Vec::new();
        if let Some(object) = object {
            for (p, names) in object.raw.iter().zip(&names) {
                inputs.push(Shown {
                    label: p.label.clone(),
                    name: p.term.clone(),
                    names: names.clone(),
                });
            }
        }
        let of_object = inputs.len();
        let sizes = m.class.values.iter().filter_map(|v| v.capacity);
        let counts = object.map(|o| o.raw.as_slice()).unwrap_or_default().iter();
        let counts = counts.filter(|p| p.term.ends_with(".count"));
        let lists = counts.map(|p| p.term.clone()).zip(sizes).collect();
        inputs.extend(given.iter().map(|(label, name, names)| Shown {
            label: label.clone(),
            name: name.clone(),
            names: names.clone(),
        }));
        Story {
            text: s.text,
            overflows: s.overflows,
            inputs,
            of_object,
            outputs,
            expected,
            allowed,
            same,
            taken,
            lists,
        }
    }

    /// One event, from any object the model allows and any arguments.
    fn event(m: &Meaning<'_>, e: usize) -> Result<Story, String> {
        let (mut s, object, allowed) = Story::started(m)?;
        let event = &m.class.events[e];
        let (names, raw, declared) = m.arguments(&mut s, e);
        m.externals(&mut s);
        let effect = m.event(&mut s, &object.fields, &names, e)?;
        let given = event.params.iter().zip(&event.kinds).zip(raw);
        let given = given.map(|((p, k), x)| (p.name.clone(), x, value_names(m.model, k)));
        let given: Vec<_> = given.collect();
        let allowed = format!("(and {allowed} {declared})");
        Ok(Story::finished(
            m,
            s,
            Some(&object),
            &given,
            allowed,
            &Numbers::Bits.widened(&effect.answer),
            &effect.after,
            effect.taken,
        ))
    }

    /// The reset: whatever was there, the initial object, which the model
    /// allows.
    fn reset(m: &Meaning<'_>) -> Result<Story, String> {
        let mut s = Script::new(Numbers::Bits);
        let initial = m.initial(s.numbers)?;
        let kept = m.keeps(&mut s, &initial)?;
        let n = |x| s.numbers.wide(x);
        // A model whose initial object broke a rule would have no answer.
        let answer = format!("(ite {kept} {} {})", n(meaning::OK), n(-2));
        let story = Story::finished(
            m,
            s,
            None,
            &[],
            "true".into(),
            &answer,
            &initial,
            Vec::new(),
        );
        Ok(story)
    }

    /// Whether the rules hold of any object of declared values: the answer
    /// is a truth value, and the object stays as it was. Also whether the
    /// ranges hold.
    fn holds(m: &Meaning<'_>) -> Result<(Story, String), String> {
        let mut s = Script::new(Numbers::Bits);
        let object = m.object(&mut s);
        let within = m.within(&mut s, &object.fields)?;
        let kept = m.keeps(&mut s, &object.fields)?;
        let (declared, fits) = (object.declared.clone(), &object.fits);
        let answer = meaning::from_truth(s.numbers, &format!("(and {fits} {kept})"));
        let answer = s.numbers.widened(&answer);
        let within = format!("(and {declared} {fits} {within})");
        let fields = object.fields.clone();
        let mut story = Story::finished(
            m,
            s,
            Some(&object),
            &[],
            declared,
            &answer,
            &fields,
            Vec::new(),
        );
        // The object as it was: whatever its numbers, not only those within
        // 32 bits.
        for (e, i) in story.expected[1..].iter_mut().zip(&story.inputs) {
            e.0.clone_from(&i.name);
        }
        story.outputs[0].names = vec!["broken".into(), "kept".into()];
        Ok((story, within))
    }

    /// What a query gives, as the elements of the list it gives, in their
    /// order: how many, and each, 0 after the last.
    fn query(m: &Meaning<'_>, k: usize, q: &Query) -> Result<Story, String> {
        let (mut s, object, allowed) = Story::started(m)?;
        let (names, raw, declared) = m.asked(&mut s, q);
        let given = m.query(&mut s, &object.fields, &names, k)?;
        let list = &m.procedures.selections[k].list;
        let Some(meaning::Held::List(_, items)) = object.fields.get(list) else {
            return Err("a query of no list".into());
        };
        let value = m.class.values.iter().find(|v| v.attr.id == *list);
        let kind = &value.ok_or("a query of no list")?.kind;
        let numbers = s.numbers;
        let items: Vec<String> = items
            .iter()
            .map(|x| match kind {
                Kind::BoolKind => meaning::from_truth(numbers, x),
                _ => x.clone(),
            })
            .collect();
        let answer = format!(
            "(ite {} {} {})",
            given.outside,
            numbers.wide(meaning::OUT_OF_RANGE),
            numbers.wide(meaning::OK)
        );
        let shown = q.params.iter().zip(raw);
        let shown: Vec<_> = shown
            .map(|(p, x)| (p.name.clone(), x, value_names(m.model, &kind_of(&p.r#type))))
            .collect();
        let allowed = format!("(and {allowed} {declared})");
        let mut story = Story::finished(
            m,
            s,
            Some(&object),
            &shown,
            allowed,
            &answer,
            &object.fields,
            Vec::new(),
        );
        story.selected(&given, &items, &value_names(m.model, kind));
        Ok(story)
    }

    /// The outputs of a query: each position's bit, then the elements given.
    fn selected(&mut self, given: &meaning::Given, items: &[String], names: &[String]) {
        let numbers = Numbers::Bits;
        let (sort, wide) = (numbers.sort(), numbers.wide_sort());
        let mut more = Vec::new();
        let bits = given
            .positions
            .iter()
            .map(|p| meaning::from_truth(numbers, p));
        for (i, bit) in bits.enumerate() {
            more.push((
                format!("selected[{i}]"),
                Vec::new(),
                numbers.widened(&bit),
                None,
            ));
        }
        // How many are given before each position, and in all.
        let mut before = vec![numbers.number(0)];
        for (i, p) in given.positions.iter().enumerate() {
            let next = format!("(bvadd {} {})", before[i], meaning::from_truth(numbers, p));
            self.text
                .push_str(&format!("(define-fun given.{i}.after () {sort} {next})\n"));
            before.push(format!("given.{i}.after"));
        }
        let count = before[items.len()].clone();
        let answered = format!("(not {})", given.outside);
        more.push((
            "found_count".into(),
            Vec::new(),
            numbers.widened(&count),
            Some(answered),
        ));
        for k in 0..items.len() {
            // The element with `k` given before it.
            let mut x = numbers.number(0);
            for (i, item) in items.iter().enumerate().rev() {
                let this = format!(
                    "(and {} (= {} {}))",
                    given.positions[i],
                    before[i],
                    numbers.number(k as i64)
                );
                x = format!("(ite {this} {item} {x})");
            }
            let held = here(numbers, k, &count);
            more.push((
                format!("found[{k}]"),
                names.to_vec(),
                numbers.widened(&x),
                Some(held),
            ));
        }
        for (label, names, term, held) in more {
            let name = format!("code.{}", label.replace(['[', ']'], "."));
            self.text
                .push_str(&format!("(declare-const {name} {wide})\n"));
            self.outputs.push(Shown { label, name, names });
            self.expected.push((term, held));
        }
    }

    /// The outputs of these labels as the model says.
    fn as_expected(&self, wanted: impl Fn(&str) -> bool) -> String {
        let pairs = self.outputs.iter().zip(&self.expected);
        let pairs = pairs.filter(|(o, _)| wanted(&o.label));
        let same = pairs.map(|(o, (term, held))| {
            let same = format!("(= {} {term})", o.name);
            match held {
                None => same,
                Some(h) => format!("(or (not {h}) {same})"),
            }
        });
        all(&same.collect::<Vec<_>>())
    }

    /// The cases a question is asked in: together, every object there is.
    fn cases(&self) -> Vec<String> {
        let mut cases = vec!["true".to_string()];
        for (count, most) in &self.lists {
            let sizes = (0..=*most).map(|n| format!("(= {count} (_ bv{n} 64))"));
            let sizes: Vec<String> = sizes.collect();
            let both = cases.iter().flat_map(|c| {
                let sizes = sizes.iter();
                sizes.map(move |s| format!("(and {c} {s})"))
            });
            cases = both.collect();
        }
        if !self.lists.is_empty() {
            let inside = self.lists.iter().map(|(count, most)| {
                format!("(and (bvsle (_ bv0 64) {count}) (bvsle {count} (_ bv{most} 64)))")
            });
            cases.push(format!("(not {})", all(&inside.collect::<Vec<_>>())));
        }
        cases
    }

    /// The values to ask the solver for, to show a case: every input and
    /// output, then what the model says of each output and whether it does.
    fn values(&self) -> Vec<String> {
        let inputs = self.inputs.iter().map(|i| i.name.clone());
        let outputs = self.outputs.iter().map(|o| o.name.clone());
        let expected = self.expected.iter().map(|(t, _)| t.clone());
        let numbers = Numbers::Bits;
        let held = self.expected.iter().map(|(_, h)| {
            h.as_ref().map_or(numbers.wide(1), |h| {
                numbers.widened(&meaning::from_truth(numbers, h))
            })
        });
        inputs.chain(outputs).chain(expected).chain(held).collect()
    }

    /// A case the solver found, in words; `relevant` says which outputs were
    /// asked about.
    fn case(&self, values: &[i64], relevant: impl Fn(&str) -> bool) -> String {
        let (n, k) = (self.inputs.len(), self.outputs.len());
        if values.len() != n + 3 * k {
            return "(the solver gave no values)".into();
        }
        let show = |s: &Shown, x: i64| {
            let name = usize::try_from(x).ok().and_then(|x| s.names.get(x));
            match name {
                Some(name) => format!("{} {name}", s.label),
                None => format!("{} {x}", s.label),
            }
        };
        let list = |of: &mut dyn Iterator<Item = String>| of.collect::<Vec<_>>().join(", ");
        let before = list(
            &mut self.inputs[..self.of_object]
                .iter()
                .zip(values)
                .map(|(s, x)| show(s, *x)),
        );
        let given = list(
            &mut self.inputs[self.of_object..]
                .iter()
                .zip(&values[self.of_object..])
                .map(|(s, x)| show(s, *x)),
        );
        let (code, rest) = values[n..].split_at(k);
        let (model, held) = rest.split_at(k);
        let differ: Vec<usize> = (0..k)
            .filter(|&i| relevant(&self.outputs[i].label) && held[i] == 1 && code[i] != model[i])
            .collect();
        let of =
            |values: &[i64]| list(&mut differ.iter().map(|&i| show(&self.outputs[i], values[i])));
        let mut out = String::new();
        if !before.is_empty() {
            out.push_str(&format!("from {before}"));
        }
        if !given.is_empty() {
            out.push_str(&format!("\nwith {given}"));
        }
        if differ.is_empty() {
            out.push_str("\nthe code does something C leaves undefined, or a loop does not end");
        } else {
            out.push_str(&format!(
                "\nthe model gives {}\nthe code gives {}",
                of(model),
                of(code)
            ));
        }
        out.trim_start().to_string()
    }
}

fn here(numbers: Numbers, i: usize, count: &str) -> String {
    // Below the count, both read as signed.
    match numbers {
        Numbers::Whole => format!("(< {i} {count})"),
        Numbers::Bits => format!("(bvslt {} {count})", numbers.number(i as i64)),
    }
}

/// The names of the values of a kind, by number.
fn value_names(model: &Model, k: &Kind) -> Vec<String> {
    match k {
        Kind::EnumKind { enumeration } => {
            let e = model.enums.iter().find(|e| e.id == *enumeration);
            let names = e.map(|e| e.literals.iter().map(|l| l.name.clone()).collect());
            names.unwrap_or_default()
        }
        _ => Vec::new(),
    }
}

/// The names of the values of each part of an object, in their order.
fn part_names(m: &Meaning<'_>) -> Vec<Vec<String>> {
    let states = m.class.machine.map(|x| &x.states).into_iter().flatten();
    let mut out = vec![states.map(|s| s.name.clone()).collect()];
    for v in &m.class.values {
        let names = value_names(m.model, &v.kind);
        match v.capacity {
            None => out.push(names),
            Some(n) => {
                out.push(Vec::new());
                out.extend(vec![names; n as usize]);
            }
        }
    }
    out
}

/// A name of the model as a target writes it: in the target's words, and
/// escaped where the target reserves the word or the cartridge keeps it.
fn written(target: &Target, kept: &[&str], name: &str) -> String {
    let name = snake(name);
    if target.reserved.contains(&name) || kept.contains(&name.as_str()) {
        let (before, after) = (&target.escape_prefix, &target.escape_suffix);
        let text = |x: &Option<String>| x.clone().unwrap_or_default();
        format!("{}{name}{}", text(before), text(after))
    } else {
        name
    }
}

/// The name of an answer in a target, by its number.
fn answer_names(target: &Target) -> Vec<String> {
    use qed_model::target::Outcome as O;
    let of = |o: O| {
        let s = target.statuses.iter().find(|s| s.meaning == o);
        s.map_or(String::new(), |s| s.name.clone())
    };
    // In the order of `meaning::OK` to `meaning::RULE_BROKEN`.
    vec![
        of(O::Ok),
        of(O::OutOfRange),
        of(O::NotAllowed),
        of(O::Refused),
        of(O::RuleBroken),
    ]
}

/// A folder for the files of one class, apart from every other's: many may
/// be judged at once.
fn work_folder(what: &str, class: &str) -> Result<PathBuf, String> {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    crate::process::Built::work(&format!("{what}-{n}"), &snake(class))
}

/// What the solver said.
struct Answer {
    said: std::result::Result<bool, String>,
    values: Vec<i64>,
    work: u64,
    memory: f64,
}

impl Answer {
    fn none(why: String) -> Answer {
        Answer {
            said: Err(why),
            values: Vec::new(),
            work: 0,
            memory: 0.0,
        }
    }

    /// A question that asks for a case against the code.
    fn claim(self, what: String, case: impl Fn(&[i64]) -> String) -> Claim {
        Claim {
            what,
            outcome: match self.said {
                Ok(false) => Outcome::Proved,
                Ok(true) => Outcome::Differs(case(&self.values)),
                Err(why) => Outcome::Unknown(why),
            },
            work: self.work,
            memory: self.memory,
        }
    }
}

/// The end of a formula in which the code never comes to its answer: CBMC
/// found a loop that always goes on, or an access that is always wrong. The
/// formula then asks for that alone, and no answer proves anything.
const NEVER_RETURNS: &str = "; the code never returns\n";

/// A question ready for the solver.
struct Ask<'a> {
    what: String,
    script: std::result::Result<String, String>,
    story: &'a Story,
    /// The outputs it is about, by label.
    gives: &'a [String],
}

/// Ask every question, each in cases: one for each number of values every
/// list can hold, and one for anything else, so that nothing is left out.
/// With the numbers known, the sums of the code and of the model become the
/// same additions, which a solver of bits does not find by itself.
fn decide(class: &str, target: &str, asks: &[Ask<'_>], limits: &Limits) -> Vec<Claim> {
    let mut cases = Vec::new();
    for (k, ask) in asks.iter().enumerate() {
        let each = ask.story.cases();
        let many = each.len();
        cases.extend(each.into_iter().enumerate().map(|(i, c)| (k, i, many, c)));
    }
    // Short lists first: a case that differs is found soonest there.
    cases.sort_by_key(|(_, i, _, _)| *i);
    // One case that differs is enough: the others are left.
    let over = AtomicBool::new(false);
    let settled: Vec<AtomicBool> = asks.iter().map(|_| AtomicBool::new(false)).collect();
    let answers = parallel(limits.jobs, &cases, |(k, i, many, case)| {
        let ask = &asks[*k];
        let script = match &ask.script {
            Ok(s) => s,
            Err(why) => return Some((*k, Answer::none(why.clone()))),
        };
        if settled[*k].load(Ordering::Relaxed) {
            return None;
        }
        if limits.first && over.load(Ordering::Relaxed) {
            return Some((*k, Answer::none("not asked".into())));
        }
        let mut name = format!("{class} {target} {}", ask.what);
        if *many > 1 {
            name.push_str(&format!(" {i}"));
        }
        let script = script.replacen("(check-sat)", &format!("(assert {case})\n(check-sat)"), 1);
        let a = ask_solver(&name, &script, &ask.story.values(), limits);
        if a.said == Ok(true) {
            settled[*k].store(true, Ordering::Relaxed);
            over.store(true, Ordering::Relaxed);
        }
        Some((*k, a))
    });
    let mut claims: Vec<Claim> = asks
        .iter()
        .map(|a| Claim {
            what: a.what.clone(),
            outcome: Outcome::Proved,
            work: 0,
            memory: 0.0,
        })
        .collect();
    for (k, a) in answers.into_iter().flatten() {
        let claim = &mut claims[k];
        claim.work += a.work;
        claim.memory = claim.memory.max(a.memory);
        let given = |label: &str| asks[k].gives.iter().any(|g| g == label);
        match a.said {
            Ok(false)
                if asks[k]
                    .script
                    .as_ref()
                    .is_ok_and(|s| s.ends_with(NEVER_RETURNS)) =>
            {
                claim.outcome = Outcome::Unknown("no run of the code returns".into());
            }
            Ok(false) => {}
            Ok(true) => claim.outcome = Outcome::Differs(asks[k].story.case(&a.values, given)),
            Err(why) if claim.outcome == Outcome::Proved => {
                claim.outcome = Outcome::Unknown(why);
            }
            Err(_) => {}
        }
    }
    claims
}

/// Ask the solver, within the limits; the values of the terms when it finds
/// a case.
fn ask_solver(name: &str, script: &str, values: &[String], limits: &Limits) -> Answer {
    if let Some(dir) = &limits.keep {
        let file: String = name
            .chars()
            .map(|c| if c.is_alphanumeric() { c } else { '-' })
            .collect();
        let to = dir.join(format!("{file}.smt2"));
        if let Err(e) = std::fs::create_dir_all(dir).and_then(|()| std::fs::write(&to, script)) {
            eprintln!("{}: {e}", to.display());
        }
    }
    // Most formulas are of bits, with arrays at most: a function nothing is
    // known of is there only where the integrator provides one.
    let functions = script.lines().any(|l| {
        l.strip_prefix("(declare-fun ")
            .and_then(|l| l.split_once(" ("))
            .is_some_and(|(_, l)| !l.starts_with(')'))
    });
    let script = if functions {
        script.to_string()
    } else {
        // These steps: z3's own choice for such formulas reorders the
        // additions of a sum, and then does not see that two are the same.
        // Where they do not fit, its own choice after all.
        let (logic, choice) = if script.contains("(Array ") {
            ("QF_AUFBV", "qfaufbv")
        } else {
            ("QF_BV", "qfbv")
        };
        let steps = "simplify propagate-values solve-eqs elim-uncnstr simplify bit-blast sat fail-if-undecided";
        script
            .replacen("(set-logic QF_AUFBV)", &format!("(set-logic {logic})"), 1)
            .replace(
                "(check-sat)",
                &format!("(check-sat-using (or-else (then {steps}) {choice}))"),
            )
    };
    let script = script.as_str();
    let first = solver(script, limits);
    let (said, work, memory) = match first {
        Err(why) => (Err(why), 0, 0.0),
        Ok(out) => {
            let word = out.lines().next().unwrap_or("").trim().to_string();
            let said = match word.as_str() {
                "sat" => Ok(true),
                "unsat" => Ok(false),
                _ => Err(format!(
                    "the solver stopped without an answer ({word}) after {} steps",
                    statistic(&out, ":rlimit-count").unwrap_or(0.0)
                )),
            };
            let work = statistic(&out, ":rlimit-count").unwrap_or(0.0) as u64;
            (said, work, statistic(&out, ":max-memory").unwrap_or(0.0))
        }
    };
    // Asked again with the values wanted: they cannot be asked for before
    // the answer is known.
    let mut found = Vec::new();
    if said == Ok(true) && !values.is_empty() {
        let sort = Numbers::Bits.wide_sort();
        let named = values.iter().enumerate();
        let named = named.map(|(k, v)| format!("(define-fun v.{k} () {sort} {v})\n"));
        let asked = (0..values.len()).map(|k| format!("(get-value (v.{k}))\n"));
        let question = script.replacen("(check-sat)", "", 1);
        let again = format!(
            "{question}\n{}(check-sat)\n{}",
            named.collect::<String>(),
            asked.collect::<String>()
        );
        if let Ok(out) = solver(&again, limits) {
            found = read_values(&out);
        }
    }
    Answer {
        said,
        values: found,
        work,
        memory,
    }
}

fn solver(script: &str, limits: &Limits) -> Result<String, String> {
    let mut z3 = Command::new(std::env::var("QED_SMT_SOLVER").unwrap_or_else(|_| "z3".into()));
    z3.args(["-in", "-st", "model.completion=true"]);
    z3.arg(format!("rlimit={}", limits.work.min(u64::from(u32::MAX))));
    z3.arg(format!("-T:{}", limits.time.as_secs()));
    let guard = limits.time + Duration::from_secs(30);
    let out = run_within(z3, Some(script.to_string()), guard, "z3")?;
    let text = String::from_utf8_lossy(&out.stdout).to_string();
    match text.lines().find(|l| l.starts_with("(error")) {
        Some(e) => Err(format!("z3: {e}")),
        None => Ok(text),
    }
}

/// A number of the solver's statistics.
fn statistic(out: &str, name: &str) -> Option<f64> {
    let rest = out.rsplit(name).next()?;
    if rest.len() == out.len() {
        return None;
    }
    let word = rest.split_whitespace().next()?;
    word.trim_end_matches(')').parse().ok()
}

/// The numbers of the lines `((v.K #x…))`, by K.
fn read_values(out: &str) -> Vec<i64> {
    let mut found = Vec::new();
    for line in out.lines() {
        let Some((_, value)) = line.strip_prefix("((v.").and_then(|l| l.split_once(" #x")) else {
            continue;
        };
        let digits = value.trim_end_matches(')');
        found.push(u64::from_str_radix(digits, 16).unwrap_or(0).cast_signed());
    }
    found
}

/// `f` of each item, several at once, in the items' order.
pub fn parallel<T: Sync, R: Send>(jobs: usize, items: &[T], f: impl Fn(&T) -> R + Sync) -> Vec<R> {
    let next = AtomicUsize::new(0);
    let mut out: Vec<(usize, R)> = std::thread::scope(|s| {
        let work = || {
            let mut mine = Vec::new();
            while let Some((i, item)) = {
                let i = next.fetch_add(1, Ordering::Relaxed);
                items.get(i).map(|x| (i, x))
            } {
                mine.push((i, f(item)));
            }
            mine
        };
        let threads: Vec<_> = (0..jobs.max(1)).map(|_| s.spawn(work)).collect();
        let joined = threads.into_iter().map(|t| t.join().expect("a thread"));
        joined.flatten().collect()
    });
    out.sort_by_key(|(i, _)| *i);
    out.into_iter().map(|(_, r)| r).collect()
}

/// The kind of a parameter or a result, whatever its range: the C checks it.
fn kind_of(t: &TypeRef) -> Kind {
    match t {
        TypeRef::EnumTypeRef { target } => Kind::EnumKind {
            enumeration: target.clone(),
        },
        TypeRef::PrimTypeRef {
            prim: PrimType::Bool,
        } => Kind::BoolKind,
        _ => Kind::IntKind {
            range: Range {
                min: INT32_MIN,
                max: INT32_MAX,
            },
        },
    }
}

/// The parts of an object, each with its value and the element's position.
fn pieces<'a>(m: &'a Meaning<'_>) -> Vec<(Option<&'a bounded::Value<'a>>, Place)> {
    let mut out = vec![(None, Place::One)];
    for v in &m.class.values {
        match v.capacity {
            None => out.push((Some(v), Place::One)),
            Some(n) => {
                out.push((Some(v), Place::Count));
                out.extend((0..n as usize).map(|i| (Some(v), Place::At(i))));
            }
        }
    }
    out
}

/// Where a part of an object is, in the order of [`Meaning::parts`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Place {
    One,
    Count,
    At(usize),
}
