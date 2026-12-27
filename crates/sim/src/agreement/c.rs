//! The generated C compared with the meaning of its model: CBMC reads the
//! C and writes what it does as a formula, with every loop unrolled to its
//! end and every access and calculation checked.
//!
//! A program made here (the harness) calls each function on an object and
//! arguments nothing is known of, and hands the numbers before and after to
//! two functions that no C defines. CBMC keeps a function whose name starts
//! with `__CPROVER_uninterpreted_` as a function of the formula; their
//! declarations are then replaced by the meaning's definitions. So the C is
//! read by CBMC alone, its integers, casts and enumerations as a compiler
//! with that data model has them, and the meaning is not translated to C.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use qed_cartridge_api::bounded::{self, Kind};
use qed_cartridge_api::procedure::{self, Value};
use qed_cartridge_api::rust::snake;
use qed_cartridge_api::targets;
use qed_model::ir::{Enum, Operation};

use super::{
    Ask, Claim, Limits, Outcome, Place, Report, Story, ask_solver, decide, kind_of, parallel,
    pieces, written,
};
use crate::meaning::{Meaning, UNKNOWN};
use crate::process::{COMPILE_LIMIT, run_capped, run_within};

/// The most text read from CBMC: a formula of a few hundred thousand lines.
const FORMULA_LIMIT: u64 = 1 << 30;

/// The sizes of C's types, as CBMC names them: `int` has 32 bits in both.
/// 32-bit pointers and `long` (`ILP32`), as on the microcontrollers this C is
/// for, unless `QED_C_DATA_MODEL` says `LP64`.
fn data_model() -> Result<(&'static str, &'static str), String> {
    match std::env::var("QED_C_DATA_MODEL").as_deref() {
        Err(_) | Ok("" | "ILP32") => Ok(("ILP32", "-m32")),
        Ok("LP64") => Ok(("LP64", "-m64")),
        Ok(other) => Err(format!("QED_C_DATA_MODEL is ILP32 or LP64, not {other}")),
    }
}

/// The names of the C of one class.
struct Names {
    /// `pump`: the file, and the start of the names of the model.
    file: String,
    /// `pump`: the start of the names of the class.
    class: String,
}

/// One function of the harness, and what is asked of it.
struct Question {
    what: String,
    function: String,
    /// The outputs the C gives, by label; the others are not asked about.
    gives: Vec<String>,
    story: Story,
}

pub fn agree(m: &Meaning<'_>, dir: &Path, limits: &Limits) -> Result<Report, String> {
    let names = Names {
        file: snake(&m.model.name),
        class: snake(&m.class.class.name),
    };
    let work = super::work_folder("agree-c", &names.class)?;
    let result = asked(m, &names, dir, &work, limits);
    let _ = std::fs::remove_dir_all(&work);
    result
}

