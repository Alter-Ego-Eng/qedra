//! Back-to-back runs on hand-written Python (step 20d), through the binding
//! `qed translate` wrote: a driver script imports the module, reads events
//! on standard input, calls the object's own methods and prints after each
//! the line [`Sim::show`](crate::Sim::show) prints, as far as Python shows
//! it: whether the event was taken (or `-` when the methods return
//! nothing), the state as its index in the model, and every value. An
//! exception (`raise`, a failed `assert`) means the event was not taken.
//! Needs `python3` (or the interpreter `QED_PYTHON` names).

use crate::process::Built;
use std::fmt::Write as _;
use std::path::Path;

use qed_cartridge_api::rust::snake;
use qed_model::binding::{Binding, Results};

use crate::c::{Report, coarse, foreign_results, tests};
use crate::{Limits, Sim};

/// A Python string literal.
fn quoted(s: &str) -> String {
    let mut q = String::from("\"");
    for ch in s.chars() {
        match ch {
            '\\' => q.push_str("\\\\"),
            '"' => q.push_str("\\\""),
            '\n' => q.push_str("\\n"),
            c => q.push(c),
        }
    }
    q.push('"');
    q
}

/// A dotted name of the module (`Phase.OFF`), as an expression on `m`.
fn on_module(name: &str) -> Result<String, String> {
    if name.is_empty()
        || !name
            .split('.')
            .all(|p| !p.is_empty() && p.chars().all(|c| c.is_ascii_alphanumeric() || c == '_'))
    {
        return Err(format!("{name:?} is not a name of the module"));
    }
    Ok(format!("m.{name}"))
}

fn ident(name: &str) -> Result<&str, String> {
    if !name.is_empty() && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
        Ok(name)
    } else {
        Err(format!("{name:?} is not a Python name"))
    }
}

/// The driver script: it takes the path of the module as its argument.
pub fn driver(sim: &Sim<'_>, b: &Binding) -> Result<String, String> {
    let mut s = String::from(
        "import importlib.util\nimport os\nimport sys\n\n# The tests come on stdin and the results go to stdout: the source gets\n# neither (what it prints goes to stderr, what it reads is empty).\nIN, OUT = sys.stdin, sys.stdout\nsys.stdin, sys.stdout = open(os.devnull), sys.stderr\n\nspec = importlib.util.spec_from_file_location(\"qed_source\", sys.argv[1])\nm = importlib.util.module_from_spec(spec)\nsys.modules[spec.name] = m\nspec.loader.exec_module(m)\n\nSTATES = [",
    );
    let states: Vec<String> = b
        .states
        .iter()
        .map(|x| on_module(&x.constant))
        .collect::<Result<_, _>>()?;
    s.push_str(&states.join(", "));
    let state = ident(&b.state)?;
    let _ = write!(
        s,
        "]\n\n\ndef value(x):\n    try:\n        return str(int(x))\n    except Exception:\n        return \"?\"\n\n\ndef show(w, o):\n    s = -1\n    for i, x in enumerate(STATES):\n        if o.{state} == x:\n            s = i\n    out = [w, str(s)]\n"
    );
    for (name, list) in sim.values() {
        if list {
            return Err(format!(
                "the attribute {name} is a list: lists of hand-written Python are not bound yet"
            ));
        }
        let f = b
            .attributes
            .iter()
            .find(|a| a.attribute == name)
            .ok_or_else(|| format!("the binding has no field for the attribute {name}"))?;
        let field = ident(&f.field)?;
        if f.states.is_empty() {
            let _ = writeln!(s, "    out.append(value(o.{field}))");
        } else {
            // A field the source reuses holds this attribute only in some
            // states (step 20c); elsewhere `*` matches the model's value.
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
                "    out.append(value(o.{field}) if s in ({},) else \"*\")",
                held.join(", ")
            );
        }
    }
    let (taken, refused) = match b.results {
        Results::Truth => ("\"ok\" if r else \"no\"", "\"no\""),
        Results::Nothing => ("\"-\"", "\"-\""),
    };
    let _ = write!(
        s,
        "    print(\" \".join(out), file=OUT)\n\n\n# Parameters of __init__ only set fields outside the model: None.\ndef make(cls):\n    import inspect\n    ps = inspect.signature(cls.__init__).parameters.values()\n    need = [p for p in list(ps)[1:] if p.default is p.empty and p.kind in (p.POSITIONAL_ONLY, p.POSITIONAL_OR_KEYWORD)]\n    return cls(*[None] * len(need))\n\n\no = None\nfor line in IN:\n    ws = line.split()\n    if not ws:\n        continue\n    w = ws[0]\n    a = [int(x) for x in ws[1:] if x != \"|\"]\n    if w == \"init\":\n        o = make(m.{})\n        show({}, o)\n",
        ident(&b.structure)?,
        if b.results == Results::Truth {
            "\"ok\""
        } else {
            "\"-\""
        }
    );
    for (name, _) in sim.events() {
        let e = b
            .events
            .iter()
            .find(|e| e.event == name)
            .ok_or_else(|| format!("the binding has no method for the event {name}"))?;
        let _ = write!(
            s,
            "    elif w == {}:\n        try:\n            r = o.{}(*a)\n            show({taken}, o)\n        except Exception:\n            show({refused}, o)\n",
            quoted(&snake(&name)),
            ident(&e.function)?
        );
    }
    s.push_str("    OUT.flush()\n");
    Ok(s)
}

/// The driver script, run by `python3` (`QED_PYTHON` names another) on
/// the source.
pub fn build(sim: &Sim<'_>, dir: &Path, b: &Binding) -> Result<Built, String> {
    let work = Built::work("conform-python", &snake(&b.class))?;
    let script = work.join("driver.py");
    let python = std::env::var("QED_PYTHON").unwrap_or_else(|_| "python3".into());
    let built = Built {
        exe: python.into(),
        args: vec![
            "-I".into(),
            "-B".into(),
            script.clone().into(),
            dir.join(&b.source).into(),
        ],
        work,
    };
    std::fs::write(&script, driver(sim, b)?).map_err(|e| e.to_string())?;
    Ok(built)
}

/// Run the tests derived from the model on the Python in `dir`, through
/// its binding.
pub fn conform(sim: &Sim<'_>, dir: &Path, b: &Binding, limits: Limits) -> Result<Report, String> {
    if !sim.externals().is_empty() {
        return Err("operations of hand-written Python are not bound yet".into());
    }
    let mut t = tests(sim, limits);
    for (_, expected) in &mut t.cases {
        for e in expected.iter_mut() {
            *e = coarse(e, &b.results);
        }
    }
    // One process for every test: the script reads them all.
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
