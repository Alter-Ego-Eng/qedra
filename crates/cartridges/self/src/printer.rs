//! A printing grammar compiled to Rust (step 56a): one function per rule,
//! over the Rust types the self cartridge makes of the metamodel (the
//! structures of `model/transformations/structure.tuml`), writing the
//! tokens the interpreter (`qed_model::grammar::unparse`) writes for the
//! same object as JSON. What the interpreter decides as it goes, the
//! compiler decides once: which attribute a part prints and its type,
//! whether a rule reads the object, which kinds a part can start with.
//!
//! - An alternative, an optional part and each turn of a repetition are
//!   tried and undone when they do not fit (the tokens written, the items
//!   taken from lists), as the interpreter undoes them.
//! - The items taken from each list of an object (`params+=…`) are
//!   counted in a small array, one place per attribute that takes items.
//! - What cannot be typed (a rule printing an object of another class, a
//!   list printed whole) is refused with the rule and the reason.

use std::collections::{BTreeMap, BTreeSet};

use qed_cartridge_api::CartridgeError;
use qed_cartridge_api::rust::{ident as rust_ident, snake};
use qed_model::structure::{Base, Field, Record, Shape, Structure};
use qed_model::{grammar::printing::as_printed, grammars::*};

/// What a value is where the grammar prints it.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Ty {
    Struct(String),
    Union(String),
    Enum(String),
    Bool,
    Int,
    Text,
}

/// A field of a struct or of some kinds of a union.
struct Access {
    ty: Ty,
    shape: Shape,
    /// The Rust type of one value, as a reference to it reads it.
    rust: String,
    /// An expression of type `Option<&T>` (`&T` for a struct's field; `T`
    /// the field's Rust type), and whether it is the plain reference.
    code: String,
    plain: bool,
}

/// The types of a metamodel and of the packages it uses.
struct Types<'s> {
    records: BTreeMap<&'s str, &'s Record>,
    union_of: BTreeMap<&'s str, &'s str>,
    choices: BTreeMap<&'s str, Vec<&'s str>>,
}

impl<'s> Types<'s> {
    fn new(structures: &'s [Structure]) -> Self {
        let mut t = Types {
            records: BTreeMap::new(),
            union_of: BTreeMap::new(),
            choices: BTreeMap::new(),
        };
        for st in structures {
            for c in &st.choices {
                t.choices
                    .entry(&c.name)
                    .or_insert_with(|| c.values.iter().map(|v| v.name.as_str()).collect());
            }
            for r in &st.records {
                t.records.entry(&r.name).or_insert(r);
                for v in &r.variants {
                    t.union_of.entry(&v.name).or_insert(&r.name);
                }
            }
        }
        t
    }

    /// The type of a value of the class or enumeration `name`.
    fn named(&self, name: &str) -> Option<Ty> {
        if self.choices.contains_key(name) {
            return Some(Ty::Enum(name.to_string()));
        }
        if let Some(u) = self.union_of.get(name) {
            return Some(Ty::Union((*u).to_string()));
        }
        let r = self.records.get(name)?;
        Some(if r.union {
            Ty::Union(name.to_string())
        } else {
            Ty::Struct(name.to_string())
        })
    }

    fn field_ty(&self, f: &Field) -> Option<Ty> {
        match f.base {
            Base::TruthValue => Some(Ty::Bool),
            Base::Integer => Some(Ty::Int),
            Base::DecimalNumber | Base::TextValue | Base::IdentifierValue => Some(Ty::Text),
            Base::Named => self.named(f.named.as_deref()?),
        }
    }

    fn rust(ty: &Ty) -> String {
        match ty {
            Ty::Struct(n) | Ty::Union(n) | Ty::Enum(n) => n.clone(),
            Ty::Bool => "bool".into(),
            Ty::Int => "i64".into(),
            Ty::Text => "String".into(),
        }
    }

