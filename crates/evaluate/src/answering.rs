//! What a person answers (step 55), read as a fact: a closed form, and no
//! guess. What is understood is said again, so that they can put it right.

use qed_model::ir::{Attribute, PrimType, TypeRef, Unit};
use qed_model::tuml::names::words;
use qed_model::units;

use crate::asking::{either, kind};
use crate::facts::Given;
use crate::number::{End, Rat, Span};
use crate::program::{Feature, Program, ratio};
use crate::value::bounds;
use crate::world::fits;

/// An answer that was read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Answer {
    /// The value, as the JSON of a fact (`docs/guide/evaluate.md`).
    pub fact: String,
    /// How it was understood, in words.
    pub said: String,
}

const UNITS: &str = "write the unit in full, as the question does";

/// The answer to what the value of an attribute of a class is, or why it
/// cannot be read and what may be written.
pub fn read(program: &Program, class: &str, feature: &str, text: &str) -> Result<Answer, String> {
    let at = program
        .class_called(class)
        .ok_or_else(|| format!("the model has no class {class}"))?;
    let Some(Feature::Attribute(a)) = program.feature(at, feature) else {
        return Err(format!("a {class} has no value called {feature}"));
    };
    if kind(program, a).is_none() {
        return Err(format!(
            "the {} is a list, an object or a secret: no one answer gives it",
            words(&a.name)
        ));
    }
    let text = text.trim();
    if text.is_empty() {
        return Err("there is no answer: write a value, or unknown".into());
    }
    if let Some(reason) = after(text, "unknown") {
        let why = match reason.strip_prefix(',') {
            _ if reason.is_empty() => "not known to who was asked",
            Some(why) if !why.trim().is_empty() => why.trim(),
            _ => return Err("write unknown, or unknown, a comma and why".into()),
        };
        return Ok(Answer {
            fact: format!("{{\"unknown\":{}}}", json(why)),
            said: format!("not known: {why}"),
        });
    }
    if a.multiplicity.lower == 0 && text.eq_ignore_ascii_case("none") {
        return Ok(Answer {
            fact: "null".into(),
            said: "there is none".into(),
        });
    }
    let (given, fact, said) = match &a.r#type {
        TypeRef::PrimTypeRef {
            prim: PrimType::Int | PrimType::Decimal,
        } => number(a, text)?,
        TypeRef::PrimTypeRef {
            prim: PrimType::Bool,
        } => {
            let yes = match text.to_lowercase().as_str() {
                "yes" | "true" => true,
                "no" | "false" => false,
                _ => return Err("write yes or no".into()),
            };
            let said = if yes { "yes" } else { "no" };
            (Given::Bool(yes), yes.to_string(), said.to_string())
        }
        TypeRef::EnumTypeRef { target } => {
            let all = program.model().enums.iter().find(|e| e.id == *target);
            let literals = all.map_or(&[][..], |e| &e.literals);
            let id = program.literal(target, text);
            let Some(l) = literals.iter().find(|l| Some(l.id.as_str()) == id) else {
                let names: Vec<String> = literals.iter().map(|l| l.name.clone()).collect();
                return Err(format!("write {}", either(&names)));
            };
            (Given::Text(l.name.clone()), json(&l.name), l.name.clone())
        }
        _ => {
            // Quotes are for a text that is a word of the answers: "unknown".
            let inner = text.strip_prefix('"').and_then(|t| t.strip_suffix('"'));
            let t = inner.unwrap_or(text);
            (Given::Text(t.to_string()), json(t), format!("\"{t}\""))
        }
    };
    fits(program, a, &given)?;
    // What is personal is not repeated.
    let said = match a.sensitivity {
        Some(_) => "read, and not repeated here: it is personal data".to_string(),
        None => said,
    };
    Ok(Answer { fact, said })
}

fn json(text: &str) -> String {
    serde_json::Value::from(text).to_string()
}

/// What follows a word that starts a text, whatever its capitals.
fn after<'t>(text: &'t str, word: &str) -> Option<&'t str> {
    let start = text.get(..word.len())?;
    let rest = &text[word.len()..];
    let whole = !rest.starts_with(|c: char| c.is_alphanumeric());
    (start.eq_ignore_ascii_case(word) && whole).then(|| rest.trim())
}

