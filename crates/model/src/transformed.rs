//! What a transformation compiled to Rust calls (step 56a): the self
//! cartridge compiles a transformation written in qed
//! (`model/transformations/`) into Rust over the metamodels' own types,
//! with the values of the interpreter (`qed_transform`): nothing, a truth
//! value, a number, a text, an object of a source, an object made, or a
//! list. Each helper here does what the interpreter does with them, so
//! that the two make the same output.

use std::borrow::Cow;

use crate::naming;
use crate::transformation::Naming;

/// A value of a compiled transformation: `O` the objects of its sources
/// (references into the input), `M` the objects it makes.
#[derive(Debug, Clone, PartialEq)]
pub enum Val<'a, O, M> {
    Null,
    Bool(bool),
    Int(i64),
    Text(Cow<'a, str>),
    Obj(O),
    /// Boxed: an object made can be large, and every value moves.
    Made(Box<M>),
    List(Vec<Val<'a, O, M>>),
}

pub type Out<'a, O, M> = Result<Val<'a, O, M>, String>;

impl<'a, O, M> Val<'a, O, M> {
    /// The kind of value, in words, for messages.
    pub fn shape(&self) -> &'static str {
        match self {
            Val::Null => "nothing",
            Val::Bool(_) => "a truth value",
            Val::Int(_) => "a number",
            Val::Text(_) => "a text",
            Val::Obj(_) | Val::Made(_) => "an object",
            Val::List(_) => "a list",
        }
    }

    pub fn text(s: &'a str) -> Self {
        Val::Text(Cow::Borrowed(s))
    }

    /// An optional value of the input.
    pub fn opt<T: ?Sized>(x: Option<&'a T>, f: impl FnOnce(&'a T) -> Self) -> Self {
        x.map_or(Val::Null, f)
    }

    /// A condition's value.
    pub fn truth(self) -> Result<bool, String> {
        match self {
            Val::Bool(b) => Ok(b),
            v => Err(format!("expected a condition, found {}", v.shape())),
        }
    }

    /// The elements of a list.
    pub fn items(self, what: &str) -> Result<Vec<Self>, String> {
        match self {
            Val::List(xs) => Ok(xs),
            v => Err(format!("{what} needs a list, found {}", v.shape())),
        }
    }

    /// The elements `for each` walks: a list's, none for nothing, one
    /// value as itself.
    pub fn each(self) -> Vec<Self> {
        match self {
            Val::List(xs) => xs,
            Val::Null => Vec::new(),
            one => vec![one],
        }
    }

    /// Whether a value is there: not nothing, and not an empty list.
    pub fn present(&self) -> bool {
        match self {
            Val::Null => false,
            Val::List(xs) => !xs.is_empty(),
            _ => true,
        }
    }

    pub fn int(self, what: &str) -> Result<i64, String> {
        match self {
            Val::Int(n) => Ok(n),
            v => Err(format!("{what} needs a number, found {}", v.shape())),
        }
    }
}

impl<'a, O: PartialEq, M: PartialEq> Val<'a, O, M> {
    /// `the distinct …`: the first of equal values.
    pub fn distinct(self) -> Self {
        match self {
            Val::List(items) => {
                let mut out: Vec<Self> = Vec::new();
                for i in items {
                    if !out.contains(&i) {
                        out.push(i);
                    }
                }
                Val::List(out)
            }
            v => v,
        }
    }

    /// `the part of L before X`.
    pub fn before(self, item: &Self) -> Out<'a, O, M> {
        let items = self.items("\"the part of … before\"")?;
        let Some(k) = items.iter().position(|i| i == item) else {
            return Err(format!(
                "\"the part of … before\" a value that is not in the list, {}",
                item.shape()
            ));
        };
        Ok(Val::List(items.into_iter().take(k).collect()))
    }
}

/// `the last of …` of a list (an object's `last` is read by the caller).
pub fn last<'a, O, M>(list: Vec<Val<'a, O, M>>) -> Out<'a, O, M> {
    let mut list = list;
    list.pop()
        .ok_or_else(|| "\"the last of\" an empty list".to_string())
}

