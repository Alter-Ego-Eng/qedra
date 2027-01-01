//! Name resolution: syntax tree -> IR. Assigns qualified-name ids, resolves
//! types, attribute and parameter references, and enumeration values.
//! Deterministic: declaration order is preserved; lookups use ordered maps.
//!
//! Only what is needed to build a well-typed IR value is checked here; model
//! well-formedness (reachability, typing of rules, …) is the Lean gate's job.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};

use super::Error;
use super::lexer::Pos;
use super::names::{camel, is_valid_word, move_words, transition_id, trigger_words, words};
use super::syntax::{
    self, AttrDecl, BinOp, Decl, Document, Ident, LiteralDecl, Mark, Mult, Name, ParamDecl,
    RangeDecl, TypeSpec,
};
use crate::IR_VERSION;
use crate::ir::{
    Assignment, Association, AssociationEnd, AttrKind, Attribute, BinaryOp, Call, Case, Class,
    CodeElement, CodeKind, Derived, Enum, EnumLiteral, Event, Expr, Invariant, ListOp, ListUpdate,
    Model, Multiplicity, Operation, Parameter, PrimType, Query, Range, Requirement, State,
    StateAction, StateMachine, TextFormat, Transition, TypeRef, UnaryOp,
};

mod actors;
mod document;

mod machines;

mod examples;
mod requirements;
mod scenarios;

mod collected;
mod queries;
mod sequences;

mod conversions;
mod expressions;
mod kinds;
mod texts;

mod instances;
pub(crate) mod participles;
mod preferences;
mod readings;
mod synonyms;

/// The identifier of an element defined in code, from its symbol alone (so
/// that the quoted and unquoted spellings of a symbol agree): an operation
/// whose symbol is words joined by `_` gets the name of those words
/// (`bulk_create`: `bulkCreate`); anything else keeps its symbol.
pub fn code_id(kind: syntax::CodeDeclKind, code: &str) -> String {
    match kind {
        syntax::CodeDeclKind::Operation => match code_words(code) {
            Some(w) => camel(&w),
            None => code.to_string(),
        },
        syntax::CodeDeclKind::Type => code.to_string(),
    }
}

/// The words of an operation's symbol, if it can be written as a name:
/// lowercase words joined by `_`, none of them reserved.
pub fn code_words(code: &str) -> Option<Vec<String>> {
    let w: Vec<String> = code.split('_').map(String::from).collect();
    w.iter()
        .all(|x| {
            is_valid_word(x)
                && x.starts_with(|c: char| c.is_ascii_lowercase())
                && !syntax::RESERVED.contains(&x.as_str())
        })
        .then_some(w)
}

/// Resolve a document; the first problem if any.
pub fn resolve(doc: &Document) -> Result<Model, Error> {
    resolve_all(doc).map_err(|mut errors| errors.remove(0))
}

/// Resolve a document and report every problem, in source order. A
/// declaration, attribute, case or transition with a problem is skipped and
/// the rest resolved; a reference to a skipped element is not reported again
/// (its problem is the root cause).
pub fn resolve_all(doc: &Document) -> Result<Model, Vec<Error>> {
    resolve_all_with(doc, &[])
}

/// Like [`resolve_all`], with the models this one uses (and the models they
/// use, in any order): their enumerations and classes are in scope, as if
/// declared before this model's own, and are not part of the result
/// (step 32a).
pub fn resolve_all_with(doc: &Document, used: &[Model]) -> Result<Model, Vec<Error>> {
    let mut r = Resolver::default();
    let (doc, synonym_errors) = synonyms::canonical(doc, used);
    for e in synonym_errors {
        r.note(e);
    }
    let model = r.run(&doc, used);
    let quiet = r.quiet.into_inner();
    let mut errors: Vec<Error> = r
        .errors
        .into_inner()
        .into_iter()
        .filter(|e| !quiet.contains(&e.pos))
        .collect();
    if errors.is_empty() {
        return Ok(model);
    }
    errors.sort_by_key(|e| e.pos);
    errors.dedup();
    Err(errors)
}

