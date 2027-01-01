//! What a patch was written against (step 61a): under `Written against:`,
//! the declarations its operations name, as its author had read them. Tools
//! write it ([`with_original`]); it changes nothing. A model that says
//! otherwise today has been changed since, and what the patch puts back or
//! removes is then a conflict ([`changed_since`]), never lost silently.
//!
//! The declarations are kept whole, in the words of the model, and not as a
//! hash: a hash says that something changed but not what, and changes with
//! every version of the IR. They are compared as they are written, token by
//! token, so that another layout is no change.

use std::collections::{BTreeMap, BTreeSet};

use super::cut::{self, Cut};
use super::syntax::{self, Decl, Document, Op, Patch, TypeItem};
use super::{Error, Pos, lexer, patch};

/// A declaration a patch names that is not today what its author had read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Since {
    /// The qualified name of what it declares (`Order.nonNegativeTotal`).
    pub element: String,
    /// What it declares, in words (`the class Order`).
    pub what: String,
    /// As the author of the patch had read it; `None`: it did not exist.
    pub base: Option<String>,
    /// As it is today; `None`: it is gone.
    pub theirs: Option<String>,
    /// As the patch writes it; `None`: it removes it, or a part of it.
    pub yours: Option<String>,
    /// Where the patch names it; its head, for one it only relies on.
    pub pos: Pos,
    /// Whether the patch only reads it, and does not change it.
    pub relied: bool,
}

fn read(patch_text: &str) -> Result<Patch, Error> {
    syntax::parse_patch(&lexer::tokenize_in(patch_text, true)?)
}

/// What the patch was written against, by identity; `None` when it does not
/// say.
fn recorded(patch_text: &str) -> Result<Option<BTreeMap<String, String>>, Error> {
    let patch = read(patch_text)?;
    if !patch.ops.iter().any(|o| matches!(o, Op::Original(_))) {
        return Ok(None);
    }
    Ok(Some(cut::patch_decls(&super::blocks_under(
        patch_text,
        &["Written against:"],
    ))))
}

/// Whether the patch says what it was written against.
pub fn is_recorded(patch_text: &str) -> bool {
    matches!(recorded(patch_text), Ok(Some(_)))
}

/// Whether two texts are the same words, however they are laid out.
pub(crate) fn same_words(a: &str, b: &str) -> bool {
    let words = |t: &str| {
        let tokens = lexer::tokenize(t).ok()?;
        Some(tokens.into_iter().map(|t| t.tok).collect::<Vec<_>>())
    };
    a == b || matches!((words(a), words(b)), (Some(x), Some(y)) if x == y)
}

/// The qualified name of what a declaration declares.
pub(crate) fn element(d: &Decl) -> String {
    // Its parts are named after it, so its own name is the first.
    let names = super::locate::of(d).into_keys();
    names
        .into_iter()
        .next()
        .unwrap_or_else(|| "text maximum".into())
}

/// What a declaration declares, in words: `the class Order`.
pub(crate) fn what(d: &Decl) -> String {
    let kind = patch::kind(d);
    let kind = kind.split_once(' ').map_or(kind, |(_, k)| k);
    let words = |n: &syntax::Name| n.words.join(" ");
    match d {
        Decl::Rule { name, context, .. } => format!("the {kind} \"{name}\" of {}", context.text),
        Decl::Preference(p) => format!("the {kind} \"{}\" of {}", p.name, p.context.text),
        Decl::Requirement(r) => format!("the {kind} \"{}\"", r.name),
        Decl::Scenario(s) => format!("the {kind} \"{}\"", s.name),
        Decl::Examples(x) => format!("the {kind} of {}", x.of.words()),
        Decl::StateMachine { name, context, .. } => {
            format!("the {kind} {} of {}", name.text, context.text)
        }
        Decl::Derived { name, context, .. } => {
            format!("the {kind} {} of {}", words(name), context.text)
        }
        Decl::Operation { name, .. } => format!("the {kind} {}", words(name)),
        Decl::Query(q) => format!("the {kind} {}", words(&q.name)),
        Decl::Instance(i) => format!("the {kind} {}", i.name.text),
        Decl::Code { name, .. } => format!("the {kind}, {name}"),
        Decl::Right(r) => format!("a {kind} of {}", r.actor.text),
        Decl::TextMaximum { .. } => format!("the {kind}"),
        _ => format!("the {kind} {}", patch::top_name(d).unwrap_or_default()),
    }
}

