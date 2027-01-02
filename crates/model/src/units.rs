//! Units of measures (step 48, brought forward by step 49): the catalogue
//! `model/units/units.tuml`, read once, and the units written in models
//! (`measure in square metres`, `measure in millilitres per hour`).
//!
//! A unit phrase is `[square | cubic] NAME [per [square | cubic] SINGULAR]`,
//! with the names of the catalogue. Its dimension and its size, an exact
//! fraction of the coherent SI unit, are computed from the catalogue's.

use std::sync::LazyLock;

use crate::instances::Datum;
use crate::ir::{Attribute, BinaryOp, Derived, Expr, Function, Operation};
use crate::types::Unit;

/// The features of a unit's dimension, in the order of the IR.
pub const BASES: [&str; 8] = [
    "length",
    "mass",
    "time",
    "current",
    "temperature",
    "amount",
    "luminosity",
    "angle",
];

/// The largest numerator or denominator a unit's size may have.
pub const LIMIT: i128 = 1_000_000_000_000_000;

#[derive(Debug, Clone)]
struct Entry {
    plural: String,
    singular: String,
    unit: Unit,
}

std::thread_local! {
    /// Set while the catalogue itself is parsed: its numbers are not read
    /// as numbers with units, which would need the catalogue.
    static LOADING: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Whether the catalogue is being read on this thread.
pub fn loading() -> bool {
    LOADING.with(std::cell::Cell::get)
}

static CATALOGUE: LazyLock<Vec<Entry>> = LazyLock::new(|| {
    LOADING.with(|l| l.set(true));
    let model = crate::tuml::parse(include_str!("../../../model/units/units.tuml"));
    LOADING.with(|l| l.set(false));
    let model = model.expect("the unit catalogue parses");
    model
        .instances
        .iter()
        .map(|i| {
            let text = |f: &str| {
                i.slots.iter().find_map(|s| match &s.value {
                    Datum::TextDatum { value } if s.feature == format!("Unit.{f}") => {
                        Some(value.clone())
                    }
                    _ => None,
                })
            };
            let int = |f: &str, default: i64| {
                i.slots
                    .iter()
                    .find_map(|s| match &s.value {
                        Datum::IntDatum { value } if s.feature == format!("Unit.{f}") => {
                            Some(*value)
                        }
                        _ => None,
                    })
                    .unwrap_or(default)
            };
            let plural = text("name").expect("a unit has a name");
            Entry {
                singular: text("singular").expect("a unit has a singular"),
                unit: Unit {
                    name: plural.clone(),
                    length: int("length", 0),
                    mass: int("mass", 0),
                    time: int("time", 0),
                    current: int("current", 0),
                    temperature: int("temperature", 0),
                    amount: int("amount", 0),
                    luminosity: int("luminosity", 0),
                    angle: int("angle", 0),
                    numerator: int("numerator", 1),
                    denominator: int("denominator", 1),
                },
                plural,
            }
        })
        .collect()
});

/// The names a unit phrase may use after `measure in`: the plurals of the
/// catalogue (for suggestions).
pub fn names() -> Vec<String> {
    CATALOGUE.iter().map(|e| e.plural.clone()).collect()
}

/// The powers of the base quantities of `u`.
pub fn dimension(u: &Unit) -> [i64; 8] {
    [
        u.length,
        u.mass,
        u.time,
        u.current,
        u.temperature,
        u.amount,
        u.luminosity,
        u.angle,
    ]
}

/// Whether two units are the same: the same dimension and size.
pub fn same(a: &Unit, b: &Unit) -> bool {
    dimension(a) == dimension(b)
        && i128::from(a.numerator) * i128::from(b.denominator)
            == i128::from(b.numerator) * i128::from(a.denominator)
}

/// Whether two units measure the same quantity (convertible by a factor).
pub fn same_dimension(a: &Unit, b: &Unit) -> bool {
    dimension(a) == dimension(b)
}

fn gcd(a: i128, b: i128) -> i128 {
    if b == 0 { a.abs() } else { gcd(b, a % b) }
}

/// `a` times `b` raised to `power` (negative: divided), named `name`; `None`
/// when the size leaves the limits.
fn combine(a: &Unit, b: &Unit, power: i64, name: String) -> Option<Unit> {
    let da = dimension(a);
    let db = dimension(b);
    let d: Vec<i64> = (0..8).map(|i| da[i] + power * db[i]).collect();
    if d.iter().any(|x| !(-6..=6).contains(x)) {
        return None;
    }
    let (mut n, mut m) = (i128::from(a.numerator), i128::from(a.denominator));
    for _ in 0..power.unsigned_abs() {
        let (bn, bd) = (i128::from(b.numerator), i128::from(b.denominator));
        if power > 0 {
            n *= bn;
            m *= bd;
        } else {
            n *= bd;
            m *= bn;
        }
        let g = gcd(n, m);
        n /= g;
        m /= g;
        if n > LIMIT || m > LIMIT {
            return None;
        }
    }
    Some(Unit {
        name,
        length: d[0],
        mass: d[1],
        time: d[2],
        current: d[3],
        temperature: d[4],
        amount: d[5],
        luminosity: d[6],
        angle: d[7],
        numerator: i64::try_from(n).ok()?,
        denominator: i64::try_from(m).ok()?,
    })
}

/// The unit with no dimension and size one: what plain numbers have.
pub fn one() -> Unit {
    Unit {
        name: String::new(),
        length: 0,
        mass: 0,
        time: 0,
        current: 0,
        temperature: 0,
        amount: 0,
        luminosity: 0,
        angle: 0,
        numerator: 1,
        denominator: 1,
    }
}

/// Why a unit phrase is refused: the message, and the words that were not
/// recognised with the names that would be (for suggestions).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Refusal {
    pub message: String,
    pub unknown: Option<String>,
    pub candidates: Vec<String>,
}

