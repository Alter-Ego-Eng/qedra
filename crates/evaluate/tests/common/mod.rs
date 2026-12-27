//! Facts made at random for any model of the repository, always the same
//! for the same seed: values at the ends of their ranges and around the
//! numbers and texts the rules compare with, so that rules hold and fail.
#![allow(dead_code)]

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use qed_model::ir::{
    AttrKind, Attribute, Class, Datum, Expr, Instance, Model, PrimType, Slot, TypeRef,
};
use qed_model::tuml::{self, workspace};
use qed_model::types::{CharacterKind, Pattern};
use serde_json::{Value, json};

pub const ROOT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");

/// Every model of the repository that reads, with what it uses.
pub fn models() -> Vec<(String, Model)> {
    fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
        let mut entries: Vec<PathBuf> = std::fs::read_dir(dir)
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| e.path())
            .collect();
        entries.sort();
        for p in entries {
            if p.is_dir() {
                walk(&p, out);
            } else if p.extension().is_some_and(|x| x == "tuml") {
                out.push(p);
            }
        }
    }
    let mut files = Vec::new();
    for d in ["model/domain", "model/fixtures", "model/self"] {
        walk(&Path::new(ROOT).join(d), &mut files);
    }
    files
        .into_iter()
        .filter_map(|p| {
            let text = std::fs::read_to_string(&p).ok()?;
            if tuml::target::is_target(&text) || tuml::transformation::is_transformation(&text) {
                return None;
            }
            let used = workspace::used_models(&p).ok()?;
            let model = tuml::parse_with(&text, &used).ok()?;
            let name = p.strip_prefix(ROOT).unwrap_or(&p).display().to_string();
            Some((name, workspace::compose(&model, &used)))
        })
        .collect()
}

pub struct Random(pub u64);

impl Random {
    pub fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % n.max(1) as u64) as usize
    }

    pub fn one<'a, T>(&mut self, of: &'a [T]) -> &'a T {
        &of[self.below(of.len())]
    }
}

/// An object, its values by the name of the attribute or the end.
#[derive(Debug, Clone)]
pub struct Obj {
    pub name: String,
    pub class: String,
    pub values: BTreeMap<String, Value>,
}

pub fn facts(objects: &[Obj]) -> String {
    let all: Vec<Value> = objects
        .iter()
        .map(|o| json!({"class": o.class, "name": o.name, "values": o.values}))
        .collect();
    Value::Array(all).to_string()
}

/// What the rules of a model compare with.
pub struct Written {
    numbers: Vec<i64>,
    texts: Vec<String>,
}

pub fn written(m: &Model) -> Written {
    fn walk(v: &Value, w: &mut Written) {
        match v {
            Value::Array(a) => a.iter().for_each(|x| walk(x, w)),
            Value::Object(o) => {
                if let Some(n) = o.get("IntLit").and_then(|l| l["value"].as_i64()) {
                    w.numbers.push(n);
                }
                if let Some(t) = o.get("DecimalLit").and_then(|l| l["value"].as_str()) {
                    w.numbers.extend(t.parse::<f64>().ok().map(|x| x as i64));
                }
                if let Some(t) = o.get("StringLit").and_then(|l| l["value"].as_str()) {
                    w.texts.push(t.to_string());
                }
                o.values().for_each(|x| walk(x, w));
            }
            _ => {}
        }
    }
    let mut w = Written {
        numbers: vec![0, 1],
        texts: ["", "Abc", "a b", "x1", "7"].map(String::from).to_vec(),
    };
    for c in &m.classes {
        walk(&serde_json::to_value(&c.invariants).unwrap(), &mut w);
    }
    walk(&serde_json::to_value(&m.preferences).unwrap(), &mut w);
    w
}

pub fn lineage<'m>(m: &'m Model, class: &str) -> Vec<&'m Class> {
    let mut out: Vec<&Class> = Vec::new();
    let mut next = Some(class.to_string());
    while let Some(c) = next.and_then(|n| m.classes.iter().find(|c| c.id == n)) {
        out.push(c);
        next = c.superclass.clone().filter(|_| out.len() < 50);
    }
    out
}

fn conforms(m: &Model, class: &str, to: &str) -> bool {
    lineage(m, class).iter().any(|c| c.id == to)
}

/// The shortest text of a pattern.
fn shortest(p: &Pattern) -> String {
    match p {
        Pattern::PatternText { text } => text.clone(),
        Pattern::PatternCharacters { kinds, others } => match kinds.first() {
            Some(CharacterKind::Digit) => "4".into(),
            Some(CharacterKind::Lowercase) => "k".into(),
            Some(_) => "K".into(),
            None => others.iter().flat_map(|o| o.chars()).take(1).collect(),
        },
        Pattern::PatternSequence { parts } => parts.iter().map(shortest).collect(),
        Pattern::PatternChoice { choices } => shortest(&choices[0]),
        Pattern::PatternRepeat {
            pattern, minimum, ..
        } => shortest(pattern).repeat(*minimum as usize),
    }
}

