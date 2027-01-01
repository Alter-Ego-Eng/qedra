//! Back-to-back runs on hand-written Rust (step 18d), through the binding
//! `qed translate` wrote. The source is copied with a driver appended as a
//! child module, so the driver reads the object's private fields without
//! the source being changed; `rustc` builds it (debug, so arithmetic that
//! leaves its type panics). The driver reads events on standard input,
//! calls the object's own methods and prints after each the line
//! [`Sim::show`](crate::Sim::show) prints: whether the event was taken
//! (`bool`, or `Ok`/`Err`; `-` when the methods return nothing), the state
//! as its index in the model, and every value. A panic (a failed
//! `assert!`, an overflow) means the event was not taken. Needs `rustc`
//! (or the compiler `QED_RUSTC` names).

use crate::process::Built;
use std::fmt::Write as _;
use std::path::Path;
use std::process::Command;

use qed_cartridge_api::rust::snake;
use qed_model::binding::{Binding, Results};

use crate::c::{Report, coarse, foreign_results, tests};
use crate::{Limits, Sim};

fn ident(name: &str) -> Result<&str, String> {
    if !name.is_empty()
        && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
        && !name.starts_with(|c: char| c.is_ascii_digit())
    {
        Ok(name)
    } else {
        Err(format!("{name:?} is not a Rust name"))
    }
}

/// A path of the source (`Mode::Empty`, `Kettle::new`).
fn path(name: &str) -> Result<&str, String> {
    if name.split("::").all(|p| ident(p).is_ok()) {
        Ok(name)
    } else {
        Err(format!("{name:?} is not a Rust path"))
    }
}

/// The driver: a module appended to the source.
pub fn driver(sim: &Sim<'_>, b: &Binding) -> Result<String, String> {
    let mut s = String::from(
        "\n\n// Appended by `qed conform` (step 18d): the tests come on stdin, the\n// results go to stdout.\n#[allow(dead_code, unused_imports, unreachable_patterns, clippy::all)]\npub mod qed_driver {\n    use super::*;\n    use std::io::{BufRead, Write};\n\n    pub trait Taken {\n        fn taken(self) -> &'static str;\n    }\n    impl Taken for bool {\n        fn taken(self) -> &'static str {\n            if self { \"ok\" } else { \"no\" }\n        }\n    }\n    impl Taken for () {\n        fn taken(self) -> &'static str {\n            \"-\"\n        }\n    }\n    impl<T, E> Taken for Result<T, E> {\n        fn taken(self) -> &'static str {\n            if self.is_ok() { \"ok\" } else { \"no\" }\n        }\n    }\n\n    pub trait Arg {\n        fn arg(x: i64) -> Self;\n    }\n    macro_rules! int_arg {\n        ($($t:ty),*) => {$(impl Arg for $t {\n            // A value the type cannot hold is no call the Rust can\n            // receive: the event is not taken, as the model says.\n            fn arg(x: i64) -> Self {\n                <$t>::try_from(x).expect(\"out of range\")\n            }\n        })*};\n    }\n    int_arg!(u8, u16, i8, i16, i32);\n    impl Arg for bool {\n        fn arg(x: i64) -> Self {\n            x != 0\n        }\n    }\n    fn arg<T: Arg>(a: &[i64], k: usize) -> T {\n        T::arg(a.get(k).copied().unwrap_or(0))\n    }\n\n",
    );
    let state = ident(&b.state)?;
    let structure = ident(&b.structure)?;
    let _ = write!(
        s,
        "    fn show(out: &mut impl Write, w: &str, o: &{structure}) {{\n        let s: i64 = match o.{state} {{\n"
    );
    for (i, x) in b.states.iter().enumerate() {
        let _ = writeln!(s, "            {} => {i},", path(&x.constant)?);
    }
    s.push_str("            _ => -1,\n        };\n        let mut line = format!(\"{w} {s}\");\n");
    for (name, list) in sim.values() {
        if list {
            return Err(format!(
                "the attribute {name} is a list: lists of hand-written Rust are not bound yet"
            ));
        }
        let f = b
            .attributes
            .iter()
            .find(|a| a.attribute == name)
            .ok_or_else(|| format!("the binding has no field for the attribute {name}"))?;
        let field = ident(&f.field)?;
        if f.states.is_empty() {
            let _ = writeln!(
                s,
                "        line.push_str(&format!(\" {{}}\", o.{field} as i64));"
            );
        } else {
            let mut held = Vec::new();
            for st in &f.states {
                let i = b
                    .states
                    .iter()
                    .position(|x| x.state == *st)
                    .ok_or_else(|| format!("the binding has no constant for the state {st}"))?;
                held.push(i.to_string());
            }
            let _ = writeln!(
                s,
                "        if matches!(s, {}) {{ line.push_str(&format!(\" {{}}\", o.{field} as i64)); }} else {{ line.push_str(\" *\"); }}",
                held.join(" | ")
            );
        }
    }
    let first = if b.results == Results::Truth {
        "ok"
    } else {
        "-"
    };
    let refused = if b.results == Results::Truth {
        "no"
    } else {
        "-"
    };
    let _ = write!(
        s,
        "        let _ = writeln!(out, \"{{line}}\");\n    }}\n\n    pub fn main() {{\n        // Panics are outcomes here, not messages.\n        std::panic::set_hook(Box::new(|_| {{}}));\n        let stdin = std::io::stdin();\n        let mut out = std::io::stdout().lock();\n        let mut o: Option<{structure}> = None;\n        for line in stdin.lock().lines() {{\n            let line = line.unwrap_or_default();\n            let ws: Vec<&str> = line.split_whitespace().collect();\n            let Some(w) = ws.first() else {{ continue }};\n            let a: Vec<i64> = ws[1..].iter().filter(|x| **x != \"|\").map(|x| x.parse().unwrap_or(0)).collect();\n            if *w == \"init\" {{\n                let made = {}();\n                show(&mut out, \"{first}\", &made);\n                o = Some(made);\n                continue;\n            }}\n            let Some(obj) = o.as_mut() else {{ continue }};\n            let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| match *w {{\n",
        path(&b.init)?
    );
    for (name, params) in sim.events() {
        let e = b
            .events
            .iter()
            .find(|e| e.event == name)
            .ok_or_else(|| format!("the binding has no method for the event {name}"))?;
        let args: Vec<String> = (0..params.len()).map(|k| format!("arg(&a, {k})")).collect();
        let _ = writeln!(
            s,
            "                {:?} => Some(Taken::taken(obj.{}({}))),",
            snake(&name),
            ident(&e.function)?,
            args.join(", ")
        );
    }
    let _ = write!(
        s,
        "                _ => None,\n            }}));\n            match r {{\n                Ok(Some(t)) => show(&mut out, t, obj),\n                Ok(None) => {{}}\n                Err(_) => show(&mut out, \"{refused}\", obj),\n            }}\n        }}\n        let _ = out.flush();\n    }}\n}}\n"
    );
    Ok(s)
}

