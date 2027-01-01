//! Patching scenarios (step 65h): one is added, replaced and removed by its
//! name, whole: its steps mean something only together.

use super::super::syntax::ScenarioDecl;
use super::*;

fn find(doc: &Document, name: &str) -> Option<usize> {
    doc.decls
        .iter()
        .position(|d| matches!(d, Decl::Scenario(x) if x.name == name))
}

fn none(doc: &Document, name: &str, pos: Pos) -> Error {
    let names = doc.decls.iter().filter_map(|d| match d {
        Decl::Scenario(x) => Some(format!("\"{}\"", x.name)),
        _ => None,
    });
    Error::at(
        pos,
        format!(
            "there is no scenario \"{name}\" (scenarios: {})",
            list(names)
        ),
    )
}

/// `Add:` of a scenario: a new one.
pub(super) fn add(doc: &mut Document, s: &ScenarioDecl) -> Result<(), Error> {
    if find(doc, &s.name).is_some() {
        return Err(Error::at(
            s.name_pos,
            format!(
                "scenario \"{}\" already exists; use \"Replace:\" or choose another name",
                s.name
            ),
        ));
    }
    doc.decls.push(Decl::Scenario(Box::new(s.clone())));
    Ok(())
}

pub(super) fn replace(doc: &mut Document, s: &ScenarioDecl) -> Result<(), Error> {
    let i = find(doc, &s.name).ok_or_else(|| none(doc, &s.name, s.name_pos))?;
    doc.decls[i] = Decl::Scenario(Box::new(s.clone()));
    Ok(())
}

pub(super) fn remove(doc: &mut Document, name: &str, pos: Pos) -> Result<(), Error> {
    let i = find(doc, name).ok_or_else(|| none(doc, name, pos))?;
    doc.decls.remove(i);
    Ok(())
}