    /// The field `attribute` of a value of type `ty` named `v`.
    fn access(
        &self,
        ty: &Ty,
        kind: Option<&str>,
        v: &str,
        attribute: &str,
    ) -> Result<Option<Access>, String> {
        let field = rust_ident(&snake(attribute));
        let one = |f: &Field| -> Result<(Ty, Shape, String), String> {
            let t = self
                .field_ty(f)
                .ok_or_else(|| format!("the type of {attribute} is not known"))?;
            let rust = Self::rust(&t);
            Ok((t, f.shape.clone(), rust))
        };
        match ty {
            Ty::Struct(n) => {
                let r = self.records[n.as_str()];
                let Some(f) = r.fields.iter().find(|f| f.name == attribute) else {
                    return Ok(None);
                };
                let (ty, shape, rust) = one(f)?;
                Ok(Some(Access {
                    ty,
                    shape,
                    rust,
                    code: format!("&{v}.{field}"),
                    plain: true,
                }))
            }
            Ty::Union(n) => {
                let r = self.records[n.as_str()];
                let mut kinds = Vec::new();
                let mut found: Option<(Ty, Shape, String)> = None;
                for k in r
                    .variants
                    .iter()
                    .filter(|k| kind.is_none_or(|n| k.name == n))
                {
                    if let Some(f) = k.fields.iter().find(|f| f.name == attribute) {
                        let t = one(f)?;
                        if found.as_ref().is_some_and(|x| *x != t) {
                            return Err(format!(
                                "the kinds of {n} have {attribute} of different types"
                            ));
                        }
                        found = Some(t);
                        kinds.push(format!("{n}::{} {{ {field}, .. }}", k.name));
                    }
                }
                let Some((ty, shape, rust)) = found else {
                    return Ok(None);
                };
                let rest = if kinds.len() < r.variants.len() {
                    ", _ => None"
                } else {
                    ""
                };
                Ok(Some(Access {
                    ty,
                    shape,
                    rust,
                    code: format!(
                        "match {v} {{ {} => Some({field}){rest} }}",
                        kinds.join(" | ")
                    ),
                    plain: false,
                }))
            }
            _ => Ok(None),
        }
    }

    fn is_variant(&self, ty: &Ty, kind: &str) -> bool {
        matches!(ty, Ty::Union(n) if self.records[n.as_str()].variants.iter().any(|k| k.name == kind))
    }

    /// A test that a value of type `ty` named `v` is of one of `kinds`.
    fn is_kind(&self, ty: &Ty, v: &str, kinds: &BTreeSet<String>) -> String {
        let pats: Vec<String> = match ty {
            Ty::Union(n) => self.records[n.as_str()]
                .variants
                .iter()
                .filter(|k| kinds.contains(&k.name))
                .map(|k| {
                    if k.fields.is_empty() {
                        format!("{n}::{}", k.name)
                    } else {
                        format!("{n}::{} {{ .. }}", k.name)
                    }
                })
                .collect(),
            Ty::Enum(n) => self.choices[n.as_str()]
                .iter()
                .filter(|k| kinds.contains(**k))
                .map(|k| format!("{n}::{k}"))
                .collect(),
            Ty::Text => kinds
                .iter()
                .filter(|k| k.starts_with(|c: char| c.is_ascii_uppercase()))
                .map(|k| format!("{k:?}"))
                .collect(),
            _ => Vec::new(),
        };
        if pats.is_empty() {
            return "false".into();
        }
        match ty {
            Ty::Text => format!("matches!({v}.as_str(), {})", pats.join(" | ")),
            _ => format!("matches!({v}, {})", pats.join(" | ")),
        }
    }
}

/// The compiler of one printing grammar.
struct Compiler<'g, 's> {
    g: &'g PrintingGrammar,
    types: Types<'s>,
    rules: BTreeMap<&'g str, &'g Term>,
    /// The type of the objects each rule prints.
    rule_ty: BTreeMap<&'g str, (Ty, Option<String>)>,
    /// Rules whose printing reads the object.
    reads: BTreeSet<&'g str>,
    /// The attributes that take items, by their place in the cursors.
    cursors: Vec<String>,
    fresh: usize,
}

fn reads_object(t: &Term, reads: &BTreeSet<&str>) -> bool {
    match t {
        Term::Assignment { .. } | Term::Case { .. } => true,
        Term::RuleRef { rule } => reads.contains(rule.as_str()),
        Term::Sequence { items } => items.iter().any(|x| reads_object(x, reads)),
        Term::Alternatives { options } => options.iter().any(|x| reads_object(x, reads)),
        Term::Optional { term } | Term::Repetition { term } => reads_object(term, reads),
        _ => false,
    }
}

fn must_fit(t: &Term) -> bool {
    match t {
        Term::Layout {
            kind: LayoutKind::Fits,
            ..
        } => true,
        Term::Sequence { items } => items.first().is_some_and(must_fit),
        _ => false,
    }
}

fn adds(t: &Term, out: &mut BTreeSet<String>) {
    match t {
        Term::Assignment {
            attribute,
            operator,
            term,
        } => {
            if *operator == AssignOperator::AddItem {
                out.insert(attribute.clone());
            }
            adds(term, out);
        }
        Term::Sequence { items } => items.iter().for_each(|x| adds(x, out)),
        Term::Alternatives { options } => options.iter().for_each(|x| adds(x, out)),
        Term::Optional { term } | Term::Repetition { term } => adds(term, out),
        _ => {}
    }
}

