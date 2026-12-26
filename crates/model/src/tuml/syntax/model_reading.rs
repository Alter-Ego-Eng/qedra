//! What the parser compiled from the model's printing grammar calls (step
//! 56b): the self cartridge compiles `model/grammar/tuml.print.ebnf` into
//! `generated/self/rust/model_parser.rs`, which reads the head of a model,
//! decides each declaration from its first words, and reads the frames of
//! classes and their attributes, derived values, rules, operations and
//! instances: their names, other names, articles, parameters and items.
//! The rules the grammar leaves to the model's parser (`? parsed … ?`:
//! types, values, conditions, cases, the declarations the next two words
//! do not decide) are read here by the hand-written parser, from the same
//! tokens, so their values, positions and errors are its own.
//!
//! A name of several words ends at a word of the language, before the
//! phrases the grammar lists (`? names end before "followed" "by", "in"
//! TUML_UNIT, "that" ?`), and where the words after it begin what its rule
//! reads next: the compiled parser gives each name its follow (`of` after
//! the name of a derived value, `for` and an article after the name of an
//! operation). No Rust here says where a name ends.
//!
//! The compiled parser reads objects as attributes and their values
//! ([`Object`]); each object read is made here into the syntax tree the
//! resolver reads ([`Document`]), so both parsers give the same tree.

use super::{
    AttrDecl, CaseDecl, Decl, Document, Expected, Expr, Ident, Mark, Name, ParamDecl, Parser,
    RangeDecl, SlotDecl, TypeSpec, is_name_word, is_upper,
};
use crate::tuml::Error;
use crate::tuml::lexer::{self, Pos, Tok, Token};

/// The classes of words the reader knows, in the order of their numbers
/// ([`class`]).
pub const CLASSES: &[&str] = &[
    "TUML_UPPER",
    "TUML_LAST",
    "TUML_LOWER",
    "TUML_NAME",
    "TUML_ARTICLE",
    "TUML_SMALL_ARTICLE",
    "TUML_QUOTED",
    "TUML_DESCRIPTION",
    "NATURAL",
    "TUML_UNIT",
    "TUML_A_CLASS",
];

/// The classes of one word, which a decision may test past the next word.
pub const AHEAD: &[&str] = &[
    "TUML_UPPER",
    "TUML_LAST",
    "TUML_LOWER",
    "TUML_NAME",
    "TUML_ARTICLE",
    "TUML_SMALL_ARTICLE",
    "TUML_QUOTED",
    "TUML_DESCRIPTION",
    "TUML_UNIT",
];

/// The classes read as names of several words.
pub const NAMES: &[&str] = &["TUML_LOWER", "TUML_NAME"];

/// The number of each class, as a compiled parser names it.
pub(crate) mod class {
    pub const TUML_UPPER: usize = 0;
    pub const TUML_LAST: usize = 1;
    pub const TUML_LOWER: usize = 2;
    pub const TUML_NAME: usize = 3;
    pub const TUML_ARTICLE: usize = 4;
    pub const TUML_SMALL_ARTICLE: usize = 5;
    pub const TUML_QUOTED: usize = 6;
    pub const TUML_DESCRIPTION: usize = 7;
    pub const NATURAL: usize = 8;
    pub const TUML_UNIT: usize = 9;
    pub const TUML_A_CLASS: usize = 10;
}
use class::*;

/// The rules the grammar leaves to the model's parser, as a compiled
/// parser names them.
pub(crate) mod parsed {
    pub const USES_LIST: usize = 0;
    pub const CODE_DECLARATION: usize = 1;
    pub const ENUMERATION: usize = 2;
    pub const FORMAT_DECLARATION: usize = 3;
    pub const ATTRIBUTE_TYPE: usize = 4;
    pub const FACTOR: usize = 5;
    pub const VALUE: usize = 6;
    pub const CONDITION: usize = 7;
    pub const PARAMETER_TYPE: usize = 8;
    pub const CASE_LINE: usize = 9;
    pub const STATE_MACHINE_DECLARATION: usize = 10;
    pub const ASSOCIATION_DECLARATION: usize = 11;
    pub const QUERY_DECLARATION: usize = 12;
    pub const REQUIREMENT_DECLARATION: usize = 13;
    pub const PREFERENCE_DECLARATION: usize = 14;
    pub const SLOT_VALUES: usize = 15;
    pub const ACTOR_DECLARATION: usize = 16;
    pub const RIGHT_DECLARATION: usize = 17;
    pub const TEXT_MAXIMUM: usize = 18;
}