/// A number at the start of a text, and what follows it.
fn leading(text: &str) -> Result<(&str, Rat, &str), String> {
    let (negative, body) = match after(text, "negative") {
        Some(rest) => (true, rest),
        None => (false, text),
    };
    let sign = usize::from(body.starts_with('-'));
    let digits = |c: char| c.is_ascii_digit() || c == '.';
    let end = body[sign..]
        .find(|c| !digits(c))
        .map_or(body.len(), |i| sign + i);
    let (written, rest) = body.split_at(end);
    // `12,5` and `12,500` are two numbers in some countries and one in others.
    if rest.starts_with(',') && rest[1..].starts_with(|c: char| c.is_ascii_digit()) {
        return Err("write a number with a point and no comma: 12.5, 12500".into());
    }
    let n = Rat::parse(written).ok_or("write a number, such as 12.5")?;
    let n = if negative { n.neg() } else { Some(n) };
    let n = n.ok_or("the number is too large")?;
    Ok((written.trim_start_matches('-'), n, rest.trim_start()))
}

/// A unit at the start of a text, as how many of the attribute's it is, and
/// what follows it. Without one, the attribute's.
fn unit<'t>(a: &Attribute, text: &'t str) -> Result<(Rat, &'t str), String> {
    let one = Rat::int(1);
    let end = text.find([',', '+', '±']).unwrap_or(text.len());
    let phrase = &text[..end];
    let end = find_word(phrase, "give").unwrap_or(end);
    let named: Vec<String> = text[..end]
        .split_whitespace()
        .map(str::to_lowercase)
        .collect();
    if named.is_empty() {
        return Ok((one, text));
    }
    let Some(of) = &a.unit else {
        return Err(format!("the {} has no unit", words(&a.name)));
    };
    let found: Unit =
        units::spoken(&named).map_err(|r| format!("{}: {UNITS}, {}", r.message, of.name))?;
    if !units::same_dimension(&found, of) {
        return Err(format!(
            "{} do not measure the same as {}",
            found.name, of.name
        ));
    }
    let by = ratio(&found, of).ok_or("the unit is too large or too small")?;
    Ok((by, text[end..].trim_start()))
}

fn find_word(text: &str, word: &str) -> Option<usize> {
    let lower = text.to_ascii_lowercase();
    lower.match_indices(word).map(|(i, _)| i).find(|i| {
        let starts = *i == 0 || lower[..*i].ends_with(char::is_whitespace);
        starts && !lower[i + word.len()..].starts_with(|c: char| c.is_alphanumeric())
    })
}

