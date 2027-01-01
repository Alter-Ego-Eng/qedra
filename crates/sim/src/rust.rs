//! Back-to-back runs on the generated `no_std` Rust (cartridge
//! `rust-no-std`): a driver program links the crate, reads events on
//! standard input, calls its methods, and prints after each the line
//! [`Sim::show`](crate::Sim::show) prints: the outcome (a refusal's name in
//! snake case), the state as its index, and every value. The crate and the
//! driver are compiled with `rustc` alone: the crate has no dependencies.
//! Lists, queries and operations of the integrator are not driven yet.

use std::fmt::Write as _;
use std::path::Path;
use std::process::Command;

use qed_cartridge_api::bounded::Kind;
use qed_cartridge_api::rust::{ident, pascal, snake};

use crate::c::{Difference, Report, first_difference, tests};
use crate::process::{COMPILE_LIMIT, run_within};
use crate::scenarios;
use crate::{Limits, Sim};

/// The crate name of a `Cargo.toml` (`pump-model` → `pump_model`).
fn crate_name(manifest: &str) -> Option<String> {
    manifest.lines().find_map(|l| {
        let (k, v) = l.split_once('=')?;
        (k.trim() == "name").then(|| v.trim().trim_matches('"').replace('-', "_"))
    })
}

/// The driver program for the crate `krate`.
pub fn driver(sim: &Sim<'_>, krate: &str) -> Result<String, String> {
    if !sim.externals().is_empty() {
        return Err("operations of the integrator are not driven on Rust yet".into());
    }
    if !sim.queries().is_empty() {
        return Err("queries are not driven on Rust yet".into());
    }
    let ty = pascal(sim.name());
    let mut s = format!(
        "use {krate}::*;\nuse std::io::BufRead as _;\n\n\
         /// The outcome as the model words it: a refusal's name in snake case.\n\
         fn word<T>(r: &Result<T, Refusal>) -> String {{\n    let Err(e) = r else {{ return \"ok\".into() }};\n    let mut w = String::new();\n    for (i, c) in format!(\"{{e:?}}\").chars().enumerate() {{\n        if c.is_ascii_uppercase() && i > 0 {{\n            w.push('_');\n        }}\n        w.push(c.to_ascii_lowercase());\n    }}\n    w\n}}\n\n\
         trait Arg {{\n    fn arg(v: i64) -> Self;\n}}\nimpl Arg for bool {{\n    fn arg(v: i64) -> Self {{\n        v != 0\n    }}\n}}\n"
    );
    for t in ["i8", "i16", "i32", "i64", "u8", "u16", "u32", "u64"] {
        let _ = writeln!(
            s,
            "impl Arg for {t} {{\n    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]\n    fn arg(v: i64) -> Self {{\n        v as {t}\n    }}\n}}"
        );
    }
    // A value of an enumeration is its index among the literals.
    let kinds = sim.class().events.iter().flat_map(|e| &e.kinds);
    let mut named: Vec<&str> = kinds
        .filter_map(|k| match k {
            Kind::EnumKind { enumeration } => Some(enumeration.as_str()),
            _ => None,
        })
        .collect();
    named.sort_unstable();
    named.dedup();
    for e in sim.model.enums.iter().filter(|e| named.contains(&&*e.id)) {
        let name = pascal(&e.name);
        let values: Vec<String> = (e.literals.iter())
            .map(|l| format!("{name}::{}", pascal(&l.name)))
            .collect();
        let _ = writeln!(
            s,
            "impl Arg for {name} {{\n    fn arg(v: i64) -> Self {{\n        let all = [{}];\n        all[usize::try_from(v).expect(\"an index\")]\n    }}\n}}",
            values.join(", ")
        );
    }
    let _ = write!(
        s,
        "\nfn show(w: &str, o: &{ty}) {{\n    let mut s = format!(\"{{w}} {{}}\", o.{}() as i64);\n",
        ident(&snake(sim.machine_name()))
    );
    for (name, list) in sim.values() {
        if list {
            return Err(format!(
                "the attribute {name} is a list: lists are not driven on Rust yet"
            ));
        }
        let _ = writeln!(
            s,
            "    s.push_str(&format!(\" {{}}\", o.{}() as i64));",
            ident(&snake(&name))
        );
    }
    let _ = write!(
        s,
        "    println!(\"{{s}}\");\n}}\n\nfn main() {{\n    let mut o: Option<{ty}> = None;\n    for line in std::io::stdin().lock().lines() {{\n        let Ok(line) = line else {{ break }};\n        let mut ws = line.split_whitespace();\n        let Some(w) = ws.next() else {{ continue }};\n        let a: Vec<i64> = ws.take_while(|x| *x != \"|\").map(|x| x.parse().unwrap_or(0)).collect();\n        let a = |i: usize| a.get(i).copied().unwrap_or(0);\n        if w == \"init\" {{\n            let r = {ty}::new();\n            match &r {{\n                Ok(x) => show(\"ok\", x),\n                Err(_) => println!(\"{{}}\", word(&r)),\n            }}\n            o = r.ok();\n            continue;\n        }}\n        let Some(o) = o.as_mut() else {{ println!(\"no object\"); continue }};\n        match w {{\n"
    );
    for (name, params) in sim.events() {
        let f = ident(&snake(&name));
        let args: Vec<String> = (0..params.len())
            .map(|i| format!("Arg::arg(a({i}))"))
            .collect();
        let _ = writeln!(
            s,
            "            \"{}\" => {{\n                let r = o.{f}({});\n                show(&word(&r), o);\n            }}",
            snake(&name),
            args.join(", ")
        );
    }
    s.push_str("            _ => println!(\"unknown event\"),\n        }\n    }\n}\n");
    Ok(s)
}