/// Where a part is printed: the value, its type, its cursors and the
/// tokens written to.
#[derive(Clone)]
struct At {
    ty: Ty,
    /// The kind of a union the value is known to be: the class of the
    /// rule, or a `#Kind` earlier in the sequence.
    kind: Option<String>,
    v: String,
    c: String,
    out: String,
}

impl<'g, 's> Compiler<'g, 's> {
    fn new(g: &'g PrintingGrammar, structures: &'s [Structure]) -> Result<Self, String> {
        let types = Types::new(structures);
        let rules: BTreeMap<&str, &Term> =
            g.rules.iter().map(|r| (r.name.as_str(), &r.body)).collect();
        let mut rule_ty = BTreeMap::new();
        for r in &g.rules {
            let returns = r
                .returns
                .as_deref()
                .ok_or_else(|| format!("the rule {} says no class it prints", r.name))?;
            let ty = types
                .named(returns)
                .ok_or_else(|| format!("the rule {} prints {returns}, no type", r.name))?;
            let kind = types
                .union_of
                .contains_key(returns)
                .then(|| returns.to_string());
            rule_ty.insert(r.name.as_str(), (ty, kind));
        }
        let mut reads = BTreeSet::new();
        loop {
            let before = reads.len();
            for (name, body) in &rules {
                if reads_object(body, &reads) {
                    reads.insert(*name);
                }
            }
            if reads.len() == before {
                break;
            }
        }
        let mut all = BTreeSet::new();
        for r in &g.rules {
            adds(&r.body, &mut all);
        }
        Ok(Compiler {
            g,
            types,
            rules,
            rule_ty,
            reads,
            cursors: all.into_iter().collect(),
            fresh: 0,
        })
    }

    fn name(&mut self, stem: &str) -> String {
        self.fresh += 1;
        format!("{stem}{}", self.fresh)
    }

    /// The kinds `t` can print when each of its alternatives starts by
    /// choosing one, as the interpreter finds them.
    fn leading(&self, t: &Term, depth: usize) -> Option<BTreeSet<String>> {
        if depth > 8 {
            return None;
        }
        match t {
            Term::Case { kind } => Some(BTreeSet::from([kind.clone()])),
            Term::RuleRef { rule } => self.leading(self.rules.get(rule.as_str())?, depth + 1),
            Term::Sequence { items } => self.leading(items.first()?, depth + 1),
            Term::Alternatives { options } => {
                let mut all = BTreeSet::new();
                for o in options {
                    all.extend(self.leading(o, depth + 1)?);
                }
                Some(all)
            }
            _ => None,
        }
    }

    /// `t` tried: undone when it does not fit.
    fn attempt(&mut self, t: &Term, at: &At) -> Result<String, String> {
        let body = self.term(t, at)?;
        let s = self.name("s");
        Ok(format!(
            "{{ let {s} = (*{c}, {o}.len()); ({body}) || {{ *{c} = {s}.0; {o}.truncate({s}.1); false }} }}",
            c = at.c,
            o = at.out
        ))
    }

