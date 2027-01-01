//! Back-to-back runs on generated embedded C: a driver program that reads
//! events on standard input, calls the C functions, and prints after each
//! the line [`Sim::show`] prints; the integrator's functions return the
//! results the test chooses. Needs gcc.

use crate::process::Built;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::process::Command;

use qed_cartridge_api::rust::snake;
use qed_cartridge_api::targets;
use qed_model::binding::{Binding, Results};

use crate::process::{COMPILE_LIMIT, OUTPUT_LIMIT, RUN_LIMIT, run_capped, run_within};
use crate::scenarios::{self, Ran};
use crate::{Limits, Sim, script, suite};

/// The name of a member of the generated structure: a word that C reserves is
/// escaped.
fn member(name: &str) -> String {
    targets::escape(targets::c(), &snake(name))
}

/// A C program that reads events from stdin and prints, after each, the
/// line [`Sim::show`] prints.
pub fn driver(sim: &Sim<'_>, prefix: &str, header: &str) -> Result<String, String> {
    let status = format!("{}_", prefix.to_ascii_uppercase());
    // The status type is the model's; the object and its functions are
    // its class's.
    let obj = snake(sim.name());
    let mut s = format!(
        "#include <stdio.h>\n#include <string.h>\n#include <stdlib.h>\n#include \"{prefix}.h\"\n\n\
         static long queue[16];\nstatic int queued, taken;\n#define REFUSE (-2147483647L - 2L)\n\n\
         static void show({prefix}_status_t st, const {obj}_t *o) {{\n    const char *w = \"?\";\n    switch (st) {{\n"
    );
    for (c, w) in [
        ("OK", "ok"),
        ("INVALID_ARGUMENT", "invalid_argument"),
        ("OUT_OF_RANGE", "out_of_range"),
        ("NOT_ALLOWED", "not_allowed"),
        ("REFUSED", "refused"),
        ("RULE_BROKEN", "rule_broken"),
    ] {
        let _ = writeln!(s, "    case {status}{c}: w = \"{w}\"; break;");
    }
    let _ = writeln!(
        s,
        "    }}\n    printf(\"%s %d\", w, (int)o->{});",
        member(sim.machine_name())
    );
    for (name, list) in sim.values() {
        let f = member(&name);
        if list {
            let _ = writeln!(
                s,
                "    printf(\" [%u\", (unsigned)o->{f}_count);\n    for (unsigned i = 0; i < (unsigned)o->{f}_count; i++) printf(\" %ld\", (long)o->{f}[i]);\n    printf(\"]\");"
            );
        } else {
            let _ = writeln!(s, "    printf(\" %ld\", (long)o->{f});");
        }
    }
    // Each query, with each of its arguments: what it gives. The casts
    // drop the `const` of `o` from the types of the results.
    for (q, list, calls) in sim.queries() {
        let f = snake(&q);
        let l = member(&list);
        for args in calls {
            let args: String = args.iter().map(|a| format!(", (int32_t){a}")).collect();
            let _ = writeln!(
                s,
                "    {{\n        __typeof__((__typeof__(o->{l}[0]))0) found[sizeof o->{l} / sizeof o->{l}[0]];\n        __typeof__((__typeof__(o->{l}_count))0) n = 0;\n        {prefix}_status_t q = {obj}_{f}(o{args}, found, &n);\n        if (q == {status}OK) {{\n            printf(\" q[%u\", (unsigned)n);\n            for (unsigned i = 0; i < (unsigned)n; i++) printf(\" %ld\", (long)found[i]);\n            printf(\"]\");\n        }} else if (q == {status}OUT_OF_RANGE) {{\n            printf(\" qout_of_range\");\n        }} else {{\n            printf(\" q?\");\n        }}\n    }}"
            );
        }
    }
    s.push_str("    printf(\"\\n\");\n}\n\n");
    s.push_str(&integrators(&sim.externals(), prefix, header)?);
    s.push_str(&rules_driver(sim, &obj));
    s.push_str("int main(void) {\n");
    let _ = writeln!(
        s,
        "    {obj}_t o;\n    char line[4096];\n    memset(&o, 0, sizeof o);\n    while (fgets(line, sizeof line, stdin)) {{\n        char *w = strtok(line, \" \\n\");\n        long a[8] = {{0}};\n        int n = 0;\n        char *t;\n        if (!w) continue;\n        if (strcmp(w, \"=holds\") == 0) {{ holds(); continue; }}\n        if (strcmp(w, \"=object\") == 0) {{ read_object(&o); show({obj}_rules_hold(&o) ? {status}OK : {status}RULE_BROKEN, &o); continue; }}\n        queued = 0; taken = 0;\n        int results = 0;\n        while ((t = strtok(NULL, \" \\n\"))) {{\n            if (strcmp(t, \"|\") == 0) results = 1;\n            else if (results && queued < 16) queue[queued++] = strcmp(t, \"refuse\") == 0 ? REFUSE : strtol(t, NULL, 10);\n            else if (n < 8) a[n++] = strtol(t, NULL, 10);\n        }}\n        (void)a;\n        if (strcmp(w, \"init\") == 0) show({obj}_init(&o), &o);"
    );
    for (name, params) in sim.events() {
        let f = snake(&name);
        let args: String = (0..params.len())
            .map(|i| format!(", (int32_t)a[{i}]"))
            .collect();
        let _ = writeln!(
            s,
            "        else if (strcmp(w, \"{f}\") == 0) show({obj}_{f}(&o{args}), &o);"
        );
    }
    s.push_str("    }\n    return 0;\n}\n");
    Ok(s)
}

