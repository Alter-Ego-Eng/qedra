//! Patching instances (step 38a): `Add:` writes new instances, or values not
//! yet written of an instance that exists; `Change:` sets values of an
//! instance that exists, keeping the others; `Remove from Courtyard:`
//! removes values.

use super::*;
use crate::tuml::syntax::{InstanceDecl, Name};

/// The index of the instance named `instance`.
pub(super) fn find(doc: &Document, instance: &str) -> Option<usize> {
    doc.decls
        .iter()
        .position(|d| matches!(d, Decl::Instance(i) if i.name.text == instance))
}

/// `Add:` of an instance: a new one, or new values of one that exists.
pub(super) fn add(doc: &mut Document, new: &InstanceDecl, d: &Decl) -> Result<(), Error> {
    match find(doc, &new.name.text) {
        None => doc.decls.push(d.clone()),
        Some(i) => {
            let Decl::Instance(old) = &mut doc.decls[i] else {
                unreachable!("found an instance")
            };
            if old.class.text != new.class.text {
                return Err(Error::at(
                    new.class.pos,
                    format!(
                        "{} is a {}, not a {}",
                        new.name.text, old.class.text, new.class.text
                    ),
                ));
            }
            for slot in &new.slots {
                if old.slots.iter().any(|s| s.name.words == slot.name.words) {
                    return Err(Error::at(
                        slot.name.pos,
                        format!(
                            "the {} of {} is already written; use \"Replace:\" to change it",
                            slot.name.words.join(" "),
                            new.name.text
                        ),
                    ));
                }
                old.slots.push(slot.clone());
            }
            if new.description.is_some() {
                old.description = new.description.clone();
            }
        }
    }
    Ok(())
}

/// The instance named `name`, or where to add it.
fn existing<'d>(doc: &'d mut Document, name: &Ident) -> Result<&'d mut InstanceDecl, Error> {
    let Some(i) = find(doc, &name.text) else {
        return Err(Error::at(
            name.pos,
            format!(
                "there is no instance {}; use \"Add:\" to write a new one",
                name.text
            ),
        ));
    };
    let Decl::Instance(old) = &mut doc.decls[i] else {
        unreachable!("found an instance")
    };
    Ok(old)
}

/// `Change:` of an instance that exists: each value or link listed
/// replaces the one written, or is added after the others; the values not
/// listed are kept.
pub(super) fn change(doc: &mut Document, new: &InstanceDecl) -> Result<(), Error> {
    let old = existing(doc, &new.name)?;
    if old.class.text != new.class.text {
        return Err(Error::at(
            new.class.pos,
            format!(
                "{} is a {}, not a {}",
                new.name.text, old.class.text, new.class.text
            ),
        ));
    }
    for slot in &new.slots {
        match old
            .slots
            .iter_mut()
            .find(|s| s.name.words == slot.name.words)
        {
            Some(s) => s.values = slot.values.clone(),
            None => old.slots.push(slot.clone()),
        }
    }
    if new.description.is_some() {
        old.description = new.description.clone();
    }
    Ok(())
}

/// `Remove from Courtyard:`: values or links of an instance, which must be
/// written.
pub(super) fn remove_slots(doc: &mut Document, name: &Ident, slots: &[Name]) -> Result<(), Error> {
    let old = existing(doc, name)?;
    for slot in slots {
        let Some(k) = old.slots.iter().position(|s| s.name.words == slot.words) else {
            return Err(Error::at(
                slot.pos,
                format!("{} has no {} written", name.text, slot.words.join(" ")),
            ));
        };
        old.slots.remove(k);
    }
    Ok(())
}