fn asked(
    m: &Meaning<'_>,
    n: &Names,
    dir: &Path,
    work: &Path,
    limits: &Limits,
) -> Result<Report, String> {
    let (harness, questions) = harness(m, n)?;
    std::fs::write(work.join("agree.c"), harness).map_err(|e| e.to_string())?;
    let read = [
        preprocessed(&work.join("agree.c"), dir, &work.join("agree.i"))?,
        preprocessed(
            &dir.join(format!("{}.c", n.file)),
            dir,
            &work.join("code.i"),
        )?,
    ];
    let unwind = unwind(m);
    let class = &m.class.class.name;
    let formulas = parallel(limits.jobs, &questions, |q| {
        formula(&read, &q.function, unwind, work)
    });
    let formulas: Vec<String> = formulas.into_iter().collect::<Result<_, _>>()?;
    let asks: Vec<Ask<'_>> = questions
        .iter()
        .zip(&formulas)
        .map(|(q, formula)| {
            let given = |label: &str| q.gives.iter().any(|g| g == label);
            let script = completed(formula, &q.story, &q.story.as_expected(given));
            let returns = !script
                .as_ref()
                .is_ok_and(|s| s.ends_with(super::NEVER_RETURNS));
            Ask {
                what: q.what.clone(),
                script,
                story: &q.story,
                gives: if returns { &q.gives } else { &[] },
            }
        })
        .collect();
    let mut claims = decide(class, "C", &asks, limits);
    // Asked of CBMC alone: a null pointer is answered so, and reads nothing;
    // no two constants of an enumeration have one code.
    claims.push(alone("null pointers", "agree_null", &read, unwind, limits));
    claims.push(alone("codes", "agree_codes", &read, unwind, limits));
    // A run of the C through each transition: the formula is not empty.
    let mut covers = Vec::new();
    for (k, q) in questions.iter().enumerate() {
        covers.extend(q.story.taken.iter().map(|(id, taken)| (k, id, taken)));
    }
    let transitions = covers.len();
    let mut reached = 0;
    if limits.covers {
        let found = parallel(limits.jobs, &covers, |(k, id, taken)| {
            let ask = completed(
                &formulas[*k],
                &questions[*k].story,
                &format!("(not {taken})"),
            );
            (
                id.to_string(),
                ask.map(|s| ask_solver(&format!("{class} C reaches {id}"), &s, &[], limits)),
            )
        });
        for (id, a) in found {
            match a.map(|a| a.said) {
                Ok(Ok(true)) => reached += 1,
                Ok(Ok(false)) => claims.push(unknown(
                    &id,
                    "no run of the C takes this transition: the proof says nothing of it".into(),
                )),
                Ok(Err(why)) | Err(why) => claims.push(unknown(&id, why)),
            }
        }
    }
    Ok(Report {
        class: m.class.class.name.clone(),
        target: "C",
        claims,
        reached,
        transitions,
    })
}

fn unknown(what: &str, why: String) -> Claim {
    Claim {
        what: what.to_string(),
        outcome: Outcome::Unknown(why),
        work: 0,
        memory: 0.0,
    }
}

/// One more than the most rounds of any loop: the longest list, or a value
/// computed in rounds. CBMC then checks that no loop goes on: too small a
/// number fails the proof, it does not weaken it.
fn unwind(m: &Meaning<'_>) -> i64 {
    let mut most = 1;
    for c in m.class.values.iter().filter_map(|v| v.capacity) {
        most = most.max(c);
    }
    for op in &m.model.operations {
        most = most.max(
            op.params
                .iter()
                .filter_map(|p| p.capacity)
                .max()
                .unwrap_or(0),
        );
    }
    let mut look = |v: &Value| rounds(v, &mut most);
    let p = m.procedures;
    p.rules.iter().for_each(|r| look(&r.value));
    p.selections
        .iter()
        .filter_map(|s| s.condition.as_ref())
        .for_each(&mut look);
    for c in p.computations.iter().flat_map(|c| &c.cases) {
        c.condition.iter().chain(&c.result).for_each(&mut look);
    }
    let procedures = p.machines.iter().flat_map(|m| &m.procedures);
    for b in procedures.flat_map(|p| &p.branches) {
        procedure::reads(b).into_iter().for_each(&mut look);
    }
    most + 1
}

fn rounds(v: &Value, most: &mut i64) {
    if let Value::Repeat { rounds, .. } = v {
        *most = (*most).max(*rounds);
    }
    for x in procedure::children(v) {
        rounds(x, most);
    }
}

/// A file through gcc's preprocessor alone, with the types of the data model
/// and no header of a C library but the compiler's own.
fn preprocessed(file: &Path, include: &Path, to: &Path) -> Result<PathBuf, String> {
    let mut gcc = Command::new("gcc");
    gcc.args(["-E", "-std=c11", "-ffreestanding", data_model()?.1, "-I"])
        .arg(include)
        .arg(file)
        .arg("-o")
        .arg(to);
    let out = run_within(gcc, None, COMPILE_LIMIT, "gcc")?;
    if out.status.success() {
        Ok(to.to_path_buf())
    } else {
        let why = String::from_utf8_lossy(&out.stderr).to_string();
        Err(format!("{}: {why}", file.display()))
    }
}