/// The integrator's functions, by these names: each returns the next result
/// of the test.
pub(crate) fn integrators(names: &[String], prefix: &str, header: &str) -> Result<String, String> {
    let mut s = String::new();
    for op in names {
        let name = format!("{prefix}_{}(", snake(op));
        let decl = header
            .lines()
            .find(|l| l.contains(&name) && l.trim_end().ends_with(");"))
            .ok_or_else(|| format!("{prefix}.h declares no {name}...)"))?;
        let decl = decl.trim_end().trim_end_matches(';');
        let _ = writeln!(s, "{decl} {{");
        let params = &decl[decl.find('(').map_or(0, |i| i + 1)..decl.len() - 1];
        for p in params.split(',') {
            let p = p.trim();
            if let Some(id) = p
                .rsplit(|c: char| !(c.is_alphanumeric() || c == '_'))
                .find(|w| !w.is_empty())
            {
                let _ = writeln!(s, "    (void){id};");
            }
        }
        s.push_str("    long v = taken < queued ? queue[taken++] : 0;\n");
        if decl.contains("*result") {
            s.push_str(
                "    if (v == REFUSE) return false;\n    *result = v;\n    return true;\n}\n\n",
            );
        } else {
            s.push_str("    return v;\n}\n\n");
        }
    }
    Ok(s)
}

/// The driver's functions that read an object (`STATE VALUE…`, a list as its
/// count and its values), for a test that starts with it (`=object`), and that
/// print whether the C says that the rules hold of it (`=holds`): words that
/// no event can have.
fn rules_driver(sim: &Sim<'_>, obj: &str) -> String {
    let mut s = format!(
        "static long next_value(void) {{\n    char *t = strtok(NULL, \" \\n\");\n    return t ? strtol(t, NULL, 10) : 0;\n}}\n\n\
         static void read_object({obj}_t *o) {{\n    memset(o, 0, sizeof *o);\n    o->{} = next_value();\n",
        member(sim.machine_name())
    );
    for (name, list) in sim.values() {
        let f = member(&name);
        let _ = if list {
            writeln!(
                s,
                "    o->{f}_count = next_value();\n    for (unsigned i = 0; i < (unsigned)o->{f}_count; i++) o->{f}[i] = next_value();"
            )
        } else {
            writeln!(s, "    o->{f} = next_value();")
        };
    }
    let _ = writeln!(
        s,
        "}}\n\nstatic void holds(void) {{\n    {obj}_t o;\n    read_object(&o);\n    puts({obj}_rules_hold(&o) ? \"holds\" : \"broken\");\n}}\n"
    );
    s
}