/// The declarations of `doc` an operation names, and where it names them.
fn named(doc: &Document, op: &Op) -> Vec<(usize, Pos)> {
    let all = |keep: &dyn Fn(&Decl) -> bool, pos: Pos| -> Vec<(usize, Pos)> {
        let found = doc.decls.iter().enumerate().filter(|(_, d)| keep(d));
        found.map(|(i, _)| (i, pos)).collect()
    };
    match op {
        Op::Add(decls) | Op::Replace(decls) | Op::Change(decls) => decls
            .iter()
            .filter_map(|d| Some((patch::written_as(doc, d)?, patch::position(d))))
            .collect(),
        Op::RemoveElement(name) => all(
            &|d| {
                patch::top_name(d) == Some(&name.text)
                    || patch::belongs_to(d, &name.text)
                    || matches!(d, Decl::Instance(i) if i.name.text == name.text)
            },
            name.pos,
        ),
        Op::RemoveOperation(name) => all(
            &|d| matches!(d, Decl::Operation { name: n, .. } if n.words == name.words),
            name.pos,
        ),
        Op::RemoveQuery(name) => all(
            &|d| matches!(d, Decl::Query(q) if q.name.words == name.words),
            name.pos,
        ),
        Op::RemoveRequirement(name, pos) => all(
            &|d| matches!(d, Decl::Requirement(r) if r.name == *name),
            *pos,
        ),
        Op::RemoveExamples(of) => all(
            &|d| matches!(d, Decl::Examples(x) if x.of.words() == of.words()),
            of.pos(),
        ),
        Op::RemoveScenario(name, pos) => {
            all(&|d| matches!(d, Decl::Scenario(s) if s.name == *name), *pos)
        }
        Op::RemoveFromType { ty, items } => items
            .iter()
            .flat_map(|item| {
                let of = &ty.text;
                all(
                    &|d| match (item, d) {
                        (TypeItem::Attribute(_) | TypeItem::Literal(_), d) => {
                            patch::top_name(d) == Some(of)
                        }
                        (TypeItem::Rule(r, _), Decl::Rule { name, context, .. }) => {
                            name == r && context.text == *of
                        }
                        (TypeItem::Derived(n), Decl::Derived { name, context, .. }) => {
                            name.words == n.words && context.text == *of
                        }
                        (TypeItem::StateMachine(_), Decl::StateMachine { context, .. }) => {
                            context.text == *of
                        }
                        (TypeItem::Preference(n, _), Decl::Preference(p)) => {
                            p.name == *n && p.context.text == *of
                        }
                        _ => false,
                    },
                    ty.pos,
                )
            })
            .collect(),
        Op::RemoveFromMachine {
            machine, context, ..
        } => all(
            &|d| matches!(d, Decl::StateMachine { context: c, .. } if c.text == context.text),
            machine.pos,
        ),
        Op::RemoveFromInstance { instance, .. } => all(
            &|d| matches!(d, Decl::Instance(i) if i.name.text == instance.text),
            instance.pos,
        ),
        Op::Move { .. } | Op::Use(_) | Op::Original(_) => Vec::new(),
    }
}

/// The patch with what it was written against: the declarations of the
/// model `base`, as its author had read it, that its operations name, and
/// those it relies on, by identity (`merging::relied`): what it reads. A
/// patch that says so already, or that moves declarations, stays as it is.
pub fn with_original(
    base: &str,
    patch_text: &str,
    relied: &BTreeSet<String>,
) -> Result<String, Error> {
    let patch = read(patch_text)?;
    if patch
        .ops
        .iter()
        .any(|o| matches!(o, Op::Original(_) | Op::Move { .. }))
    {
        return Ok(patch_text.to_string());
    }
    let cut = Cut::of(base)?;
    let doc = syntax::parse(&lexer::tokenize(base)?)?;
    let patch = patch::own_names(&doc, &patch);
    let touched: BTreeSet<usize> = patch
        .ops
        .iter()
        .flat_map(|o| named(&doc, o))
        .map(|(i, _)| i)
        .chain((0..cut.decls.len()).filter(|i| relied.contains(&cut.decls[*i].1)))
        .collect();
    let mut out = format!("{}\n\n", patch_text.trim_end());
    if touched.is_empty() {
        out.push_str("Written against nothing it names.\n");
        return Ok(out);
    }
    out.push_str("Written against:");
    for i in touched {
        out.push('\n');
        for line in cut.decls[i].2.trim_end().lines() {
            if !line.trim().is_empty() {
                out.push_str("  ");
                out.push_str(line);
            }
            out.push('\n');
        }
    }
    Ok(out)
}