/// One factor of a phrase: `[square | cubic] NAME` from `words`, the names
/// being plurals or singulars; the words read.
fn factor(words: &[String], singular: bool) -> Result<(Unit, usize), Refusal> {
    let (power, skip) = match words.first().map(String::as_str) {
        Some("square") => (2, 1),
        Some("cubic") => (3, 1),
        _ => (1, 0),
    };
    let rest = &words[skip..];
    // The longest name that starts the rest (`kilowatt hours`).
    let found = CATALOGUE
        .iter()
        .filter_map(|e| {
            let name = if singular { &e.singular } else { &e.plural };
            let n: Vec<&str> = name.split(' ').collect();
            (rest.len() >= n.len() && rest[..n.len()].iter().zip(&n).all(|(a, b)| a == b))
                .then_some((e, n.len()))
        })
        .max_by_key(|(_, n)| *n);
    let Some((entry, n)) = found else {
        let written = rest.first().cloned().unwrap_or_default();
        let candidates = CATALOGUE
            .iter()
            .map(|e| {
                if singular {
                    e.singular.clone()
                } else {
                    e.plural.clone()
                }
            })
            .collect();
        return Err(Refusal {
            message: if written.is_empty() {
                "a unit is missing here".to_string()
            } else {
                format!("unknown unit \"{written}\"")
            },
            unknown: (!written.is_empty()).then_some(written),
            candidates,
        });
    };
    if power > 1 && dimension(&entry.unit) != [1, 0, 0, 0, 0, 0, 0, 0] {
        return Err(Refusal {
            message: format!(
                "only lengths are squared or cubed (\"{}\" is not a length)",
                entry.plural
            ),
            unknown: None,
            candidates: Vec::new(),
        });
    }
    let unit = combine(&one(), &entry.unit, power, String::new()).ok_or_else(|| Refusal {
        message: "this unit is too large or too small".to_string(),
        unknown: None,
        candidates: Vec::new(),
    })?;
    Ok((unit, skip + n))
}

/// The unit a phrase names (`square metres`, `millilitres per hour`), with
/// its canonical name.
pub fn resolve(words: &[String]) -> Result<Unit, Refusal> {
    resolved(words, false)
}

/// As [`resolve`], of what a person says: one of them too (`1 metre`).
pub fn spoken(words: &[String]) -> Result<Unit, Refusal> {
    resolved(words, false).or_else(|plural| resolved(words, true).map_err(|_| plural))
}

