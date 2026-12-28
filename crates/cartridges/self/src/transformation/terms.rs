//! The terms of a transformation compiled: each to a Rust expression of
//! the interpreter's values (or a truth value for a condition), then the
//! mappings, derived attributes, refusals and the entry around them.

use std::fmt::Write;

use qed_model::structure::{Base, Field, Shape};
use qed_model::transformation::{Relation, Term};
use qed_model::tuml::transformation::variable;

use super::{Compiler, ident, refused, rust_var};

/// The variables in scope, innermost last: each name and its Rust variable.
type Env = Vec<(String, String)>;

impl Compiler<'_, '_> {
    fn var(&mut self, name: &str) -> String {
        let n = self.name("_");
        format!("{}{n}", rust_var(name))
    }

    fn lookup(&self, name: &str, env: &Env) -> Result<String, String> {
        if let Some((_, v)) = env.iter().rev().find(|(n, _)| n == name) {
            return Ok(format!("{v}.clone()"));
        }
        if self.globals().iter().any(|g| g == name) {
            return Ok(format!("self.{}.clone()", global(name)));
        }
        Err(format!(
            "\"the {}\" is not in scope",
            qed_model::naming::words(name)
        ))
    }

    /// The inputs, by the variable of their class (`the model`).
    fn globals(&self) -> Vec<String> {
        self.src
            .model
            .classes
            .first()
            .map(|c| vec![variable(&c.name)])
            .unwrap_or_default()
    }

    fn nav(&mut self, name: &str) -> String {
        self.navs.insert(name.to_string());
        format!("nav_{}", qed_cartridge_api::rust::snake(name))
    }