    fn term(&mut self, t: &Term, at: &At) -> Result<String, String> {
        let ty = &at.ty;
        let v = &at.v;
        let out = &at.out;
        Ok(match t {
            Term::Literal { text } => format!("rt::keyword({out}, {text:?})"),
            Term::Layout { kind, width } => format!(
                "rt::mark({out}, LayoutKind::{kind:?}, {})",
                match width {
                    Some(w) => format!("Some({w})"),
                    None => "None".into(),
                }
            ),
            Term::Expectation { .. } => "true".into(),
            Term::Lexeme { class } if class == "TUML_ONE" => match ty {
                Ty::Int => format!("*{v} == 1"),
                _ => "false".into(),
            },
            Term::Lexeme { class } if class == "TUML_TRUE" => match ty {
                Ty::Bool => format!("*{v}"),
                _ => "false".into(),
            },
            Term::Lexeme { class } if class == "TUML_SAME_ENDS" => {
                match (
                    self.types.access(ty, at.kind.as_deref(), v, "start")?,
                    self.types.access(ty, at.kind.as_deref(), v, "end")?,
                ) {
                    (Some(a), Some(b)) => format!("({}) == ({})", a.code, b.code),
                    _ => "false".into(),
                }
            }
            Term::Lexeme { class } if class == "TUML_OWN_VARIABLE" => {
                match (
                    self.types.access(ty, at.kind.as_deref(), v, "class")?,
                    self.types.access(ty, at.kind.as_deref(), v, "variable")?,
                ) {
                    (Some(a), Some(b)) => format!(
                        "({}) != &crate::tuml::transformation::variable({})",
                        b.code, a.code
                    ),
                    _ => "false".into(),
                }
            }
            Term::Lexeme { class } if class == "TUML_COLLECTED" => match ty {
                Ty::Struct(n) if n == "Collected" => {
                    format!("rt::written({out}, crate::tuml::collected({v}))")
                }
                _ => "false".into(),
            },
            Term::Lexeme { class } => match ty {
                Ty::Text => format!("rt::word({out}, {class:?}, {v}.clone())"),
                Ty::Int | Ty::Bool => format!("rt::word({out}, {class:?}, {v}.to_string())"),
                Ty::Enum(_) => format!("rt::word({out}, {class:?}, {v}.name().to_string())"),
                _ => "false".into(),
            },
            Term::Case { kind } => self.types.is_kind(ty, v, &BTreeSet::from([kind.clone()])),
            Term::RuleRef { rule } => {
                let Some(rt) = self.rule_ty.get(rule.as_str()) else {
                    return Err(format!("no rule {rule}"));
                };
                if rt.0 != *ty {
                    return Err(format!("the rule {rule} prints a {rt:?}, here a {ty:?}"));
                }
                format!("r_{rule}({v}, {}, {out}, d + 1)", at.c)
            }
            Term::Sequence { items } => {
                // A sequence with a `#Kind` prints only that kind: every
                // part of it reads the value as that kind.
                let mut here = at.clone();
                for x in items {
                    if let Term::Case { kind } = x
                        && self.types.is_variant(&here.ty, kind)
                    {
                        here.kind = Some(kind.clone());
                    }
                }
                let mut parts = Vec::new();
                for x in items {
                    if let Some(check) = self.may_fit(x, &here)? {
                        parts.push(check);
                    }
                }
                parts.push(self.sequence(items, &here)?);
                format!("({})", parts.join(" && "))
            }
            Term::Alternatives { options } if options.iter().any(must_fit) => {
                let ch = self.name("ch");
                let after = self.name("after");
                let label = self.name("'alt");
                let mut s = format!(
                    "{{ let mut {ch}: Vec<Vec<Token>> = Vec::new(); let mut {after} = None; {label}: {{ "
                );
                for x in options {
                    let c = self.name("c");
                    let o = self.name("o");
                    let inner = At {
                        c: c.clone(),
                        out: o.clone(),
                        ..at.clone()
                    };
                    let body = self.term(x, &inner)?;
                    s += &format!(
                        "{{ let {c} = &mut {{ *{} }}; let {o} = &mut Vec::new(); if {body} {{ {ch}.push(std::mem::take({o})); {after}.get_or_insert(*{c}); {} }} }} ",
                        at.c,
                        if must_fit(x) {
                            String::new()
                        } else {
                            format!("break {label};")
                        }
                    );
                }
                s += &format!(
                    "}} match {after} {{ Some(a) => {{ *{} = a; rt::choices({out}, {ch}); true }} None => false }} }}",
                    at.c
                );
                s
            }
            Term::Alternatives { options } => {
                let mut parts = Vec::new();
                for x in options {
                    parts.push(self.attempt(x, at)?);
                }
                format!("({})", parts.join(" || "))
            }
            Term::Optional { term } => {
                if reads_object(term, &self.reads) {
                    format!("{{ let _ = {}; true }}", self.attempt(term, at)?)
                } else {
                    "true".into()
                }
            }
            Term::Repetition { term } => {
                if !reads_object(term, &self.reads) {
                    return Ok("true".into());
                }
                let before = self.name("before");
                let len = self.name("len");
                let body = self.term(term, at)?;
                let marks = self.marks(term, &at.c);
                format!(
                    "{{ {marks}loop {{ let {before} = *{c}; let {len} = {out}.len(); if !{body} {{ *{c} = {before}; {out}.truncate({len}); break; }} if *{c} == {before} {{ break; }} }} true }}",
                    c = at.c
                )
            }
            Term::Assignment {
                attribute,
                operator,
                term,
            } => self.assignment(attribute, operator, term, at)?,
        })
    }

