//! Renames found between two states of a model, and followed in another: on
//! the IR by the ids the metamodel says a property holds, and in the text
//! where the words were written, checked against the IR.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::Value;

use super::flat::{Flat, Node, ROOT, flat, subtree};
use super::shape::{Holds, references};
use super::weave::{Block, Meaning, settle};
use crate::ir::Model;
use crate::tuml::cut::Cut;
use crate::tuml::lexer::{self, Tok};
use crate::tuml::names::{self, words};

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct Rename {
    pub class: String,
    pub old: String,
    pub new: String,
    /// The new name as the IR holds it.
    pub name: String,
}

/// The elements renamed from `base` to `side`: outermost ones only, so that a
/// caller asks again once these are followed. With `said`, an element without
/// parts is renamed only if it is described as before: a merge may follow a
/// name whose description changed too, but who reads a change would miss that
/// one thing took the place of another.
pub(super) fn find(base: &Flat, side: &Flat, said: bool) -> Vec<Rename> {
    let outer = |a: &Flat, b: &Flat| -> Vec<String> {
        a.iter()
            .filter(|(k, n)| {
                *k != ROOT
                    && !b.contains_key(*k)
                    && b.contains_key(&n.parent)
                    && !matches!(n.class.as_str(), "Transition" | "Slot" | "Right")
            })
            .map(|(k, _)| k.clone())
            .collect()
    };
    let (gone, new) = (outer(base, side), outer(side, base));
    let fits = |g: &str, n: &str| {
        let (a, b) = (&base[g], &side[n]);
        a.class == b.class
            && (&a.parent, &a.list) == (&b.parent, &b.list)
            && alike(base, side, g, n, said)
    };
    let mut out = Vec::new();
    for g in &gone {
        let to: Vec<&String> = new.iter().filter(|n| fits(g, n)).collect();
        if let [n] = to.as_slice()
            && gone.iter().filter(|x| fits(x, n)).count() == 1
        {
            let name = side[*n].properties.get("name").and_then(Value::as_str);
            out.push(Rename {
                class: base[g].class.clone(),
                old: base[g].element.clone(),
                new: side[*n].element.clone(),
                name: name.unwrap_or_default().to_string(),
            });
        }
    }
    out
}

/// Whether an element gone and a new one are one element renamed: without
/// parts, the same but for the name; with parts, at least half of
/// them kept.
fn alike(base: &Flat, side: &Flat, gone: &str, new: &str, said: bool) -> bool {
    let (g, n) = (&base[gone], &side[new]);
    let own = |v: &BTreeMap<String, Value>, to: Option<(&str, &str)>| {
        let mut v = v.clone();
        for p in ["id", "name", "description", "synonyms"] {
            v.remove(p);
        }
        if let Some((from, to)) = to {
            for (p, x) in &mut v {
                let holds = references()[&g.class].get(p);
                rewrite(x, holds, &|id| renamed(id, from, to));
            }
        }
        v
    };
    let kept: Vec<&String> = g.parts.values().flatten().collect();
    if kept.is_empty() || n.parts.values().all(Vec::is_empty) {
        return own(&g.properties, Some((&g.element, &n.element))) == own(&n.properties, None)
            && (!said || told(g, n))
            && (g.element.is_empty() == n.element.is_empty())
            && !g.properties.iter().all(|(_, v)| v.is_null());
    }
    let last = |f: &Flat, k: &str| {
        let e = &f[k].element;
        e.strip_prefix(&f[&f[k].parent].element)
            .unwrap_or(e)
            .to_string()
    };
    let there: BTreeSet<String> = n.parts.values().flatten().map(|k| last(side, k)).collect();
    let same = kept
        .iter()
        .filter(|k| there.contains(&last(base, k)))
        .count();
    same * 2 >= kept.len().max(there.len())
}

/// Whether two elements are described alike, each by its own name.
fn told(g: &Node, n: &Node) -> bool {
    let text = |x: &Node| match x.properties.get("description") {
        Some(Value::String(d)) => {
            let name = names::last_segment(&x.element);
            let d = names::replace_word(d, name, "\0");
            names::replace_word(&d, words(name).trim(), "\0")
        }
        _ => String::new(),
    };
    text(g) == text(n)
}

/// The id once `old` is `new`: itself or what is named after it.
fn renamed(id: &str, old: &str, new: &str) -> Option<String> {
    let rest = id.strip_prefix(old)?;
    (rest.is_empty() || rest.starts_with(['.', '['])).then(|| format!("{new}{rest}"))
}

/// An id as it is once `r` is followed.
pub(super) fn moved(id: &str, r: &Rename) -> String {
    renamed(id, &r.old, &r.new).unwrap_or_else(|| id.to_string())
}