fn resolved(words: &[String], singular: bool) -> Result<Unit, Refusal> {
    let (top, used) = factor(words, singular)?;
    let (unit, used) = if words.get(used).map(String::as_str) == Some("per") {
        let (bottom, more) = factor(&words[used + 1..], true)?;
        let unit = combine(&top, &bottom, -1, String::new()).ok_or_else(|| Refusal {
            message: "this unit is too large or too small".to_string(),
            unknown: None,
            candidates: Vec::new(),
        })?;
        (unit, used + 1 + more)
    } else {
        (top, used)
    };
    if used < words.len() {
        return Err(Refusal {
            message: format!(
                "unexpected \"{}\" after the unit (write \"per\" for a quotient)",
                words[used]
            ),
            unknown: None,
            candidates: Vec::new(),
        });
    }
    Ok(Unit {
        name: words.join(" "),
        ..unit
    })
}

/// How many of `words` a unit phrase takes (`square metres per hour is` takes
/// 4): the longest start that names a unit, none if it names none. Lets the
/// parser end a conversion (`the width in millimetres is …`) without
/// backtracking.
pub fn phrase_len(words: &[String]) -> Option<usize> {
    let (_, used) = factor(words, false).ok()?;
    if words.get(used).map(String::as_str) == Some("per")
        && let Ok((_, more)) = factor(&words[used + 1..], true)
    {
        return Some(used + 1 + more);
    }
    Some(used)
}

/// The product of two units, unnamed.
pub fn times(a: &Unit, b: &Unit) -> Option<Unit> {
    combine(a, b, 1, String::new())
}

/// Where a value's unit is looked up: the elements of a model by id.
pub trait Declared {
    fn attribute(&self, id: &str) -> Option<&Attribute>;
    fn derived(&self, id: &str) -> Option<&Derived>;
    fn operation(&self, id: &str) -> Option<&Operation>;
}

/// The unit of what a name in scope holds (a parameter, `each reading`).
pub type InScope<'f, 'a> = &'f dyn Fn(&str) -> Option<&'a Unit>;

/// The unit a value is written in, when it is one an element declares.
pub fn of<'a>(e: &'a Expr, model: &'a dyn Declared, names: InScope<'_, 'a>) -> Option<&'a Unit> {
    let attr = |id: &str| model.attribute(id)?.unit.as_ref();
    match e {
        Expr::AttrRef { attr: a } | Expr::Before { attr: a } | Expr::Member { attr: a, .. } => {
            attr(a)
        }
        Expr::Sum { list } | Expr::Extreme { list, .. } | Expr::EndOf { list, .. } => attr(list),
        Expr::ParamRef { name } => names(name),
        Expr::Unary { operand, .. } => of(operand, model, names),
        Expr::Binary {
            op: BinaryOp::Add | BinaryOp::Sub,
            lhs,
            rhs,
        } => of(lhs, model, names).or_else(|| of(rhs, model, names)),
        Expr::Convert { unit, .. } => Some(unit),
        _ => None,
    }
}