    /// Whether the object `v` of type `ty` was printed whole: each list
    /// taken from (its cursor's high bit) has no item left (step 56a).
    fn whole(&self, ty: &Ty, v: &str, c: &str) -> String {
        let check = |this: &Self, fields: &[Field], at: &dyn Fn(&str) -> String| {
            let parts: Vec<String> = fields
                .iter()
                .filter(|f| f.shape == Shape::Many)
                .filter_map(|f| {
                    let k = this.cursors.iter().position(|n| *n == f.name)?;
                    Some(format!(
                        "({c}[{k}] & 0x8000 == 0 || {}.len() == ({c}[{k}] & 0x7fff) as usize)",
                        at(&rust_ident(&snake(&f.name)))
                    ))
                })
                .collect();
            parts
        };
        match ty {
            Ty::Struct(n) => {
                let parts = check(self, &self.types.records[n.as_str()].fields, &|f| {
                    format!("{v}.{f}")
                });
                if parts.is_empty() {
                    "true".into()
                } else {
                    format!("({})", parts.join(" && "))
                }
            }
            Ty::Union(n) => {
                let mut arms = Vec::new();
                for k in &self.types.records[n.as_str()].variants {
                    let parts = check(self, &k.fields, &|f| f.to_string());
                    if parts.is_empty() {
                        continue;
                    }
                    let names: Vec<String> = k
                        .fields
                        .iter()
                        .filter(|f| f.shape == Shape::Many && self.cursors.contains(&f.name))
                        .map(|f| rust_ident(&snake(&f.name)))
                        .collect();
                    arms.push(format!(
                        "{n}::{} {{ {}, .. }} => {}",
                        k.name,
                        names.join(", "),
                        parts.join(" && ")
                    ));
                }
                // A union whose every kind has lists is matched whole.
                let rest = if arms.len() < self.types.records[n.as_str()].variants.len() {
                    ", _ => true"
                } else {
                    ""
                };
                if arms.is_empty() {
                    "true".into()
                } else {
                    format!("(match {v} {{ {}{rest} }})", arms.join(", "))
                }
            }
            _ => "true".into(),
        }
    }

    /// Marks the lists `t` takes items from as taken from, so that a
    /// repetition that takes none still has them printed whole.
    fn marks(&self, t: &Term, c: &str) -> String {
        taken_from(t)
            .iter()
            .filter_map(|a| self.cursors.iter().position(|n| n == a))
            .map(|k| format!("{c}[{k}] |= 0x8000; "))
            .collect()
    }

    /// The items of a sequence in turn. A repetition followed by more
    /// items takes all it can, then gives items back one at a time while
    /// what follows does not fit: `{ "," items+=x } "and" items+=x` writes
    /// `a, b and c` (step 56a), as the interpreter does.
    fn sequence(&mut self, items: &[Term], at: &At) -> Result<String, String> {
        let Some((first, rest)) = items.split_first() else {
            return Ok("true".into());
        };
        match first {
            Term::Repetition { term } if !rest.is_empty() && reads_object(term, &self.reads) => {
                let states = self.name("states");
                let before = self.name("before");
                let len = self.name("len");
                let ok = self.name("ok");
                let body = self.term(term, at)?;
                let after = self.sequence(rest, at)?;
                let marks = self.marks(term, &at.c);
                Ok(format!(
                    "{{ {marks}let mut {states} = vec![(*{c}, {out}.len())]; loop {{ let {before} = *{c}; let {len} = {out}.len(); if !{body} {{ *{c} = {before}; {out}.truncate({len}); break; }} {states}.push((*{c}, {out}.len())); if *{c} == {before} {{ break; }} }} let mut {ok} = false; while let Some(s) = {states}.pop() {{ *{c} = s.0; {out}.truncate(s.1); if {after} {{ {ok} = true; break; }} }} {ok} }}",
                    c = at.c,
                    out = at.out
                ))
            }
            _ if rest.is_empty() => self.term(first, at),
            _ => Ok(format!(
                "{} && {}",
                self.term(first, at)?,
                self.sequence(rest, at)?
            )),
        }
    }