/// `the first of …` of a list.
pub fn first<'a, O, M>(list: Vec<Val<'a, O, M>>) -> Out<'a, O, M> {
    list.into_iter()
        .next()
        .ok_or_else(|| "\"the first of\" an empty list".to_string())
}

/// `the number of …`.
pub fn count<'a, O, M>(v: Val<'a, O, M>) -> Out<'a, O, M> {
    match v {
        Val::List(items) => Ok(Val::Int(items.len() as i64)),
        Val::Null => Ok(Val::Int(0)),
        other => Err(format!(
            "\"the number of\" needs a list, found {}",
            other.shape()
        )),
    }
}

/// `A minus B`.
pub fn difference<'a, O, M>(a: Val<'a, O, M>, b: Val<'a, O, M>) -> Out<'a, O, M> {
    match (a, b) {
        (Val::Int(a), Val::Int(b)) => a
            .checked_sub(b)
            .map(Val::Int)
            .ok_or_else(|| format!("{a} minus {b} is outside the integers")),
        (a, b) => Err(format!(
            "\"minus\" needs two integers, found {} and {}",
            a.shape(),
            b.shape()
        )),
    }
}

/// `negative …`.
pub fn opposite<'a, O, M>(a: Val<'a, O, M>) -> Out<'a, O, M> {
    Ok(Val::Int(-a.int("\"negative\"")?))
}

/// An ordering of two numbers.
pub fn ordered<O, M>(
    l: &Val<'_, O, M>,
    r: &Val<'_, O, M>,
    f: impl FnOnce(i64, i64) -> bool,
) -> Result<bool, String> {
    match (l, r) {
        (Val::Int(a), Val::Int(b)) => Ok(f(*a, *b)),
        _ => Err(format!(
            "only numbers are ordered: found {} and {}",
            l.shape(),
            r.shape()
        )),
    }
}

/// `sorted by`: stable, by texts or numbers.
pub fn sort<'a, O, M>(keyed: Vec<(Val<'a, O, M>, Val<'a, O, M>)>) -> Out<'a, O, M> {
    let mut keyed = keyed;
    let mut bad = None;
    keyed.sort_by(|(a, _), (b, _)| match (a, b) {
        (Val::Text(a), Val::Text(b)) => a.cmp(b),
        (Val::Int(a), Val::Int(b)) => a.cmp(b),
        (a, _) => {
            bad.get_or_insert(a.shape());
            std::cmp::Ordering::Equal
        }
    });
    if let Some(b) = bad {
        return Err(format!(
            "\"sorted by\" needs texts or numbers to compare, found {b}"
        ));
    }
    Ok(Val::List(keyed.into_iter().map(|(_, i)| i).collect()))
}

/// `A followed by B`: texts (and numbers among texts) joined into one
/// text; otherwise a list, where a list adds its elements, nothing adds
/// none, and adjacent texts among lists are one element. `grouped` says
/// which parts were joins in parentheses: among lists, such a text is one
/// element.
pub fn join<'a, O, M>(parts: Vec<Val<'a, O, M>>, grouped: &[bool]) -> Out<'a, O, M> {
    let mut parts = parts;
    if parts.iter().any(|v| matches!(v, Val::List(_))) {
        for (g, v) in grouped.iter().zip(parts.iter_mut()) {
            if *g && matches!(v, Val::Text(_)) {
                *v = Val::List(vec![std::mem::replace(v, Val::Null)]);
            }
        }
    }
    let texts = parts.iter().any(|p| matches!(p, Val::Text(_)))
        && parts
            .iter()
            .all(|p| matches!(p, Val::Text(_) | Val::Int(_) | Val::Null));
    let list = parts.iter().any(|p| matches!(p, Val::List(_)));
    if texts {
        let mut out = String::new();
        for p in parts {
            match p {
                Val::Text(t) => out.push_str(&t),
                Val::Int(n) => out.push_str(&n.to_string()),
                _ => {}
            }
        }
        return Ok(Val::Text(Cow::Owned(out)));
    }
    let mut out = Vec::new();
    let mut text: Option<String> = None;
    for p in parts {
        match p {
            Val::Text(t) if list => text.get_or_insert_with(String::new).push_str(&t),
            Val::Int(n) if list => text
                .get_or_insert_with(String::new)
                .push_str(&n.to_string()),
            Val::Null => {}
            Val::Text(_) | Val::Int(_) | Val::Bool(_) => {
                return Err(format!(
                    "\"followed by\" joins texts, or lists and objects, not {} with them",
                    p.shape()
                ));
            }
            x => {
                out.extend(text.take().map(|t| Val::Text(Cow::Owned(t))));
                match x {
                    Val::List(xs) => out.extend(xs),
                    x => out.push(x),
                }
            }
        }
    }
    out.extend(text.map(|t| Val::Text(Cow::Owned(t))));
    Ok(Val::List(out))
}

