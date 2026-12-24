//! The impact of a change on generated code, computed exactly: generation
//! is deterministic, so qed generates every profile before and after the
//! change and compares the files (Müller and Rumpe's impact checklist,
//! computed instead of written by hand).

use std::collections::BTreeMap;

use qed_model::ir::Model;
use serde_json::{Value, json};

use crate::{Result, load_profile, run_cartridge};

/// The files of a profile for a model (`cartridge/path` → text), or why it
/// cannot generate them.
fn files(model: &Model, profile: &str) -> std::result::Result<BTreeMap<String, String>, String> {
    let p = load_profile(profile).map_err(|e| e.to_string())?;
    let model = &qed_model::lowering::lower(model);
    if p.output.is_some() {
        return Err("generates from its own models".into());
    }
    let platform = match p.deployment {
        Some(_) => Some(qed_mda::lower(model, &p).map_err(|e| e.to_string())?),
        None => None,
    };
    let mut out = BTreeMap::new();
    for id in &p.cartridges {
        let run = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            run_cartridge(id, model, &[], &p, platform.as_ref(), &p.cartridges)
                .map_err(|e| e.to_string())
        }));
        match run {
            Ok(Ok(files)) => {
                for (path, bytes) in files {
                    out.insert(
                        format!("{id}/{path}"),
                        String::from_utf8_lossy(&bytes).into_owned(),
                    );
                }
            }
            Ok(Err(e)) => return Err(e),
            Err(_) => return Err(format!("cartridge `{id}` failed")),
        }
    }
    Ok(out)
}

/// Lines added and removed between two texts: the common start and end
/// are set aside, then the longest common subsequence of the middle (or, for
/// a very large middle, the lines counted as a multiset).
pub fn line_delta(a: &str, b: &str) -> (usize, usize) {
    let x: Vec<&str> = a.lines().collect();
    let y: Vec<&str> = b.lines().collect();
    let pre = x.iter().zip(&y).take_while(|(u, v)| u == v).count();
    let suf = x[pre..]
        .iter()
        .rev()
        .zip(y[pre..].iter().rev())
        .take_while(|(u, v)| u == v)
        .count();
    let (x, y) = (&x[pre..x.len() - suf], &y[pre..y.len() - suf]);
    let common = if x.len() * y.len() <= 4_000_000 {
        let mut row = vec![0u32; y.len() + 1];
        for u in x {
            let mut diag = 0;
            for (j, v) in y.iter().enumerate() {
                let up = row[j + 1];
                row[j + 1] = if u == v { diag + 1 } else { up.max(row[j]) };
                diag = up;
            }
        }
        row[y.len()] as usize
    } else {
        let mut count: BTreeMap<&str, i64> = BTreeMap::new();
        for u in x {
            *count.entry(u).or_default() += 1;
        }
        y.iter()
            .filter(|v| {
                let c = count.entry(v).or_default();
                *c -= 1;
                *c >= 0
            })
            .count()
    };
    (y.len() - common, x.len() - common)
}

/// Generated files that others depend on: a component's WIT world, a C
/// header, a database schema, a service's HTTP API.
pub fn is_interface(path: &str) -> bool {
    path.ends_with(".wit")
        || path.ends_with(".h")
        || path.ends_with("schema.sql")
        || path.ends_with("/src/api.rs")
}

/// One profile's impact.
pub struct Profile {
    pub name: String,
    /// Per cartridge: files added, changed, removed; lines added, removed.
    pub cartridges: BTreeMap<String, [usize; 5]>,
    /// Generation refused before or after: (before, after).
    pub refused: (Option<String>, Option<String>),
    /// Interface files added, changed or removed (`cartridge/path`).
    pub interfaces: Vec<String>,
}