/// Objects near those the events reach, given to the function that checks
/// the rules: events keep every rule (the gate proved it), so only objects
/// no event makes tell whether each rule is checked.
pub fn rule_cases(sim: &Sim<'_>, limits: Limits) -> Vec<(String, Vec<String>)> {
    let line = |o: &crate::Object| {
        let mut s = format!("=holds {}", o.state);
        for v in &o.values {
            s.push(' ');
            s.push_str(&crate::show_val(v).replace(['[', ']'], ""));
        }
        s.push('\n');
        s
    };
    crate::neighbours(sim, limits)
        .iter()
        .map(|o| {
            let word = if sim.rules_hold(o) { "holds" } else { "broken" };
            (line(o), vec![word.to_string()])
        })
        .collect()
}

/// Where the code and the model first differ.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Difference {
    /// The events of the test, up to and including the one that differs.
    pub events: Vec<String>,
    pub model: String,
    pub code: String,
}

/// The result of a back-to-back run.
#[derive(Debug, Clone)]
pub struct Report {
    pub tests: usize,
    pub steps: usize,
    pub fired: usize,
    /// The transitions the tests fired, by identifier.
    pub fired_ids: std::collections::BTreeSet<String>,
    pub transitions: usize,
    pub difference: Option<Difference>,
    /// The scenarios of the class, each run on the code.
    pub scenarios: Vec<Ran>,
}

/// The tests derived from the model, as driver input and expected lines.
pub struct Tests {
    pub cases: Vec<(String, Vec<String>)>,
    pub fired: usize,
    pub fired_ids: std::collections::BTreeSet<String>,
    pub transitions: usize,
}

pub fn tests(sim: &Sim<'_>, limits: Limits) -> Tests {
    let names: Vec<String> = sim.events().into_iter().map(|(n, _)| snake(&n)).collect();
    let s = suite(sim, limits);
    Tests {
        cases: s.tests.iter().map(|t| script(sim, &names, t)).collect(),
        fired: s.fired.len(),
        fired_ids: s.fired.clone(),
        transitions: sim.transitions().len(),
    }
}

/// Compile `c` (the code of `PREFIX.c`) with the headers of `include` and
/// a driver, in `work`.
pub fn compile(
    work: &Path,
    include: &Path,
    prefix: &str,
    c: &str,
    driver: &str,
) -> Result<PathBuf, String> {
    let src = work.join(format!("{prefix}.c"));
    std::fs::write(&src, c).map_err(|e| e.to_string())?;
    std::fs::write(work.join("driver.c"), driver).map_err(|e| e.to_string())?;
    let exe = work.join(format!("{prefix}-driver"));
    let mut gcc = Command::new("gcc");
    gcc.args(["-std=c11", "-O1", "-w", "-I"])
        .arg(include)
        .arg(&src)
        .arg(work.join("driver.c"))
        .arg("-o")
        .arg(&exe);
    let out = run_within(gcc, None, COMPILE_LIMIT, "gcc")?;
    if !out.status.success() {
        return Err(format!(
            "the C does not compile:\n{}",
            String::from_utf8_lossy(&out.stderr)
        ));
    }
    Ok(exe)
}

/// Run every test in one process; the first step where the code differs.
pub fn first_difference(
    exe: &Path,
    cases: &[(String, Vec<String>)],
) -> Result<Option<Difference>, String> {
    first_difference_of(Command::new(exe), cases)
}