/// Some values an attribute, or an item of its list, may have.
pub fn candidates(m: &Model, a: &Attribute, w: &Written, objects: &[Obj]) -> Vec<Value> {
    let mut out: Vec<Value> = match &a.r#type {
        TypeRef::EnumTypeRef { target } => m
            .enums
            .iter()
            .filter(|e| &e.id == target)
            .flat_map(|e| &e.literals)
            .map(|l| json!(l.name))
            .collect(),
        TypeRef::ClassTypeRef { target } => objects
            .iter()
            .filter(|o| conforms(m, &o.class, target))
            .map(|o| json!(o.name))
            .collect(),
        TypeRef::PrimTypeRef { prim } => match prim {
            PrimType::Bool => vec![json!(true), json!(false)],
            PrimType::Int | PrimType::Decimal => numbers(a, prim, w),
            PrimType::Moment => [
                "2026-12-24T09:30:00Z",
                "2026-12-24T09:30:00.5Z",
                "2027-01-01T00:00:00Z",
            ]
            .map(|t| json!(t))
            .to_vec(),
            PrimType::Date => ["2026-12-24", "2026-12-25", "2027-01-01"]
                .map(|t| json!(t))
                .to_vec(),
            PrimType::String | PrimType::Id => {
                let format = a
                    .format
                    .as_ref()
                    .and_then(|f| m.formats.iter().find(|x| &x.id == f)?.pattern.as_ref());
                match format {
                    Some(p) => vec![json!(shortest(p))],
                    None => w
                        .texts
                        .iter()
                        .map(|t| {
                            let least = a.minimum_length.unwrap_or(0) as usize;
                            let t = format!("{t}{}", "z".repeat(least));
                            let most = a.length.unwrap_or(1000) as usize;
                            json!(t.chars().take(most).collect::<String>())
                        })
                        .collect(),
                }
            }
        },
    };
    out.dedup();
    out
}

fn numbers(a: &Attribute, prim: &PrimType, w: &Written) -> Vec<Value> {
    let k = a
        .range
        .as_ref()
        .and_then(|r| r.decimals)
        .or(a.decimals)
        .unwrap_or(0);
    // A tenth of the model's numbers too, where decimals are.
    let one = 10i64.pow(k as u32);
    let mut counts: Vec<i64> = w
        .numbers
        .iter()
        .flat_map(|n| [n - 1, *n, n + 1])
        .filter_map(|n| n.checked_mul(one))
        .flat_map(|n| {
            if k > 0 {
                vec![n - 1, n, n + 1]
            } else {
                vec![n]
            }
        })
        .collect();
    if let Some(r) = &a.range {
        let (lo, hi) = (r.has_min(), r.has_max());
        let up = i64::from(r.min_excluded);
        let down = i64::from(r.max_excluded);
        if lo {
            counts.extend([r.min + up, r.min + up + 1]);
        }
        if hi {
            counts.extend([r.max - down, r.max - down - 1]);
        }
        counts.retain(|n| (!lo || r.min + up <= *n) && (!hi || *n <= r.max - down));
    }
    counts.sort_unstable();
    counts.dedup();
    if k == 0 && *prim == PrimType::Int {
        return counts.into_iter().map(|n| json!(n)).collect();
    }
    counts
        .into_iter()
        .map(|n| json!(qed_model::decimals::text(n, k as u32)))
        .collect()
}

/// A value for an attribute.
fn value(m: &Model, a: &Attribute, w: &Written, objects: &[Obj], r: &mut Random) -> Option<Value> {
    let all = candidates(m, a, w, objects);
    if a.multiplicity.upper == Some(1) {
        // An instance without a value has the initial one: absence cannot be
        // written where there is one.
        let optional = a.multiplicity.lower == 0 && a.initial.is_none();
        if all.is_empty() || (optional && r.below(3) == 0) {
            return optional.then_some(Value::Null);
        }
        return Some(r.one(&all).clone());
    }
    let most = a.multiplicity.upper.unwrap_or(3).min(3) as usize;
    let least = (a.multiplicity.lower as usize).min(3);
    if all.is_empty() {
        return (least == 0).then(|| json!([]));
    }
    let n = least + r.below(most.max(least) - least + 1);
    Some((0..n).map(|_| r.one(&all).clone()).collect())
}