    /// `t` as a value.
    pub(super) fn eval(&mut self, t: &Term, env: &Env) -> Result<String, String> {
        if let Some(why) = refused(t) {
            return Err(format!("{why} is not compiled yet"));
        }
        Ok(match t {
            Term::Var { name } => self.lookup(name, env)?,
            Term::Nav {
                name,
                object,
                distinct,
            } => {
                let o = self.eval(object, env)?;
                let f = self.nav(name);
                if *distinct {
                    format!("(self.{f}({o})?).distinct()")
                } else {
                    format!("self.{f}({o})?")
                }
            }
            Term::First { list } | Term::Last { list } => {
                let (word, f) = if matches!(t, Term::First { .. }) {
                    ("first", "rt::first")
                } else {
                    ("last", "rt::last")
                };
                let l = self.eval(list, env)?;
                let attr = if self.has_attribute(word) {
                    let n = self.nav(word);
                    format!("o @ (Val::Obj(_) | Val::Made(_)) => self.{n}(o)?,")
                } else {
                    String::new()
                };
                format!(
                    "match {l} {{ Val::List(xs) => {f}(xs)?, {attr} other => return Err(format!(\"\\\"the {word} of\\\" needs a list, found {{}}\", other.shape())) }}"
                )
            }
            Term::Before { list, item } => {
                let i = self.eval(item, env)?;
                let l = self.eval(list, env)?;
                let x = self.name("item");
                format!("{{ let {x} = {i}; ({l}).before(&{x})? }}")
            }
            Term::Lookup { class, ids, each } => {
                let v = self.eval(ids, env)?;
                if *each {
                    format!(
                        "match {v} {{ Val::List(items) => Val::List(items.iter().map(|i| self.find({class:?}, i)).collect::<Result<_, _>>()?), other => return Err(format!(\"\\\"each {class} identified by\\\" needs a list of ids, found {{}}\", other.shape())) }}"
                    )
                } else {
                    format!("self.find({class:?}, &{v})?")
                }
            }
            Term::Each {
                variable,
                class: _,
                list,
                condition,
                key,
            } => {
                let l = self.eval(list, env)?;
                let x = self.var(variable);
                let mut inner = env.clone();
                inner.push((variable.clone(), x.clone()));
                let keep = match condition {
                    Some(c) => self.truth(c, &inner)?,
                    None => "true".into(),
                };
                let out = self.name("out");
                let it = self.name("it");
                let mut s = format!(
                    "{{ let mut {out} = Vec::new(); for {it} in ({l}).items(\"\\\"each {} of\\\"\")? {{ let {x} = {it}; if {keep} {{ {out}.push({x}); }} }} ",
                    qed_model::naming::words(variable)
                );
                match key {
                    Some(k) => {
                        let kv = self.truthless(k, &inner)?;
                        let keyed = self.name("keyed");
                        let _ = write!(
                            s,
                            "let mut {keyed} = Vec::new(); for {it} in {out} {{ let {x} = {it}; {keyed}.push(({kv}, {x})); }} rt::sort({keyed})? }}"
                        );
                    }
                    None => {
                        let _ = write!(s, "Val::List({out}) }}");
                    }
                }
                s
            }
            Term::Make {
                made,
                label,
                sources,
            } => {
                let mut args = Vec::new();
                for x in sources {
                    args.push(self.eval(x, env)?);
                }
                let key = (made.clone(), label.clone(), sources.len());
                let n = self.makes.len();
                let k = *self.makes.entry(key).or_insert(n);
                format!("self.make_{k}(vec![{}])?", args.join(", "))
            }
            Term::IntTerm { value } => format!("Val::Int({value})"),
            Term::TextTerm { value } => format!("Val::Text(Cow::Borrowed({value:?}))"),
            Term::TextsTerm { values } => {
                let v: Vec<String> = values
                    .iter()
                    .map(|x| format!("Val::Text(Cow::Borrowed({x:?}))"))
                    .collect();
                format!("Val::List(vec![{}])", v.join(", "))
            }
            Term::Nothing => "Val::Null".into(),
            Term::Join { parts } => {
                let mut vs = Vec::new();
                let mut grouped = Vec::new();
                for p in parts {
                    vs.push(self.eval(p, env)?);
                    grouped.push(matches!(p, Term::Join { .. }).to_string());
                }
                format!(
                    "rt::join(vec![{}], &[{}])?",
                    vs.join(", "),
                    grouped.join(", ")
                )
            }
            Term::Named { naming, text } => {
                let v = self.eval(text, env)?;
                format!("rt::named(&Naming::{naming:?}, {v})?")
            }
            Term::Decimal { count, decimals } => {
                let c = self.eval(count, env)?;
                let d = self.eval(decimals, env)?;
                format!("rt::decimal({c}, {d})?")
            }
            Term::Cases {
                values,
                conditions,
                other,
            } => {
                let mut s = String::new();
                for (v, c) in values.iter().zip(conditions) {
                    let c = self.truth(c, env)?;
                    let v = self.eval(v, env)?;
                    let _ = write!(s, "if {c} {{ {v} }} else ");
                }
                let o = self.eval(other, env)?;
                format!("({s}{{ {o} }})")
            }
            Term::Count { list } => format!("rt::count({})?", self.eval(list, env)?),
            Term::Opposite { part } => format!("rt::opposite({})?", self.eval(part, env)?),
            Term::Difference { left, right } => {
                let l = self.eval(left, env)?;
                let r = self.eval(right, env)?;
                format!("rt::difference({l}, {r})?")
            }
            Term::Numbers { low, high } => format!(
                "rt::numbers_from({}, {})?",
                self.eval(low, env)?,
                self.eval(high, env)?
            ),
            Term::Concatenation { list } => {
                format!("rt::concatenation({})?", self.eval(list, env)?)
            }
            Term::Indented { text, by } => {
                format!("rt::indented({}, {by})?", self.eval(text, env)?)
            }
            Term::ForEach {
                variable,
                list,
                second_variable,
                second_list,
                condition,
                body,
            } => {
                let l = self.eval(list, env)?;
                let x = self.var(variable);
                let mut inner = env.clone();
                inner.push((variable.clone(), x.clone()));
                let (out, k, it) = (self.name("out"), self.name("k"), self.name("it"));
                let mut s = format!("{{ let mut {out} = Vec::new(); ");
                let mut second = String::new();
                if let (Some(v), Some(l2)) = (second_variable, second_list) {
                    let l2 = self.eval(l2, env)?;
                    let ys = self.name("seconds");
                    let y = self.var(v);
                    inner.push((v.clone(), y.clone()));
                    let _ = write!(s, "let {ys} = ({l2}).each(); ");
                    second = format!("let Some({y}) = {ys}.get({k}).cloned() else {{ break }}; ");
                }
                let cond = match condition {
                    Some(c) => format!("if !{} {{ continue; }} ", self.truth(c, &inner)?),
                    None => String::new(),
                };
                let b = self.eval(body, &inner)?;
                let _ = write!(
                    s,
                    "for ({k}, {it}) in ({l}).each().into_iter().enumerate() {{ let {x} = {it}; {second}{cond}match {b} {{ Val::List(xs) => {out}.extend(xs), Val::Null => {{}} x => {out}.push(x), }} }} Val::List({out}) }}"
                );
                s
            }
            Term::Instance { .. } => unreachable!("refused above"),
            Term::TruthTerm { .. }
            | Term::All { .. }
            | Term::Any { .. }
            | Term::Negation { .. }
            | Term::Has { .. }
            | Term::Compare { .. }
            | Term::IsA { .. }
            | Term::Exists { .. } => format!("Val::Bool({})", self.truth(t, env)?),
        })
    }