/// The rules [`parsed`] numbers, in order: what the self cartridge checks
/// the grammar's `? parsed ?` against.
pub const PARSED: &[&str] = &[
    "uses_list",
    "code_declaration",
    "enumeration",
    "format_declaration",
    "attribute_type",
    "factor",
    "value",
    "condition",
    "parameter_type",
    "case_line",
    "state_machine_declaration",
    "association_declaration",
    "query_declaration",
    "requirement_declaration",
    "preference_declaration",
    "slot_values",
    "actor_declaration",
    "right_declaration",
    "text_maximum",
];

/// A word or a class of words of a phrase that ends a name.
pub(crate) enum End {
    Word(&'static str),
    Class(usize),
    /// A part the reader cannot test one word at a time: any word.
    Any,
}

/// A value read for an attribute.
pub(crate) enum Value {
    Ident(Ident),
    Name(Name),
    Quoted(String, Pos),
    Number(i64),
    Text(String),
    Flag,
    Expr(Box<Expr>),
    Exprs(Vec<Expr>),
    Decl(Box<Decl>),
    Attr(Box<AttrDecl>),
    Param(Box<ParamDecl>),
    Case(Box<CaseDecl>),
    Slot(SlotDecl),
    Type(Box<TypeSpec>, Option<RangeDecl>),
    Uses(Vec<Ident>, Vec<Ident>),
    Object(Object),
}

/// An object being read: its kind, and its attributes' values in the
/// order read.
pub(crate) struct Object {
    kind: Option<&'static str>,
    fields: Vec<(&'static str, Value)>,
}

impl Object {
    #[inline]
    pub(crate) fn new() -> Self {
        Object {
            kind: None,
            fields: Vec::with_capacity(4),
        }
    }

    /// Sets a flag read.
    #[inline]
    pub(crate) fn flag(&mut self, attribute: &'static str) {
        self.fields.push((attribute, Value::Flag));
    }

    fn take(&mut self, attribute: &str) -> Option<Value> {
        let i = self.fields.iter().position(|f| f.0 == attribute)?;
        Some(self.fields.remove(i).1)
    }

    /// The values of `attribute`, in the order read, taken in one pass.
    fn all(&mut self, attribute: &str) -> Vec<Value> {
        let (out, rest): (Vec<_>, Vec<_>) = std::mem::take(&mut self.fields)
            .into_iter()
            .partition(|f| f.0 == attribute);
        self.fields = rest;
        out.into_iter().map(|f| f.1).collect()
    }

    fn has(&self, attribute: &str) -> bool {
        self.fields.iter().any(|f| f.0 == attribute)
    }

    fn ident(&mut self, attribute: &str) -> Option<Ident> {
        match self.take(attribute)? {
            Value::Ident(i) => Some(i),
            _ => None,
        }
    }

    fn idents(&mut self, attribute: &str) -> Vec<Ident> {
        self.all(attribute)
            .into_iter()
            .filter_map(|v| match v {
                Value::Ident(i) => Some(i),
                _ => None,
            })
            .collect()
    }

    fn name(&mut self, attribute: &str) -> Option<Name> {
        match self.take(attribute)? {
            Value::Name(n) => Some(n),
            _ => None,
        }
    }

    fn names(&mut self, attribute: &str) -> Vec<Name> {
        self.all(attribute)
            .into_iter()
            .filter_map(|v| match v {
                Value::Name(n) => Some(n),
                _ => None,
            })
            .collect()
    }