    /// `x=…`, `x?=…`, `x+=…`.
    fn assignment(
        &mut self,
        attribute: &str,
        operator: &AssignOperator,
        term: &Term,
        at: &At,
    ) -> Result<String, String> {
        let found = self
            .types
            .access(&at.ty, at.kind.as_deref(), &at.v, attribute)?;
        // `x=ABSENT` fits an attribute with no value, or a kind without it.
        if matches!(term, Term::Lexeme { class } if class == "ABSENT") {
            return Ok(match found {
                None => "true".into(),
                Some(a) => match (a.shape, a.plain) {
                    (Shape::Optional, true) => format!("({}).is_none()", a.code),
                    (Shape::Optional, false) => {
                        format!("({}).is_none_or(|x| x.is_none())", a.code)
                    }
                    (_, true) => "false".into(),
                    (_, false) => format!("({}).is_none()", a.code),
                },
            });
        }
        let Some(a) = found else {
            return Ok("false".into());
        };
        let x = self.name("x");
        // A value printed by `term` with cursors of its own.
        let inner = |this: &mut Self, x: &str| -> Result<String, String> {
            // A word assigned (`what="operation"`): for that value only.
            if let (Term::Literal { text }, Ty::Text) = (term, &a.ty) {
                let k = format!("rt::keyword({}, {text:?})", at.out);
                return Ok(format!("({x}.as_str() == {text:?} && {k})"));
            }
            let c = this.name("c");
            let body = this.term(
                term,
                &At {
                    ty: a.ty.clone(),
                    kind: None,
                    v: x.to_string(),
                    c: c.clone(),
                    out: at.out.clone(),
                },
            )?;
            Ok(if body.contains(c.as_str()) {
                let whole = this.whole(&a.ty, x, &c);
                format!("{{ let {c} = &mut [0u16; CURSORS]; {body} && {whole} }}")
            } else {
                body
            })
        };
        let rust = a.rust.clone();
        Ok(match operator {
            AssignOperator::SetValue => match a.shape {
                Shape::Single => {
                    let body = inner(self, &x)?;
                    if a.plain {
                        format!("{{ let {x}: &{rust} = {}; {body} }}", a.code)
                    } else {
                        format!(
                            "match {} {{ Some({x}) => {{ let {x}: &{rust} = {x}; {body} }} None => false }}",
                            a.code
                        )
                    }
                }
                Shape::Optional => {
                    let body = inner(self, &x)?;
                    let value = if a.plain {
                        format!("({}).as_ref()", a.code)
                    } else {
                        format!("({}).and_then(|{x}| {x}.as_ref())", a.code)
                    };
                    format!(
                        "match {value} {{ Some({x}) => {{ let {x}: &{rust} = {x}; {body} }} None => false }}"
                    )
                }
                Shape::Many => {
                    return Err(format!("{attribute} is a list, printed whole"));
                }
            },
            AssignOperator::SetFlag => {
                if a.ty != Ty::Bool || a.shape != Shape::Single {
                    return Err(format!("{attribute} is not a truth value"));
                }
                let body = self.term(term, at)?;
                if a.plain {
                    format!("(*{} && {body})", a.code)
                } else {
                    format!("(matches!({}, Some(true)) && {body})", a.code)
                }
            }
            AssignOperator::AddItem => {
                if a.shape != Shape::Many {
                    return Err(format!("{attribute} is not a list"));
                }
                let k = self
                    .cursors
                    .iter()
                    .position(|n| n == attribute)
                    .expect("every attribute that takes items has a cursor");
                // A cursor's high bit says its list was taken from (an
                // object is printed whole); `x+=END` fits where no item is
                // left (step 56a).
                if matches!(term, Term::Lexeme { class } if class == "END") {
                    return Ok(if a.plain {
                        format!(
                            "(({}).len() == ({c}[{k}] & 0x7fff) as usize)",
                            a.code,
                            c = at.c
                        )
                    } else {
                        format!(
                            "({}).is_some_and(|l| l.len() == ({c}[{k}] & 0x7fff) as usize)",
                            a.code,
                            c = at.c
                        )
                    });
                }
                let body = inner(self, &x)?;
                let list = if a.plain {
                    format!("({}).get(({c}[{k}] & 0x7fff) as usize)", a.code, c = at.c)
                } else {
                    format!(
                        "({}).and_then(|l| l.get(({c}[{k}] & 0x7fff) as usize))",
                        a.code,
                        c = at.c
                    )
                };
                format!(
                    "match {list} {{ Some({x}) => {{ {c}[{k}] = (({c}[{k}] & 0x7fff) + 1) | 0x8000; let {x}: &{rust} = {x}; {body} }} None => false }}",
                    c = at.c
                )
            }
        })
    }

    /// The interpreter's check before a sequence prints: a value it
    /// assigns is of a kind its term can start with.
    fn may_fit(&mut self, t: &Term, at: &At) -> Result<Option<String>, String> {
        let Term::Assignment {
            attribute,
            operator: AssignOperator::SetValue,
            term,
        } = t
        else {
            return Ok(None);
        };
        let Some(kinds) = self.leading(term, 0) else {
            return Ok(None);
        };
        let Some(a) = self
            .types
            .access(&at.ty, at.kind.as_deref(), &at.v, attribute)?
        else {
            return Ok(None);
        };
        let x = self.name("k");
        let test = self.types.is_kind(&a.ty, &x, &kinds);
        Ok(Some(match (a.shape, a.plain) {
            (Shape::Many, _) => "false".into(),
            (Shape::Single, true) => format!("{{ let {x}: &{} = {}; {test} }}", a.rust, a.code),
            // A kind without the attribute: nothing to check.
            (Shape::Single, false) => format!(
                "match {} {{ Some({x}) => {{ let {x}: &{} = {x}; {test} }} None => true }}",
                a.code, a.rust
            ),
            (Shape::Optional, true) => format!(
                "match ({}).as_ref() {{ Some({x}) => {{ let {x}: &{} = {x}; {test} }} None => false }}",
                a.code, a.rust
            ),
            (Shape::Optional, false) => format!(
                "match {} {{ Some(Some({x})) => {{ let {x}: &{} = {x}; {test} }} Some(None) => false, None => true }}",
                a.code, a.rust
            ),
        }))
    }

