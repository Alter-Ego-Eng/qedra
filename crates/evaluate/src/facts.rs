//! Facts as JSON, read without a loss: a number stays the text it is
//! written as, and a key given twice is seen.

use serde::Deserialize;
use serde::de::{MapAccess, Visitor};
use serde_json::value::RawValue;

/// A value of the facts, before the model says what it is.
#[derive(Debug, Clone)]
pub enum Given {
    Null,
    Bool(bool),
    /// A number as it is written.
    Number(String),
    Text(String),
    List(Vec<Given>),
    /// `{"unknown": "why"}`; of a list, with `known`, the items it is known
    /// to hold.
    Unknown {
        why: String,
        known: Vec<Given>,
    },
    /// `{"value": "1.20", "within": "0.01"}`: a number known within limits, or
    /// within a part of itself, `"percent"`; with who says so, `"source"`.
    Within {
        value: Box<Given>,
        limit: String,
        percent: bool,
        source: String,
    },
    /// An object written where it is contained.
    Object(Box<Thing>),
    /// What cannot be read, and why.
    Bad(String),
}

/// An object of the facts.
#[derive(Debug, Clone, Default)]
pub struct Thing {
    pub class: Option<String>,
    pub name: Option<String>,
    /// Written by the types `qed gen types` makes: a measure with decimals
    /// is a count, a link is named `floor_id`, and the object has an `id`
    /// and a state.
    pub typed: bool,
    pub values: Vec<(String, Given)>,
    /// What is wrong with its shape.
    pub faults: Vec<String>,
}

/// An object's keys and values in the order written, none lost.
struct Pairs(Vec<(String, Box<RawValue>)>);

impl<'de> Deserialize<'de> for Pairs {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        struct Read;
        impl<'de> Visitor<'de> for Read {
            type Value = Pairs;
            fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str("an object")
            }
            fn visit_map<A: MapAccess<'de>>(self, mut m: A) -> Result<Pairs, A::Error> {
                let mut out = Vec::new();
                while let Some(pair) = m.next_entry()? {
                    out.push(pair);
                }
                Ok(Pairs(out))
            }
        }
        d.deserialize_map(Read)
    }
}

/// How deep objects and lists of the facts may hold one another.
const DEPTH: usize = 64;

/// The objects of the facts; an error when they are not a list of objects.
pub fn read(json: &str) -> Result<Vec<Thing>, String> {
    let list: Vec<Box<RawValue>> = serde_json::from_str(json)
        .map_err(|e| format!("the facts are not a JSON list of objects: {e}"))?;
    list.iter()
        .enumerate()
        .map(|(i, raw)| {
            let pairs: Pairs = serde_json::from_str(raw.get())
                .map_err(|_| format!("the facts hold, at place {}, no object", i + 1))?;
            Ok(thing(pairs, 0))
        })
        .collect()
}

fn thing(pairs: Pairs, depth: usize) -> Thing {
    let mut t = Thing::default();
    let (mut seen, mut values) = (Vec::new(), None);
    for (key, raw) in pairs.0 {
        if seen.contains(&key) {
            t.faults.push(format!("\"{key}\" is given twice"));
            continue;
        }
        let text = |t: &mut Thing| {
            let read = serde_json::from_str::<Option<String>>(raw.get());
            read.unwrap_or_else(|_| {
                t.faults.push(format!("\"{key}\" is not a text"));
                None
            })
        };
        match key.as_str() {
            "class" => t.class = text(&mut t),
            "name" => t.name = text(&mut t),
            "typed" => t.typed = raw.get() == "true",
            "values" => match serde_json::from_str::<Pairs>(raw.get()) {
                Ok(p) => values = Some(p),
                Err(_) => t.faults.push("\"values\" is not an object".into()),
            },
            other => t.faults.push(format!(
                "\"{other}\" is none of class, name and values: what an object holds is in its values"
            )),
        }
        seen.push(key);
    }
    for (key, raw) in values.map_or_else(Vec::new, |p| p.0) {
        t.values.push((key, given(raw.get(), depth + 1)));
    }
    t
}