/// `12.5`, `12500 grams`, `12.5 give or take 0.2`, `12.5 kilograms give or
/// take 2 percent, a tape`, `about 12`.
fn number(a: &Attribute, text: &str) -> Result<(Given, String, String), String> {
    let large = || "the number is too large".to_string();
    let about = after(text, "about");
    let (written, n, rest) = leading(about.unwrap_or(text))?;
    let (by, rest) = unit(a, rest)?;
    let value = n.mul(by).ok_or_else(large)?;
    let (mut limit, mut rest) = (None, rest);
    if let Some(more) = ["give or take", "+/-", "±"]
        .iter()
        .find_map(|w| after(rest, w).or_else(|| rest.strip_prefix(w).map(str::trim)))
    {
        if about.is_some() {
            return Err("write about, or give or take and how much, not both".into());
        }
        let (_, much, after_it) = leading(more)?;
        if much.sign() < 0 {
            return Err("write how much it may be off as a number of zero or more".into());
        }
        let part = after(after_it, "percent").or_else(|| after_it.strip_prefix('%').map(str::trim));
        if let Some(after_it) = part {
            let size = if value.sign() < 0 {
                value.neg()
            } else {
                Some(value)
            };
            let part = size.and_then(|s| s.mul(much)?.mul(Rat::new(1, 100)?));
            limit = Some(part.ok_or_else(large)?);
            rest = after_it;
        } else {
            // `12.5 kilograms give or take 200 grams`; without a unit, the
            // value's own.
            let (own, after_it_all) = unit(a, after_it)?;
            let own = if after_it_all.len() == after_it.len() {
                by
            } else {
                own
            };
            limit = Some(much.mul(own).ok_or_else(large)?);
            rest = after_it_all;
        }
    } else if about.is_some() {
        limit = Some(
            last_digit(written)
                .and_then(|d| d.mul(by))
                .ok_or_else(large)?,
        );
    }
    let source = match rest.strip_prefix(',') {
        _ if rest.is_empty() => "",
        Some(s) if !s.trim().is_empty() => s.trim(),
        _ => {
            return Err(format!(
                "\"{rest}\" cannot be read here: write a number, its unit, give or take and how much, and who says so after a comma"
            ));
        }
    };
    let named = a
        .unit
        .as_ref()
        .map(|u| format!(" {}", u.name))
        .unwrap_or_default();
    let of = |s: &str| match s {
        "" => String::new(),
        s => format!(", {s}"),
    };
    let Some(limit) = limit else {
        let t = value.text();
        if t.contains('/') {
            return Err(format!(
                "the decimals of {t}{named} do not end: write it in {}",
                named.trim()
            ));
        }
        let (given, said) = (
            Given::Number(t.clone()),
            format!("{t}{named}{}", of(source)),
        );
        return Ok((given, t, said));
    };
    // An uncertain number may stand between two that the attribute holds: the
    // nearest takes its place, and the limits grow by as much.
    let places = a.decimals.unwrap_or(0);
    let whole = matches!(
        a.r#type,
        TypeRef::PrimTypeRef {
            prim: PrimType::Int
        }
    );
    let centre = if whole {
        nearest(value, places)
    } else {
        Some(value)
    };
    let centre = centre.ok_or_else(large)?;
    let moved = value
        .add(centre.neg().ok_or_else(large)?)
        .ok_or_else(large)?;
    let moved = if moved.sign() < 0 {
        moved.neg()
    } else {
        Some(moved)
    };
    let limit = moved
        .and_then(|m| up(limit.add(m)?, places + 6))
        .ok_or_else(large)?;
    let told = of(source);
    let source = match (about, source) {
        (Some(_), "") => "said as about",
        (_, s) => s,
    };
    let (c, l) = (centre.text(), limit.text());
    let fact = format!(
        "{{\"value\":{c},\"within\":{l},\"source\":{}}}",
        json(source)
    );
    let ends = limit
        .neg()
        .and_then(|m| Some((centre.add(m)?, centre.add(limit)?)));
    let (low, high) = ends.ok_or_else(large)?;
    let Span { lo, hi } = bounds(a);
    let (lo, hi) = (End::At(low).max(lo), End::At(high).min(hi));
    let between = match (lo, hi) {
        (End::At(x), End::At(y)) if x <= y => format!("from {} to {}", x.text(), y.text()),
        _ => format!("{c} give or take {l}"),
    };
    let said = format!("{between}{named}{told}");
    let given = Given::Within {
        value: Box::new(Given::Number(c)),
        limit: l,
        percent: false,
        source: source.to_string(),
    };
    Ok((given, fact, said))
}

/// One of the last digit that is not a zero: 0.1 for `12.5`, 1 for `12`, 100
/// for `1200`; of a number of zeros, one of its last digit.
fn last_digit(written: &str) -> Option<Rat> {
    let (whole, part) = written.split_once('.').unwrap_or((written, ""));
    let power = |k: usize| 10i128.checked_pow(u32::try_from(k).ok()?);
    if !part.is_empty() {
        // `12.50` says that the second decimal is known.
        return Rat::new(1, power(part.len())?);
    }
    let digits = whole.trim_end_matches('0');
    let zeros = if digits.is_empty() {
        0
    } else {
        whole.len() - digits.len()
    };
    Some(Rat::int(power(zeros)?))
}

/// The nearest number of so many decimals.
fn nearest(n: Rat, decimals: i64) -> Option<Rat> {
    let scale = Rat::counts(1, decimals)?;
    let half = n.mul(scale.inverse()?)?.add(Rat::new(1, 2)?)?;
    half.floor().mul(scale)
}

/// The least number of so many decimals that is not below it.
fn up(n: Rat, decimals: i64) -> Option<Rat> {
    let scale = Rat::counts(1, decimals)?;
    n.mul(scale.inverse()?)?.ceiling()?.mul(scale)
}