    fn compile(
        mut self,
        entry: &str,
        source: &str,
        module: &str,
        fragments: &[(&str, &str)],
    ) -> Result<String, String> {
        let mut s = format!(
            "// @generated by qed cartridge `self` from {source}. Do not edit.\n\
             // Regenerate with `qed gen self`; CI checks that this file is a fixed point.\n\
             //! The printing grammar `{}` compiled to Rust (step 56a).\n\n",
            self.g.name
        );
        s += "#![allow(clippy::all, unused_parens, unused_braces, unused_variables)]\n\n";
        s += "use crate::grammar::compiled::{self as rt, DEPTH};\n";
        s += "use crate::grammar::unparse::Token;\n";
        s += "use crate::grammars::LayoutKind;\n";
        s += &format!("use crate::{module}::*;\n\n");
        s += &format!(
            "/// The places of the items taken from each list: {}.\nconst CURSORS: usize = {};\n\n",
            if self.cursors.is_empty() {
                "none".to_string()
            } else {
                self.cursors.join(", ")
            },
            self.cursors.len().max(1)
        );
        let entry_ty = self
            .rule_ty
            .get(entry)
            .map(|t| t.0.clone())
            .ok_or_else(|| format!("no rule {entry}"))?;
        s += &format!(
            "/// The text of a {t}, as the grammar prints it.\npub fn print(v: &{t}) -> Option<String> {{\n    let mut out = Vec::new();\n    let c = &mut [0u16; CURSORS];\n    if r_{entry}(v, c, &mut out, 0) && {whole} {{\n        Some(crate::grammar::unparse::marked(&out, {}, {}))\n    }} else {{\n        None\n    }}\n}}\n",
            self.g.indentation.unwrap_or(2),
            self.g.width.unwrap_or(100),
            t = Types::rust(&entry_ty),
            whole = self.whole(&entry_ty, "v", "c"),
        );
        // Parts of the language printed alone (a condition, a value), for
        // reviews, diagrams and generators: every rule of a class the
        // grammar shares with its model's source.
        for (name, f) in fragments {
            let Some((ty, _)) = self.rule_ty.get(*name).cloned() else {
                continue;
            };
            s += &format!(
                "\n/// A {t} alone, as the rule `{name}` prints it.\npub fn {f}(v: &{t}) -> Option<String> {{\n    let mut out = Vec::new();\n    let c = &mut [0u16; CURSORS];\n    if r_{name}(v, c, &mut out, 0) && {whole} {{\n        Some(crate::grammar::unparse::marked(&out, {}, usize::MAX))\n    }} else {{\n        None\n    }}\n}}\n",
                self.g.indentation.unwrap_or(2),
                t = Types::rust(&ty),
                whole = self.whole(&ty, "v", "c"),
            );
        }
        let rules: Vec<(&str, &Term)> = self
            .g
            .rules
            .iter()
            .map(|r| (r.name.as_str(), &r.body))
            .collect();
        for (name, body) in rules {
            let (ty, kind) = self.rule_ty[name].clone();
            self.fresh = 0;
            let at = At {
                ty: ty.clone(),
                kind,
                v: "v".into(),
                c: "c".into(),
                out: "out".into(),
            };
            let code = self
                .term(body, &at)
                .map_err(|e| format!("rule {name}: {e}"))?;
            s += &format!(
                "\nfn r_{name}(v: &{}, c: &mut [u16; CURSORS], out: &mut Vec<Token>, d: usize) -> bool {{\n    d <= DEPTH && {code}\n}}\n",
                Types::rust(&ty)
            );
        }
        Ok(s)
    }
}

/// The Rust printer of `grammar`, which prints from the rule `entry`
/// objects of the metamodel whose structures (and its packages') are
/// `structures`.
pub fn compile(
    grammar: &PrintingGrammar,
    structures: &[Structure],
    entry: &str,
    source: &str,
    module: &str,
    fragments: &[(&str, &str)],
) -> Result<String, CartridgeError> {
    Compiler::new(&as_printed(grammar), structures)
        .and_then(|c| c.compile(entry, source, module, fragments))
        .map_err(|e| CartridgeError::Transformation(format!("{}: {e}", grammar.name)))
}

