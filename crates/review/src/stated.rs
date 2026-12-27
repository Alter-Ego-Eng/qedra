//! What a model says of one thing, in its words and as data (`Stated` of
//! `model/self/library.tuml`): a value, a bound, a length, how many there are.

use qed_model::comparisons::opposite;
use qed_model::ir::{Attribute, Expr, Multiplicity, Range, Sensitivity, TypeRef, UnaryOp, Unit};
use qed_model::library::{Relation, Stated, Strictness};
use qed_model::tuml;
use qed_model::tuml::names::{last_segment, words};

/// A value alone, or as something other than a comparison says it.
pub fn stated(text: impl Into<String>, value: Option<String>) -> Stated {
    Stated {
        text: text.into(),
        subject: None,
        feature: None,
        relation: None,
        value,
        unit: None,
    }
}

/// `text` as the value it is.
pub fn said(text: impl Into<String>) -> Stated {
    let text = text.into();
    stated(text.clone(), Some(text))
}

/// An identifier as a model writes the name it is of.
pub fn called(id: &str) -> String {
    let last = last_segment(id);
    if last.starts_with(char::is_uppercase) {
        last.to_string()
    } else {
        words(last)
    }
}

/// A value in digits, or as it is; a computation in the words of the model.
pub fn value(e: &Expr) -> String {
    match e {
        Expr::IntLit { value } => value.to_string(),
        Expr::DecimalLit { value } => value.to_string(),
        Expr::StringLit { value } => value.clone(),
        Expr::BoolLit { value } => value.to_string(),
        Expr::EnumLit { literal } => last_segment(literal).to_string(),
        Expr::Convert {
            value: v,
            factor: 1,
            ..
        } if is_number(v) => value(v),
        Expr::Unary {
            op: UnaryOp::Neg,
            operand,
        } if is_number(operand) => format!("-{}", value(operand)),
        e => text_of(e),
    }
}

pub fn is_number(e: &Expr) -> bool {
    matches!(e, Expr::IntLit { .. } | Expr::DecimalLit { .. })
}

pub fn text_of(e: &Expr) -> String {
    tuml::value_text(e)
        .or_else(|_| tuml::condition_text(e))
        .unwrap_or_else(|e| e.message)
}

/// The element a value is read from as it is.
pub fn feature(e: &Expr) -> Option<String> {
    match e {
        Expr::Formula { body } => feature(body),
        Expr::AttrRef { attr: id }
        | Expr::Member { attr: id, .. }
        | Expr::DerivedRef { derived: id }
        | Expr::Linked { end: id }
        | Expr::LinkedFrom { end: id, .. } => Some(id.clone()),
        _ => None,
    }
}

/// `text` (`-4.50`) as a count that compares with others.
pub fn count(text: &str) -> Option<i64> {
    let (sign, digits) = match text.strip_prefix('-') {
        Some(d) => (-1, d),
        None => (1, text),
    };
    qed_model::decimals::count(digits, 9).map(|n| sign * n)
}

/// What a bound that becomes another does to what passes.
pub fn effect(before: &Stated, after: &Stated) -> Option<Strictness> {
    use Relation::{AtLeast, AtMost, Equal, Less, More};
    if before.subject != after.subject || before.unit != after.unit {
        return None;
    }
    let (rb, ra) = (before.relation.clone()?, after.relation.clone()?);
    let (vb, va) = (before.value.as_deref()?, after.value.as_deref()?);
    if vb == va && ra == opposite(rb.clone()) {
        return Some(Strictness::Opposite);
    }
    let tighter = |yes| {
        Some(if yes {
            Strictness::Stricter
        } else {
            Strictness::Looser
        })
    };
    if vb == va {
        return match (rb, ra) {
            (AtLeast, More) | (AtMost, Less) | (AtLeast | AtMost, Equal) => tighter(true),
            (More, AtLeast) | (Less, AtMost) | (Equal, AtLeast | AtMost) => tighter(false),
            _ => None,
        };
    }
    let (b, a) = (count(vb)?, count(va)?);
    match (rb, ra) {
        (AtLeast | More, AtLeast | More) => tighter(a > b),
        (AtMost | Less, AtMost | Less) => tighter(a < b),
        _ => None,
    }
}