    /// A sort key: a value.
    fn truthless(&mut self, t: &Term, env: &Env) -> Result<String, String> {
        self.eval(t, env)
    }

    /// `t` as a condition.
    pub(super) fn truth(&mut self, t: &Term, env: &Env) -> Result<String, String> {
        Ok(match t {
            Term::TruthTerm { value } => value.to_string(),
            Term::All { parts } | Term::Any { parts } => {
                let op = if matches!(t, Term::All { .. }) {
                    " && "
                } else {
                    " || "
                };
                let mut ps = Vec::new();
                for p in parts {
                    ps.push(self.truth(p, env)?);
                }
                format!("({})", ps.join(op))
            }
            Term::Negation { part } => format!("!({})", self.truth(part, env)?),
            Term::IsA { object, class } => {
                let o = self.eval(object, env)?;
                format!(
                    "(match {o} {{ Val::Obj(o) => src_is_a(class_of(&o), {class:?}), Val::Made(m) => dst_is_a(made_class(&m), {class:?}), _ => false }})"
                )
            }
            Term::Has {
                object,
                name,
                present,
            } => {
                let o = self.eval(object, env)?;
                let f = self.nav(name);
                format!("(self.{f}({o})?.present() == {present})")
            }
            Term::Compare { lhs, relation, rhs } => {
                let l = self.eval(lhs, env)?;
                let r = self.eval(rhs, env)?;
                let (a, b) = (self.name("l"), self.name("r"));
                let test = match relation {
                    Relation::Equal => format!("{a} == {b}"),
                    Relation::NotEqual => format!("{a} != {b}"),
                    rel => {
                        let op = match rel {
                            Relation::Less => "<",
                            Relation::Greater => ">",
                            Relation::AtLeast => ">=",
                            _ => "<=",
                        };
                        format!("rt::ordered(&{a}, &{b}, |a, b| a {op} b)?")
                    }
                };
                format!("{{ let {a} = {l}; let {b} = {r}; {test} }}")
            }
            Term::Exists {
                variable,
                class,
                list,
                condition,
            } => {
                let l = self.eval(list, env)?;
                let x = self.var(variable);
                let mut inner = env.clone();
                inner.push((variable.clone(), x.clone()));
                let c = self.truth(condition, &inner)?;
                let (found, it) = (self.name("found"), self.name("it"));
                match class {
                    Some(cl) => {
                        let (lv, all) = (self.name("lv"), self.name("all"));
                        format!(
                            "{{ let {lv} = {l}; let mut {all} = Vec::new(); within(&{lv}, &mut {all}); let mut {found} = false; for {it} in {all} {{ if src_is_a(class_of(&{it}), {cl:?}) {{ let {x} = Val::Obj({it}); if {c} {{ {found} = true; break; }} }} }} {found} }}"
                        )
                    }
                    None => format!(
                        "{{ let mut {found} = false; for {it} in ({l}).items(\"\\\"there is a {} of\\\"\")? {{ let {x} = {it}; if {c} {{ {found} = true; break; }} }} {found} }}",
                        qed_model::naming::words(variable)
                    ),
                }
            }
            other => format!("({}).truth()?", self.eval(other, env)?),
        })
    }

