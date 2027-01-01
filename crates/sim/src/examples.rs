//! The examples of a model (step 65k) as conformance tests of the generated
//! C: each operation is called with the values of each example, and what it
//! gives is compared with what the example says, which the gate found true of
//! the model. The function of an operation with cases is `static`, so the
//! program of the test is the generated file with a `main` after it.

use std::fmt::Write as _;
use std::path::Path;
use std::process::Command;

use qed_cartridge_api::rust::snake;
use qed_model::ir::{Example, ExampleSet, Expr, Model, Operation, UnaryOp};
use qed_model::tuml::names::words;

use crate::Sim;
use crate::c::{compile, first_difference_of, integrators};
use crate::scenarios::Verdict;

/// The examples of one operation or kind of text, run on the code.
#[derive(Debug, Clone)]
pub struct Ran {
    /// What they are of, in the words of the model.
    pub of: String,
    /// The names of the requirements they check.
    pub checking: Vec<String>,
    pub examples: usize,
    pub verdict: Verdict,
}

/// The line the program prints when the operation refuses.
const REFUSES: &str = "refuses";

/// A value as C takes it and as the program prints it: a whole number, 1 or 0
/// for a truth value, the place of a value among those of its enumeration.
fn value(model: &Model, e: &Expr) -> Option<i64> {
    match e {
        Expr::IntLit { value } => Some(*value),
        Expr::BoolLit { value } => Some(i64::from(*value)),
        Expr::EnumLit { literal } => {
            let mut all = model.enums.iter();
            let place = all.find_map(|e| e.literals.iter().position(|l| l.id == *literal))?;
            i64::try_from(place).ok()
        }
        Expr::Unary {
            op: UnaryOp::Neg,
            operand,
        } => value(model, operand)?.checked_neg(),
        _ => None,
    }
}

/// An example as a call (the values, in the order of the parameters) and the
/// line expected of it.
fn call(model: &Model, e: &Example) -> Option<(Vec<i64>, String)> {
    let args = e.args.iter().map(|a| match a.items.as_slice() {
        [one] => value(model, one),
        _ => None,
    });
    let expected = match &e.answer {
        Some(v) => value(model, v)?.to_string(),
        None => REFUSES.to_string(),
    };
    Some((args.collect::<Option<_>>()?, expected))
}

/// The function's declaration, when the file defines it.
fn declaration<'c>(c: &'c str, function: &str) -> Option<&'c str> {
    let named = format!(" {function}(");
    let mut lines = c.lines();
    lines.find(|l| l.starts_with("static ") && l.contains(&named) && !l.ends_with(';'))
}

/// The program: the file, the integrator's functions, and the calls.
fn program(c: &str, stubs: &str, function: &str, decl: &str, calls: &[Vec<i64>]) -> String {
    let mut s = format!(
        "{c}\n#include <stdio.h>\n\
         static long queue[1];\nstatic int queued, taken;\n#define REFUSE (-2147483647L - 2L)\n\n{stubs}\
         int main(void) {{\n    while (getchar() != EOF) {{}}\n"
    );
    // An operation that may refuse gives its result through a pointer.
    let result = decl.split(['(', ',']).find(|p| p.contains("*result"));
    let result = result.map(|p| p.split('*').next().unwrap_or_default().trim());
    for args in calls {
        let args: Vec<String> = args.iter().map(ToString::to_string).collect();
        let args = args.join(", ");
        let _ = match result {
            Some(t) => {
                let and = if args.is_empty() { "" } else { ", " };
                writeln!(
                    s,
                    "    {{\n        {t} r = 0;\n        if ({function}({args}{and}&r)) printf(\"%ld\\n\", (long)r);\n        else puts(\"{REFUSES}\");\n    }}"
                )
            }
            None => writeln!(s, "    printf(\"%ld\\n\", (long){function}({args}));"),
        };
    }
    s.push_str("    return 0;\n}\n");
    s
}

/// Why the examples of this operation do not run on the generated C.
fn unable(op: &Operation) -> Option<&'static str> {
    op.cases
        .is_empty()
        .then_some("the integrator provides the operation, and the C only calls it")
}

/// The examples of the model on the C of `dir` (`PREFIX.h` and `PREFIX.c`).
pub fn on_c(model: &Model, sims: &[Sim<'_>], dir: &Path, prefix: &str) -> Result<Vec<Ran>, String> {
    if model.examples.is_empty() {
        return Ok(Vec::new());
    }
    let read = |f: String| std::fs::read_to_string(dir.join(&f)).map_err(|e| format!("{f}: {e}"));
    let (header, c) = (read(format!("{prefix}.h"))?, read(format!("{prefix}.c"))?);
    let mut names: Vec<String> = sims.iter().flat_map(Sim::externals).collect();
    names.sort_unstable();
    names.dedup();
    let stubs = integrators(&names, prefix, &header)?;
    let verdict = |x: &ExampleSet| -> Result<Verdict, String> {
        let not = |why: &str| Ok(Verdict::NotRun(why.to_string()));
        let Some(op) = operation(model, x) else {
            return not("the generated C holds no texts");
        };
        if let Some(why) = unable(op) {
            return not(why);
        }
        let function = format!("{prefix}_{}", snake(&op.name));
        let Some(decl) = declaration(&c, &function) else {
            return not("no class calls the operation, so the generated C does not have it");
        };
        let calls: Option<Vec<_>> = x.examples.iter().map(|e| call(model, e)).collect();
        let Some(calls) = calls else {
            return not("it takes a value that the generated C does not hold");
        };
        let args: Vec<Vec<i64>> = calls.iter().map(|c| c.0.clone()).collect();
        let source = program(&c, &stubs, &function, decl, &args);
        let cases: Vec<(String, Vec<String>)> = (calls.into_iter())
            .map(|(args, expected)| {
                let args: String = args.iter().map(|a| format!(" {a}")).collect();
                (format!("{}{args}\n", snake(&op.name)), vec![expected])
            })
            .collect();
        let work = format!("qed-examples-{}-{function}", std::process::id());
        let work = std::env::temp_dir().join(work);
        std::fs::create_dir_all(&work).map_err(|e| e.to_string())?;
        let found = compile(&work, dir, prefix, "", &source)
            .and_then(|exe| first_difference_of(Command::new(exe), &cases));
        let _ = std::fs::remove_dir_all(&work);
        Ok(found?.map_or(Verdict::Holds, Verdict::Differs))
    };
    (model.examples.iter())
        .map(|x| Ok(ran(model, x, verdict(x)?)))
        .collect()
}

/// The examples of the model, none of them run, for this reason.
pub fn not_run(model: &Model, why: &str) -> Vec<Ran> {
    (model.examples.iter())
        .map(|x| ran(model, x, Verdict::NotRun(why.to_string())))
        .collect()
}

fn operation<'m>(model: &'m Model, x: &ExampleSet) -> Option<&'m Operation> {
    let id = x.operation.as_ref()?;
    model.operations.iter().find(|o| o.id == *id)
}

fn ran(model: &Model, x: &ExampleSet, verdict: Verdict) -> Ran {
    let named = |id: &String| {
        let r = model.requirements.iter().find(|r| r.id == *id);
        r.map_or_else(|| id.clone(), |r| r.name.clone())
    };
    Ran {
        of: match (operation(model, x), &x.format) {
            (Some(op), _) => words(&op.name),
            (None, kind) => kind.clone().unwrap_or_default(),
        },
        checking: x.checking.iter().map(named).collect(),
        examples: x.examples.len(),
        verdict,
    }
}