/// The rename undone.
pub(super) fn undone(r: &Rename) -> Rename {
    let name = match r.class.as_str() {
        "Requirement" => r.old.strip_prefix("requirement.").unwrap_or(&r.old),
        _ => names::last_segment(&r.old),
    };
    Rename {
        class: r.class.clone(),
        old: r.new.clone(),
        new: r.old.clone(),
        name: name.to_string(),
    }
}

/// Rewrites every id in a value of the metamodel.
fn rewrite(v: &mut Value, holds: Option<&Holds>, f: &dyn Fn(&str) -> Option<String>) {
    match v {
        Value::Array(a) => a.iter_mut().for_each(|x| rewrite(x, holds, f)),
        Value::String(s) => {
            if let (Some(Holds::Id { .. }), Some(new)) = (holds, f(s)) {
                *s = new;
            }
        }
        Value::Object(o) => {
            let Some(Holds::Objects(class)) = holds else {
                return;
            };
            let all = references();
            let kind = o.keys().next().cloned().filter(|k| {
                o.len() == 1
                    && all.contains_key(k)
                    && !all[class].contains_key(k)
                    && o[k].is_object()
            });
            if let Some(kind) = kind {
                rewrite(
                    o.get_mut(&kind).expect("the kind"),
                    Some(&Holds::Objects(kind)),
                    f,
                );
                return;
            }
            for (p, v) in o {
                rewrite(v, all[class].get(p), f);
            }
        }
        _ => {}
    }
}

/// The ids made of others: a transition's of its states, a right's of its
/// actor and what it is about, those of examples of what they are of.
fn composed(model: &Model) -> Vec<String> {
    let mut out = Vec::new();
    for sm in model.classes.iter().filter_map(|c| c.statemachine.as_ref()) {
        for t in &sm.transitions {
            out.push(names::transition_id(
                &sm.id,
                names::last_segment(&t.source),
                names::last_segment(&t.target),
                &t.event.name,
                names::Way::of(t),
            ));
        }
    }
    for r in &model.rights {
        let end = r.owner_end.as_deref().map(names::last_segment);
        let end = end.map(|e| format!(".{e}")).unwrap_or_default();
        let what = r.query.as_ref().or(r.class.as_ref());
        let what = what.cloned().unwrap_or_default();
        out.push(format!("right.{}.{what}{end}", r.actor));
    }
    for x in &model.examples {
        let of = x.operation.as_ref().or(x.format.as_ref());
        out.push(names::examples_id(of.map_or("", String::as_str)));
    }
    out
}

fn composed_now(model: &mut Model) -> Vec<&mut String> {
    let machines = model
        .classes
        .iter_mut()
        .filter_map(|c| c.statemachine.as_mut());
    machines
        .flat_map(|m| &mut m.transitions)
        .map(|t| &mut t.id)
        .chain(model.rights.iter_mut().map(|r| &mut r.id))
        .chain(model.examples.iter_mut().map(|x| &mut x.id))
        .collect()
}

/// The model with an element renamed, and everything that names it.
pub(super) fn follow(model: &Model, r: &Rename) -> serde_json::Result<Model> {
    let root = Holds::Objects("Model".into());
    let apply = |m: &Model, f: &dyn Fn(&str) -> Option<String>| -> serde_json::Result<Value> {
        let mut v = serde_json::to_value(m)?;
        rewrite(&mut v, Some(&root), f);
        Ok(v)
    };
    let mut v = apply(model, &|id| renamed(id, &r.old, &r.new))?;
    name(&mut v, &r.new, &r.name);
    if r.class == "Instance"
        && let Some(Value::Array(all)) = v.get_mut("instances")
    {
        for i in all {
            if i["name"] == r.old.as_str() {
                i["name"] = Value::String(r.name.clone());
            }
        }
    }
    let mut out: Model = serde_json::from_value(v)?;
    let now = composed(&out);
    let mut moved = BTreeMap::new();
    for (id, new) in composed_now(&mut out).into_iter().zip(now) {
        if *id != new {
            moved.insert(std::mem::replace(id, new.clone()), new);
        }
    }
    if moved.is_empty() {
        return Ok(out);
    }
    serde_json::from_value(apply(&out, &|id| moved.get(id).cloned())?)
}

/// Sets the name of the element with that id.
fn name(v: &mut Value, id: &str, to: &str) {
    match v {
        Value::Array(a) => a.iter_mut().for_each(|x| name(x, id, to)),
        Value::Object(o) => {
            if o.get("id").and_then(Value::as_str) == Some(id) && o.contains_key("name") {
                o.insert("name".into(), Value::String(to.into()));
            }
            o.values_mut().for_each(|x| name(x, id, to));
        }
        _ => {}
    }
}