fn cbmc(read: &[PathBuf; 2], function: &str, unwind: i64) -> Result<Command, String> {
    let mut c = Command::new(std::env::var("QED_CBMC").unwrap_or_else(|_| "cbmc".into()));
    c.args(read)
        .args(["--function", function])
        .arg(format!("--{}", data_model()?.0))
        .args(["--unwind", &unwind.to_string(), "--unwinding-assertions"])
        // `while (true) {}` is an endless loop, not an impossible run.
        .arg("--no-self-loops-to-assumptions");
    Ok(c)
}

/// What CBMC says one function of the harness does.
fn formula(
    read: &[PathBuf; 2],
    function: &str,
    unwind: i64,
    work: &Path,
) -> Result<String, String> {
    let to = work.join(format!("{function}.smt2"));
    let mut c = cbmc(read, function, unwind)?;
    c.args(["--smt2", "--outfile"]).arg(&to);
    let out = run_within(c, None, Duration::from_secs(600), "cbmc")?;
    let text = std::fs::read_to_string(&to).unwrap_or_default();
    if !out.status.success() || !text.contains("(check-sat)") {
        let said = String::from_utf8_lossy(&out.stdout).to_string();
        let said = said + &String::from_utf8_lossy(&out.stderr);
        let last: Vec<&str> = said.lines().rev().take(12).collect();
        let last: Vec<&str> = last.into_iter().rev().collect();
        return Err(format!("cbmc gave no formula:\n{}", last.join("\n")));
    }
    Ok(text)
}

/// The formula with the meaning in it: the declarations of the functions no
/// C defines become definitions, and what is only for reading a model of
/// the formula goes. `same` is what must hold of the code's numbers.
fn completed(formula: &str, story: &Story, same: &str) -> Result<String, String> {
    let mut out = String::new();
    let (mut meant, mut allows, mut compares) = (false, false, false);
    for line in formula.lines() {
        if line.starts_with("(get-value") || line.starts_with("(exit") {
            continue;
        }
        let declared = line.strip_prefix(&format!("(declare-fun {UNKNOWN}"));
        match declared.and_then(|r| r.split_once(' ')) {
            Some((name, _)) if name.starts_with("allowed_") => {
                allows = true;
                let given = bound(story.inputs.iter().map(|i| i.name.as_str()));
                out.push_str(&defined(name, &given, &story.allowed));
            }
            Some((name, _)) if name.starts_with("same_") => {
                compares = true;
                let inputs = story.inputs.iter().map(|i| i.name.as_str());
                let outputs = story.outputs.iter();
                let outputs = outputs.filter(|o| !o.label.starts_with("selected["));
                let outputs = outputs.map(|o| o.name.as_str());
                let given = bound(inputs.chain(outputs));
                let same = format!("(or (not {}) {same})", given.1);
                out.push_str(&defined(name, &(given.0, "true".into()), &same));
            }
            // An integrator's function: the meaning declares it.
            Some(_) => {}
            None => {
                out.push_str(line);
                out.push('\n');
            }
        }
        if line.starts_with("(set-logic") {
            meant = true;
            out.push_str(&story.text);
        }
    }
    if meant && !formula.contains(&format!("{UNKNOWN}same_")) {
        out.push_str(super::NEVER_RETURNS);
        return Ok(out);
    }
    if meant && compares && (allows || story.inputs.is_empty()) {
        Ok(out)
    } else {
        Err("the formula of CBMC does not ask the meaning: is it the version of scripts/install-cbmc.sh?".into())
    }
}

/// The parameters of a function, and that each is the constant it is for.
fn bound<'a>(constants: impl Iterator<Item = &'a str>) -> (String, String) {
    let (mut parameters, mut equal) = (String::new(), vec!["true".to_string()]);
    for (i, c) in constants.enumerate() {
        let _ = write!(parameters, "(p{i} (_ BitVec 64)) ");
        equal.push(format!("(= p{i} {c})"));
    }
    (parameters, format!("(and {})", equal.join(" ")))
}

fn defined(name: &str, given: &(String, String), holds: &str) -> String {
    format!(
        "(define-fun {UNKNOWN}{name} ({}) (_ BitVec 8) (ite (and {} {holds}) (_ bv1 8) (_ bv0 8)))\n",
        given.0, given.1
    )
}