    fn text(&mut self, attribute: &str) -> Option<String> {
        match self.take(attribute)? {
            Value::Text(t) => Some(t),
            _ => None,
        }
    }

    fn expr(&mut self, attribute: &str) -> Option<Expr> {
        match self.take(attribute)? {
            Value::Expr(e) => Some(*e),
            _ => None,
        }
    }

    fn params(&mut self, attribute: &str) -> Vec<ParamDecl> {
        self.all(attribute)
            .into_iter()
            .filter_map(|v| match v {
                Value::Param(p) => Some(*p),
                _ => None,
            })
            .collect()
    }
}

/// A model read by a compiled parser.
pub struct Reader<'t> {
    p: Parser<'t>,
    /// The model's name, which a version too large is said at.
    model: Option<Ident>,
    /// The kind of the innermost object read that has one.
    kind: Option<&'static str>,
    /// The class or kind of the object being read: what its words are
    /// called in an error.
    context: &'static str,
    /// The line each object of the first rule read starts on.
    lines: Vec<u32>,
}

/// The kind of declaration a rule left to the model's parser makes.
fn declaration(rule: usize) -> &'static str {
    match rule {
        parsed::CODE_DECLARATION => "CodeDeclaration",
        parsed::ENUMERATION => "Enumeration",
        parsed::FORMAT_DECLARATION => "FormatDeclaration",
        parsed::STATE_MACHINE_DECLARATION => "StateMachineDeclaration",
        parsed::ASSOCIATION_DECLARATION => "AssociationDeclaration",
        parsed::QUERY_DECLARATION => "QueryDeclaration",
        parsed::REQUIREMENT_DECLARATION => "RequirementDeclaration",
        parsed::ACTOR_DECLARATION => "ActorDeclaration",
        parsed::RIGHT_DECLARATION => "RightDeclaration",
        parsed::TEXT_MAXIMUM => "TextMaximum",
        _ => "PreferenceDeclaration",
    }
}

impl<'t> Reader<'t> {
    fn new(tokens: &'t [Token], recover: bool) -> Self {
        Reader {
            p: Parser::new(tokens, recover),
            model: None,
            kind: None,
            context: "Head",
            lines: Vec::new(),
        }
    }

    /// Whether the next word is `word`.
    #[inline]
    pub(crate) fn is(&self, word: &'static str) -> bool {
        self.p.is_word(word)
    }

    /// Whether the word `k` after the next is `word`.
    #[inline]
    pub(crate) fn is_at(&self, k: usize, word: &'static str) -> bool {
        self.p.is_word_at(k, word)
    }

    /// Whether the next token is the punctuation `t`.
    #[inline]
    pub(crate) fn at(&self, t: Tok) -> bool {
        self.p.at(&t)
    }

    /// Whether the text ends here, where the first rule repeats its
    /// objects: noted for completion, with the words a declaration begins
    /// with, in the model parser's order.
    #[inline]
    pub(crate) fn at_end(&self) -> bool {
        let _ = self.p.starts_declaration();
        self.p.at(&Tok::Eof)
    }

    /// Reads `word`.
    #[inline]
    pub(crate) fn keyword(&mut self, word: &'static str) -> Result<(), Error> {
        self.p.word(word)
    }

    /// Reads the punctuation `t`.
    #[inline]
    pub(crate) fn symbol(&mut self, t: Tok) -> Result<(), Error> {
        self.p.punct(t)
    }

    /// The error of a choice none of whose words is next.
    pub(crate) fn expected(&self, what: &str) -> Error {
        self.p.error_value(what)
    }

    /// Sets the kind of the object `o` read.
    #[inline]
    pub(crate) fn kind(&mut self, o: &mut Object, kind: &'static str) {
        o.kind = Some(kind);
        self.kind = Some(kind);
        self.context = kind;
    }

    /// Whether the next words begin a word of `class`.
    #[inline]
    pub(crate) fn starts(&self, class: usize) -> bool {
        self.starts_at(0, class)
    }

