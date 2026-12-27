//! The impact of a change on generated code, computed exactly: generation
//! is deterministic, so qed generates every profile before and after the
//! change and compares the files (Müller and Rumpe's impact checklist,
//! computed instead of written by hand).

use std::collections::BTreeMap;

use qed_model::ir::Model;
use serde_json::{Value, json};

use qed_core::planning::lines::{delta as line_delta, is_interface};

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
            run_cartridge(id, model, &[], &p, platform.as_ref()).map_err(|e| e.to_string())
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