/// Run the tests derived from the model on the generated `no_std` Rust
/// crate in `dir` (its `Cargo.toml` and `src/lib.rs`).
pub fn conform(sim: &Sim<'_>, dir: &Path, limits: Limits) -> Result<Report, String> {
    let t = tests(sim, limits);
    let no_start = "it starts from given values, and the fields of the generated Rust are private";
    let (difference, scenarios) = with_driver(sim, dir, |exe| {
        let command = || Command::new(exe);
        let scenarios = scenarios::run(sim, &command, Some(no_start), &str::to_string)?;
        Ok((first_difference(exe, &t.cases)?, scenarios))
    })?;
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

/// Run these tests ([`crate::script`]) on the generated `no_std` Rust crate
/// in `dir`: the first step where it differs.
pub fn run(
    sim: &Sim<'_>,
    dir: &Path,
    cases: &[(String, Vec<String>)],
) -> Result<Option<Difference>, String> {
    with_driver(sim, dir, |exe| first_difference(exe, cases))
}

/// What `job` gives of the generated `no_std` Rust crate in `dir`, compiled
/// with its driver.
fn with_driver<T>(
    sim: &Sim<'_>,
    dir: &Path,
    job: impl FnOnce(&Path) -> Result<T, String>,
) -> Result<T, String> {
    let manifest = std::fs::read_to_string(dir.join("Cargo.toml"))
        .map_err(|e| format!("{}: {e}", dir.join("Cargo.toml").display()))?;
    let krate = crate_name(&manifest).ok_or("Cargo.toml names no package")?;
    let work =
        std::env::temp_dir().join(format!("qed-conform-rust-{}-{krate}", std::process::id()));
    std::fs::create_dir_all(&work).map_err(|e| e.to_string())?;
    let result = (|| {
        let rustc = std::env::var("RUSTC").unwrap_or_else(|_| "rustc".into());
        let mut cmd = Command::new(&rustc);
        cmd.args(["--edition", "2024", "--crate-type", "rlib", "--crate-name"])
            .arg(&krate)
            .arg(dir.join("src").join("lib.rs"))
            .arg("--out-dir")
            .arg(&work);
        let lib = run_within(cmd, None, COMPILE_LIMIT, "rustc")?;
        if !lib.status.success() {
            return Err(format!(
                "the crate does not compile:\n{}",
                String::from_utf8_lossy(&lib.stderr)
            ));
        }
        let src = work.join("driver.rs");
        std::fs::write(&src, driver(sim, &krate)?).map_err(|e| e.to_string())?;
        let exe = work.join("driver");
        let mut cmd = Command::new(&rustc);
        cmd.args(["--edition", "2024", "-A", "warnings", "--extern"])
            .arg(format!(
                "{krate}={}",
                work.join(format!("lib{krate}.rlib")).display()
            ))
            .arg("-L")
            .arg(&work)
            .arg(&src)
            .arg("-o")
            .arg(&exe);
        let out = run_within(cmd, None, COMPILE_LIMIT, "rustc")?;
        if !out.status.success() {
            return Err(format!(
                "the driver does not compile:\n{}",
                String::from_utf8_lossy(&out.stderr)
            ));
        }
        job(&exe)
    })();
    let _ = std::fs::remove_dir_all(&work);
    result
}

#[cfg(test)]
mod tests {
    use super::crate_name;

    #[test]
    fn crate_names_come_from_the_manifest() {
        assert_eq!(
            crate_name("[package]\nname = \"pump-model\"\nversion = \"1.0.0\"\n").as_deref(),
            Some("pump_model")
        );
    }
}