/// The source with its driver, built by `rustc` (`QED_RUSTC` names
/// another).
pub fn build(sim: &Sim<'_>, dir: &Path, b: &Binding) -> Result<Built, String> {
    let work = Built::work("conform-rust", &snake(&b.class))?;
    let built = Built {
        exe: work.join("driver"),
        args: Vec::new(),
        work: work.clone(),
    };
    let source = std::fs::read_to_string(dir.join(&b.source))
        .map_err(|e| format!("{}: {e}", dir.join(&b.source).display()))?;
    // Inner attributes and doc comments of the source stay at its top.
    std::fs::write(work.join("source.rs"), source + &driver(sim, b)?).map_err(|e| e.to_string())?;
    std::fs::write(
        work.join("main.rs"),
        "#[path = \"source.rs\"]\n#[allow(dead_code)]\nmod source;\n\nfn main() {\n    source::qed_driver::main();\n}\n",
    )
    .map_err(|e| e.to_string())?;
    let rustc = std::env::var("QED_RUSTC").unwrap_or_else(|_| "rustc".into());
    let out = Command::new(rustc)
        .args(["--edition", "2024", "-A", "warnings", "-o"])
        .arg(work.join("driver"))
        .arg(work.join("main.rs"))
        .output()
        .map_err(|e| format!("rustc: {e}"))?;
    if !out.status.success() {
        return Err(format!(
            "rustc did not build the source with its driver:\n{}",
            String::from_utf8_lossy(&out.stderr)
        ));
    }
    Ok(built)
}

/// Run the tests derived from the model on the Rust in `dir`, through its
/// binding.
pub fn conform(sim: &Sim<'_>, dir: &Path, b: &Binding, limits: Limits) -> Result<Report, String> {
    if !sim.externals().is_empty() {
        return Err("operations of hand-written Rust are not bound yet".into());
    }
    let mut t = tests(sim, limits);
    for (_, expected) in &mut t.cases {
        for e in expected.iter_mut() {
            *e = coarse(e, &b.results);
        }
    }
    let p = build(sim, dir, b)?;
    let (difference, scenarios) = foreign_results(sim, &p, b, &t)?;
    Ok(Report {
        tests: t.cases.len(),
        steps: t.cases.iter().map(|(_, e)| e.len()).sum(),
        fired: t.fired,
        fired_ids: t.fired_ids.clone(),
        transitions: t.transitions,
        difference,
        scenarios,
    })
}