/// The unit of a value in words, that of a product or a quotient included
/// (`metres divided by seconds`); none for a plain number.
pub fn name_of<'a>(e: &'a Expr, model: &'a dyn Declared, names: InScope<'_, 'a>) -> Option<String> {
    if let Some(u) = of(e, model, names) {
        return Some(u.name.clone()).filter(|n| !n.is_empty());
    }
    let name = |x: &'a Expr| name_of(x, model, names);
    let either = |a: &'a Expr, b: &'a Expr| name(a).or_else(|| name(b));
    match e {
        Expr::Formula { body: x }
        | Expr::Unary { operand: x, .. }
        | Expr::Accumulate { value: x, .. }
        | Expr::LinkedSum { value: x, .. } => name(x),
        // Its value sees no name of the condition it is in.
        Expr::DerivedRef { derived } => name_of(&model.derived(derived)?.value, model, &|_| None),
        Expr::Invoke { operation, .. } => {
            let unit = model.operation(operation)?.result.unit.as_ref();
            unit.map(|u| u.name.clone())
        }
        Expr::Choice { chosen, other, .. } => either(chosen, other),
        Expr::Apply {
            function:
                Function::Abs | Function::Min | Function::Max | Function::Floor | Function::Ceiling,
            argument,
            ..
        } => name(argument),
        Expr::Binary { op, lhs, rhs } => match op {
            BinaryOp::Add | BinaryOp::Sub => either(lhs, rhs),
            BinaryOp::Mul => match (name(lhs), name(rhs)) {
                (Some(a), Some(b)) => Some(format!("{a} times {b}")),
                (a, b) => a.or(b),
            },
            BinaryOp::Div => match (name(lhs), name(rhs)) {
                (Some(a), Some(b)) if a == b => None,
                (Some(a), Some(b)) => Some(format!("{a} divided by {b}")),
                (None, Some(b)) => Some(format!("one divided by {b}")),
                (a, None) => a,
            },
            _ => None,
        },
        _ => None,
    }
}

/// The unit two values are compared in: the shorter name of one unit,
/// `square metres` rather than `metres times metres`.
pub fn shorter(a: Option<String>, b: Option<String>) -> Option<String> {
    match (a, b) {
        (Some(a), Some(b)) => Some(if b.len() < a.len() { b } else { a }),
        (a, b) => a.or(b),
    }
}

/// The model with every conversion (`the width in millimetres`) replaced by
/// the value times its factor: what the generators and the interpreter read,
/// once the gate has checked the factor (`lean/Qed/Convert.lean` does the
/// same, so `qed-check --expand` and `qed ir expand` agree).
pub fn expand(model: &crate::ir::Model) -> crate::ir::Model {
    use serde_json::{Value, json};
    fn walk(v: &mut Value) {
        match v {
            Value::Array(items) => items.iter_mut().for_each(walk),
            Value::Object(o) => {
                o.values_mut().for_each(walk);
                if let Some(Value::Object(c)) = o.get("Convert") {
                    let value = c.get("value").cloned().unwrap_or(Value::Null);
                    let factor = c.get("factor").cloned().unwrap_or(Value::Null);
                    // By one (a number written with its unit): the value.
                    *v = if factor.as_i64() == Some(1) {
                        value
                    } else {
                        json!({"Binary": {"lhs": value, "op": "Mul", "rhs": {"IntLit": {"value": factor}}}})
                    };
                }
            }
            _ => {}
        }
    }
    let mut json = serde_json::to_value(model).expect("the IR serializes");
    if !json.to_string().contains("\"Convert\"") {
        return model.clone();
    }
    walk(&mut json);
    serde_json::from_value(json).expect("expansion keeps the IR's shape")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn w(s: &str) -> Vec<String> {
        s.split(' ').map(String::from).collect()
    }

    #[test]
    fn phrases_compose() {
        let mm = resolve(&w("millimetres")).unwrap();
        assert_eq!((mm.length, mm.numerator, mm.denominator), (1, 1, 1000));
        let mm2 = resolve(&w("square millimetres")).unwrap();
        assert!(same(&times(&mm, &mm).unwrap(), &mm2));
        let flow = resolve(&w("millilitres per hour")).unwrap();
        assert_eq!((flow.length, flow.time), (3, -1));
        assert_eq!((flow.numerator, flow.denominator), (1, 3_600_000_000));
        assert_eq!(flow.name, "millilitres per hour");
        let energy = resolve(&w("kilowatt hours")).unwrap();
        assert_eq!(energy.numerator, 3_600_000);
        let m2 = resolve(&w("square metres")).unwrap();
        assert!(same_dimension(&m2, &mm2) && !same(&m2, &mm2));
    }

    #[test]
    fn unknown_units_are_refused_with_candidates() {
        let r = resolve(&w("milimetres")).unwrap_err();
        assert_eq!(r.unknown.as_deref(), Some("milimetres"));
        assert!(r.candidates.contains(&"millimetres".to_string()));
        assert!(resolve(&w("square seconds")).is_err());
        assert!(resolve(&w("metres per hours")).is_err());
    }
}