/// The lists a term takes items from itself (`x+=…`).
fn taken_from(t: &Term) -> Vec<String> {
    match t {
        Term::Assignment {
            attribute,
            operator: AssignOperator::AddItem,
            ..
        } => vec![attribute.clone()],
        Term::Sequence { items } => items.iter().flat_map(taken_from).collect(),
        Term::Alternatives { options } => options.iter().flat_map(taken_from).collect(),
        Term::Optional { term } | Term::Repetition { term } => taken_from(term),
        _ => Vec::new(),
    }
}

/// qed's own language as `model/grammar/tuml.print.ebnf` prints it, over
/// the sentences of `model/self/sentences.tuml`.
/// The rules printed alone, and the function each is printed by.
const FRAGMENTS: &[(&str, &str)] = &[
    ("condition", "condition"),
    ("value", "value"),
    ("attribute_type", "attribute_type"),
    ("end_text", "end_text"),
    ("transition_label", "transition_label"),
    ("query_text", "query_text"),
    ("instance_declaration", "instance"),
    ("head", "head"),
    ("block", "block"),
    ("attribute_line", "attribute_line"),
    ("state_name", "state_name"),
    ("transition_line", "transition_line"),
    ("slot_line", "slot_line"),
];

pub fn tuml() -> Result<String, CartridgeError> {
    let grammar = qed_model::grammar::printing::parse_ebnf(
        "tuml.print",
        include_str!("../../../../model/grammar/tuml.print.ebnf"),
    )
    .map_err(CartridgeError::Transformation)?;
    let structure = qed_cartridge_api::structure::structure(qed_model::metamodels::sentences())?;
    compile(
        &grammar,
        &[structure],
        "document",
        "model/grammar/tuml.print.ebnf",
        "sentences",
        FRAGMENTS,
    )
}

/// The transformation language as `model/grammar/transformation.print.ebnf`
/// prints it, over the IR of `model/self/transformation.tuml` itself.
pub fn transformation(metamodel: &qed_model::ir::Model) -> Result<String, CartridgeError> {
    let grammar = qed_model::grammar::printing::parse_ebnf(
        "transformation.print",
        include_str!("../../../../model/grammar/transformation.print.ebnf"),
    )
    .map_err(CartridgeError::Transformation)?;
    let structure = qed_cartridge_api::structure::structure(metamodel)?;
    compile(
        &grammar,
        &[structure],
        "transformation",
        "model/grammar/transformation.print.ebnf",
        "transformation",
        &[],
    )
}

/// Patches as `model/grammar/patch.print.ebnf` prints them, over
/// `model/self/patches.tuml`.
pub fn patches(metamodel: &qed_model::ir::Model) -> Result<String, CartridgeError> {
    let grammar = qed_model::grammar::printing::parse_ebnf(
        "patch.print",
        include_str!("../../../../model/grammar/patch.print.ebnf"),
    )
    .map_err(CartridgeError::Transformation)?;
    let structure = qed_cartridge_api::structure::structure(metamodel)?;
    compile(
        &grammar,
        &[structure],
        "patch",
        "model/grammar/patch.print.ebnf",
        "patches",
        &[],
    )
}

/// Questions as `model/grammar/question.print.ebnf` prints them, over
/// `model/self/questions.tuml`.
pub fn questions(metamodel: &qed_model::ir::Model) -> Result<String, CartridgeError> {
    let grammar = qed_model::grammar::printing::parse_ebnf(
        "question.print",
        include_str!("../../../../model/grammar/question.print.ebnf"),
    )
    .map_err(CartridgeError::Transformation)?;
    let structure = qed_cartridge_api::structure::structure(metamodel)?;
    compile(
        &grammar,
        &[structure],
        "question",
        "model/grammar/question.print.ebnf",
        "questions",
        &[],
    )
}

/// Answers as `model/grammar/answer.print.ebnf` prints them, over
/// `model/self/answers.tuml`.
pub fn answers(metamodel: &qed_model::ir::Model) -> Result<String, CartridgeError> {
    let grammar = qed_model::grammar::printing::parse_ebnf(
        "answer.print",
        include_str!("../../../../model/grammar/answer.print.ebnf"),
    )
    .map_err(CartridgeError::Transformation)?;
    let structure = qed_cartridge_api::structure::structure(metamodel)?;
    compile(
        &grammar,
        &[structure],
        "answer",
        "model/grammar/answer.print.ebnf",
        "answers",
        &[],
    )
}