/// Run every test in one process of `cmd` (a program with its arguments);
/// the first step where the code differs.
pub fn first_difference_of(
    cmd: Command,
    cases: &[(String, Vec<String>)],
) -> Result<Option<Difference>, String> {
    let mut input = String::new();
    let mut expected = Vec::new();
    for (k, (i, e)) in cases.iter().enumerate() {
        input.push_str(i);
        let lines: Vec<&str> = i.lines().collect();
        expected.extend(
            e.iter()
                .enumerate()
                .map(|(j, x)| (k, lines[..=j].to_vec(), x.clone())),
        );
    }
    // The output read is bounded by twice what the model prints, so that
    // a program printing without end is stopped, and a long suite (many
    // queries, many arguments) is read whole.
    let wanted: u64 = expected.iter().map(|(_, _, e)| e.len() as u64 + 1).sum();
    let cap = OUTPUT_LIMIT.max(2 * wanted + (1 << 20));
    let out = run_capped(cmd, Some(input), RUN_LIMIT, "the program", cap)?;
    if out.stdout.len() as u64 >= cap {
        return Err(format!(
            "the program printed more than {} MiB, twice what the model prints: stopped",
            cap >> 20
        ));
    }
    let got = String::from_utf8_lossy(&out.stdout);
    let got: Vec<&str> = got.lines().collect();
    // `*` in the code's line matches any value (a field that does not hold
    // that attribute in the current state); generated drivers never print it.
    let matches = |got: &str, e: &str| {
        let (g, x): (Vec<&str>, Vec<&str>) = (got.split(' ').collect(), e.split(' ').collect());
        g.len() == x.len() && g.iter().zip(&x).all(|(a, b)| a == b || *a == "*")
    };
    for (n, (_, events, e)) in expected.iter().enumerate() {
        if !got.get(n).is_some_and(|g| matches(g, e)) {
            return Ok(Some(Difference {
                events: events.iter().map(|s| (*s).to_string()).collect(),
                model: e.clone(),
                code: got
                    .get(n)
                    .map_or_else(|| stopped(&out), |s| (*s).to_string()),
            }));
        }
    }
    Ok(None)
}

/// What a program that stopped early says: the last line of its error
/// output (a missing module, a failed assertion), if any.
fn stopped(out: &std::process::Output) -> String {
    let err = String::from_utf8_lossy(&out.stderr);
    match err.lines().rev().find(|l| !l.trim().is_empty()) {
        Some(last) => {
            let last: String = last.trim().chars().take(200).collect();
            format!("(nothing: the program stopped: {last})")
        }
        None => "(nothing: the program stopped)".into(),
    }
}