fn given(raw: &str, depth: usize) -> Given {
    let bad = |m: &str| Given::Bad(m.to_string());
    if depth > DEPTH {
        return bad("is nested too deeply");
    }
    let raw = raw.trim();
    match raw.as_bytes().first() {
        Some(b'n') => Given::Null,
        Some(b't') => Given::Bool(true),
        Some(b'f') => Given::Bool(false),
        Some(b'"') => serde_json::from_str(raw).map_or_else(|_| bad("is no text"), Given::Text),
        Some(b'[') => match serde_json::from_str::<Vec<Box<RawValue>>>(raw) {
            Ok(items) => Given::List(items.iter().map(|i| given(i.get(), depth + 1)).collect()),
            Err(_) => bad("cannot be read"),
        },
        Some(b'{') => match serde_json::from_str::<Pairs>(raw) {
            Ok(p) if p.0.iter().any(|(k, _)| k == "unknown") => unknown(p, depth),
            Ok(p) if p.0.iter().any(|(k, _)| k == "within" || k == "percent") => within(p, depth),
            Ok(p) => Given::Object(Box::new(thing(p, depth))),
            Err(_) => bad("cannot be read"),
        },
        _ => Given::Number(raw.to_string()),
    }
}

fn unknown(p: Pairs, depth: usize) -> Given {
    let (mut why, mut known) = (String::new(), Vec::new());
    for (k, raw) in p.0 {
        match (k.as_str(), given(raw.get(), depth + 1)) {
            ("unknown", Given::Text(t)) => why = t,
            ("known", Given::List(items)) => known = items,
            _ => {
                return Given::Bad(
                    "is unknown with something else than a reason and the items known".into(),
                );
            }
        }
    }
    Given::Unknown { why, known }
}

fn within(p: Pairs, depth: usize) -> Given {
    let (mut value, mut limit, mut source) = (None, None, String::new());
    let mut seen = Vec::new();
    for (k, raw) in p.0 {
        match (k.as_str(), given(raw.get(), depth + 1)) {
            _ if seen.contains(&k) => {
                return Given::Bad(format!("says \"{k}\" twice"));
            }
            ("value", g @ (Given::Number(_) | Given::Text(_))) => value = Some(g),
            (by @ ("within" | "percent"), Given::Number(t) | Given::Text(t)) if limit.is_none() => {
                limit = Some((t, by == "percent"));
            }
            ("source", Given::Text(t)) => source = t,
            _ => {
                return Given::Bad(
                    "is known within limits with something else than a value, one of within and percent, and a source".into(),
                );
            }
        }
        seen.push(k);
    }
    match (value, limit) {
        (Some(value), Some((limit, percent))) => Given::Within {
            value: Box::new(value),
            limit,
            percent,
            source,
        },
        _ => Given::Bad("is known within limits, but of no value".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_and_twice_given_keys_are_kept() {
        let t = read(
            r#"[{"class": "A", "name": "a", "values":
                {"x": 0.10000000000000000001, "x": 1, "y": {"unknown": "no", "known": [1]}}}]"#,
        )
        .unwrap();
        assert_eq!(t[0].values.len(), 3);
        assert!(
            matches!(&t[0].values[0].1, Given::Number(n) if n == "0.10000000000000000001"),
            "{t:?}"
        );
        assert!(matches!(&t[0].values[2].1, Given::Unknown { known, .. } if known.len() == 1));
    }

    #[test]
    fn what_is_no_list_of_objects_is_refused() {
        for t in ["", "{}", "[1]", "[{}", "null"] {
            assert!(read(t).is_err(), "{t}");
        }
        let deep = format!(
            r#"[{{"values": {{"x": {}1{}}}}}]"#,
            "[".repeat(100),
            "]".repeat(100)
        );
        assert!(read(&deep).is_ok());
    }
}