    /// Whether the words from the `k`th after the next begin a word of
    /// `class`.
    pub(crate) fn starts_at(&self, k: usize, class: usize) -> bool {
        let tok = self.p.peek_at(k);
        match class {
            TUML_UPPER | TUML_LAST => matches!(tok, Tok::Word(w) if is_upper(w)),
            TUML_LOWER | TUML_NAME => matches!(tok, Tok::Word(w) if is_name_word(w)),
            TUML_ARTICLE => matches!(tok, Tok::Word(w) if w == "A" || w == "An"),
            TUML_SMALL_ARTICLE | TUML_A_CLASS => {
                matches!(tok, Tok::Word(w) if w == "a" || w == "an")
            }
            TUML_QUOTED => matches!(tok, Tok::Str(_)),
            TUML_DESCRIPTION => matches!(tok, Tok::Description(_)),
            NATURAL => matches!(tok, Tok::Number(_)),
            TUML_UNIT => self.p.unit_ahead(k),
            _ => false,
        }
    }

    /// `A TaxCode, also called FiscalCode or TaxNumber, is text …`: a class
    /// begins alike, and the words after the other names decide.
    fn text_after_other_names(&self) -> bool {
        let word = |k: usize, w: &str| matches!(self.p.peek_at(k), Tok::Word(x) if x == w);
        if *self.p.peek_at(2) != Tok::Comma || !word(3, "also") || !word(4, "called") {
            return false;
        }
        let mut k = 6;
        while word(k, "or") {
            k += 2;
        }
        *self.p.peek_at(k) == Tok::Comma && word(k + 1, "is") && word(k + 2, "text")
    }

    /// Whether the next words begin what the rule `rule`, left to the
    /// model's parser, reads: the words its declaration starts with, as
    /// that parser tells them.
    pub(crate) fn begins(&self, rule: usize) -> bool {
        let p = &self.p;
        let article = || p.is_word("A") || p.is_word("An");
        let upper_is = |w: &str| {
            matches!(p.peek_at(1), Tok::Word(x) if is_upper(x))
                && p.is_word_at(2, "is")
                && p.is_word_at(3, w)
        };
        match rule {
            parsed::CODE_DECLARATION => {
                if article() {
                    return matches!(p.peek_at(1), Tok::Str(_)) || upper_is("defined");
                }
                if !p.is_word("Operation") {
                    return false;
                }
                if matches!(p.peek_at(1), Tok::Str(_)) {
                    return true;
                }
                let mut k = 1;
                while matches!(p.peek_at(k), Tok::Word(w) if is_name_word(w)) {
                    k += 1;
                }
                k > 1 && p.is_word_at(k, "is")
            }
            parsed::ENUMERATION => article() && upper_is("one"),
            parsed::FORMAT_DECLARATION => {
                article() && (upper_is("text") || self.text_after_other_names())
            }
            parsed::TEXT_MAXIMUM => p.is_word("A") && p.is_word_at(1, "text"),
            parsed::STATE_MACHINE_DECLARATION => p.is_word("State"),
            parsed::ASSOCIATION_DECLARATION => p.is_word("Association"),
            parsed::QUERY_DECLARATION => p.is_word("Query"),
            parsed::REQUIREMENT_DECLARATION => p.is_word("Requirement"),
            parsed::PREFERENCE_DECLARATION => p.is_word("Preference"),
            // `An Editor is an actor`, `An Editor may` (step 36).
            parsed::ACTOR_DECLARATION => article() && upper_is("an") && p.is_word_at(4, "actor"),
            parsed::RIGHT_DECLARATION => {
                article()
                    && matches!(p.peek_at(1), Tok::Word(x) if is_upper(x))
                    && p.is_word_at(2, "may")
            }
            parsed::CASE_LINE => p.at(&Tok::Dash),
            _ => false,
        }
    }

    /// Whether one of the phrases `ends` begins at the next word.
    fn ends_here(&self, ends: &[&[End]]) -> bool {
        ends.iter().any(|phrase| {
            phrase.iter().enumerate().all(|(k, e)| match e {
                End::Word(w) => matches!(self.p.peek_at(k), Tok::Word(x) if x == w),
                End::Class(c) => self.starts_at(k, *c),
                End::Any => true,
            })
        })
    }