/// Run the tests derived from the model on the C in `dir` (`PREFIX.h` and
/// `PREFIX.c`, as generated or edited).
pub fn conform(sim: &Sim<'_>, dir: &Path, prefix: &str, limits: Limits) -> Result<Report, String> {
    let read = |f: String| std::fs::read_to_string(dir.join(&f)).map_err(|e| format!("{f}: {e}"));
    let header = read(format!("{prefix}.h"))?;
    let c = read(format!("{prefix}.c"))?;
    let t = tests(sim, limits);
    let mut cases = t.cases.clone();
    cases.extend(rule_cases(sim, limits));
    let work = std::env::temp_dir().join(format!("qed-conform-{}-{prefix}", std::process::id()));
    std::fs::create_dir_all(&work).map_err(|e| e.to_string())?;
    let result = compile(&work, dir, prefix, &c, &driver(sim, prefix, &header)?).and_then(|exe| {
        let scenarios = scenarios::run(sim, &|| Command::new(&exe), None, &str::to_string)?;
        Ok((first_difference(&exe, &cases)?, scenarios))
    });
    let _ = std::fs::remove_dir_all(&work);
    let (difference, scenarios) = result?;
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

/// The outcome as hand-written C can show it: `ok` or `no` when its event
/// functions return whether the event was taken, `-` when they return
/// nothing. The line of `init` is always `ok` when outcomes are shown.
pub fn coarse(line: &str, results: &Results) -> String {
    let (word, rest) = line.split_once(' ').unwrap_or((line, ""));
    let word = match results {
        Results::Truth if word == "ok" => "ok",
        Results::Truth => "no",
        Results::Nothing => "-",
    };
    format!("{word} {rest}")
}

/// A driver for hand-written C, through its binding: it calls the C's own
/// functions and prints the state as its index in the model and every
/// value in the order of the class.
pub fn foreign_driver(sim: &Sim<'_>, b: &Binding) -> Result<String, String> {
    let ty = &b.structure;
    let mut s = format!(
        "#include <stdio.h>\n#include <string.h>\n#include <stdlib.h>\n#include <stdbool.h>\n#include <stdint.h>\n#include \"{}\"\n\n\
         static void show(const char *w, const {ty} *o) {{\n    int s = -1;\n",
        b.header
    );
    for (i, st) in b.states.iter().enumerate() {
        let _ = writeln!(s, "    if (o->{} == {}) s = {i};", b.state, st.constant);
    }
    s.push_str("    printf(\"%s %d\", w, s);\n");
    for (name, list) in sim.values() {
        if list {
            return Err(format!(
                "the attribute {name} is a list: lists of hand-written C are not bound yet"
            ));
        }
        let f = b
            .attributes
            .iter()
            .find(|a| a.attribute == name)
            .ok_or_else(|| format!("the binding has no field for the attribute {name}"))?;
        if f.states.is_empty() {
            let _ = writeln!(s, "    printf(\" %ld\", (long)o->{});", f.field);
        } else {
            // A field the C reuses holds this attribute only in some states
            // (step 20c); elsewhere `*` matches whatever the model has.
            let mut held = Vec::new();
            for st in &f.states {
                let i = b
                    .states
                    .iter()
                    .position(|x| x.state == *st)
                    .ok_or_else(|| format!("the binding has no constant for the state {st}"))?;
                held.push(format!("s == {i}"));
            }
            let _ = writeln!(
                s,
                "    if ({}) printf(\" %ld\", (long)o->{}); else printf(\" *\");",
                held.join(" || "),
                f.field
            );
        }
    }
    s.push_str("    printf(\"\\n\");\n}\n\nint main(void) {\n");
    let _ = writeln!(
        s,
        "    {ty} o;\n    char line[512];\n    memset(&o, 0, sizeof o);\n    while (fgets(line, sizeof line, stdin)) {{\n        char *w = strtok(line, \" \\n\");\n        long a[8] = {{0}};\n        int n = 0;\n        char *t;\n        if (!w) continue;\n        while ((t = strtok(NULL, \" \\n\")) && n < 8) a[n++] = strtol(t, NULL, 10);\n        (void)a;\n        if (strcmp(w, \"init\") == 0) {{ memset(&o, 0, sizeof o); {}show(\"{}\", &o); }}",
        if b.init.is_empty() {
            String::new()
        } else {
            format!("{}(&o); ", b.init)
        },
        if b.results == Results::Truth {
            "ok"
        } else {
            "-"
        }
    );
    let refused = match b.results {
        Results::Truth => "no",
        Results::Nothing => "-",
    };
    for (name, params) in sim.events() {
        let e = b
            .events
            .iter()
            .find(|e| e.event == name)
            .ok_or_else(|| format!("the binding has no function for the event {name}"))?;
        let f = &e.function;
        let args: String = (0..params.len()).map(|i| format!(", a[{i}]")).collect();
        let call = format!("{f}(&o{args})");
        // A value the parameter's C type cannot hold never reaches the
        // function: the event is refused and the object unchanged.
        let fits: Vec<String> = e
            .parameters
            .iter()
            .enumerate()
            .map(|(i, t)| format!("(long)({t})a[{i}] == a[{i}]"))
            .collect();
        let fits = if fits.is_empty() {
            "1".to_string()
        } else {
            fits.join(" && ")
        };
        let shown = match b.results {
            Results::Truth => format!(
                "if ({fits}) show({call} ? \"ok\" : \"no\", &o); else show(\"{refused}\", &o);"
            ),
            Results::Nothing => format!("if ({fits}) {call}; show(\"-\", &o);"),
        };
        let _ = writeln!(
            s,
            "        else if (strcmp(w, \"{}\") == 0) {{ {shown} }}",
            snake(&name)
        );
    }
    s.push_str("    }\n    return 0;\n}\n");
    Ok(s)
}

/// Hand-written C with its driver, built by `gcc`.
pub fn build_foreign(sim: &Sim<'_>, dir: &Path, b: &Binding) -> Result<Built, String> {
    let work = Built::work("conform-foreign", &snake(&b.class))?;
    let built = Built {
        exe: work.join("driver"),
        args: Vec::new(),
        work: work.clone(),
    };
    std::fs::write(work.join("driver.c"), foreign_driver(sim, b)?).map_err(|e| e.to_string())?;
    let mut gcc = Command::new("gcc");
    gcc.args(["-std=c11", "-O1", "-w", "-I"]).arg(dir);
    // Without a header the driver includes the source itself.
    if b.header != b.source {
        gcc.arg(dir.join(&b.source));
    }
    gcc.arg(work.join("driver.c")).arg("-o").arg(&built.exe);
    let out = run_within(gcc, None, COMPILE_LIMIT, "gcc")?;
    if !out.status.success() {
        return Err(format!(
            "the C does not compile:\n{}",
            String::from_utf8_lossy(&out.stderr)
        ));
    }
    Ok(built)
}

/// The derived tests and the scenarios on hand-written code, as its binding
/// lets it show what it does.
pub(crate) fn foreign_results(
    sim: &Sim<'_>,
    p: &Built,
    b: &Binding,
    t: &Tests,
) -> Result<(Option<Difference>, Vec<Ran>), String> {
    let no_start = "it starts from given values, which hand-written code is not given yet";
    let seen = |l: &str| coarse(l, &b.results);
    Ok((
        first_difference_of(p.command(), &t.cases)?,
        scenarios::run(sim, &|| p.command(), Some(no_start), &seen)?,
    ))
}

/// Run the tests derived from the model on hand-written C in `dir`,
/// through its binding.
pub fn conform_foreign(
    sim: &Sim<'_>,
    dir: &Path,
    b: &Binding,
    limits: Limits,
) -> Result<Report, String> {
    if !sim.externals().is_empty() {
        return Err("operations of hand-written C are not bound yet".into());
    }
    let mut t = tests(sim, limits);
    for (_, expected) in &mut t.cases {
        for e in expected.iter_mut() {
            *e = coarse(e, &b.results);
        }
    }
    let p = build_foreign(sim, dir, b)?;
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

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    #[test]
    fn a_program_that_stops_early_says_why() {
        let mut cmd = Command::new("sh");
        cmd.args(["-c", "echo 'No module named numpy' >&2; exit 1"]);
        let cases = vec![("go\n".to_string(), vec!["- 0".to_string()])];
        let d = first_difference_of(cmd, &cases).unwrap().unwrap();
        assert_eq!(
            d.code,
            "(nothing: the program stopped: No module named numpy)"
        );
    }

    /// More output than the default bound is read whole when the model
    /// prints as much: a long line late in the suite is not cut short.
    #[test]
    fn a_long_suite_is_read_whole() {
        let line = "x ".repeat(1000);
        let n = 20_000; // about 20 MB, more than 16 MiB
        let mut cmd = Command::new("sh");
        cmd.args([
            "-c",
            &format!("cat > /dev/null; yes '{line}' | head -n {n}"),
        ]);
        let cases = vec![("go\n".repeat(n), vec![line.clone(); n])];
        assert_eq!(first_difference_of(cmd, &cases).unwrap(), None);
    }

    /// A program that prints without end is stopped, and said so.
    #[test]
    fn endless_output_is_an_error() {
        let mut cmd = Command::new("sh");
        cmd.args(["-c", "cat > /dev/null; yes"]);
        let cases = vec![("go\n".to_string(), vec!["- 0".to_string()])];
        let e = first_difference_of(cmd, &cases).unwrap_err();
        assert!(e.contains("printed more than"), "{e}");
    }
}