    /// Whether a class of either side has an attribute of that name.
    fn has_attribute(&self, name: &str) -> bool {
        [&self.src, &self.dst].iter().any(|s| {
            s.records.values().any(|r| {
                r.fields.iter().any(|f| f.name == name)
                    || r.variants
                        .iter()
                        .any(|k| k.fields.iter().any(|f| f.name == name))
            })
        })
    }

    /// How a value is stored in the field `f` of the target, as a
    /// function from a value to the field's Rust value.
    fn store(&mut self, f: &Field, made: &str) -> Result<String, String> {
        let one = match f.base {
            Base::TruthValue => "rt::to_bool(v)".to_string(),
            Base::Integer => "rt::to_int(v)".to_string(),
            Base::TextValue => "rt::to_text(v)".to_string(),
            Base::DecimalNumber | Base::IdentifierValue => "rt::to_word(v)".to_string(),
            Base::Named => {
                let n = f.named.clone().unwrap_or_default();
                if self.dst.choices.contains(&n) {
                    self.enums.insert(n.clone());
                    format!("rt::to_word(v).and_then(|s| enum_{n}(&s))")
                } else {
                    let r = match self.dst.union_of.get(&n) {
                        Some(_) => {
                            return Err(format!(
                                "{made}: the attribute {} holds one kind of a union",
                                f.name
                            ));
                        }
                        None => n.clone(),
                    };
                    let copy = if self.src.records.contains_key(&r) && self.shared(&r) {
                        format!("Val::Obj(O::{r}(x)) => Ok(x.clone()), ")
                    } else {
                        String::new()
                    };
                    let value = format!(
                        "match v {{ Val::Made(m) => match *m {{ M::{r}(x) => Ok(x), _ => Err(\"an object does not fit\".to_string()) }}, {copy}v => Err(format!(\"{{}} does not fit\", v.shape())) }}"
                    );
                    if f.boxed {
                        format!("({value}).map(Box::new)")
                    } else {
                        value
                    }
                }
            }
        };
        Ok(format!("|v: V<'a>| {one}"))
    }