#[derive(Default)]
struct Resolver {
    /// Enumeration name -> literal names.
    enums: BTreeMap<String, Vec<String>>,
    /// Enumeration name -> other name of a value -> the value (step 37a).
    value_synonyms: BTreeMap<String, BTreeMap<String, String>>,
    /// Class name -> index in `Model::classes`.
    classes: BTreeMap<String, usize>,
    /// Superclass of each class, by name.
    supers: BTreeMap<String, Option<String>>,
    /// The kinds of texts declared here or in a model used, by name.
    formats: BTreeMap<String, TextFormat>,
    /// The most characters of a text that says nothing itself.
    text_maximum: Option<i64>,
    /// Every top-level name (types and associations share one namespace).
    names: BTreeSet<String>,
    /// Problems found so far, in the order found.
    errors: RefCell<Vec<Error>>,
    /// Elements skipped because of a problem: `Class.attribute`,
    /// `operation(parameter)`.
    failed: RefCell<BTreeSet<String>>,
    /// Positions of references to skipped elements: follow-on problems,
    /// not reported.
    quiet: RefCell<Vec<Pos>>,
    /// Every derived value written, `Class.name`, to explain a use before
    /// its declaration and an attempt to set one.
    derived: BTreeSet<String>,
    /// Type name -> the used model that declares it (step 32a).
    origin: BTreeMap<String, String>,
    /// Types of other models named here before they are known: only
    /// references to them are allowed.
    forward: BTreeSet<String>,
    /// The operation whose body is being read, when it states a measure:
    /// its body may call it (step 35b).
    recursive: RefCell<Option<Operation>>,
    /// What the kind tests around the condition being read show: each
    /// object with a kind it is of there (step 58).
    known: RefCell<Vec<(Expr, String)>>,
}

#[derive(Clone)]
struct Scope<'m> {
    model: &'m Model,
    /// None: the body of an operation, which sees only its parameters.
    class: Option<usize>,
    params: &'m [Parameter],
    /// In a postcondition: `the X before the event` may be read.
    post: bool,
    /// The element of the innermost quantifier: what `its` refers to.
    bound: Option<syntax::Name>,
}

/// Whether the model text declares the element an item names (which may
/// still have been skipped because of a problem of its own).
fn written(
    doc: &Document,
    model: &Model,
    context: Option<&Ident>,
    item: &syntax::TraceItem,
) -> bool {
    use syntax::TraceItem as T;
    let Some(context) = context else {
        return false;
    };
    doc.decls.iter().any(|d| match (d, item) {
        (
            Decl::Rule {
                name, context: c, ..
            },
            T::Rule(text, _),
        ) => {
            // The rule, or one of that name skipped because its class does
            // not resolve.
            name == text
                && (c.text == context.text || !model.classes.iter().any(|k| k.name == c.text))
        }
        (Decl::StateMachine { context: c, .. }, _) if c.text != context.text => false,
        (Decl::StateMachine { name, .. }, T::StateMachine(m)) => name.text == m.text,
        (Decl::StateMachine { states, .. }, T::State(st)) => {
            states.iter().any(|x| x.name.text == st.text)
        }
        (
            Decl::StateMachine {
                name,
                states,
                transitions,
                ..
            },
            T::Transition {
                event,
                way,
                source,
                target,
                ..
            },
        ) => transitions.iter().any(|t| {
            // The same transition, or one of the same event and source that
            // was skipped (its target may be the misspelled part).
            let id = transition_id(
                &format!("{}.{}", context.text, name.text),
                &t.source.text,
                &t.target.text,
                &camel(&t.event.words),
                t.way(),
            );
            let skipped = !model
                .classes
                .iter()
                .filter_map(|c| c.statemachine.as_ref())
                .any(|sm| sm.transitions.iter().any(|x| x.id == id));
            let same = t.event.words == event.words
                && t.way() == *way
                && t.source.text == source.text
                && t.target.text == target.text;
            // A skipped transition of the same event that agrees on one end:
            // its other end may be the misspelled part.
            // Both ends of the item must be states the machine declares: a
            // misspelled end in the item itself is its own problem.
            let declared = |x: &Ident| states.iter().any(|st| st.name.text == x.text);
            same || (skipped
                && t.event.words == event.words
                && declared(source)
                && declared(target)
                && (t.source.text == source.text || t.target.text == target.text))
        }),
        _ => false,
    })
}

/// The first character of a text in quotes, where a correction of the
/// text starts.
fn inside_quotes(pos: Pos) -> Pos {
    Pos {
        column: pos.column + 1,
        ..pos
    }
}