    /// Reads a name of several words of `class` into the attribute
    /// `attribute` of `o`: lowercase words that are not words of the
    /// language, the first always, each next one unless a phrase of
    /// `ends` (every name's) or of `follow` (what its rule reads after
    /// it) begins there.
    pub(crate) fn name(
        &mut self,
        _class: usize,
        ends: &[&[End]],
        follow: &[&[End]],
        o: &mut Object,
        attribute: &'static str,
    ) -> Result<(), Error> {
        let what = label(self.context, attribute);
        self.p.probe(self.p.i, Expected::Name(what.to_string()));
        let pos = self.p.pos();
        let mut words = Vec::new();
        while let Tok::Word(w) = self.p.peek() {
            if !is_name_word(w)
                || self.ends_here(follow)
                || !words.is_empty() && self.ends_here(ends)
            {
                break;
            }
            words.push(w.clone());
            self.p.bump();
        }
        if words.is_empty() {
            return Err(self.p.reserved_in_name(what));
        }
        o.fields.push((attribute, Value::Name(Name { words, pos })));
        Ok(())
    }

    /// Reads a word of `class` into the attribute `attribute` of `o`.
    pub(crate) fn word(
        &mut self,
        class: usize,
        o: &mut Object,
        attribute: &'static str,
    ) -> Result<(), Error> {
        let what = label(self.context, attribute);
        let p = &mut self.p;
        let v = match class {
            TUML_UPPER | TUML_LAST => {
                let id = p.upper(what)?;
                if self.model.is_none() {
                    self.model = Some(id.clone());
                }
                Value::Ident(id)
            }
            TUML_ARTICLE => {
                p.article()?;
                Value::Flag
            }
            TUML_SMALL_ARTICLE => {
                p.lower_article()?;
                Value::Flag
            }
            // `a Floor`: a class named after its article.
            TUML_A_CLASS => {
                p.lower_article()?;
                Value::Ident(p.upper(what)?)
            }
            TUML_QUOTED => {
                let pos = p.pos();
                match p.peek().clone() {
                    Tok::Str(s) => {
                        p.bump();
                        Value::Quoted(s, pos)
                    }
                    _ => return p.error(what),
                }
            }
            TUML_DESCRIPTION => match p.description() {
                Some(d) => Value::Text(d),
                None => return p.error("a description (\">\")"),
            },
            NATURAL => {
                let after = self.model.clone().unwrap_or(Ident {
                    text: String::new(),
                    pos: p.pos(),
                });
                Value::Number(p.version(&after)?)
            }
            _ => return p.error("a word of a class no reader knows"),
        };
        o.fields.push((attribute, v));
        Ok(())
    }

