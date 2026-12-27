//! The model as the gate, the generators and the interpreter read it:
//! formulas written with what the language has ([`crate::formulas`]), derived
//! values expanded where used ([`crate::derived`]) after measures with
//! decimals are made whole numbers ([`crate::decimals`]), calls of library
//! operations expanded into their cases ([`crate::invoke`]), then timed transitions
//! lowered to a counter and a `time passes` event ([`crate::time`]) and
//! machines with states inside others made flat ([`crate::nested`]). The canonical
//! model keeps what was written; this form is computed, deterministically.

use crate::ir::Model;

/// The model with derived values, calls and conversions expanded, timed
/// transitions lowered and nested machines made flat.
pub fn lower(model: &Model) -> Model {
    let flat = crate::nested::flatten(&for_gate(model));
    crate::units::expand(&crate::invoke::expand(&flat))
}

/// The model as the Lean gate reads it: like [`lower`], but with nested
/// machines, the calls of library operations and the conversions of units
/// kept, for the gate checks them before lowering them itself
/// (`lean/Qed/Nested.lean`, `lean/Qed/Calls.lean`, `lean/Qed/Convert.lean`)
/// exactly as [`lower`] does.
pub fn for_gate(model: &Model) -> Model {
    let model = crate::formulas::expand(model);
    crate::time::lower(&crate::derived::expand(&crate::decimals::lower(&model)))
}