/// The patch without what it was written against.
pub fn without(patch_text: &str) -> Result<String, Error> {
    read(patch_text)?;
    let mut out = String::new();
    let mut inside = false;
    for line in patch_text.split_inclusive('\n') {
        if line.starts_with(|c: char| c.is_alphabetic()) {
            inside = line.starts_with("Written against");
        }
        if !inside {
            out.push_str(line);
        }
    }
    Ok(format!("{}\n", out.trim_end()))
}

/// The model as the author of the patch had read it, as far as the patch
/// says: the declarations it names as it recorded them, all others as they
/// are today. `None` when the patch does not say.
pub fn as_read(model_text: &str, patch_text: &str) -> Result<Option<String>, Error> {
    let Some(recorded) = recorded(patch_text)? else {
        return Ok(None);
    };
    let cut = Cut::of(model_text)?;
    let doc = syntax::parse(&lexer::tokenize(model_text)?)?;
    let patch = patch::own_names(&doc, &read(patch_text)?);
    let touched: BTreeSet<usize> = patch
        .ops
        .iter()
        .flat_map(|o| named(&doc, o))
        .map(|(i, _)| i)
        .collect();
    let mut blocks = vec![(cut.header.clone(), false)];
    let mut left = recorded;
    for (i, (_, key, text)) in cut.decls.iter().enumerate() {
        match left.remove(key) {
            Some(was) => {
                let gap = &text[text.trim_end().len()..];
                blocks.push((format!("{was}{gap}"), false));
            }
            // What the patch names and does not record did not exist.
            None if touched.contains(&i) => {}
            None => blocks.push((text.clone(), false)),
        }
    }
    blocks.extend(left.into_values().map(|t| (format!("{t}\n\n"), true)));
    Ok(Some(cut::joined(&blocks)))
}

/// What the patch names that is not today what its author had read; empty
/// when nothing is, or when the patch does not say what it was written
/// against.
pub fn changed_since(model_text: &str, patch_text: &str) -> Result<Vec<Since>, Error> {
    let Some(base) = as_read(model_text, patch_text)? else {
        return Ok(Vec::new());
    };
    let patch = read(patch_text)?;
    let yours = cut::patch_decls(&super::blocks_under(patch_text, &["Add:", "Replace:"]));
    let (was, now) = (Cut::of(&base)?, Cut::of(model_text)?);
    let mut out: Vec<Since> = Vec::new();
    let mut seen = BTreeSet::new();
    for (cut, text) in [(&was, base.as_str()), (&now, model_text)] {
        let doc = syntax::parse(&lexer::tokenize(text)?)?;
        let patch = patch::own_names(&doc, &patch);
        let adds = |o: &Op| matches!(o, Op::Add(_));
        let all = patch
            .ops
            .iter()
            .flat_map(|o| named(&doc, o).into_iter().map(move |n| (n, adds(o))));
        for ((i, pos), adds) in all {
            let (decl, key, _) = &cut.decls[i];
            if !seen.insert(key.clone()) {
                continue;
            }
            let of = |c: &Cut| c.by_key().get(key.as_str()).map(ToString::to_string);
            let (base, theirs) = (of(&was), of(&now));
            let same = match (&base, &theirs) {
                // What is added keeps what is there.
                (Some(_), Some(_)) if adds => true,
                (Some(a), Some(b)) => same_words(a, b),
                (a, b) => a.is_none() && b.is_none(),
            };
            if !same {
                out.push(Since {
                    yours: yours.get(key).cloned(),
                    element: element(decl),
                    what: what(decl),
                    base,
                    theirs,
                    pos,
                    relied: false,
                });
            }
        }
    }
    // What the patch relies on and does not name: recorded, and not so today.
    let recorded = recorded(patch_text)?.unwrap_or_default();
    let now_by = now.by_key();
    for (decl, key, text) in &was.decls {
        if !recorded.contains_key(key) || !seen.insert(key.clone()) {
            continue;
        }
        let theirs = now_by.get(key.as_str()).map(ToString::to_string);
        if theirs.as_ref().is_some_and(|t| same_words(t, text)) {
            continue;
        }
        out.push(Since {
            element: element(decl),
            what: what(decl),
            base: Some(text.trim_end().to_string()),
            theirs,
            yours: None,
            pos: patch.model.pos,
            relied: true,
        });
    }
    Ok(out)
}
