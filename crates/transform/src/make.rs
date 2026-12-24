//! Making objects of the target: choosing the mapping, setting each
//! attribute, writing the result as canonical JSON, and reading it back.

use super::*;

impl<'a> Run<'a> {
    /// The mapping that makes a `made` from these sources: its first source
    /// is the class of the first value or one it is a kind of, and its
    /// condition, if any, holds of them. When `made` is abstract, the
    /// mappings that make one of its kinds compete: the one whose first
    /// source is closest to the first object's class wins, and two at the
    /// same distance are an error.
    pub(crate) fn mapping(
        &self,
        made: &str,
        label: Option<&str>,
        args: &[V<'a>],
    ) -> Result<&'a Mapping, String> {
        let target = self.models.len() - 1;
        let first = &args[0];
        let mut best: Option<(usize, &'a Mapping)> = None;
        let mut tie = false;
        for m in &self.t.mappings {
            if !self.is_a(target, &m.made, made)
                || m.sources.len() != args.len()
                || m.label.as_deref() != label
            {
                continue;
            }
            let V::Obj(k, c, _) = first else { continue };
            let Ok((sk, sc)) =
                self.source_class_in(&m.sources[0].class, m.sources[0].model.as_deref())
            else {
                continue;
            };
            let Some(d) = (sk == *k).then(|| self.distance(*k, c, sc)).flatten() else {
                continue;
            };
            // `… when CONDITION`: only if it holds of these sources.
            if let Some(cond) = &m.condition {
                let scope: Scope<'a> = m
                    .sources
                    .iter()
                    .zip(args)
                    .map(|(s, a)| (s.variable.clone(), a.clone()))
                    .collect();
                if !self.truth(cond, &scope).map_err(|e| {
                    format!("Make {} from {}, when: {e}", m.made, m.sources[0].class)
                })? {
                    continue;
                }
            }
            match best {
                Some((b, _)) if b < d => {}
                Some((b, _)) if b == d => tie = true,
                _ => {
                    best = Some((d, m));
                    tie = false;
                }
            }
        }
        match (best, first) {
            (Some((_, m)), V::Obj(_, c, _)) if tie => Err(format!(
                "two mappings make a {made} from a {c}: {} and another",
                m.made
            )),
            (Some((_, m)), _) => Ok(m),
            (None, V::Obj(_, c, _)) => Err(format!(
                "no mapping makes {} {made} from {} {c}",
                qed_model::tuml::article(made, false),
                qed_model::tuml::article(c, false)
            )),
            (None, other) => Err(format!(
                "a {made} is made from an object, not {}",
                shape(other)
            )),
        }
    }

    /// How many steps up from `class` reach `of`, if it is one.
    pub(crate) fn distance(&self, model: usize, class: &str, of: &str) -> Option<usize> {
        let mut c = self.class(model, class);
        let mut n = 0;
        while let Some(x) = c {
            if x.name == of {
                return Some(n);
            }
            n += 1;
            c = x
                .superclass
                .as_ref()
                .and_then(|s| self.models[model].classes.iter().find(|y| &y.id == s));
        }
        None
    }

    pub(crate) fn make(&self, m: &'a Mapping, args: &[V<'a>]) -> Result<V<'a>, String> {
        let target = self.models.len() - 1;
        let scope: Scope<'a> = m
            .sources
            .iter()
            .zip(args)
            .map(|(s, a)| (s.variable.clone(), a.clone()))
            .collect();
        let class = self.class(target, &m.made).expect("checked");
        let mut out = Map::new();
        for a in self.attrs(target, class) {
            let item = m
                .items
                .iter()
                .find(|i| i.field == a.name)
                .expect("checked: every attribute is set");
            let v = self.eval(&item.value, &scope).map_err(|e| {
                format!(
                    "Make {} from {}, {}: {e}",
                    m.made,
                    m.sources[0].class,
                    words(&a.name)
                )
            })?;
            let json = self.output(target, a, v).map_err(|e| {
                format!(
                    "Make {} from {}, {}: {e}",
                    m.made,
                    m.sources[0].class,
                    words(&a.name)
                )
            })?;
            out.insert(a.name.clone(), json);
        }
        Ok(V::Made(class.name.as_str(), Value::Object(out)))
    }

    /// The value of an attribute of an object already made (its JSON as
    /// [`Self::output`] wrote it), read back for `the name of the secret`.
    pub(crate) fn made_field(&self, target: usize, a: &'a Attribute, v: &Value) -> V<'a> {
        let one = |x: &Value| -> V<'a> {
            match (&a.r#type, x) {
                (_, Value::Null) => V::Null,
                (_, Value::Bool(b)) => V::Bool(*b),
                (_, Value::Number(n)) => n.as_i64().map_or(V::Null, V::Int),
                (TypeRef::ClassTypeRef { target: c }, x) => {
                    match (self.class(target, c).is_some_and(|k| k.r#abstract), x) {
                        (true, Value::Object(o)) if o.len() == 1 => {
                            let (tag, fields) = o.iter().next().expect("one entry");
                            let tag = self
                                .class(target, tag)
                                .map_or(c.as_str(), |k| k.name.as_str());
                            V::Made(tag, fields.clone())
                        }
                        (true, Value::String(tag)) => V::Made(
                            self.class(target, tag)
                                .map_or(c.as_str(), |k| k.name.as_str()),
                            Value::Null,
                        ),
                        _ => {
                            let name = self
                                .class(target, c)
                                .map_or(c.as_str(), |k| k.name.as_str());
                            V::Made(name, x.clone())
                        }
                    }
                }
                (_, Value::String(s)) => V::Text(s.clone()),
                _ => V::Null,
            }
        };
        if a.multiplicity.upper == Some(1) {
            one(v)
        } else {
            match v {
                Value::Array(items) => V::List(items.iter().map(one).collect()),
                _ => V::List(Vec::new()),
            }
        }
    }

    /// A value as the target attribute stores it, in canonical JSON.
    pub(crate) fn output(&self, target: usize, a: &Attribute, v: V<'a>) -> Result<Value, String> {
        let one = |v: V<'a>| -> Result<Value, String> {
            Ok(match (&a.r#type, v) {
                (_, V::Null) if a.multiplicity.lower == 0 => Value::Null,
                (_, V::Null) => return Err("nothing, where a value is required".into()),
                (
                    TypeRef::PrimTypeRef {
                        prim: PrimType::Bool,
                    },
                    V::Bool(b),
                ) => Value::Bool(b),
                (
                    TypeRef::PrimTypeRef {
                        prim: PrimType::Int,
                    },
                    V::Int(n),
                ) => Value::from(n),
                (TypeRef::PrimTypeRef { .. } | TypeRef::EnumTypeRef { .. }, V::Text(s)) => {
                    Value::String(s)
                }
                // A number where a text is stored is written in digits, as
                // among texts joined.
                (
                    TypeRef::PrimTypeRef {
                        prim: PrimType::String,
                    },
                    V::Int(n),
                ) => Value::String(n.to_string()),
                (TypeRef::ClassTypeRef { target: c }, V::Made(made, x)) => {
                    let abstract_ = self.class(target, c).is_some_and(|x| x.r#abstract);
                    // A kind with no attributes is written by its name, as
                    // the canonical JSON writes it (`"ThisExpression"`).
                    if abstract_ && x.as_object().is_some_and(Map::is_empty) {
                        Value::String(made.to_string())
                    } else if abstract_ {
                        let mut tagged = Map::new();
                        tagged.insert(made.to_string(), x);
                        Value::Object(tagged)
                    } else {
                        x
                    }
                }
                // A reference holds the id of the object it refers to.
                (TypeRef::ClassTypeRef { .. }, V::Text(s)) if a.kind == AttrKind::Ref => {
                    Value::String(s)
                }
                // An object of the input is copied as it is when the input
                // and the output have the same metamodel (a transformation
                // from Qed to Qed keeps what it does not change), or when
                // its class is declared alike in both, from a package they
                // share (the expressions of qed's sentences, step 56a).
                (TypeRef::ClassTypeRef { target: c }, V::Obj(m, class, fields))
                    if (self.models[m].name == self.models[target].name
                        || self.class(m, class).is_some()
                            && self.class(m, class) == self.class(target, class))
                        && self.is_a(target, class, c) =>
                {
                    let abstract_ = self.class(target, c).is_some_and(|x| x.r#abstract);
                    match (abstract_, fields) {
                        (true, Value::Null) => Value::String(class.to_string()),
                        (true, f) => {
                            let mut tagged = Map::new();
                            tagged.insert(class.to_string(), f.clone());
                            Value::Object(tagged)
                        }
                        (false, f) => f.clone(),
                    }
                }
                (_, v) => return Err(format!("{} does not fit", shape(&v))),
            })
        };
        if a.multiplicity.upper == Some(1) {
            one(v)
        } else {
            match v {
                V::Null => Ok(Value::Array(Vec::new())),
                V::List(items) => Ok(Value::Array(
                    items.into_iter().map(one).collect::<Result<_, _>>()?,
                )),
                // A single value is a list of one, as in a derived
                // attribute written with `are`.
                other => Ok(Value::Array(vec![one(other)?])),
            }
        }
    }
}

/// `A followed by B`: texts (and numbers among texts) joined into one text;
/// otherwise a list, where a list adds its elements, nothing adds none, and
/// adjacent texts among lists are one element.
pub(crate) fn join(parts: Vec<V<'_>>) -> Result<V<'_>, String> {
    // Texts joined make one text; with a list among them, each text is an
    // element of the list.
    let texts = parts.iter().any(|p| matches!(p, V::Text(_)))
        && parts
            .iter()
            .all(|p| matches!(p, V::Text(_) | V::Int(_) | V::Null));
    let list = parts.iter().any(|p| matches!(p, V::List(_)));
    if texts {
        let mut out = String::new();
        for p in parts {
            match p {
                V::Text(t) => out.push_str(&t),
                V::Int(n) => out.push_str(&n.to_string()),
                _ => {}
            }
        }
        return Ok(V::Text(out));
    }
    let mut out = Vec::new();
    // Adjacent texts among lists: one element, written as they are joined.
    let mut text: Option<String> = None;
    for p in parts {
        match p {
            V::Text(t) if list => text.get_or_insert_with(String::new).push_str(&t),
            V::Int(n) if list => text
                .get_or_insert_with(String::new)
                .push_str(&n.to_string()),
            V::Null => {}
            V::Text(_) | V::Int(_) | V::Bool(_) => {
                return Err(format!(
                    "\"followed by\" joins texts, or lists and objects, not {} with them",
                    shape(&p)
                ));
            }
            x => {
                out.extend(text.take().map(V::Text));
                match x {
                    V::List(xs) => out.extend(xs),
                    x => out.push(x),
                }
            }
        }
    }
    out.extend(text.map(V::Text));
    Ok(V::List(out))
}