    /// Reads what the rule `rule`, left to the model's parser, reads, into
    /// the attribute `attribute` of `o` (none when empty).
    pub(crate) fn parsed(
        &mut self,
        rule: usize,
        o: &mut Object,
        attribute: &'static str,
    ) -> Result<(), Error> {
        let kind = self.kind;
        let p = &mut self.p;
        let v = match rule {
            parsed::USES_LIST => {
                let (models, libraries) = p.uses()?;
                Value::Uses(models, libraries)
            }
            parsed::CODE_DECLARATION if p.is_word("Operation") => {
                Value::Decl(Box::new(p.operation_decl()?))
            }
            parsed::CODE_DECLARATION | parsed::ENUMERATION | parsed::FORMAT_DECLARATION => {
                Value::Decl(Box::new(p.enum_or_class()?))
            }
            parsed::STATE_MACHINE_DECLARATION => Value::Decl(Box::new(p.statemachine(true)?)),
            parsed::ASSOCIATION_DECLARATION => Value::Decl(Box::new(p.association()?)),
            parsed::QUERY_DECLARATION => Value::Decl(Box::new(p.query()?)),
            parsed::REQUIREMENT_DECLARATION => Value::Decl(Box::new(p.requirement()?)),
            parsed::ACTOR_DECLARATION => Value::Decl(Box::new(p.actor()?)),
            parsed::RIGHT_DECLARATION => Value::Decl(Box::new(p.right()?)),
            parsed::TEXT_MAXIMUM => Value::Decl(Box::new(p.text_maximum()?)),
            // The last choice of a declaration: none of the others began,
            // so the model's parser says what may begin one.
            parsed::PREFERENCE_DECLARATION => Value::Decl(Box::new(p.declaration_in(true)?)),
            parsed::ATTRIBUTE_TYPE => {
                let spec = p.type_spec()?;
                let range = p.range_with(spec.decimals.unwrap_or(0), spec.ty.text == "decimal")?;
                Value::Type(Box::new(spec), range)
            }
            parsed::FACTOR => Value::Expr(Box::new(p.factor()?)),
            parsed::VALUE => Value::Expr(Box::new(p.value()?)),
            parsed::CONDITION => Value::Expr(Box::new(p.condition()?)),
            parsed::PARAMETER_TYPE => {
                // A result is named `result`, where `gives` is; a parameter
                // of an operation may be a list.
                let result = attribute == "result";
                let pos = if result {
                    p.tokens[p.i.saturating_sub(1)].pos
                } else {
                    p.pos()
                };
                let name = Name {
                    words: vec!["result".into()],
                    pos,
                };
                let list = !result && kind == Some("OperationDeclaration");
                Value::Param(Box::new(p.param_type(name, list)?))
            }
            parsed::CASE_LINE => Value::Case(Box::new(p.case()?)),
            parsed::SLOT_VALUES => {
                let mut values = vec![p.factor()?];
                while p.at(&Tok::Comma) || p.is_word("and") {
                    p.bump();
                    values.push(p.factor()?);
                }
                Value::Exprs(values)
            }
            _ => return p.error("a part of a rule no reader knows"),
        };
        if rule != parsed::PARAMETER_TYPE
            && rule != parsed::ATTRIBUTE_TYPE
            && let Value::Decl(_) = v
        {
            self.kind = Some(declaration(rule));
        }
        o.fields.push((attribute, v));
        Ok(())
    }