/// Where an item of a requirement is written.
fn item_pos(item: &syntax::TraceItem) -> Pos {
    use syntax::TraceItem as T;
    match item {
        T::Element(i) | T::StateMachine(i) | T::State(i) => i.pos,
        T::Attribute(n) | T::Operation(n) | T::Query(n) => n.pos,
        T::Rule(_, pos) | T::Transition { pos, .. } => *pos,
    }
}

fn multiplicity(m: Mult, least: Option<i64>, max: Option<i64>) -> Multiplicity {
    let (lower, upper) = match m {
        Mult::One => (1, Some(1)),
        Mult::Optional => (0, Some(1)),
        Mult::List => (least.unwrap_or(0), max),
        Mult::OneOrMore => (1, None),
    };
    Multiplicity { lower, upper }
}

impl Resolver {
    fn note(&self, e: Error) {
        self.errors.borrow_mut().push(e);
    }

    /// The value, or `None` after noting the problem.
    fn ok<T>(&self, r: Result<T, Error>) -> Option<T> {
        r.map_err(|e| self.note(e)).ok()
    }

    fn class_names(&self) -> Vec<String> {
        self.classes.keys().cloned().collect()
    }

    /// The attributes visible in a class (its own and inherited), as
    /// written; only lists when `lists`.
    fn attr_names(&self, model: &Model, class: Option<usize>, lists: bool) -> Vec<String> {
        let mut out = Vec::new();
        let mut cur = class;
        while let Some(i) = cur {
            let c = &model.classes[i];
            // The lists: a query of qed's metamodel (step 27).
            let attrs = if lists {
                c.list_attributes()
            } else {
                c.attrs.iter().collect()
            };
            out.extend(attrs.into_iter().map(|a| words(&a.name)));
            // Attributes skipped for a problem of their own are still the
            // names people meant: a misspelling of one is corrected to it.
            let prefix = format!("{}.", c.name);
            out.extend(self.failed.borrow().iter().filter_map(|k| {
                k.strip_prefix(&prefix)
                    .filter(|n| !n.contains(['.', '(']))
                    .map(words)
            }));
            if !lists {
                out.extend(c.derived.iter().map(|d| words(&d.name)));
            }
            cur = c
                .superclass
                .as_ref()
                .and_then(|s| self.classes.get(s).copied());
        }
        out
    }

    fn fail(&self, key: String) {
        self.failed.borrow_mut().insert(key);
    }

    /// A reference to `key` that does not resolve: a follow-on problem (not
    /// reported) when `key` was skipped because of its own problem.
    fn missing(&self, key: &str, e: Error) -> Error {
        if self.failed.borrow().contains(key) {
            self.quiet.borrow_mut().push(e.pos);
        }
        e
    }

    fn declare_unique(&mut self, name: &str, pos: Pos) -> Result<(), Error> {
        if self.names.insert(name.to_string()) {
            Ok(())
        } else if let Some(m) = self.origin.get(name) {
            Err(Error::at(
                pos,
                format!("{name} is already declared by {m}, which this model uses"),
            ))
        } else {
            Err(Error::at(pos, format!("{name} is already declared")))
        }
    }

    fn declare_types(&mut self, doc: &Document, imported: usize) {
        let mut class_count = imported;
        for decl in &doc.decls {
            match decl {
                Decl::TextMaximum { most, pos } => {
                    if self.text_maximum.replace(*most).is_some() {
                        self.note(Error::at(
                            *pos,
                            "the most characters of a text is stated twice",
                        ));
                    }
                }
                Decl::Format { name, synonyms, .. } => {
                    for n in std::iter::once(name).chain(synonyms) {
                        if let Err(e) = self.declare_unique(&n.text, n.pos) {
                            self.note(e);
                        }
                    }
                    self.formats
                        .insert(name.text.clone(), texts::declared(decl));
                }
                Decl::Enum { name, literals, .. } => {
                    if let Err(e) = self.declare_unique(&name.text, name.pos) {
                        self.note(e);
                    }
                    self.enums.insert(
                        name.text.clone(),
                        literals.iter().map(|l| l.name.text.clone()).collect(),
                    );
                    self.value_synonyms.insert(
                        name.text.clone(),
                        literals
                            .iter()
                            .flat_map(|l| {
                                l.synonyms
                                    .iter()
                                    .map(|s| (s.text.clone(), l.name.text.clone()))
                            })
                            .collect(),
                    );
                }
                Decl::Code {
                    kind: syntax::CodeDeclKind::Type,
                    name,
                    pos,
                    model: None,
                    ..
                } => {
                    if let Err(e) = self.declare_unique(name, *pos) {
                        self.note(e);
                    }
                }
                Decl::Class {
                    name, superclass, ..
                } => {
                    if let Err(e) = self.declare_unique(&name.text, name.pos) {
                        self.note(e);
                    }
                    self.classes.insert(name.text.clone(), class_count);
                    self.supers.insert(
                        name.text.clone(),
                        superclass.as_ref().map(|s| s.text.clone()),
                    );
                    class_count += 1;
                }
                _ => {}
            }
        }
    }

