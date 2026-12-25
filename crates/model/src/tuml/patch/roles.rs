//! Patching actors and their rights (step 36): an actor is added, replaced
//! and removed by its name (`Remove Editor.` also removes its rights); a
//! right by its actor and what it is about (the class and the end, or the
//! query), so `Replace:` changes its actions.

use super::super::syntax::RightDecl;
use super::*;

fn same_right(a: &RightDecl, b: &RightDecl) -> bool {
    let words = |n: &Option<Name>| n.as_ref().map(|n| n.words.clone());
    a.actor.text == b.actor.text
        && a.class.as_ref().map(|c| &c.text) == b.class.as_ref().map(|c| &c.text)
        && words(&a.owner_end) == words(&b.owner_end)
        && words(&a.query) == words(&b.query)
}

fn find(doc: &Document, d: &Decl) -> Option<usize> {
    doc.decls.iter().position(|e| match (e, d) {
        (Decl::Actor(x), Decl::Actor(y)) => x.name.text == y.name.text,
        (Decl::Right(x), Decl::Right(y)) => same_right(x, y),
        _ => false,
    })
}

fn at(d: &Decl) -> (Pos, String) {
    match d {
        Decl::Actor(a) => (a.name.pos, format!("actor {}", a.name.text)),
        Decl::Right(r) => (r.actor.pos, format!("such right of {}", r.actor.text)),
        _ => unreachable!("an actor or a right"),
    }
}

/// `Add:` of an actor or a right: a new one.
pub(super) fn add(doc: &mut Document, d: &Decl) -> Result<(), Error> {
    let taken = match d {
        Decl::Actor(a) => find_top(doc, &a.name.text).is_some(),
        _ => find(doc, d).is_some(),
    };
    if taken {
        let (pos, what) = at(d);
        return Err(Error::at(
            pos,
            format!(
                "the model already has {}; use \"Replace:\" to change it",
                what.replace("such ", "this ")
            ),
        ));
    }
    doc.decls.push(d.clone());
    Ok(())
}

/// `Replace:` of an actor (by its name) or of a right (by its actor and
/// what it is about).
pub(super) fn replace(doc: &mut Document, d: &Decl) -> Result<(), Error> {
    match find(doc, d) {
        Some(i) => {
            doc.decls[i] = d.clone();
            Ok(())
        }
        None => {
            let (pos, what) = at(d);
            Err(Error::at(
                pos,
                format!("there is no {what} to replace; use \"Add:\""),
            ))
        }
    }
}

/// After `Remove NAME.`: the rights of the actor, or on the class, go too.
pub(super) fn removed(doc: &mut Document, name: &str) {
    doc.decls.retain(|d| match d {
        Decl::Right(r) => r.actor.text != name && r.class.as_ref().is_none_or(|c| c.text != name),
        _ => true,
    });
}
