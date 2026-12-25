//! Ranges in Rust: the range of an attribute or parameter as a Rust
//! range or comparisons, and its message in the model's words.

use qed_cartridge_api::rust_layout::Doc;
use qed_model::ir::{PrimType, Range, TypeRef};

use super::tuml_words;

/// `(0..=1200)`, the Rust form of a range; a decimal's bounds are
/// `Decimal`s, exact (`Decimal::new(5, 2)` is 0.05).
fn range_expr(r: &Range, ty: &TypeRef) -> String {
    if matches!(
        ty,
        TypeRef::PrimTypeRef {
            prim: PrimType::Decimal
        }
    ) {
        let k = r.decimals.unwrap_or(0);
        format!(
            "(Decimal::new({}, {k})..=Decimal::new({}, {k}))",
            r.min, r.max
        )
    } else {
        format!("({}..={})", r.min, r.max)
    }
}

/// The condition that a value lies outside a range: `!(0..=1200).contains(
/// REFERENCE)`, or, when a decimal's range excludes a bound or has one
/// only, comparisons of the `value` with its bounds (`x <= Decimal::new(0,
/// 0) || x > Decimal::new(1, 0)`, `x < Decimal::new(0, 0)`).
pub(crate) fn outside(r: &Range, ty: &TypeRef, reference: &str, value: &str) -> Doc {
    if !r.min_excluded && !r.max_excluded && r.unbounded.is_none() {
        let range = Doc::atom(range_expr(r, ty));
        return Doc::wrap(
            "!",
            range.method("contains", vec![Doc::atom(reference)]),
            "",
        );
    }
    let k = r.decimals.unwrap_or(0);
    let bound = |n: i64| {
        Doc::call(
            "Decimal::new",
            vec![Doc::atom(n.to_string()), Doc::atom(k.to_string())],
        )
    };
    let low = if r.min_excluded { "<=" } else { "<" };
    let high = if r.max_excluded { ">=" } else { ">" };
    let low = Doc::binary(low, Doc::atom(value), bound(r.min));
    let high = Doc::binary(high, Doc::atom(value), bound(r.max));
    match (r.has_min(), r.has_max()) {
        (true, false) => low,
        (false, true) => high,
        _ => Doc::binary("||", low, high),
    }
}

/// The message of a value outside its range, the range as the model
/// writes it (`from negative 40 to 85`, `greater than 0 and at most 1`).
pub(crate) fn range_message(name: &str, r: &Range) -> String {
    format!("the {} must be {}", tuml_words(name), r.text(None))
}