    fn name(&self, name: &Name) -> Result<String, Error> {
        if let Some(bad) = name.words.iter().find(|w| !is_valid_word(w)) {
            return Err(Error::at(
                name.pos,
                format!("\"{bad}\": name words use lowercase letters and digits only"),
            ));
        }
        Ok(camel(&name.words))
    }

    fn param(&self, p: &ParamDecl) -> Result<Parameter, Error> {
        let text = self.text_of(&texts::Written {
            pos: p.name.pos,
            text: p.ty.text == "text",
            kind: p.kind.as_ref(),
            length: p.length,
            min_length: p.min_length,
            format: p.format.as_ref(),
            mark: p.mark,
        })?;
        Ok(Parameter {
            named_kind: text.named_kind,
            default_length: text.default_length,
            sensitivity: text.sensitivity,
            unit: unit(p.unit.as_ref())?,
            decimals: p.decimals.map(i64::from),
            name: self.name(&p.name)?,
            r#type: self.type_ref(&p.ty)?,
            range: p.range.map(range),
            length: text.length,
            minimum_length: text.minimum_length,
            format: text.format,
            fewest: p.fewest,
            capacity: p.capacity,
        })
    }

    /// A class of this model, to give rules, derived values or a state
    /// machine: a used model's classes are complete where they are declared.
    fn own_class_index(&self, id: &Ident) -> Result<usize, Error> {
        if let Some(m) = self.origin.get(&id.text) {
            return Err(Error::at(
                id.pos,
                format!(
                    "{} is declared by {m}: write its rules, derived values and state machine there",
                    id.text
                ),
            ));
        }
        self.class_index(id)
    }

    fn class_index(&self, id: &Ident) -> Result<usize, Error> {
        self.classes.get(&id.text).copied().ok_or_else(|| {
            Error::at(id.pos, format!("unknown class {}", id.text))
                .about(&id.text, self.class_names())
        })
    }

    fn enumeration(&self, name: &Ident, literals: &[LiteralDecl]) -> Enum {
        let mut seen = BTreeSet::new();
        let mut out = Vec::new();
        for LiteralDecl {
            name: l,
            description,
            synonyms,
        } in literals
        {
            if !seen.insert(&l.text) {
                self.note(Error::at(l.pos, format!("{} is listed twice", l.text)));
                continue;
            }
            out.push(EnumLiteral {
                id: format!("{}.{}", name.text, l.text),
                name: l.text.clone(),
                description: description.clone(),
                synonyms: synonyms.iter().map(|i| i.text.clone()).collect(),
            });
        }
        Enum {
            id: name.text.clone(),
            name: name.text.clone(),
            literals: out,
            description: None,
        }
    }

    /// The format a text is written as: one the model declares or uses.
    fn format(&self, written: Option<&Ident>) -> Result<Option<String>, Error> {
        let Some(f) = written else {
            return Ok(None);
        };
        let Some(known) = self.formats.get(&f.text) else {
            return Err(Error::at(f.pos, format!("unknown text format {}", f.text))
                .about(&f.text, self.formats.keys().cloned()));
        };
        // Nothing the kind says is left out in silence.
        if known.pattern.is_none()
            || known.length.is_some()
            || known.minimum_length.is_some()
            || known.sensitivity.is_some()
        {
            let words = crate::kinds::words(&known.name);
            return Err(Error::at(
                f.pos,
                format!(
                    "{} is a kind of text with more than a format: write \"{words}\" as the type, not \"text written as\"",
                    f.text
                ),
            ));
        }
        Ok(Some(f.text.clone()))
    }

