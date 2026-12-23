//! The model as the gate, the generators and the interpreter read it:
//! formulas written with what the language has ([`crate::formulas`]), derived
//! values expanded where used ([`crate::derived`]) after measures with
//! decimals are made whole numbers ([`crate::decimals`]), calls of library
//! operations expanded into their cases ([`crate::invoke`]), then timed transitions
//! lowered to a counter and a `time passes` event ([`crate::time`]). The canonical
//! model keeps what was written; this form is computed, deterministically.

use crate::ir::Model;

/// The model with derived values, calls and conversions expanded and timed
/// transitions lowered.
pub fn lower(model: &Model) -> Model {
    crate::units::expand(&crate::invoke::expand(&for_gate(model)))
}

/// The model as the Lean gate reads it: like [`lower`], but with the calls
/// of library operations and the conversions of units kept, for the gate
/// checks them before expanding them itself (`lean/Qed/Calls.lean`,
/// `lean/Qed/Convert.lean`) exactly as [`lower`] does.
pub fn for_gate(model: &Model) -> Model {
    let model = crate::formulas::expand(model);
    crate::time::lower(&crate::derived::expand(&crate::decimals::lower(&model)))
}