/// Every profile with a domain model (or those named), before and after.
pub fn impact(old: &Model, new: &Model, names: &[&str]) -> Result<Vec<Profile>> {
    let all: Vec<String> = if names.is_empty() {
        let mut v: Vec<String> = std::fs::read_dir("profiles")?
            .filter_map(|e| e.ok())
            .filter_map(|e| {
                e.path()
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .map(str::to_string)
            })
            .filter(|n| n != "self")
            .collect();
        v.sort();
        v
    } else {
        names.iter().map(|n| (*n).to_string()).collect()
    };
    let mut out = Vec::new();
    for name in all {
        let (b, a) = (files(old, &name), files(new, &name));
        if let (Err(_), Err(_)) = (&b, &a) {
            continue; // the profile does not take this model
        }
        let mut p = Profile {
            name: name.clone(),
            cartridges: BTreeMap::new(),
            refused: (b.as_ref().err().cloned(), a.as_ref().err().cloned()),
            interfaces: Vec::new(),
        };
        let (b, a) = (b.unwrap_or_default(), a.unwrap_or_default());
        let paths: std::collections::BTreeSet<&String> = b.keys().chain(a.keys()).collect();
        for path in paths {
            let cartridge = path.split('/').next().unwrap_or("").to_string();
            if is_interface(path) && b.get(path) != a.get(path) {
                p.interfaces.push(path.clone());
            }
            let entry = p.cartridges.entry(cartridge).or_default();
            match (b.get(path), a.get(path)) {
                (None, Some(t)) => {
                    entry[0] += 1;
                    entry[3] += t.lines().count();
                }
                (Some(t), None) => {
                    entry[2] += 1;
                    entry[4] += t.lines().count();
                }
                (Some(x), Some(y)) if x != y => {
                    entry[1] += 1;
                    let (add, del) = line_delta(x, y);
                    entry[3] += add;
                    entry[4] += del;
                }
                _ => {}
            }
        }
        p.cartridges.retain(|_, v| v.iter().any(|n| *n > 0));
        out.push(p);
    }
    Ok(out)
}

/// A Markdown table (also readable in a terminal).
pub fn markdown(profiles: &[Profile]) -> String {
    let mut s = String::from(
        "Impact on generated code (every profile generated before and after):\n\n\
         | Profile | Cartridge | Files added | Files changed | Files removed | Lines + | Lines − |\n\
         | --- | --- | ---: | ---: | ---: | ---: | ---: |\n",
    );
    let mut none = Vec::new();
    for p in profiles {
        match &p.refused {
            (None, Some(e)) => {
                s += &format!("| {} | refused after the change: {e} | | | | | |\n", p.name)
            }
            (Some(_), None) => {
                s += &format!(
                    "| {} | generates after the change (refused before) | | | | | |\n",
                    p.name
                )
            }
            _ => {}
        }
        if p.cartridges.is_empty() && p.refused.0.is_none() && p.refused.1.is_none() {
            none.push(p.name.as_str());
        }
        for (c, n) in &p.cartridges {
            s += &format!(
                "| {} | {c} | {} | {} | {} | {} | {} |\n",
                p.name, n[0], n[1], n[2], n[3], n[4]
            );
        }
    }
    let interfaces: Vec<String> = profiles
        .iter()
        .flat_map(|p| {
            p.interfaces
                .iter()
                .map(move |f| format!("`{}/{f}`", p.name))
        })
        .collect();
    if !interfaces.is_empty() {
        s += &format!(
            "\nInterfaces changed (what depends on them must follow): {}.\n",
            interfaces.join(", ")
        );
    }
    if !none.is_empty() {
        s += &format!("\nUnchanged: {}.\n", none.join(", "));
    }
    s
}

pub fn json(profiles: &[Profile]) -> Value {
    Value::Array(
        profiles
            .iter()
            .map(|p| {
                json!({
                    "profile": p.name,
                    "refused before": p.refused.0,
                    "refused after": p.refused.1,
                    "interfaces": p.interfaces,
                    "cartridges": p.cartridges.iter().map(|(c, n)| json!({
                        "cartridge": c, "files added": n[0], "files changed": n[1],
                        "files removed": n[2], "lines added": n[3], "lines removed": n[4],
                    })).collect::<Vec<_>>(),
                })
            })
            .collect(),
    )
}

#[cfg(test)]
mod tests {
    use super::{is_interface, line_delta};

    #[test]
    fn interfaces() {
        assert!(is_interface("wasm-component/wit/pump.wit"));
        assert!(is_interface("rust-axum/src/api.rs"));
        assert!(is_interface("c-embedded/pump.h"));
        assert!(!is_interface("rust-axum/src/store.rs"));
    }

    #[test]
    fn lines_added_and_removed() {
        assert_eq!(line_delta("a\nb\nc\n", "a\nx\nc\n"), (1, 1));
        assert_eq!(line_delta("a\nb\n", "a\nb\nc\nd\n"), (2, 0));
        assert_eq!(line_delta("a\nb\nc\n", "c\n"), (0, 2));
        assert_eq!(line_delta("same\n", "same\n"), (0, 0));
    }
}