    fn type_ref(&self, ty: &Ident) -> Result<TypeRef, Error> {
        let prim = match ty.text.as_str() {
            "text" => Some(PrimType::String),
            "integer" => Some(PrimType::Int),
            "decimal" => Some(PrimType::Decimal),
            "boolean" => Some(PrimType::Bool),
            "identifier" => Some(PrimType::Id),
            "moment" => Some(PrimType::Moment),
            "date" => Some(PrimType::Date),
            // Whole numbers of its unit (step 48).
            "measure" => Some(PrimType::Int),
            _ => None,
        };
        if let Some(prim) = prim {
            Ok(TypeRef::PrimTypeRef { prim })
        } else if self.enums.contains_key(&ty.text) {
            Ok(TypeRef::EnumTypeRef {
                target: ty.text.clone(),
            })
        } else if self.classes.contains_key(&ty.text) {
            Ok(TypeRef::ClassTypeRef {
                target: ty.text.clone(),
            })
        } else {
            let prims = [
                "text",
                "integer",
                "decimal",
                "boolean",
                "identifier",
                "moment",
                "date",
            ];
            Err(
                Error::at(ty.pos, format!("unknown type {}", ty.text)).about(
                    &ty.text,
                    prims
                        .iter()
                        .map(|p| (*p).to_string())
                        .chain(self.enums.keys().cloned())
                        .chain(self.class_names()),
                ),
            )
        }
    }

    fn attribute(&self, class: &str, decl: &AttrDecl) -> Result<Attribute, Error> {
        let name = self.name(&decl.name)?;
        let TypeSpec {
            mult,
            least,
            max,
            reference,
            ty,
            length,
            min_length,
            format,
            unit: written_unit,
            decimals,
            kind: named,
        } = &decl.spec;
        let r#type = self.type_ref(ty)?;
        if *reference && !matches!(r#type, TypeRef::ClassTypeRef { .. }) {
            return Err(Error::at(ty.pos, "only a class can be referred to"));
        }
        if !*reference && self.forward.contains(&ty.text) {
            return Err(Error::at(
                ty.pos,
                format!(
                    "{} is defined in {}, named here before it is known: write \"reference to {}\", or use {}",
                    ty.text, self.origin[&ty.text], ty.text, self.origin[&ty.text]
                ),
            ));
        }
        let text = self.text_of(&texts::Written {
            pos: decl.name.pos,
            text: ty.text == "text",
            kind: named.as_ref(),
            length: *length,
            min_length: *min_length,
            format: format.as_ref(),
            mark: decl.mark,
        })?;
        Ok(Attribute {
            creator: decl.creator,
            named_kind: text.named_kind,
            default_length: text.default_length,
            sensitivity: text.sensitivity,
            minimum_length: text.minimum_length,
            format: text.format,
            synonyms: decl
                .synonyms
                .iter()
                .map(|n| self.name(n))
                .collect::<Result<_, _>>()?,
            unit: unit(written_unit.as_ref())?,
            id: format!("{class}.{name}"),
            name,
            kind: if *reference {
                AttrKind::Ref
            } else {
                AttrKind::Value
            },
            r#type,
            multiplicity: multiplicity(*mult, *least, *max),
            range: decl.range.map(range),
            initial: match &decl.initial {
                Some(e) => {
                    let v = self.literal(e)?;
                    if let Some(d) = decimals {
                        fits(&v, *d, decl.name.pos)?;
                    }
                    Some(v)
                }
                None => None,
            },
            decimals: decimals.map(i64::from),
            length: text.length,
            description: decl.description.clone(),
        })
    }

    fn class(
        &self,
        name: &Ident,
        synonyms: &[Ident],
        is_abstract: bool,
        superclass: Option<&Ident>,
        attrs: &[AttrDecl],
    ) -> Class {
        let mut superclass = superclass;
        if let Some(s) = superclass
            && !self.classes.contains_key(&s.text)
        {
            self.note(
                Error::at(s.pos, format!("unknown class {}", s.text))
                    .about(&s.text, self.class_names()),
            );
            superclass = None;
        }
        let mut out: Vec<Attribute> = Vec::new();
        for a in attrs {
            let Some(attr) = self.ok(self.attribute(&name.text, a)) else {
                self.fail(format!("{}.{}", name.text, camel(&a.name.words)));
                continue;
            };
            if out.iter().any(|b| b.name == attr.name) {
                self.note(Error::at(a.name.pos, "attribute declared twice"));
                continue;
            }
            // Other names (step 37a): each names this attribute only.
            let taken = |n: &str| {
                out.iter()
                    .any(|b| b.name == n || b.synonyms.iter().any(|s| s == n))
                    || attrs.iter().any(|b| camel(&b.name.words) == n)
            };
            if let Some((s, w)) = attr
                .synonyms
                .iter()
                .zip(&a.synonyms)
                .enumerate()
                .find(|(k, (s, _))| taken(s) || attr.synonyms[..*k].contains(s))
                .map(|(_, p)| p)
            {
                self.note(Error::at(
                    w.pos,
                    format!(
                        "\"{}\" already names an attribute of {}: another name of {} must name nothing else",
                        words(s),
                        name.text,
                        words(&attr.name)
                    ),
                ));
                continue;
            }
            out.push(attr);
        }
        Class {
            synonyms: synonyms.iter().map(|s| s.text.clone()).collect(),
            id: name.text.clone(),
            name: name.text.clone(),
            r#abstract: is_abstract,
            superclass: superclass.map(|s| s.text.clone()),
            attrs: out,
            derived: Vec::new(),
            invariants: Vec::new(),
            statemachine: None,
            description: None,
            owners: Vec::new(),
        }
    }

