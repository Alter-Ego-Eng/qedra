//! Whether the values of a column fit another one: its type, its checks.

use qed_model::sql::{Check, ColumnDefinition};

use crate::quote;

pub(super) fn stored_values(c: &ColumnDefinition) -> &[String] {
    (c.checks.iter())
        .find_map(|x| match x {
            Check::ValuesCheck { values, .. } | Check::ArrayValuesCheck { values, .. } => {
                Some(values.as_slice())
            }
            _ => None,
        })
        .unwrap_or_default()
}

/// Whether every row that met the old checks of a column meets this one.
pub(super) fn holds_already(old: &[Check], new: &Check) -> bool {
    old.iter().any(|o| implies(o, new))
}

fn implies(old: &Check, new: &Check) -> bool {
    match (old, new) {
        (a, b) if a == b => true,
        (Check::ValuesCheck { values: a, .. }, Check::ValuesCheck { values: b, .. })
        | (Check::ArrayValuesCheck { values: a, .. }, Check::ArrayValuesCheck { values: b, .. }) => {
            a.iter().all(|x| b.contains(x))
        }
        (Check::CardinalityCheck { limit: a, .. }, Check::CardinalityCheck { limit: b, .. }) => {
            a <= b
        }
        (Check::FewestCheck { minimum: a, .. }, Check::FewestCheck { minimum: b, .. })
        | (Check::LengthCheck { minimum: a, .. }, Check::LengthCheck { minimum: b, .. }) => a >= b,
        (
            Check::RangeCheck {
                minimum: a,
                maximum: x,
                minimum_excluded: ae,
                maximum_excluded: xe,
                ..
            },
            Check::RangeCheck {
                minimum: b,
                maximum: y,
                minimum_excluded: be,
                maximum_excluded: ye,
                ..
            },
        )
        | (
            Check::ArrayRangeCheck {
                minimum: a,
                maximum: x,
                minimum_excluded: ae,
                maximum_excluded: xe,
                ..
            },
            Check::ArrayRangeCheck {
                minimum: b,
                maximum: y,
                minimum_excluded: be,
                maximum_excluded: ye,
                ..
            },
        ) => (b.is_none() || below(b, a, *be && !ae)) && (y.is_none() || below(x, y, *ye && !xe)),
        _ => false,
    }
}

/// Whether one bound is below the other, or the same and the new one does not
/// leave out a value (`stricter`) that the old one allowed.
fn below(low: &Option<String>, high: &Option<String>, stricter: bool) -> bool {
    let (Some(a), Some(b)) = (low, high) else {
        return false;
    };
    // Two that are written alike are the same; others that are too near to be
    // told apart are taken as narrower.
    match (a.parse::<f64>(), b.parse::<f64>()) {
        _ if a == b => !stricter,
        (Ok(a), Ok(b)) => a < b,
        _ => false,
    }
}

pub(super) fn typed(c: &ColumnDefinition) -> String {
    let length = c.length.map(|n| format!("({n})")).unwrap_or_default();
    let array = if c.array { "[]" } else { "" };
    format!("{}{length}{array}", c.type_name)
}

pub(super) fn is_text(c: &ColumnDefinition) -> bool {
    matches!(c.type_name.as_str(), "text" | "varchar")
}

/// Whether every value of the one is a value of the other.
pub(super) fn fits(a: &ColumnDefinition, b: &ColumnDefinition) -> bool {
    let longer = match (a.length, b.length) {
        (_, None) => true,
        (None, Some(_)) => false,
        (Some(x), Some(y)) => x <= y,
    };
    match is_text(b) {
        true => longer && (is_text(a) || b.length.is_none()),
        false => a.type_name == b.type_name || b.type_name == "numeric",
    }
}

/// How each value becomes one of the other type, as SQL writes it, `None` when
/// PostgreSQL assigns it: always so that a value that does not fit is
/// refused, never cut or rounded. An error: nothing does that.
pub(super) fn converted(a: &ColumnDefinition, b: &ColumnDefinition) -> Result<Option<String>, ()> {
    let c = quote(&a.name);
    let (x, y) = (a.type_name.as_str(), b.type_name.as_str());
    if a.array != b.array {
        return match b.array && (x == y || is_text(a) && is_text(b)) {
            true => Ok(Some(format!(
                "CASE WHEN {c} IS NULL THEN '{{}}' ELSE ARRAY[{c}] END"
            ))),
            false => Err(()),
        };
    }
    if x == y || is_text(a) && is_text(b) {
        return Ok(None);
    }
    match (x, y) {
        ("bigint", "numeric") => Ok(None),
        _ if a.array || x == "jsonb" || y == "jsonb" => Err(()),
        (_, "text" | "varchar") => Ok(Some(format!("{c}::text"))),
        ("numeric", "bigint") => Ok(Some(format!("trim_scale({c})::text::bigint"))),
        ("text" | "varchar", "bigint" | "numeric" | "uuid") => Ok(Some(format!("{c}::text::{y}"))),
        _ => Err(()),
    }
}