/// A question without the meaning, answered by CBMC with its own solver.
fn alone(what: &str, function: &str, read: &[PathBuf; 2], unwind: i64, limits: &Limits) -> Claim {
    let what = what.to_string();
    let run = cbmc(read, function, unwind)
        .and_then(|c| run_capped(c, None, limits.time, "cbmc", FORMULA_LIMIT));
    let outcome = match run {
        Err(why) => Outcome::Unknown(why),
        Ok(out) => {
            let said = String::from_utf8_lossy(&out.stdout).to_string();
            let failed = said.lines().find(|l| l.ends_with("FAILURE"));
            if said.contains("VERIFICATION SUCCESSFUL") {
                Outcome::Proved
            } else if let Some(f) = failed {
                Outcome::Differs(f.trim().to_string())
            } else {
                Outcome::Unknown("cbmc gave no answer".into())
            }
        }
    };
    Claim {
        what,
        outcome,
        work: 0,
        memory: 0.0,
    }
}

// ---- The harness -----------------------------------------------------------

fn upper(name: &str) -> String {
    snake(name).to_ascii_uppercase()
}

/// A function no C defines: CBMC keeps it as a function of the formula.
fn undefined(result: &str, name: &str, parameters: usize) -> String {
    let list = match parameters {
        0 => "void".to_string(),
        n => vec!["long long"; n].join(", "),
    };
    format!("{result} {UNKNOWN}{name}({list});\n")
}

/// A function from each named constant to its number in the model; -1 for
/// anything else. The constants are found by the model's names, so that two
/// states with one code show: the second reads as the first.
fn numbering(name: &str, ty: &str, constants: &[String]) -> String {
    let mut s = format!("static long long {name}_number({ty} x)\n{{\n    return ");
    for (i, c) in constants.iter().enumerate() {
        let _ = write!(s, "(x == {c}) ? {i} : ");
    }
    s.push_str("-1;\n}\n\n");
    s
}

/// That no two of the constants are equal: a caller must tell them apart,
/// also those that nothing in this class gives.
fn distinct(constants: &[String]) -> String {
    let mut s = String::new();
    for (i, a) in constants.iter().enumerate() {
        for b in &constants[i + 1..] {
            let _ = writeln!(s, "    __CPROVER_assert({a} != {b}, \"{a} and {b}\");");
        }
    }
    s
}

struct Harness<'a> {
    m: &'a Meaning<'a>,
    n: &'a Names,
    text: String,
    /// The body of the function that passes null pointers.
    null: String,
    /// The body of the function that compares the codes.
    codes: String,
    questions: Vec<Question>,
}