/// The text with the words of `from` that stand for the element written as
/// `to`, except in descriptions.
fn reworded(text: &str, r: &Rename) -> Option<String> {
    let tokens = lexer::tokenize_written(text, false).ok()?;
    let (from, to) = (names::last_segment(&r.old), names::last_segment(&r.new));
    let (from, to) = match r.class.as_str() {
        "Requirement" => (
            r.old.strip_prefix("requirement.")?.to_string(),
            r.name.clone(),
        ),
        // Classes, states and values are capitalised, and one word.
        _ if from.starts_with(char::is_uppercase) => (from.to_string(), to.to_string()),
        _ => (words(from), words(to)),
    };
    let quoted = matches!(
        r.class.as_str(),
        "Invariant" | "Preference" | "Requirement" | "Scenario"
    );
    let list: Vec<&str> = from.split(' ').collect();
    let mut lines: Vec<String> = text.split('\n').map(str::to_string).collect();
    for i in (0..tokens.len()).rev() {
        let (line, start, end) = if quoted {
            match &tokens[i].tok {
                Tok::Str(s) if *s == from => {}
                _ => continue,
            }
            let p = tokens[i].pos;
            (p.line, p.column, p.column + from.chars().count() as u32 + 2)
        } else {
            let Some(run) = tokens.get(i..i + list.len()) else {
                continue;
            };
            let same = run
                .iter()
                .zip(&list)
                .all(|(t, w)| matches!(&t.tok, Tok::Word(x) if x == w));
            let last = run[run.len() - 1].pos;
            if !same || run[0].pos.line != last.line {
                continue;
            }
            let end = last.column + list[list.len() - 1].chars().count() as u32;
            (last.line, run[0].pos.column, end)
        };
        // `an Order` renamed is `a Purchase`.
        let before = i.checked_sub(1).map(|i| &tokens[i]);
        let article = before
            .filter(|t| t.pos.line == line)
            .and_then(|t| match &t.tok {
                Tok::Word(w) if matches!(w.as_str(), "a" | "an" | "A" | "An") => {
                    Some((t.pos.column, crate::tuml::article(&to, w.starts_with('A'))))
                }
                _ => None,
            });
        let l = &mut lines[line as usize - 1];
        let chars: Vec<char> = l.chars().collect();
        let part = |a: usize, b: usize| chars[a..b.min(chars.len())].iter().collect::<String>();
        let new = if quoted {
            format!("\"{to}\"")
        } else {
            to.clone()
        };
        let (start, new) = match article {
            Some((at, article)) if to.starts_with(char::is_uppercase) => {
                (at, format!("{article} {new}"))
            }
            _ => (start, new),
        };
        *l = format!(
            "{}{new}{}",
            part(0, start as usize - 1),
            part(end as usize - 1, chars.len())
        );
    }
    Some(lines.join("\n"))
}

/// The text of a model in which an element is renamed, in the words it was
/// written in: `model` is what it says, `after` what it must say. A
/// declaration whose words cannot be rewritten so is printed.
pub(super) fn in_text(
    text: &str,
    r: &Rename,
    (model, after): (&Model, &Model),
    used: &[Model],
) -> Option<String> {
    let expected = Meaning::of(after)?;
    let all = reworded(text, r)?;
    if expected.of_text(&all, used) {
        return Some(all);
    }
    let was = Meaning::of(model)?;
    let (w, a) = (Cut::of(text).ok()?, Cut::of(&all).ok()?);
    if w.decls.len() != a.decls.len() {
        return None;
    }
    let mut blocks = Vec::new();
    for ((_, k, t), (_, ka, ta)) in w.decls.iter().zip(&a.decls) {
        // The declaration may itself be the one renamed.
        let renamed = !expected.blocks.contains_key(k);
        let printed = expected.blocks.get(if renamed { ka } else { k })?;
        let same = !renamed && was.blocks.get(k) == Some(printed);
        blocks.push(Block {
            printed: printed.clone(),
            written: Some(if same { t.clone() } else { ta.clone() }),
        });
    }
    settle(&w.header, &blocks, |t| expected.of_text(t, used))
}

/// Every rename from `base` to `side`, each with the base once it and those
/// before it are followed: the next is looked for there.
pub(super) fn each(
    base: &Model,
    side: &Flat,
    said: bool,
) -> serde_json::Result<Vec<(Rename, Model)>> {
    let (mut found, mut base) = (Vec::new(), base.clone());
    // Classes first, then their parts, then what is in these.
    for _ in 0..4 {
        let new = find(&flat(&base)?, side, said);
        if new.is_empty() {
            break;
        }
        for r in new {
            base = follow(&base, &r)?;
            found.push((r, base.clone()));
        }
    }
    Ok(found)
}

/// Every rename from `base` to `side`.
pub(super) fn all(base: &Model, side: &Flat) -> serde_json::Result<Vec<Rename>> {
    Ok(each(base, side, false)?.into_iter().map(|r| r.0).collect())
}

/// Whether the model has an element of that id already.
pub(super) fn takes(f: &Flat, id: &str) -> bool {
    subtree(f, ROOT).iter().any(|k| f[k].element == id)
}