/// The fewest and the most values of a list, as what they ask of its number.
pub fn numbers(m: &Multiplicity, name: &str, feature: &str) -> [Option<Stated>; 2] {
    let of = |relation, phrase: &str, n: i64| Stated {
        text: format!("{phrase} {n}"),
        subject: Some(format!("the number of the {name}")),
        feature: Some(feature.to_string()),
        relation: Some(relation),
        value: Some(n.to_string()),
        unit: None,
    };
    [
        (m.lower > 0).then(|| of(Relation::AtLeast, "at least", m.lower)),
        m.upper.map(|n| of(Relation::AtMost, "at most", n)),
    ]
}

/// How many values there may be, in words.
pub fn quantity(m: &Multiplicity) -> Stated {
    said(match (m.lower, m.upper) {
        (0, Some(1)) => "optional".to_string(),
        (1, Some(1)) => "required".into(),
        (0, None) => "any number".into(),
        (n, None) => format!("at least {n}"),
        (0, Some(m)) => format!("at most {m}"),
        (n, Some(m)) => format!("from {n} to {m}"),
    })
}

pub fn quantities(b: &Multiplicity, a: &Multiplicity) -> Option<Strictness> {
    let most = |m: &Multiplicity| m.upper.unwrap_or(i64::MAX);
    let (up, down) = (
        a.lower > b.lower || most(a) < most(b),
        a.lower < b.lower || most(a) > most(b),
    );
    match (up, down) {
        (true, false) => Some(Strictness::Stricter),
        (false, true) => Some(Strictness::Looser),
        _ => None,
    }
}

pub fn protection(s: &Sensitivity) -> Stated {
    said(match s {
        Sensitivity::Personal => "personal data",
        Sensitivity::Secret => "secret",
    })
}

/// The type of an attribute without what is told apart from it: how many
/// values, their range, unit and length.
pub fn type_words(a: &Attribute) -> Option<Stated> {
    let mut bare = a.clone();
    bare.multiplicity = Multiplicity {
        lower: 1,
        upper: Some(1),
    };
    (bare.range, bare.unit, bare.decimals) = (None, None, None);
    (bare.length, bare.minimum_length, bare.sensitivity) = (None, None, None);
    (bare.initial, bare.creator) = (None, false);
    if let Some(k) = &mut bare.named_kind {
        (k.own_length, k.own_minimum, k.own_mark) = (false, false, false);
    }
    Some(match tuml::attribute_type(&bare) {
        Ok(t) => said(t),
        Err(_) => said(match &a.r#type {
            TypeRef::EnumTypeRef { target } | TypeRef::ClassTypeRef { target } => called(target),
            TypeRef::PrimTypeRef { prim } => format!("{prim:?}").to_lowercase(),
        }),
    })
}

/// The lower and the upper bound of a range, as what they ask of `subject`.
pub fn bounds(a: &Attribute) -> [Option<Stated>; 2] {
    let Some(r) = &a.range else {
        return [None, None];
    };
    bounds_of(r, &words(&a.name), Some(&a.id), a.decimals, a.unit.as_ref())
}

pub fn bounds_of(
    r: &Range,
    name: &str,
    feature: Option<&str>,
    resolution: Option<i64>,
    unit: Option<&Unit>,
) -> [Option<Stated>; 2] {
    let of = |relation, count: i64| {
        let value = r.number(count, resolution);
        let phrase = match relation {
            Relation::More => "greater than",
            Relation::AtLeast => "at least",
            Relation::Less => "less than",
            _ => "at most",
        };
        Stated {
            text: format!("{phrase} {}", value.replacen('-', "negative ", 1)),
            subject: Some(format!("the {name}")),
            feature: feature.map(str::to_string),
            relation: Some(relation),
            value: Some(value),
            unit: unit.map(|u| u.name.clone()),
        }
    };
    let low = match r.min_excluded {
        true => Relation::More,
        false => Relation::AtLeast,
    };
    let high = match r.max_excluded {
        true => Relation::Less,
        false => Relation::AtMost,
    };
    [
        r.has_min().then(|| of(low, r.min)),
        r.has_max().then(|| of(high, r.max)),
    ]
}

/// A length of a text, which must be so many characters.
pub fn length(relation: Relation, n: Option<i64>) -> Option<Stated> {
    let n = n?;
    let phrase = match relation {
        Relation::AtLeast => "at least",
        _ => "at most",
    };
    Some(Stated {
        text: format!("{phrase} {n} characters"),
        subject: Some("the length".into()),
        relation: Some(relation),
        unit: Some("characters".into()),
        ..stated("", Some(n.to_string()))
    })
}
