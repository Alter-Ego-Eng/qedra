//! Patching examples (step 65k): those of one operation, or of one kind of
//! text, are one element, added, replaced and removed whole.

use super::super::syntax::{ExamplesDecl, ExamplesOf};
use super::*;

fn find(doc: &Document, of: &ExamplesOf) -> Option<usize> {
    let key = of.words();
    doc.decls
        .iter()
        .position(|d| matches!(d, Decl::Examples(x) if x.of.words() == key))
}

fn none(doc: &Document, of: &ExamplesOf) -> Error {
    let all = doc.decls.iter().filter_map(|d| match d {
        Decl::Examples(x) => Some(x.of.words()),
        _ => None,
    });
    let said = of.words();
    Error::at(
        of.pos(),
        format!(
            "there are no examples of {said} (there are of: {})",
            list(all)
        ),
    )
}

/// `Add:` of examples: the first of their operation or kind.
pub(super) fn add(doc: &mut Document, x: &ExamplesDecl) -> Result<(), Error> {
    if find(doc, &x.of).is_some() {
        return Err(Error::at(
            x.of.pos(),
            format!(
                "there are examples of {} already: use \"Replace:\" with all of them",
                x.of.words()
            ),
        ));
    }
    doc.decls.push(Decl::Examples(Box::new(x.clone())));
    Ok(())
}

pub(super) fn replace(doc: &mut Document, x: &ExamplesDecl) -> Result<(), Error> {
    let i = find(doc, &x.of).ok_or_else(|| none(doc, &x.of))?;
    doc.decls[i] = Decl::Examples(Box::new(x.clone()));
    Ok(())
}

pub(super) fn remove(doc: &mut Document, of: &ExamplesOf) -> Result<(), Error> {
    let i = find(doc, of).ok_or_else(|| none(doc, of))?;
    doc.decls.remove(i);
    Ok(())
}