    /// `belongs to a Floor or a Wall`: the classes named, each a class of
    /// the model (the gate checks the rest, S.Owners).
    fn owners(&self, owners: &[Ident]) -> Vec<String> {
        owners
            .iter()
            .filter(|o| {
                let known = self.classes.contains_key(&o.text);
                if !known {
                    self.note(
                        Error::at(o.pos, format!("unknown class {}", o.text))
                            .about(&o.text, self.class_names()),
                    );
                }
                known
            })
            .map(|o| o.text.clone())
            .collect()
    }

    /// A class that is a kind of itself, directly or through others, is
    /// refused at its `is a kind of` (the rule "inheritance has no circles";
    /// `crate::inheritance` is its Rust oracle).
    fn check_inheritance(&self, model: &Model, doc: &Document) {
        for class in &model.classes {
            if let Some(path) = crate::inheritance::circle(model, &class.id) {
                let pos = doc
                    .decls
                    .iter()
                    .find_map(|d| match d {
                        Decl::Class {
                            name,
                            superclass: Some(s),
                            ..
                        } if name.text == class.name => Some(s.pos),
                        _ => None,
                    })
                    .unwrap_or_default();
                let mut chain = path.join(" is a kind of ");
                chain.push_str(&format!(" is a kind of {}", class.name));
                self.note(Error::at(
                    pos,
                    format!(
                        "{} is a kind of itself: {chain}; remove one \"is a kind of\"",
                        class.name
                    ),
                ));
            }
        }
    }

    /// `if the e is a Binary`: the parameters of a case, the decreasing
    /// parameter read as the kind tested, which must be a kind of its class.
    fn case_kind(
        &self,
        model: &Model,
        params: &[Parameter],
        measure: Option<&str>,
        param: &syntax::Name,
        kind: &syntax::Ident,
    ) -> Result<Vec<Parameter>, Error> {
        let n = self.name(param)?;
        if measure != Some(n.as_str()) {
            return Err(Error::at(
                param.pos,
                format!(
                    "a case tests the kind of the parameter the operation decreases: write \", decreasing the {}\" after the result",
                    param.words.join(" ")
                ),
            ));
        }
        let p = params
            .iter()
            .find(|p| p.name == n)
            .expect("the measure is a parameter");
        let TypeRef::ClassTypeRef { target } = &p.r#type else {
            return Err(Error::at(
                param.pos,
                format!(
                    "the {} is a value, not an object: only an object has a kind",
                    param.words.join(" ")
                ),
            ));
        };
        let k = model
            .classes
            .iter()
            .find(|c| c.name == kind.text)
            .ok_or_else(|| {
                Error::at(kind.pos, format!("unknown class {}", kind.text))
                    .about(&kind.text, self.class_names())
            })?;
        if &k.id != target && k.superclass.as_deref() != Some(target.as_str()) {
            let kinds: Vec<String> = model
                .classes
                .iter()
                .filter(|c| c.superclass.as_deref() == Some(target.as_str()))
                .map(|c| c.name.clone())
                .collect();
            return Err(
                Error::at(kind.pos, format!("{} is not a kind of {target}", kind.text))
                    .about(&kind.text, kinds),
            );
        }
        Ok(params
            .iter()
            .map(|q| {
                let mut q = q.clone();
                if q.name == n {
                    q.r#type = TypeRef::ClassTypeRef {
                        target: k.id.clone(),
                    };
                }
                q
            })
            .collect())
    }

    /// Attributes visible in a class: its own, then inherited ones.
    fn find_attr<'m>(
        &self,
        model: &'m Model,
        class: Option<usize>,
        name: &str,
    ) -> Option<&'m Attribute> {
        let mut cur = class;
        while let Some(i) = cur {
            let c = &model.classes[i];
            if let Some(a) = c
                .attributes_named(name)
                .and_then(|found| found.first().copied())
            {
                return Some(a);
            }
            // Another name of the attribute (step 37a).
            if let Some(a) = c
                .attrs
                .iter()
                .find(|a| a.synonyms.iter().any(|s| s == name))
            {
                return Some(a);
            }
            cur = c
                .superclass
                .as_ref()
                .and_then(|s| self.classes.get(s).copied());
        }
        None
    }

    /// A derived value of the class or of a superclass, by IR name.
    fn find_derived<'m>(
        &self,
        model: &'m Model,
        class: Option<usize>,
        name: &str,
    ) -> Option<&'m Derived> {
        let mut cur = class;
        while let Some(i) = cur {
            let c = &model.classes[i];
            if let Some(d) = c.derived.iter().find(|d| d.name == name) {
                return Some(d);
            }
            cur = c
                .superclass
                .as_ref()
                .and_then(|s| self.classes.get(s).copied());
        }
        None
    }
}