    /// The function of mapping `k`, and the test of its condition.
    fn mapping(&mut self, k: usize) -> Result<String, String> {
        let m = &self.t.mappings[k];
        let mut env = Env::new();
        let mut binds = String::from("let mut args = args.into_iter(); ");
        for s in &m.sources {
            let x = self.var(&s.variable);
            let _ = write!(binds, "let {x} = args.next().unwrap_or(Val::Null); ");
            env.push((s.variable.clone(), x));
        }
        let mut out = String::new();
        if let Some(c) = &m.condition {
            let c = self.truth(c, &env)?;
            let _ = writeln!(
                out,
                "    fn when_{k}(&self, args: Vec<V<'a>>) -> Result<bool, String> {{\n        {binds}\n        Ok({c})\n    }}\n"
            );
        }
        let Some((record, kind)) = self.dst.holder(&m.made) else {
            return Err(format!("{} is not a class of the target", m.made));
        };
        let r = record.name.clone();
        let fields: Vec<Field> = match kind {
            Some(kd) => record
                .variants
                .iter()
                .find(|x| x.name == kd)
                .map(|x| x.fields.clone())
                .unwrap_or_default(),
            None => record.fields.clone(),
        };
        let kind = kind.map(str::to_string);
        let mut sets = Vec::new();
        let mut lets = String::new();
        for f in &fields {
            let item = m
                .items
                .iter()
                .find(|i| i.field == f.name)
                .ok_or_else(|| format!("Make {}: nothing sets {}", m.made, f.name))?;
            let v = self.eval(&item.value, &env).map_err(|e| {
                format!(
                    "Make {} from {}, {}: {e}",
                    m.made, m.sources[0].class, f.name
                )
            })?;
            let store = self.store(f, &m.made)?;
            let how = match f.shape {
                Shape::Single => "rt::required",
                Shape::Optional => "rt::optional",
                Shape::Many => "rt::many",
            };
            let x = format!("f_{}", snake_field(&f.name));
            let _ = write!(
                lets,
                "let {x} = {how}({v}, {store}).map_err(|e| format!(\"Make {} from {}, {}: {{e}}\"))?;\n        ",
                m.made,
                m.sources[0].class,
                qed_model::naming::words(&f.name)
            );
            sets.push(format!("{}: {x}", ident(&f.name)));
        }
        let value = match &kind {
            Some(kd) if fields.is_empty() => format!("dst::{r}::{kd}"),
            Some(kd) => format!("dst::{r}::{kd} {{ {} }}", sets.join(", ")),
            None => format!("dst::{r} {{ {} }}", sets.join(", ")),
        };
        let _ = writeln!(
            out,
            "    fn map_{k}(&self, args: Vec<V<'a>>) -> R<'a> {{\n        {binds}\n        {lets}Ok(Val::Made(Box::new(M::{r}({value}))))\n    }}\n"
        );
        Ok(out)
    }

    /// `make_K`: the mapping that makes the class from these sources,
    /// chosen as the interpreter chooses it; over a list as first source,
    /// one object per element.
    fn make(&mut self, key: &(String, Option<String>, usize), k: usize) -> String {
        let (made, label, n) = key;
        let mut s = format!(
            "    fn make_{k}(&self, args: Vec<V<'a>>) -> R<'a> {{\n        match &args[0] {{\n            Val::Null => Ok(Val::Null),\n            Val::List(items) => {{\n                let mut out = Vec::new();\n                for i in items.clone() {{\n                    let mut a = args.clone();\n                    a[0] = i;\n                    out.push(self.make_one_{k}(a)?);\n                }}\n                Ok(Val::List(out))\n            }}\n            _ => self.make_one_{k}(args),\n        }}\n    }}\n\n    fn make_one_{k}(&self, args: Vec<V<'a>>) -> R<'a> {{\n        let c = match &args[0] {{\n            Val::Obj(o) => class_of(o),\n            other => return Err(format!(\"a {made} is made from an object, not {{}}\", other.shape())),\n        }};\n        let mut best: Option<(usize, usize)> = None;\n        let mut tie = false;\n"
        );
        for (i, m) in self.t.mappings.iter().enumerate() {
            if !self.dst.ancestors(&m.made).contains(made)
                || m.sources.len() != *n
                || m.label != *label
            {
                continue;
            }
            let when = if m.condition.is_some() {
                format!(" && self.when_{i}(args.clone())?")
            } else {
                String::new()
            };
            let _ = writeln!(
                s,
                "        if let Some(d) = src_distance(c, {:?}) {{ if true{when} {{ match best {{ Some((b, _)) if b < d => {{}} Some((b, _)) if b == d => tie = true, _ => {{ best = Some((d, {i})); tie = false; }} }} }} }}",
                m.sources[0].class
            );
        }
        let _ = write!(
            s,
            "        match best {{\n            Some(_) if tie => Err(format!(\"two mappings make a {made} from a {{c}}\")),\n            Some((_, i)) => match i {{\n"
        );
        for (i, m) in self.t.mappings.iter().enumerate() {
            if self.dst.ancestors(&m.made).contains(made)
                && m.sources.len() == *n
                && m.label == *label
            {
                let _ = writeln!(s, "                {i} => self.map_{i}(args),");
            }
        }
        let _ = write!(
            s,
            "                _ => unreachable!(),\n            }},\n            None => Err(format!(\"no mapping makes {} {made} from {{}} {{c}}\", crate::naming::article(c, false))),\n        }}\n    }}\n\n",
            qed_model::tuml::article(made, false)
        );
        s
    }