    /// Reads an object of `class` with `read` into the attribute
    /// `attribute` of `o`.
    pub(crate) fn object(
        &mut self,
        class: &'static str,
        o: &mut Object,
        attribute: &'static str,
        read: fn(&mut Reader<'t>, &mut Object) -> Result<(), Error>,
    ) -> Result<(), Error> {
        let mut q = Object::new();
        let (kind, context) = (self.kind, self.context);
        self.context = class;
        let read = read(self, &mut q);
        (self.kind, self.context) = (kind, context);
        read?;
        let v = made(class, q)?;
        o.fields.push((attribute, v));
        Ok(())
    }

    /// Reads an object of the first rule with `read`, as [`Self::object`]
    /// does. Recovering, an error is kept and reading resumes at the next
    /// word at the start of a line, as the model's parser does.
    pub(crate) fn resume(
        &mut self,
        _starts: &[&str],
        class: &'static str,
        o: &mut Object,
        attribute: &'static str,
        read: fn(&mut Reader<'t>, &mut Object) -> Result<(), Error>,
    ) -> Result<(), Error> {
        let start = self.p.i;
        let line = self.p.pos().line;
        match self.object(class, o, attribute, read) {
            Ok(()) => {
                self.lines.push(line);
                Ok(())
            }
            Err(e) if self.p.recover => {
                self.p.errors.push(e);
                if *self.p.peek() != Tok::Eof {
                    self.p.skip_declaration();
                }
                self.p.mark_skipped(start);
                Ok(())
            }
            r => r,
        }
    }
}

/// What the word read for `attribute` of an object of `context` is
/// called in an error, as the model's parser calls it.
fn label(context: &str, attribute: &str) -> &'static str {
    match (context, attribute) {
        ("Head", "name") => "a model name",
        ("ClassDeclaration", "name" | "general") => "a type name",
        ("ClassDeclaration", "otherNames") => "another name of the class",
        ("AttributeLine", "name") => "an attribute name",
        ("AttributeLine", "otherNames") => "another name of the attribute",
        ("DerivedDeclaration", "name") => "an element name",
        ("DerivedDeclaration" | "OperationDeclaration", "className" | "context") => "a class name",
        ("RuleDeclaration", "name") => "the rule name in quotes",
        ("RuleDeclaration", "className") => "a type name",
        ("OperationDeclaration", "name") => "an operation name",
        ("ParameterText" | "OperationDeclaration", _) => "a parameter name",
        ("InstanceDeclaration", "className") => "a class name",
        ("InstanceDeclaration", "name") => "the name of the instance",
        ("SlotLine", _) => "an attribute or the end of an association",
        _ => "a word",
    }
}

/// The object `o` of `class` made into the value the syntax tree keeps.
fn made(class: &str, mut o: Object) -> Result<Value, Error> {
    Ok(match (class, o.kind) {
        ("Head", _) => Value::Object(o),
        ("Block", Some(kind)) => Value::Decl(block(kind, o)?),
        ("AttributeLine", _) => {
            let (spec, range) = match o.take("") {
                Some(Value::Type(spec, range)) => (*spec, range),
                _ => unreachable!("an attribute's type read"),
            };
            Value::Attr(Box::new(AttrDecl {
                name: o.name("name").expect("a name read"),
                synonyms: o.names("otherNames"),
                spec,
                range,
                initial: o.expr("initial"),
                creator: o.has("creator"),
                mark: match (o.has("personal"), o.has("secret"), o.has("unmarked")) {
                    (true, _, _) => Some(Mark::Personal),
                    (_, true, _) => Some(Mark::Secret),
                    (_, _, true) => Some(Mark::NotPersonal),
                    _ => None,
                },
                description: o.text("description"),
            }))
        }
        ("ParameterText", _) => {
            let mut param = match o.take("") {
                Some(Value::Param(p)) => *p,
                _ => unreachable!("a parameter's type read"),
            };
            param.name = o.name("name").expect("a name read");
            Value::Param(Box::new(param))
        }
        ("SlotLine", _) => {
            let values = match o.take("") {
                Some(Value::Exprs(v)) => v,
                _ => unreachable!("a slot's values read"),
            };
            Value::Slot(SlotDecl {
                name: o.name("feature").expect("a name read"),
                values,
            })
        }
        _ => unreachable!("no object of {class} is read"),
    })
}

/// A declaration of `kind` made of what was read.
fn block(kind: &str, mut o: Object) -> Result<Box<Decl>, Error> {
    if let Some(Value::Decl(d)) = o.take("") {
        return Ok(d);
    }
    Ok(Box::new(match kind {
        "ClassDeclaration" => Decl::Class {
            name: o.ident("name").expect("a name read"),
            synonyms: o.idents("otherNames"),
            is_abstract: o.has("abstract"),
            superclass: o.ident("general"),
            owners: o.idents("owners"),
            attrs: o
                .all("attributes")
                .into_iter()
                .filter_map(|v| match v {
                    Value::Attr(a) => Some(*a),
                    _ => None,
                })
                .collect(),
            description: o.text("description"),
        },
        "DerivedDeclaration" => Decl::Derived {
            name: o.name("name").expect("a name read"),
            context: o.ident("className").expect("a class read"),
            value: o.expr("value").expect("a value read"),
            description: o.text("description"),
        },
        "RuleDeclaration" => {
            let Some(Value::Quoted(name, name_pos)) = o.take("name") else {
                unreachable!("a rule's name read")
            };
            if !super::classes::lowercase_words(&name) {
                return Err(Error::at(
                    name_pos,
                    "a rule name is lowercase words separated by single spaces",
                ));
            }
            Decl::Rule {
                name,
                name_pos,
                context: o.ident("className").expect("a class read"),
                params: o.params("params"),
                condition: o.expr("condition").expect("a condition read"),
                description: o.text("description"),
            }
        }
        "OperationDeclaration" => {
            let result = match o.take("result") {
                Some(Value::Param(p)) => *p,
                _ => unreachable!("a result read"),
            };
            Decl::Operation {
                name: o.name("name").expect("a name read"),
                params: o.params("params"),
                result: Box::new(result),
                refuses: o.has("refuses"),
                measure: o.name("measure"),
                context: o.ident("context"),
                description: o.text("description"),
                cases: o
                    .all("cases")
                    .into_iter()
                    .filter_map(|v| match v {
                        Value::Case(c) => Some(*c),
                        _ => None,
                    })
                    .collect(),
            }
        }
        "InstanceDeclaration" => Decl::Instance(Box::new(super::InstanceDecl {
            class: o.ident("className").expect("a class read"),
            name: o.ident("name").expect("a name read"),
            slots: o
                .all("slots")
                .into_iter()
                .filter_map(|v| match v {
                    Value::Slot(s) => Some(s),
                    _ => None,
                })
                .collect(),
            description: o.text("description"),
        })),
        _ => unreachable!("no declaration of the kind {kind}"),
    }))
}

/// The document of the objects read.
fn document(mut o: Object, lines: Vec<u32>) -> Document {
    let Some(Value::Object(mut head)) = o.take("head") else {
        unreachable!("a head read")
    };
    let (uses, libraries) = match head.take("") {
        Some(Value::Uses(m, l)) => (m, l),
        _ => (Vec::new(), Vec::new()),
    };
    let version = match head.take("version") {
        Some(Value::Number(n)) => n,
        _ => 0,
    };
    Document {
        name: head.ident("name").expect("a name read"),
        version,
        uses,
        libraries,
        description: head.text("description"),
        decls: o
            .all("blocks")
            .into_iter()
            .filter_map(|v| match v {
                Value::Decl(d) => Some(*d),
                _ => None,
            })
            .collect(),
        lines,
    }
}

/// Reads the model of `tokens` with the parser compiled from its printing
/// grammar.
pub fn parse(tokens: &[Token]) -> Result<Document, Error> {
    let mut r = Reader::new(tokens, false);
    let o = crate::model_parser::read(&mut r)?;
    Ok(document(o, r.lines))
}

/// Reads the model of `tokens`, recovering after an error in a
/// declaration: every error, in order, and the document of the
/// declarations read (`None` when its head is wrong).
pub fn parse_recovering(tokens: &[Token]) -> (Option<Document>, Vec<Error>) {
    let mut r = Reader::new(tokens, true);
    match crate::model_parser::read(&mut r) {
        Ok(o) => (Some(document(o, r.lines)), r.p.errors),
        Err(e) => {
            r.p.errors.push(e);
            (None, r.p.errors)
        }
    }
}

/// Reads a model's text with the parser compiled from its printing
/// grammar.
pub fn read(text: &str) -> Result<Document, Error> {
    parse(&lexer::tokenize(text)?)
}

/// Reads a model's text with the parser compiled from its printing
/// grammar, recovering after an error in a declaration.
pub fn read_recovering(text: &str) -> (Option<Document>, Vec<Error>) {
    match lexer::tokenize(text) {
        Ok(tokens) => parse_recovering(&tokens),
        Err(e) => (None, vec![e]),
    }
}

/// Reads a model's text with the hand-written parser: the oracle the
/// compiled one is kept back to back with.
pub fn read_by_hand(text: &str) -> Result<Document, Error> {
    super::parse(&lexer::tokenize(text)?)
}

/// Reads a model's text with the hand-written parser, recovering after an
/// error in a declaration.
pub fn read_by_hand_recovering(text: &str) -> (Option<Document>, Vec<Error>) {
    match lexer::tokenize(text) {
        Ok(tokens) => super::parse_recovering(&tokens),
        Err(e) => (None, vec![e]),
    }
}

/// The IR of a document read, when it resolves alone (it uses no other
/// model).
pub fn resolve(doc: &Document) -> Result<crate::ir::Model, Error> {
    crate::tuml::resolve::resolve_all_with(doc, &[]).map_err(|mut e| e.remove(0))
}