/// `the snake case of …` and the other naming conventions.
pub fn named<'a, O, M>(convention: &Naming, value: Val<'a, O, M>) -> Out<'a, O, M> {
    Ok(match value {
        Val::Text(t) => Val::Text(Cow::Owned(match convention {
            Naming::SnakeCase => naming::snake(&t),
            Naming::KebabCase => naming::kebab(&t),
            Naming::CamelCase => naming::camel(&t),
            Naming::ConstantCase => naming::constant(&t),
            Naming::Words => naming::words(&t),
            Naming::Plural => naming::plural(&t),
            Naming::Article => naming::article(&t, false).to_string(),
            Naming::CapitalArticle => naming::article(&t, true).to_string(),
            Naming::FirstLine => naming::first_line(&t).to_string(),
            Naming::SingleLine => naming::single_line(&t),
            Naming::SentenceCase => naming::sentence_case(&t),
            Naming::Phrase => naming::phrase(&t),
            Naming::PascalCase => naming::pascal(&t),
        })),
        Val::Null => Val::Null,
        other => {
            return Err(format!(
                "a naming convention needs a text, found {}",
                other.shape()
            ));
        }
    })
}

/// `the decimal of … with decimals …`.
pub fn decimal<'a, O, M>(count: Val<'a, O, M>, decimals: Val<'a, O, M>) -> Out<'a, O, M> {
    Ok(match (count, decimals) {
        (Val::Null, _) => Val::Null,
        (Val::Int(n), Val::Int(d)) if (0..=18).contains(&d) => {
            Val::Text(Cow::Owned(crate::decimals::text(n, d as u32)))
        }
        (n, d) => {
            return Err(format!(
                "\"the decimal of\" needs a number with decimals from 0 to 18, found {} with {}",
                n.shape(),
                d.shape()
            ));
        }
    })
}

/// The most numbers a transformation counts: what a target unrolls is far
/// fewer, and a bound taken from a model's range may be billions.
const MOST_NUMBERS: i64 = 65_536;

/// `the numbers from LOW to HIGH`: both included, none when the last is the
/// smaller.
pub fn numbers(low: i64, high: i64) -> Result<std::ops::RangeInclusive<i64>, String> {
    if i128::from(high) - i128::from(low) >= i128::from(MOST_NUMBERS) {
        return Err(format!(
            "\"the numbers from {low} to {high}\" are more than {MOST_NUMBERS}"
        ));
    }
    Ok(low..=high)
}

/// Said of a bound that is no whole number.
pub fn not_a_bound(shape: &str) -> String {
    format!("\"the numbers from … to …\" go from a whole number to another, found {shape}")
}

/// [`numbers`] of two values.
pub fn numbers_from<'a, O, M>(low: Val<'a, O, M>, high: Val<'a, O, M>) -> Out<'a, O, M> {
    match (low, high) {
        (Val::Int(low), Val::Int(high)) => {
            Ok(Val::List(numbers(low, high)?.map(Val::Int).collect()))
        }
        (Val::Int(_), other) | (other, _) => Err(not_a_bound(other.shape())),
    }
}