    /// The whole program.
    pub(super) fn program(&mut self, path: &str) -> Result<String, String> {
        if self.t.sources.len() != 1 {
            return Err("a transformation of several sources is not compiled yet".into());
        }
        let mut body = String::new();
        for k in 0..self.t.mappings.len() {
            body += &self.mapping(k)?;
        }
        for k in 0..self.t.derived.len() {
            let d = &self.t.derived[k];
            let x = self.var(&variable(&d.class));
            let env = vec![(variable(&d.class), x.clone())];
            let v = self
                .eval(&d.value, &env)
                .map_err(|e| format!("the {} of a {}: {e}", d.name, d.class))?;
            let wrap = if d.many {
                "match v { Val::List(xs) => Val::List(xs), Val::Null => Val::List(Vec::new()), x => Val::List(vec![x]) }"
            } else {
                "v"
            };
            let _ = writeln!(
                body,
                "    fn derived_{k}(&self, this: V<'a>) -> R<'a> {{\n        let depth = self.depth.get();\n        if depth >= 64 {{\n            return Err(\"\\\"the {}\\\" is computed from itself more than 64 deep: a cycle?\".into());\n        }}\n        self.depth.set(depth + 1);\n        let v = self.derived_body_{k}(this);\n        self.depth.set(depth);\n        let v = v?;\n        Ok({wrap})\n    }}\n\n    fn derived_body_{k}(&self, {x}: V<'a>) -> R<'a> {{\n        Ok({v})\n    }}\n",
                qed_model::naming::words(&d.name)
            );
        }
        // Refusals of the source.
        let mut refusals = String::from(
            "    fn refusals(&self, all: &[O<'a>]) -> Result<Vec<String>, String> {\n        let mut out = Vec::new();\n        for o in all {\n            let c = class_of(o);\n",
        );
        for f in &self.t.refusals {
            if self.src.class(&f.class).is_none() {
                return Err(format!("the refusal of a {} of the target", f.class));
            }
            let x = self.var(&variable(&f.class));
            let env = vec![(variable(&f.class), x.clone())];
            let cond = self.truth(&f.condition, &env)?;
            let element = match &f.element {
                Some(e) => self.eval(e, &env)?,
                None => "match (id_of(o), name_of(o)) { (Some(id), _) => Val::Text(Cow::Borrowed(id)), (_, Some(n)) => Val::Text(Cow::Owned(format!(\"{} {n}\", class_words(c)))), _ => Val::Text(Cow::Borrowed(class_words(c))) }".into(),
            };
            let message = self.eval(&f.message, &env)?;
            let _ = writeln!(
                refusals,
                "            if src_is_a(c, {:?}) {{ let {x} = Val::Obj(o.clone()); if {cond} {{ let ev: V<'a> = {element}; let e = rt::to_text(ev).map_err(|e| format!(\"Refuse {}: {{e}}\"))?; let mv: V<'a> = {message}; let m = rt::to_text(mv).map_err(|e| format!(\"Refuse {}: {{e}}\"))?; out.push(format!(\"{{e}}: {{m}}\")); }} }}",
                f.class, f.class, f.class
            );
        }
        refusals += "        }\n        Ok(out)\n    }\n\n";
        // The dispatchers of `Make`, which may name more.
        let mut makes = String::new();
        let mut done = std::collections::BTreeSet::new();
        loop {
            let pending: Vec<_> = self
                .makes
                .iter()
                .filter(|(_, k)| !done.contains(*k))
                .map(|(key, k)| (key.clone(), *k))
                .collect();
            if pending.is_empty() {
                break;
            }
            for (key, k) in pending {
                done.insert(k);
                makes += &self.make(&key, k);
            }
        }
        let navs = self.navs()?;
        let root = self
            .src
            .model
            .classes
            .first()
            .ok_or("the source has no class")?
            .name
            .clone();
        let entry = self.t.mappings.first().ok_or("no mapping")?;
        let made = self
            .dst
            .holder(&entry.made)
            .map(|(r, _)| r.name.clone())
            .ok_or("the entry makes no class of the target")?;
        let mut s = self.header(path);
        s += &self.objects();
        s += &self.walks();
        for e in &self.enums {
            let _ = writeln!(
                s,
                "fn enum_{e}(s: &str) -> Result<dst::{e}, String> {{\n    dst::{e}::ALL.iter().find(|x| x.name() == s).cloned().ok_or_else(|| format!(\"{{s}} is no {e}\"))\n}}\n"
            );
        }
        let g = global(&variable(&root));
        let _ = write!(
            s,
            "struct Run<'a> {{\n    {g}: V<'a>,\n    ids: HashMap<&'static str, HashMap<&'a str, V<'a>>>,\n    depth: std::cell::Cell<usize>,\n}}\n\n/// What the transformation makes of `input`, or why it refuses it.\npub fn run(input: &src::{root}) -> Result<dst::{made}, String> {{\n    let root = Val::Obj(O::{root}(input));\n    let (r, all) = Run::of(input);\n    let refused = r.refusals(&all)?;\n    match r.map_0(vec![root]) {{\n        _ if !refused.is_empty() => Err(refused.join(\"\\n\")),\n        Ok(Val::Made(m)) => match *m {{ M::{made}(x) => Ok(x), _ => Err(\"the entry mapping made another object\".into()) }},\n        Ok(other) => Err(format!(\"the entry mapping made {{}}\", other.shape())),\n        Err(e) => Err(e),\n    }}\n}}\n\nimpl<'a> Run<'a> {{\n    /// A run over `input`: its objects indexed by id.\n    fn of(input: &'a src::{root}) -> (Self, Vec<O<'a>>) {{\n        let root = Val::Obj(O::{root}(input));\n        let mut all = Vec::new();\n        within(&root, &mut all);\n        let mut ids: HashMap<&'static str, HashMap<&'a str, V<'a>>> = HashMap::new();\n        for o in &all {{\n            if let Some(id) = id_of(o) {{\n                for c in src_ancestors(class_of(o)) {{\n                    ids.entry(*c).or_default().entry(id).or_insert_with(|| Val::Obj(o.clone()));\n                }}\n            }}\n        }}\n        (Run {{ {g}: root, ids, depth: std::cell::Cell::new(0) }}, all)\n    }}\n\n    fn find(&self, class: &str, id: &V<'a>) -> R<'a> {{\n        match id {{\n            Val::Text(t) => self.ids.get(class).and_then(|m| m.get(t.as_ref())).cloned().ok_or_else(|| format!(\"no {{class}} has the id \\\"{{t}}\\\"\")),\n            Val::Null => Ok(Val::Null),\n            other => Err(format!(\"an id is a text, found {{}}\", other.shape())),\n        }}\n    }}\n\n"
        );
        s += &body;
        s += &refusals;
        s += &makes;
        s += &navs;
        s += "}\n\n";
        s += &self.alone(&g)?;
        s += &self.context(&root)?;
        Ok(s)
    }
}