fn number(text: &str, negative: bool, pos: Pos) -> Result<Expr, Error> {
    if text.contains('.') {
        Ok(Expr::DecimalLit {
            value: if negative {
                format!("-{text}")
            } else {
                text.to_string()
            },
        })
    } else {
        let v: i64 = text
            .parse()
            .map_err(|_| Error::at(pos, "number too large"))?;
        Ok(Expr::IntLit {
            value: if negative { -v } else { v },
        })
    }
}

/// The reference an object expression reads, if it is one: an attribute
/// declared `reference to`, or an element of a list of references.
fn references(object: &Expr, scope: &Scope<'_>) -> Option<String> {
    let attr = |id: &str| {
        scope
            .model
            .classes
            .iter()
            .flat_map(|c| &c.attrs)
            .find(|a| a.id == id)
    };
    match object {
        Expr::AttrRef { attr: a } | Expr::Member { attr: a, .. } => attr(a)
            .filter(|a| a.kind == crate::ir::AttrKind::Ref)
            .map(|a| format!("the {}", words(&a.name))),
        _ => None,
    }
}

/// The position of a value that starts with a name (`the upper of …`).
fn syntax_pos(e: &syntax::Expr) -> Pos {
    match e {
        syntax::Expr::The(n) | syntax::Expr::Member(n, _) | syntax::Expr::Its(n) => n.pos,
        _ => Pos::default(),
    }
}

/// The unit of a measure, resolved against the catalogue.
fn unit(written: Option<&syntax::UnitPhrase>) -> Result<Option<crate::types::Unit>, Error> {
    let Some(u) = written else {
        return Ok(None);
    };
    crate::units::resolve(&u.words).map(Some).map_err(|r| {
        let e = Error::at(u.pos, r.message);
        match r.unknown {
            Some(w) => e.about(w, r.candidates),
            None => e,
        }
    })
}

/// A value written for a measure with `d` decimals (`2.40`): a number with
/// at most `d` decimals.
pub(super) fn fits(v: &Expr, d: u32, pos: Pos) -> Result<(), Error> {
    let text = match v {
        Expr::IntLit { value } => value.unsigned_abs().to_string(),
        Expr::DecimalLit { value } => value.trim_start_matches('-').to_string(),
        _ => return Ok(()),
    };
    if crate::decimals::count(&text, d).is_none() {
        return Err(Error::at(
            pos,
            format!("{text} has more than {d} decimals, the resolution of this measure"),
        ));
    }
    Ok(())
}

/// The range of the IR from the range as written.
fn range(r: RangeDecl) -> Range {
    Range {
        min: r.min,
        max: r.max,
        decimals: r.decimals.map(i64::from),
        min_excluded: r.ends.min_excluded(),
        max_excluded: r.ends.max_excluded(),
        unbounded: if r.ends.no_min() {
            Some(crate::ir::RangeSide::Below)
        } else if r.ends.no_max() {
            Some(crate::ir::RangeSide::Above)
        } else {
            None
        },
    }
}