/// `the concatenation of …`.
pub fn concatenation<'a, O, M>(list: Val<'a, O, M>) -> Out<'a, O, M> {
    match list {
        Val::List(items) => {
            let mut out = String::new();
            for i in items {
                match i {
                    Val::Text(t) => out.push_str(&t),
                    Val::Int(n) => out.push_str(&n.to_string()),
                    Val::Null => {}
                    other => {
                        return Err(format!(
                            "\"the concatenation of\" joins texts, found {}",
                            other.shape()
                        ));
                    }
                }
            }
            Ok(Val::Text(Cow::Owned(out)))
        }
        Val::Null => Ok(Val::Text(Cow::Borrowed(""))),
        Val::Text(t) => Ok(Val::Text(t)),
        other => Err(format!(
            "\"the concatenation of\" needs a list of texts, found {}",
            other.shape()
        )),
    }
}

/// `… indented by N`.
pub fn indented<'a, O, M>(text: Val<'a, O, M>, by: i64) -> Out<'a, O, M> {
    match text {
        Val::Text(t) => {
            let pad = " ".repeat(usize::try_from(by).unwrap_or(0));
            let lines: Vec<String> = t
                .lines()
                .map(|l| format!("{pad}{}", l.trim_end()))
                .collect();
            Ok(Val::Text(Cow::Owned(lines.join("\n"))))
        }
        Val::Null => Ok(Val::Null),
        other => Err(format!(
            "\"indented by\" needs a text, found {}",
            other.shape()
        )),
    }
}

/// A value stored in a text attribute: a text, or a number in digits.
pub fn to_text<O, M>(v: Val<'_, O, M>) -> Result<String, String> {
    match v {
        Val::Text(t) => Ok(t.into_owned()),
        Val::Int(n) => Ok(n.to_string()),
        v => Err(format!("{} does not fit", v.shape())),
    }
}

/// A value stored in an attribute of a value of the model's own: a text.
pub fn to_word<O, M>(v: Val<'_, O, M>) -> Result<String, String> {
    match v {
        Val::Text(t) => Ok(t.into_owned()),
        v => Err(format!("{} does not fit", v.shape())),
    }
}

pub fn to_bool<O, M>(v: Val<'_, O, M>) -> Result<bool, String> {
    match v {
        Val::Bool(b) => Ok(b),
        v => Err(format!("{} does not fit", v.shape())),
    }
}

pub fn to_int<O, M>(v: Val<'_, O, M>) -> Result<i64, String> {
    match v {
        Val::Int(n) => Ok(n),
        v => Err(format!("{} does not fit", v.shape())),
    }
}

/// An optional attribute: nothing is none.
pub fn optional<'a, O, M, T>(
    v: Val<'a, O, M>,
    f: impl FnOnce(Val<'a, O, M>) -> Result<T, String>,
) -> Result<Option<T>, String> {
    match v {
        Val::Null => Ok(None),
        v => f(v).map(Some),
    }
}

/// A required attribute.
pub fn required<'a, O, M, T>(
    v: Val<'a, O, M>,
    f: impl FnOnce(Val<'a, O, M>) -> Result<T, String>,
) -> Result<T, String> {
    match v {
        Val::Null => Err("nothing, where a value is required".into()),
        v => f(v),
    }
}

/// A list attribute: nothing is empty, one value a list of one.
pub fn many<'a, O, M, T>(
    v: Val<'a, O, M>,
    f: impl Fn(Val<'a, O, M>) -> Result<T, String>,
) -> Result<Vec<T>, String> {
    match v {
        Val::Null => Ok(Vec::new()),
        Val::List(items) => items.into_iter().map(f).collect(),
        one => Ok(vec![f(one)?]),
    }
}

#[cfg(test)]
mod numbers_tests {
    use super::*;

    /// The compiled form counts as the interpreter does: the same function.
    #[test]
    fn numbers_include_both_ends_and_have_a_limit() {
        let all = |a, b| numbers(a, b).map(Iterator::collect::<Vec<_>>);
        assert_eq!(all(1, 3).unwrap(), [1, 2, 3]);
        assert_eq!(all(-1, 0).unwrap(), [-1, 0]);
        assert!(all(1, 0).unwrap().is_empty());
        assert_eq!(all(1, 65_536).unwrap().len(), 65_536);
        assert!(all(0, 65_536).is_err());
        assert!(all(i64::MIN, i64::MAX).is_err());
        assert!(all(i64::MAX, i64::MIN).unwrap().is_empty());
    }
}