impl Compiler<'_, '_> {
    /// One function for each mapping of one source and no label: what it
    /// makes of that object alone, outside any model (the model is
    /// nothing, and nothing is found by id), for parts of the target made
    /// on their own.
    fn alone(&self, g: &str) -> Result<String, String> {
        let mut s = String::new();
        let mut names = std::collections::BTreeMap::new();
        for m in &self.t.mappings {
            if m.sources.len() == 1 && m.label.is_none() {
                *names.entry(snake_field(&m.made)).or_insert(0) += 1;
            }
        }
        for (k, m) in self.t.mappings.iter().enumerate() {
            if m.sources.len() != 1 || m.label.is_some() || k == 0 {
                continue;
            }
            let source = &m.sources[0].class;
            if self.src.class(source).is_none() || self.src.union_of.contains_key(source) {
                continue;
            }
            let Some((record, _)) = self.dst.holder(&m.made) else {
                continue;
            };
            let r = record.name.clone();
            let mut name = snake_field(&m.made);
            if names[&name] > 1 {
                name = format!("{name}_from_{}", snake_field(source));
            }
            let _ = writeln!(
                s,
                "/// The {} made of a {source} alone.\npub fn {name}(x: &src::{source}) -> Result<dst::{r}, String> {{\n    let r = Run {{ {g}: Val::Null, ids: HashMap::new(), depth: std::cell::Cell::new(0) }};\n    match r.map_{k}(vec![Val::Obj(O::{source}(x))])? {{\n        Val::Made(m) => match *m {{ M::{r}(x) => Ok(x), _ => Err(\"the mapping made another object\".into()) }},\n        other => Err(format!(\"the mapping made {{}}\", other.shape())),\n    }}\n}}\n",
                qed_model::naming::words(&m.made)
            );
        }
        Ok(s)
    }
}