/// `per` objects of each class of a model, linked at random.
pub fn population(m: &Model, w: &Written, per: usize, r: &mut Random) -> Vec<Obj> {
    let mut out: Vec<Obj> = Vec::new();
    for c in m.classes.iter().filter(|c| !c.r#abstract) {
        for i in 0..per {
            out.push(Obj {
                name: format!("Made{}{i}", c.name),
                class: c.id.clone(),
                values: BTreeMap::new(),
            });
        }
    }
    for i in 0..out.len() {
        for c in lineage(m, &out[i].class.clone()) {
            for a in &c.attrs {
                if let Some(v) = value(m, a, w, &out, r) {
                    out[i].values.insert(a.name.clone(), v);
                }
            }
        }
    }
    for a in m.associations.iter().filter(|a| a.ends.len() == 2) {
        // Written at the end that names one object, or fewest.
        let near = usize::from(a.ends[0].multiplicity.upper == Some(1));
        let (near, far) = (&a.ends[near], &a.ends[1 - near]);
        let there: Vec<String> = out
            .iter()
            .filter(|o| conforms(m, &o.class, &far.participant))
            .map(|o| o.name.clone())
            .collect();
        let mut taken: BTreeMap<String, i64> = BTreeMap::new();
        for o in &mut out {
            if !conforms(m, &o.class, &near.participant) || there.is_empty() {
                continue;
            }
            let most = far.multiplicity.upper.unwrap_or(3).min(3) as usize;
            let least = far.multiplicity.lower as usize;
            let mut names: Vec<Value> = Vec::new();
            for _ in 0..least + r.below(most.max(least) - least + 1) {
                let to = r.one(&there).clone();
                let n = taken.entry(to.clone()).or_default();
                if near.multiplicity.upper.is_none_or(|u| *n < u) && !names.contains(&json!(to)) {
                    *n += 1;
                    names.push(json!(to));
                }
            }
            let v = if far.multiplicity.upper == Some(1) {
                names.pop().unwrap_or(Value::Null)
            } else {
                Value::Array(names)
            };
            o.values.insert(far.name.clone(), v);
        }
    }
    out
}

/// The same objects as a model writes them.
pub fn instances(m: &Model, objects: &[Obj]) -> Vec<Instance> {
    objects
        .iter()
        .map(|o| {
            let mut slots = Vec::new();
            for c in lineage(m, &o.class) {
                for a in &c.attrs {
                    if let Some(v) = o.values.get(&a.name).and_then(|v| datum(a, v)) {
                        slots.push(Slot {
                            feature: a.id.clone(),
                            value: v,
                        });
                    }
                }
            }
            for a in &m.associations {
                for (i, e) in a.ends.iter().enumerate() {
                    if a.ends.len() != 2 || !conforms(m, &o.class, &a.ends[1 - i].participant) {
                        continue;
                    }
                    let object = |v: &Value| Datum::ObjectDatum {
                        instance: v.as_str().unwrap().to_string(),
                    };
                    let value = match o.values.get(&e.name) {
                        Some(Value::Array(l)) => Datum::ListDatum {
                            items: l.iter().map(object).collect(),
                        },
                        Some(v @ Value::String(_)) => object(v),
                        _ => continue,
                    };
                    slots.push(Slot {
                        feature: e.id.clone(),
                        value,
                    });
                }
            }
            Instance {
                name: o.name.clone(),
                class: o.class.clone(),
                description: None,
                slots,
            }
        })
        .collect()
}

fn datum(a: &Attribute, v: &Value) -> Option<Datum> {
    Some(match (v, &a.r#type) {
        (Value::Null, _) => return None,
        (Value::Array(l), _) => Datum::ListDatum {
            items: l.iter().filter_map(|x| datum(a, x)).collect(),
        },
        (Value::Bool(b), _) => Datum::BoolDatum { value: *b },
        (Value::Number(n), _) => Datum::IntDatum { value: n.as_i64()? },
        // A reference reads as the identifier it is.
        (Value::String(s), TypeRef::ClassTypeRef { .. }) if a.kind == AttrKind::Value => {
            Datum::ObjectDatum {
                instance: s.clone(),
            }
        }
        (Value::String(s), TypeRef::EnumTypeRef { target }) => Datum::LiteralDatum {
            literal: format!("{target}.{s}"),
        },
        (
            Value::String(s),
            TypeRef::PrimTypeRef {
                prim: PrimType::Int | PrimType::Decimal,
            },
        ) => match s.parse() {
            Ok(value) => Datum::IntDatum { value },
            Err(_) => Datum::DecimalDatum { value: s.clone() },
        },
        (Value::String(s), _) => Datum::TextDatum { value: s.clone() },
        (Value::Object(_), _) => return None,
    })
}

/// The gate, when it is built.
pub fn gate() -> Option<PathBuf> {
    let g = std::env::var("QED_CHECK").ok().map_or_else(
        || Path::new(ROOT).join("lean/.lake/build/bin/qed-check"),
        PathBuf::from,
    );
    g.exists().then_some(g)
}

/// The tests run where values may be as deep as the evaluator allows: on a
/// stack as large as the library's.
pub fn deep(test: fn()) {
    let thread = std::thread::Builder::new().stack_size(qed_evaluate::STACK);
    let done = thread.spawn(test).unwrap().join();
    if let Err(e) = done {
        std::panic::resume_unwind(e);
    }
}

/// An expression, for messages.
pub fn text(e: &Expr) -> String {
    tuml::condition_text(e).unwrap_or_else(|_| format!("{e:?}"))
}