fn harness(m: &Meaning<'_>, n: &Names) -> Result<(String, Vec<Question>), String> {
    let mut h = Harness {
        m,
        n,
        text: format!(
            "/* What `qed agree` asks of the generated C: made from the model, read by CBMC. */\n\
             #include <stdbool.h>\n#include <stddef.h>\n#include <stdint.h>\n#include \"{}.h\"\n\n",
            n.file
        ),
        null: String::new(),
        codes: String::new(),
        questions: Vec::new(),
    };
    h.numberings()?;
    for op in m.model.operations.iter().filter(|o| o.cases.is_empty()) {
        let text = h.library(op)?;
        h.text.push_str(&text);
    }
    h.init()?;
    h.rules()?;
    for (e, event) in m.class.events.iter().enumerate() {
        let story = Story::event(m, e)?;
        h.calls(&event.name, &event.name, &event.kinds, None, story);
    }
    for (k, q) in m.queries() {
        let story = Story::query(m, k, q)?;
        let list = &m.procedures.selections[k].list;
        let v = m.class.values.iter().find(|v| v.attr.id == *list);
        let v = v.ok_or("a query of no list")?;
        let kinds: Vec<Kind> = q.params.iter().map(|p| kind_of(&p.r#type)).collect();
        let what = format!("query {}", q.name);
        h.calls(&what, &q.name, &kinds, Some(v), story);
    }
    let _ = write!(
        h.text,
        "void agree_null(void)\n{{\n    {}_t object;\n{}}}\n\nvoid agree_codes(void)\n{{\n{}}}\n",
        n.class, h.null, h.codes
    );
    Ok((h.text, h.questions))
}

impl Harness<'_> {
    fn status(&self) -> String {
        format!("{}_status_t", self.n.file)
    }

    fn enumeration(&self, id: &str) -> Option<&Enum> {
        self.m.model.enums.iter().find(|e| e.id == id)
    }

    fn c_type(&self, k: &Kind) -> String {
        match k {
            Kind::IntKind { .. } => "int32_t".into(),
            Kind::BoolKind => "bool".into(),
            Kind::EnumKind { enumeration } => {
                let e = self.enumeration(enumeration);
                format!("{}_t", e.map_or(String::new(), |e| snake(&e.name)))
            }
        }
    }

    /// The number a value of a kind is in the model.
    fn number(&self, k: &Kind, read: &str) -> String {
        match k {
            Kind::EnumKind { .. } => format!("{}_number({read})", self.c_type(k)),
            _ => format!("(long long){read}"),
        }
    }

    /// The functions that number the answers, the states and the values of
    /// each enumeration.
    fn numberings(&mut self) -> Result<(), String> {
        let model = self.m.model;
        let answers = super::answer_names(targets::c());
        let answers = answers.iter();
        let answers: Vec<String> = answers
            .map(|a| format!("{}_{a}", upper(&model.name)))
            .collect();
        let mut text = numbering("answer", &self.status(), &answers);
        let mut all = answers.clone();
        all.push(self.misused());
        self.codes.push_str(&distinct(&all));
        let machine = self.m.class.machine.ok_or("no state machine")?;
        let start = format!(
            "{}_{}",
            upper(&self.m.class.class.name),
            upper(&machine.name)
        );
        let states = machine.states.iter();
        let states: Vec<String> = states
            .map(|s| format!("{start}_{}", upper(&s.name)))
            .collect();
        let ty = format!("{}_{}_t", self.n.class, snake(&machine.name));
        text.push_str(&numbering("state", &ty, &states));
        self.codes.push_str(&distinct(&states));
        for e in &model.enums {
            let ty = format!("{}_t", snake(&e.name));
            let constants: Vec<String> = constants(e);
            text.push_str(&numbering(&ty, &ty, &constants));
            self.codes.push_str(&distinct(&constants));
        }
        self.text.push_str(&text);
        Ok(())
    }

    /// The numbers of an object held in `object`, in the order of the model.
    fn numbers(&self, object: &str) -> Vec<String> {
        let target = targets::c();
        let machine = self.m.class.machine.map_or("", |x| &x.name);
        let each = pieces(self.m).into_iter().map(|(v, place)| {
            let Some(v) = v else {
                let field = written(target, &[], machine);
                return format!("state_number({object}.{field})");
            };
            let name = written(target, &[], &v.attr.name);
            match place {
                Place::One => self.number(&v.kind, &format!("{object}.{name}")),
                Place::Count => format!("(long long){object}.{name}_count"),
                Place::At(i) => self.number(&v.kind, &format!("{object}.{name}[{i}]")),
            }
        });
        each.collect()
    }

    /// The first lines of a question's function: the object, whatever it is.
    fn begin(&mut self, function: &str, inputs: usize, outputs: usize) {
        if inputs > 0 {
            let allowed = undefined("_Bool", &format!("allowed_{function}"), inputs);
            self.text.push_str(&allowed);
        }
        let same = undefined("_Bool", &format!("same_{function}"), inputs + outputs);
        let class = &self.n.class;
        let _ = write!(
            self.text,
            "{same}\nvoid agree_{function}(void)\n{{\n    {class}_t object;\n"
        );
    }

    fn handed(name: &str, numbers: &[String]) -> String {
        format!("{UNKNOWN}{name}(\n        {})", numbers.join(",\n        "))
    }

    /// Only the inputs the model allows.
    fn allow(&mut self, function: &str, inputs: &[String]) {
        let allowed = Harness::handed(&format!("allowed_{function}"), inputs);
        let _ = writeln!(
            self.text,
            "    const {}_t before = object;\n    __CPROVER_assume({allowed});",
            self.n.class,
        );
    }

    fn compare(&mut self, function: &str, what: &str, numbers: &[String], story: Story) {
        let same = Harness::handed(&format!("same_{function}"), numbers);
        let _ = writeln!(
            self.text,
            "    __CPROVER_assert({same},\n        \"what the model says\");\n}}\n"
        );
        let given = |o: &&super::Shown| !o.label.starts_with("selected[");
        let gives = story.outputs.iter().filter(given);
        self.questions.push(Question {
            what: what.to_string(),
            function: format!("agree_{function}"),
            gives: gives.map(|o| o.label.clone()).collect(),
            story,
        });
    }

    fn misused(&self) -> String {
        format!("{}_INVALID_ARGUMENT", upper(&self.m.model.name))
    }

    /// A new object, whatever was there.
    fn init(&mut self) -> Result<(), String> {
        let story = Story::reset(self.m)?;
        let class = self.n.class.clone();
        self.begin("init", 0, story.outputs.len());
        let _ = writeln!(
            self.text,
            "    const {} answer = {class}_init(&object);",
            self.status()
        );
        let mut numbers = vec!["answer_number(answer)".to_string()];
        numbers.extend(self.numbers("object"));
        self.compare("init", "init", &numbers, story);
        let _ = writeln!(
            self.null,
            "    __CPROVER_assert({class}_init(NULL) == {}, \"init\");",
            self.misused()
        );
        Ok(())
    }

    /// Whether the rules hold, of any object of declared values.
    fn rules(&mut self) -> Result<(), String> {
        let story = Story::holds(self.m)?.0;
        let class = self.n.class.clone();
        self.begin("rules_hold", story.inputs.len(), story.outputs.len());
        let mut numbers = self.numbers("before");
        self.allow("rules_hold", &numbers);
        let _ = writeln!(
            self.text,
            "    const bool answer = {class}_rules_hold(&object);"
        );
        numbers.push("(long long)answer".into());
        numbers.extend(self.numbers("object"));
        self.compare("rules_hold", "rules_hold", &numbers, story);
        let _ = writeln!(
            self.null,
            "    __CPROVER_assert(!{class}_rules_hold(NULL), \"rules_hold\");"
        );
        Ok(())
    }

    /// An event, or a query of a list: its values are written where the
    /// caller says, in an array as long as the list can be.
    fn calls(
        &mut self,
        what: &str,
        name: &str,
        kinds: &[Kind],
        list: Option<&bounded::Value<'_>>,
        story: Story,
    ) {
        let name = snake(name);
        let class = self.n.class.clone();
        if let Some(v) = list {
            let held = written(targets::c(), &[], &v.attr.name);
            let _ = writeln!(
                self.text,
                "typedef __typeof__((({class}_t *)0)->{held}[0]) {name}_item_t;\n\
                 typedef __typeof__((({class}_t *)0)->{held}_count) {name}_count_t;"
            );
        }
        self.begin(
            &name,
            story.inputs.len(),
            story.outputs.len() - list_bits(&story),
        );
        let mut locals = String::new();
        for (i, k) in kinds.iter().enumerate() {
            let _ = writeln!(locals, "    {} argument_{i};", self.c_type(k));
        }
        if let Some(v) = list {
            let _ = writeln!(
                locals,
                "    {name}_item_t found[{}];\n    {name}_count_t found_count;",
                v.capacity.unwrap_or(0)
            );
        }
        self.text.push_str(&locals);
        let mut numbers = self.numbers("before");
        for (i, k) in kinds.iter().enumerate() {
            numbers.push(self.number(k, &format!("argument_{i}")));
        }
        self.allow(&name, &numbers);
        let call = |object: &str, found: [&str; 2]| {
            let mut all = vec![object.to_string()];
            all.extend((0..kinds.len()).map(|i| format!("argument_{i}")));
            all.extend(
                found
                    .map(String::from)
                    .into_iter()
                    .filter(|_| list.is_some()),
            );
            format!("{class}_{name}({})", all.join(", "))
        };
        let _ = writeln!(
            self.text,
            "    const {} answer = {};",
            self.status(),
            call("&object", ["found", "&found_count"])
        );
        numbers.push("answer_number(answer)".into());
        numbers.extend(self.numbers("object"));
        if let Some(v) = list {
            numbers.push("(long long)found_count".into());
            for i in 0..v.capacity.unwrap_or(0) {
                numbers.push(self.number(&v.kind, &format!("found[{i}]")));
            }
        }
        self.compare(&name, what, &numbers, story);
        // Each pointer null, and nothing known of the rest.
        let mut nulls = vec![call("NULL", ["found", "&found_count"])];
        if list.is_some() {
            nulls.push(call("&object", ["NULL", "&found_count"]));
            nulls.push(call("&object", ["found", "NULL"]));
        }
        let misused = self.misused();
        let _ = writeln!(self.null, "    {{\n{locals}");
        for call in nulls {
            let _ = writeln!(
                self.null,
                "    __CPROVER_assert({call} == {misused}, \"{name}\");"
            );
        }
        self.null.push_str("    }\n");
    }

    /// An integrator's function, of which nothing is known but that equal
    /// arguments give equal results, and that it gives a declared value
    /// where the model says a truth value or a value of an enumeration.
    fn library(&self, op: &Operation) -> Result<String, String> {
        let name = snake(&op.name);
        let (mut parameters, mut numbers) = (Vec::new(), Vec::new());
        let mut body = String::new();
        for (i, p) in op.params.iter().enumerate() {
            let kind = kind_of(&p.r#type);
            let ty = self.c_type(&kind);
            let Some(n) = p.capacity else {
                parameters.push(format!("{ty} argument_{i}"));
                numbers.push(self.number(&kind, &format!("argument_{i}")));
                continue;
            };
            parameters.push(format!("const {ty} argument_{i}[]"));
            parameters.push(format!("uint32_t argument_{i}_count"));
            numbers.push(format!("(long long)argument_{i}_count"));
            let _ = writeln!(
                body,
                "    __CPROVER_assert(argument_{i}_count <= {n}U, \"no more values than {name} takes\");"
            );
            for k in 0..n {
                let read = self.number(&kind, &format!("argument_{i}[{k}]"));
                numbers.push(format!("(({k}U < argument_{i}_count) ? {read} : 0)"));
            }
        }
        let result = kind_of(&op.result.r#type);
        let ty = self.c_type(&result);
        if op.refuses {
            parameters.push(format!("{ty} *result"));
        }
        if parameters.is_empty() {
            parameters.push("void".into());
        }
        let given = numbers.join(",\n        ");
        let _ = writeln!(body, "    const int number = {UNKNOWN}{name}({given});");
        let value = match &result {
            Kind::IntKind { .. } => "number".to_string(),
            Kind::BoolKind => "(number != 0)".into(),
            Kind::EnumKind { enumeration } => {
                let constants = constants(self.enumeration(enumeration).ok_or("no enumeration")?);
                let n = constants.len();
                let _ = writeln!(
                    body,
                    "    __CPROVER_assume((0 <= number) && (number < {n}));"
                );
                let mut chosen = constants[0].clone();
                for (i, c) in constants.iter().enumerate().skip(1) {
                    chosen = format!("(number == {i}) ? {c} : {chosen}");
                }
                format!("({chosen})")
            }
        };
        if op.refuses {
            let _ = writeln!(
                body,
                "    if ({UNKNOWN}{name}_refuses({given}) != 0) {{\n        return false;\n    }}\n    *result = {value};\n    return true;"
            );
        } else {
            let _ = writeln!(body, "    return {value};");
        }
        let returned = if op.refuses { "bool" } else { ty.as_str() };
        Ok(format!(
            "{}{}\n{returned} {}_{name}({})\n{{\n{body}}}\n\n",
            undefined("int", &name, numbers.len()),
            undefined("int", &format!("{name}_refuses"), numbers.len()),
            self.n.file,
            parameters.join(", ")
        ))
    }
}

/// How many of a query's outputs are bits of positions, which only a circuit
/// gives.
fn list_bits(story: &Story) -> usize {
    let bits = |o: &&super::Shown| o.label.starts_with("selected[");
    story.outputs.iter().filter(bits).count()
}

fn constants(e: &Enum) -> Vec<String> {
    let start = upper(&e.name);
    let each = e.literals.iter();
    each.map(|l| format!("{start}_{}", upper(&l.name)))
        .collect()
}