impl Compiler<'_, '_> {
    /// `Within`: the mappings run on parts of one input, with its objects
    /// found by id, for parts of the target made on their own.
    fn context(&self, root: &str) -> Result<String, String> {
        let mut s = format!(
            "/// The mappings, run on parts of one {root}.\npub struct Within<'a>(Run<'a>);\n\n/// The mappings within `input`.\npub fn within_input(input: &src::{root}) -> Within<'_> {{\n    Within(Run::of(input).0)\n}}\n\nimpl<'a> Within<'a> {{\n"
        );
        let mut names = std::collections::BTreeMap::new();
        for m in &self.t.mappings {
            if m.label.is_none() {
                *names.entry(snake_field(&m.made)).or_insert(0) += 1;
            }
        }
        for (k, m) in self.t.mappings.iter().enumerate() {
            if m.label.is_some() || k == 0 {
                continue;
            }
            if m.sources.iter().any(|x| {
                self.src.class(&x.class).is_none() || self.src.union_of.contains_key(&x.class)
            }) {
                continue;
            }
            let Some((record, _)) = self.dst.holder(&m.made) else {
                continue;
            };
            let r = record.name.clone();
            let mut name = snake_field(&m.made);
            if names[&name] > 1 {
                name = format!("{name}_from_{}", snake_field(&m.sources[0].class));
            }
            let params: Vec<String> = m
                .sources
                .iter()
                .enumerate()
                .map(|(i, x)| format!("x{i}: &'a src::{}", x.class))
                .collect();
            let args: Vec<String> = m
                .sources
                .iter()
                .enumerate()
                .map(|(i, x)| format!("Val::Obj(O::{}(x{i}))", x.class))
                .collect();
            let _ = writeln!(
                s,
                "    /// The {} made of its sources.\n    pub fn {name}(&self, {}) -> Result<dst::{r}, String> {{\n        match self.0.map_{k}(vec![{}])? {{\n            Val::Made(m) => match *m {{ M::{r}(x) => Ok(x), _ => Err(\"the mapping made another object\".into()) }},\n            other => Err(format!(\"the mapping made {{}}\", other.shape())),\n        }}\n    }}\n",
                qed_model::naming::words(&m.made),
                params.join(", "),
                args.join(", ")
            );
        }
        s += "}\n";
        Ok(s)
    }
}

fn global(name: &str) -> String {
    format!("g_{}", qed_cartridge_api::rust::snake(name))
}

fn snake_field(name: &str) -> String {
    qed_cartridge_api::rust::snake(name)
}
