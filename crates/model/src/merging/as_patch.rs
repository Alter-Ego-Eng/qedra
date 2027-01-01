//! The patch that turns one model text into another: what `qed rebase`
//! writes when a patch no longer applies as it stands (step 61c).

use std::collections::{BTreeMap, BTreeSet};

use super::weave::Meaning;
use crate::ir::Model;
use crate::patches::{Operation, Patch};
use crate::tuml::cut::Cut;
use crate::tuml::original::same_words;
use crate::tuml::syntax::Decl;
use crate::tuml::workspace::uses_of;
use crate::tuml::{apply_all_with, article, parse_with};

/// The patch from the text `now` to the text `after`, its declarations in
/// the words of `after`; checked: applied to `now`, it gives what `after` says.
pub fn as_patch(now: &str, after: &str, used: &[Model]) -> Result<String, String> {
    let (was, is) = (
        parse_with(now, used).map_err(|e| e.to_string())?,
        parse_with(after, used).map_err(|e| e.to_string())?,
    );
    if was.version != is.version {
        return Err("a patch does not change the version of a model".into());
    }
    let (a, b) = (
        Cut::of(now).map_err(|e| e.to_string())?,
        Cut::of(after).map_err(|e| e.to_string())?,
    );
    let texts = |c: &Cut| -> BTreeMap<String, String> {
        let all = c.decls.iter();
        all.map(|(_, k, t)| (k.clone(), t.trim_end().to_string()))
            .collect()
    };
    let (ta, tb) = (texts(&a), texts(&b));
    let mut operations = Vec::new();
    let uses: Vec<String> = {
        let had = uses_of(now);
        let has = uses_of(after).into_iter();
        has.filter(|u| !had.contains(u)).collect()
    };
    if !uses.is_empty() {
        operations.push(Operation::Use { models: uses });
    }
    operations.extend(removals(&a, &tb)?);
    let mut added = Vec::new();
    let mut replaced = Vec::new();
    for (_, k, t) in &b.decls {
        let t = t.trim_end().to_string();
        match ta.get(k) {
            None => added.push(t),
            Some(o) if !same_words(o, &t) => replaced.push(t),
            Some(_) => {}
        }
    }
    if !replaced.is_empty() {
        operations.push(Operation::Replacement {
            declarations: replaced,
        });
    }
    if !added.is_empty() {
        operations.push(Operation::Addition {
            declarations: added,
        });
    }
    if operations.is_empty() {
        return Err("the model already says all of it".into());
    }
    let patch = crate::patch_printer::print(&Patch {
        model: is.name.clone(),
        version: is.version,
        description: (was.description != is.description)
            .then(|| is.description.clone())
            .flatten(),
        operations,
    })
    .ok_or("the patch cannot be printed")?;
    let (done, _) = apply_all_with(now, &patch, used)
        .map_err(|e| format!("the change cannot be written as a patch: {}", e[0]))?;
    if Meaning::of(&done) != Meaning::of(&is) {
        return Err("the change cannot be written as a patch".into());
    }
    Ok(patch)
}

/// What `now` has and `after` has not: a class with all that belongs to it,
/// other declarations each by its own name.
fn removals(now: &Cut, after: &BTreeMap<String, String>) -> Result<Vec<Operation>, String> {
    let gone: Vec<&Decl> = now
        .decls
        .iter()
        .filter(|(_, k, _)| !after.contains_key(k))
        .map(|(d, ..)| d)
        .collect();
    let classes: BTreeSet<&str> = gone
        .iter()
        .filter_map(|d| match d {
            Decl::Class { name, .. } => Some(name.text.as_str()),
            _ => None,
        })
        .collect();
    let mut out = Vec::new();
    let whole = |what: Option<&str>, name: String| Operation::Removal {
        what: what.map(str::to_string),
        name,
    };
    let of = |class: &str, item: String| Operation::RemovalOfItems {
        target: format!("{} {class}", article(class, false)),
        items: vec![item],
    };
    for d in gone {
        let context = match d {
            Decl::Rule { context, .. }
            | Decl::Derived { context, .. }
            | Decl::StateMachine { context, .. } => Some(context.text.as_str()),
            Decl::Scenario(s) => Some(s.context.text.as_str()),
            Decl::Query(q) => q
                .selects
                .as_ref()
                .or(q.context.as_ref())
                .map(|c| c.text.as_str()),
            _ => None,
        };
        if context.is_some_and(|c| classes.contains(c)) {
            continue; // it goes with its class
        }
        let c = context.unwrap_or_default();
        out.push(match d {
            Decl::Enum { name, .. }
            | Decl::Class { name, .. }
            | Decl::Association { name, .. }
            | Decl::Format { name, .. } => whole(None, name.text.clone()),
            Decl::Instance(i) => whole(None, i.name.text.clone()),
            Decl::Operation { name, .. } => whole(Some("operation"), name.words.join(" ")),
            Decl::Query(q) => whole(Some("query"), q.name.words.join(" ")),
            Decl::Requirement(r) => whole(Some("requirement"), format!("\"{}\"", r.name)),
            Decl::Examples(x) => whole(Some("examples"), x.of.words()),
            Decl::Scenario(s) => whole(Some("scenario"), format!("\"{}\"", s.name)),
            Decl::Rule { name, .. } => of(c, format!("Rule \"{name}\"")),
            Decl::Derived { name, .. } => of(c, format!("the {}", name.words.join(" "))),
            Decl::StateMachine { name, .. } => of(c, format!("State machine {}", name.text)),
            Decl::Preference(p) => of(&p.context.text, format!("Preference \"{}\"", p.name)),
            other => {
                let what = crate::tuml::original::what(other);
                return Err(format!("a patch cannot remove {what}"));
            }
        });
    }
    Ok(out)
}
