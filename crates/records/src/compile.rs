//! A grammar and its metamodel made ready to read texts: each rule as the
//! steps that read it, each choice as a look at the next words, and every
//! attribute found once, here.

use std::collections::HashMap;

use super::classes::{Class, Kind, Quotes};
use super::follow::{Follows, add};
use qed_model::conform::Metamodel;
use qed_model::grammar::reading::{Atom, Decision, Reading, items};
use qed_model::grammars::{AssignOperator, Comment, PrintingGrammar, Term};
use qed_model::ir::{AttrKind, Attribute, Model, PrimType, TypeRef};

/// The most words a choice looks at.
const LOOKAHEAD: usize = 6;

/// What a value is read as.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Holds {
    Truth,
    Whole,
    Text,
    /// Its identifier, the text others refer to it by.
    Identifier,
    /// The identifier of an object of this class.
    Reference(u16),
    /// An object of this class.
    Object(u16),
    Choice,
}

#[derive(Debug, Clone)]
pub(super) struct Field {
    pub name: String,
    pub holds: Holds,
    pub many: bool,
    pub required: bool,
    /// `Kit.parts`, with the class that declares it.
    pub element: String,
}

#[derive(Debug, Clone)]
pub(super) struct ClassInfo {
    pub name: String,
    pub is_abstract: bool,
    /// The fields of an object, inherited ones first.
    pub fields: Vec<u16>,
    /// The classes it is a kind of, itself first.
    pub ancestors: Vec<u16>,
}

/// The next words that a choice, or a list, goes on with.
#[derive(Debug, Clone, Default)]
pub(super) struct Tests {
    /// Words of letters, digits and `_`, which end where these do.
    pub words: HashMap<String, usize>,
    /// Other words, the longest first.
    pub symbols: Vec<(String, usize)>,
    pub classes: Vec<(u16, usize)>,
}

#[derive(Debug, Clone)]
pub(super) enum Choose {
    Take(usize),
    Test {
        tests: Tests,
        then: Vec<Choose>,
        /// The alternative that no word begins.
        default: Option<usize>,
        expected: String,
    },
}

/// What reads a term.
#[derive(Debug, Clone)]
pub(super) enum Node {
    Nothing,
    Word(String),
    Class(u16),
    Rule(u16),
    Sequence(Vec<u32>),
    Choice {
        prefix: Vec<u32>,
        rests: Vec<Vec<u32>>,
        choose: Choose,
    },
    Optional {
        first: Tests,
        node: u32,
    },
    Repetition {
        first: Tests,
        node: u32,
        /// The lists of the first rule it reads, to add to one that is empty.
        lists: Vec<u16>,
    },
    Set {
        field: String,
        node: u32,
    },
    Add {
        field: String,
        node: u32,
    },
    Flag {
        field: String,
        node: u32,
    },
    /// `x=ABSENT`: reads nothing, and says which value there is not.
    Absent {
        field: String,
    },
    Kind(String),
}

/// How a rule's object begins: the class or enumeration it returns.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Returns {
    Class(u16),
    Choice,
}

#[derive(Debug, Clone)]
pub(super) struct Rule {
    pub name: String,
    pub body: u32,
    pub returns: Returns,
}

/// A grammar ready to read texts into instances of its metamodel.
pub struct Reader {
    pub(super) grammar: PrintingGrammar,
    pub(super) metamodel: Model,
    pub(super) nodes: Vec<Node>,
    pub(super) rules: Vec<Rule>,
    pub(super) words: Vec<Class>,
    pub(super) comments: Vec<Comment>,
    /// The class of words that names a record and refers to one.
    pub(super) identifiers: Option<u16>,
    /// Which texts in quotes the format has: `"…"`, `'…'`.
    pub(super) double_quotes: bool,
    pub(super) single_quotes: Option<Quotes>,
    pub(super) classes: Vec<ClassInfo>,
    pub(super) fields: Vec<Field>,
    class_of: HashMap<String, u16>,
    /// The field of a class by its name.
    field_of: HashMap<(u16, String), u16>,
    /// For the term that reads a record, the word every one ends with.
    pub(super) ends: HashMap<u32, String>,
    /// For each list of records, the terms that read and write an element.
    pub(super) elements: Vec<(u16, u32, Term)>,
    /// For the term that reads a record, the one that keeps it as it is
    /// written: the last alternative, when it holds a part in brackets.
    pub(super) keeps: HashMap<u32, u32>,
    /// The lists of records whose elements stand alone, with no word between
    /// them: only there can one be added or removed.
    pub(super) plain: Vec<u16>,
    /// The fields whose references carry a change; none: every one.
    pub(super) carriers: Vec<u16>,
}

impl Reader {
    pub(super) fn class_name(&self, class: u16) -> &str {
        &self.classes[usize::from(class)].name
    }

    pub(super) fn class(&self, name: &str) -> Option<u16> {
        self.class_of.get(name).copied()
    }

    pub(super) fn attribute_name(&self, field: u16) -> &str {
        &self.fields[usize::from(field)].name
    }

    pub(super) fn field(&self, class: u16, name: &str) -> Option<u16> {
        // The names are few and short: a look through them costs less than
        // a text made to look one up.
        self.classes[usize::from(class)]
            .fields
            .iter()
            .copied()
            .find(|f| self.fields[usize::from(*f)].name == name)
    }

    pub(super) fn is_a(&self, class: u16, of: u16) -> bool {
        self.classes[usize::from(class)].ancestors.contains(&of)
    }

    pub fn grammar(&self) -> &PrintingGrammar {
        &self.grammar
    }
}

/// Why `g` cannot read texts into instances of `m`: each reason with its
/// rule; none when it can.
pub fn check(g: &PrintingGrammar, m: &Model) -> Vec<(String, String)> {
    compile(g, m).err().unwrap_or_default()
}

type Problems = Vec<(String, String)>;

pub(super) fn compile(g: &PrintingGrammar, m: &Model) -> Result<Reader, Problems> {
    let mut reader = Reader {
        grammar: g.clone(),
        metamodel: m.clone(),
        nodes: Vec::new(),
        rules: Vec::new(),
        words: Vec::new(),
        comments: g.comments.clone(),
        identifiers: None,
        double_quotes: false,
        single_quotes: None,
        classes: Vec::new(),
        fields: Vec::new(),
        class_of: HashMap::new(),
        field_of: HashMap::new(),
        ends: HashMap::new(),
        elements: Vec::new(),
        keeps: HashMap::new(),
        plain: Vec::new(),
        carriers: Vec::new(),
    };
    let mut problems = Problems::new();
    metamodel(&mut reader, m);
    header(&mut reader, g, &mut problems);
    for r in &g.rules {
        let returns = r.returns.as_deref().unwrap_or_default();
        let returns = match reader.class(returns) {
            Some(c) => Returns::Class(c),
            None if m.enums.iter().any(|e| e.name == returns) => Returns::Choice,
            None => {
                problems.push((
                    r.name.clone(),
                    format!("returns {returns:?}, no class or enumeration of {}", m.name),
                ));
                Returns::Choice
            }
        };
        reader.rules.push(Rule {
            name: r.name.clone(),
            body: 0,
            returns,
        });
    }
    if !matches!(reader.rules.first().map(|r| r.returns), Some(Returns::Class(c)) if !reader.classes[usize::from(c)].is_abstract)
    {
        problems.push((
            g.start.clone(),
            "the first rule returns a class that is not abstract: what a text is".into(),
        ));
    }
    if !problems.is_empty() {
        return Err(problems);
    }
    // As few words as decide: most grammars need one or two, and looking
    // further than needed multiplies what is compared.
    let readings: Vec<Reading> = (1..=LOOKAHEAD).map(|n| Reading::of_words(g, n)).collect();
    let mut follows = match Follows::new(g, &readings[0]) {
        Ok(f) => f,
        Err(e) => return Err(vec![e]),
    };
    // A rule that reads itself before any word would never end.
    for r in &g.rules {
        if let Err(e) = follows.begins(&r.body) {
            problems.push((r.name.clone(), e));
        }
    }
    if !problems.is_empty() {
        return Err(problems);
    }
    for (i, r) in g.rules.iter().enumerate() {
        let after = follows
            .rules
            .get(r.name.as_str())
            .cloned()
            .unwrap_or_default();
        let mut c = Compiling {
            reader: &mut reader,
            readings: &readings,
            follows: &mut follows,
            rule: &r.name,
            first: i == 0,
            problems: &mut problems,
        };
        let body = c.node(&r.body, &after);
        reader.rules[i].body = body;
    }
    if problems.is_empty() {
        Ok(reader)
    } else {
        Err(problems)
    }
}

/// The classes and attributes of the metamodel, by number.
fn metamodel(reader: &mut Reader, m: &Model) {
    let of = Metamodel::new(m);
    for (i, c) in m.classes.iter().enumerate() {
        reader.class_of.insert(c.name.clone(), i as u16);
    }
    let mut declared: HashMap<*const Attribute, u16> = HashMap::new();
    for (i, c) in m.classes.iter().enumerate() {
        let mut fields = Vec::new();
        for a in of.attributes(c) {
            let n = *declared.entry(std::ptr::from_ref(a)).or_insert_with(|| {
                reader.fields.push(field(reader, a));
                (reader.fields.len() - 1) as u16
            });
            reader.field_of.insert((i as u16, a.name.clone()), n);
            fields.push(n);
        }
        let ancestors = m
            .classes
            .iter()
            .enumerate()
            .filter(|(_, k)| of.is_a(&c.name, &k.name))
            .map(|(k, _)| k as u16)
            .collect();
        reader.classes.push(ClassInfo {
            name: c.name.clone(),
            is_abstract: c.r#abstract,
            fields,
            ancestors,
        });
    }
}

fn field(reader: &Reader, a: &Attribute) -> Field {
    let class = |name: &str| reader.class(name).unwrap_or_default();
    Field {
        name: a.name.clone(),
        holds: match &a.r#type {
            TypeRef::ClassTypeRef { target } if a.kind == AttrKind::Ref => {
                Holds::Reference(class(target))
            }
            TypeRef::ClassTypeRef { target } => Holds::Object(class(target)),
            TypeRef::EnumTypeRef { .. } => Holds::Choice,
            TypeRef::PrimTypeRef { prim } => match prim {
                PrimType::Bool => Holds::Truth,
                PrimType::Int => Holds::Whole,
                PrimType::Id => Holds::Identifier,
                _ => Holds::Text,
            },
        },
        many: a.multiplicity.upper != Some(1),
        required: a.multiplicity.lower > 0,
        element: a.id.clone(),
    }
}

/// What the grammar says before its first rule.
fn header(reader: &mut Reader, g: &PrintingGrammar, problems: &mut Problems) {
    let mut fail = |why: String| problems.push((g.start.clone(), why));
    let mut names: Vec<&str> = Vec::new();
    for r in &g.rules {
        lexemes(&r.body, &mut names);
    }
    names.extend(g.identifiers.as_deref());
    for name in names {
        if ["ABSENT", "END"].contains(&name) || reader.words.iter().any(|c| c.name == name) {
            continue;
        }
        match Class::of(g, name) {
            Ok(c) => reader.words.push(c),
            Err(e) => fail(e),
        }
    }
    let number = |name: &str| reader.words.iter().position(|c| c.name == name);
    reader.double_quotes = number("STRING").is_some();
    reader.single_quotes = (number("STEP_STRING").map(|_| Quotes::Step))
        .or_else(|| number("SQL_STRING").map(|_| Quotes::Doubled));
    reader.identifiers = g.identifiers.as_deref().and_then(number).map(|n| n as u16);
    for c in &g.carriers {
        let found = reader
            .class(&c.class)
            .and_then(|k| reader.field_of.get(&(k, c.attribute.clone())))
            .copied()
            .filter(|f| matches!(reader.fields[usize::from(*f)].holds, Holds::Reference(_)));
        match found {
            Some(f) => reader.carriers.push(f),
            None => fail(format!(
                "changes follow {}.{}, which is no reference of {}",
                c.class, c.attribute, reader.metamodel.name
            )),
        }
    }
}

fn lexemes<'t>(t: &'t Term, out: &mut Vec<&'t str>) {
    if let Term::Lexeme { class } = t {
        out.push(class);
    }
    t.children().into_iter().for_each(|c| lexemes(c, out));
}

struct Compiling<'a, 'g> {
    reader: &'a mut Reader,
    /// For a look at one word, at two, …
    readings: &'g [Reading<'g>],
    follows: &'a mut Follows<'g>,
    rule: &'a str,
    /// Whether it is the first rule, whose lists hold the records.
    first: bool,
    problems: &'a mut Problems,
}

impl<'g> Compiling<'_, 'g> {
    fn fail(&mut self, why: impl Into<String>) {
        let problem = (self.rule.to_string(), why.into());
        if !self.problems.contains(&problem) {
            self.problems.push(problem);
        }
    }

    fn put(&mut self, n: Node) -> u32 {
        self.reader.nodes.push(n);
        (self.reader.nodes.len() - 1) as u32
    }

    fn class(&self, name: &str) -> u16 {
        self.reader
            .words
            .iter()
            .position(|c| c.name == name)
            .unwrap_or_default() as u16
    }

    fn all(&mut self, items: &[&'g Term], after: &[Atom]) -> Vec<u32> {
        let mut out = Vec::new();
        for (i, t) in items.iter().enumerate() {
            let next = self.follows.after(&items[i + 1..], after);
            let next = self.told(next);
            let n = self.node(t, &next);
            if !matches!(self.reader.nodes[n as usize], Node::Nothing) {
                out.push(n);
            }
        }
        out
    }

    fn told<T: Default>(&mut self, r: Result<T, String>) -> T {
        r.unwrap_or_else(|e| {
            self.fail(e);
            T::default()
        })
    }

    /// The steps that read `t`, which `after` follows.
    fn node(&mut self, t: &'g Term, after: &[Atom]) -> u32 {
        let node = match t {
            Term::Layout { .. } | Term::Expectation { .. } => Node::Nothing,
            Term::Case { kind } => Node::Kind(kind.clone()),
            Term::Literal { text } if text.trim().is_empty() => {
                self.fail("a word of the grammar is empty, or spaces");
                Node::Nothing
            }
            Term::Literal { text } => Node::Word(text.clone()),
            Term::Lexeme { class } if class == "ABSENT" || class == "END" => Node::Nothing,
            Term::Lexeme { class } => {
                self.fail(format!(
                    "a word of the class {class} is read and not kept: assign it to an attribute"
                ));
                Node::Class(self.class(class))
            }
            Term::RuleRef { rule } => Node::Rule(self.rule_number(rule)),
            Term::Sequence { items } => {
                let items: Vec<&Term> = items.iter().collect();
                Node::Sequence(self.all(&items, after))
            }
            Term::Alternatives { options } => return self.choice(options, after),
            Term::Optional { term } => {
                let first = self.goes_on(term, after, "an optional part");
                Node::Optional {
                    first,
                    node: self.node(term, after),
                }
            }
            Term::Repetition { term } => {
                let first = self.goes_on(term, after, "a repetition");
                let begins = self.follows.begins(term);
                let mut next = self.told(begins).0;
                add(&mut next, after);
                let node = self.node(term, &next);
                let lists = match self.first {
                    true => self.records(term),
                    false => Vec::new(),
                };
                Node::Repetition { first, node, lists }
            }
            Term::Assignment {
                attribute,
                operator,
                term,
            } => return self.assignment(attribute, operator, term, after),
        };
        self.put(node)
    }

    fn rule_number(&mut self, rule: &str) -> u16 {
        match self.reader.rules.iter().position(|r| r.name == *rule) {
            Some(n) => n as u16,
            None => {
                self.fail(format!("no rule {rule}"));
                0
            }
        }
    }

    /// The lists a repetition of the first rule adds records to.
    fn records(&mut self, t: &Term) -> Vec<u16> {
        let Returns::Class(c) = self.reader.rules[0].returns else {
            return Vec::new();
        };
        let turns = match t {
            Term::Alternatives { options } => options.iter().map(items).collect(),
            t => vec![items(t)],
        };
        let mut lists = Vec::new();
        let mut alone = true;
        for part in turns.iter().flatten() {
            match part {
                Term::Assignment {
                    attribute,
                    operator: AssignOperator::AddItem,
                    ..
                } => lists.extend(self.reader.field(c, attribute)),
                Term::Layout { .. } | Term::Expectation { .. } => {}
                _ => alone = false,
            }
        }
        if alone {
            self.reader.plain.extend(&lists);
        }
        lists
    }

    fn assignment(
        &mut self,
        attribute: &str,
        operator: &AssignOperator,
        term: &'g Term,
        after: &[Atom],
    ) -> u32 {
        let field = attribute.to_string();
        if matches!(term, Term::Lexeme { class } if class == "ABSENT") {
            return self.put(Node::Absent { field });
        }
        let node = match term {
            Term::Lexeme { class } if class == "END" => return self.put(Node::Nothing),
            Term::Lexeme { class } => {
                let class = self.class(class);
                self.put(Node::Class(class))
            }
            t => self.node(t, after),
        };
        let node = match operator {
            AssignOperator::SetValue => Node::Set { field, node },
            AssignOperator::SetFlag => Node::Flag { field, node },
            AssignOperator::AddItem => {
                if self.first {
                    if let Some(end) = self.last_word(term, 0) {
                        self.reader.ends.insert(node, end);
                    }
                    if let Returns::Class(c) = self.reader.rules[0].returns
                        && let Some(list) = self.reader.field(c, attribute)
                    {
                        self.reader.elements.push((list, node, term.clone()));
                        if let Some(kept) = self.keeping(term) {
                            let kept = self.node(kept, after);
                            self.reader.keeps.insert(node, kept);
                        }
                    }
                }
                Node::Add { field, node }
            }
        };
        self.put(node)
    }

    /// The last alternative of what reads a record, when it takes a part in
    /// brackets as it is written: it reads a record of any kind.
    fn keeping(&self, t: &'g Term) -> Option<&'g Term> {
        let rules = &self.readings[0];
        let mut t = t;
        for _ in 0..16 {
            match t {
                Term::RuleRef { rule } => t = rules.body(rule)?,
                Term::Alternatives { options } => {
                    let last = options.last()?;
                    let mut classes = Vec::new();
                    for part in items(last) {
                        match part {
                            Term::RuleRef { rule } => lexemes(rules.body(rule)?, &mut classes),
                            part => lexemes(part, &mut classes),
                        }
                    }
                    return classes.contains(&"ENCLOSED").then_some(last);
                }
                _ => return None,
            }
        }
        None
    }

    /// The word everything `t` writes ends with, when there is one.
    fn last_word(&self, t: &Term, depth: usize) -> Option<String> {
        if depth > 16 {
            return None;
        }
        match t {
            Term::Literal { text } => Some(text.clone()),
            Term::RuleRef { rule } => {
                let r = self.reader.grammar.rules.iter().find(|r| r.name == *rule)?;
                self.last_word(&r.body, depth + 1)
            }
            Term::Sequence { items } => items
                .iter()
                .rev()
                .find(|t| !matches!(t, Term::Layout { .. }))
                .and_then(|t| self.last_word(t, depth + 1)),
            Term::Alternatives { options } => {
                let mut all = options.iter().map(|o| self.last_word(o, depth + 1));
                let first = all.next()??;
                all.all(|x| x.as_ref() == Some(&first)).then_some(first)
            }
            _ => None,
        }
    }

    /// The words an optional part or a repetition goes on with, `after`
    /// being what may stand there instead.
    fn goes_on(&mut self, t: &'g Term, after: &[Atom], what: &str) -> Tests {
        let begins = self.follows.begins(t);
        let (first, empty) = self.told(begins);
        if empty {
            self.fail(format!("{what} may read nothing"));
        }
        let mut tests: Vec<(Atom, usize)> = Vec::new();
        for a in &first {
            for b in after {
                match (a, b) {
                    _ if a == b => self.fail(format!(
                        "{what} begins with {}, and so may what follows it: the next word does not say which",
                        said(a)
                    )),
                    // A word that ends the list, which a class could read.
                    (Atom::Class(c), Atom::Word(w)) if self.holds(c, w) => {
                        tests.push((b.clone(), 1));
                    }
                    (Atom::Class(c), Atom::Class(d)) if self.overlap(c, d) => self.fail(format!(
                        "{what} begins with a word of {c}, which may be one of {d} that follows it"
                    )),
                    _ => {}
                }
            }
            tests.push((a.clone(), 0));
        }
        self.tests(tests)
    }

    fn holds(&self, class: &str, word: &str) -> bool {
        self.reader.words[usize::from(self.class(class))].holds(word)
    }

    fn overlap(&self, a: &str, b: &str) -> bool {
        let of = |c: &str| &self.reader.words[usize::from(self.class(c))];
        of(a).overlaps(of(b))
    }

    fn tests(&mut self, all: Vec<(Atom, usize)>) -> Tests {
        let mut out = Tests::default();
        for (a, to) in all {
            match a {
                Atom::Word(w) if w.chars().all(is_word) => {
                    out.words.entry(w).or_insert(to);
                }
                Atom::Word(w) => {
                    if !out.symbols.iter().any(|s| s.0 == w) {
                        out.symbols.push((w, to));
                    }
                }
                Atom::Class(c) => {
                    let c = self.class(&c);
                    out.classes.push((c, to));
                }
            }
        }
        out.symbols.sort_by_key(|s| std::cmp::Reverse(s.0.len()));
        for (i, (a, x)) in out.classes.iter().enumerate() {
            for (b, y) in &out.classes[i + 1..] {
                let (a, b) = (
                    &self.reader.words[usize::from(*a)],
                    &self.reader.words[usize::from(*b)],
                );
                if x != y && a.overlaps(b) {
                    let why = format!(
                        "a word of {} may be one of {}: the choice between them cannot be made",
                        a.name, b.name
                    );
                    self.fail(why);
                    return out;
                }
            }
        }
        out
    }

    fn choice(&mut self, options: &'g [Term], after: &[Atom]) -> u32 {
        let mut last = String::new();
        for reading in self.readings {
            match reading.choice(options) {
                Ok(c) => {
                    let choose = self.choose(&c.decision);
                    let prefix = self.all(&c.prefix, after);
                    let rests = c.rests.iter().map(|r| self.all(r, after)).collect();
                    return self.put(Node::Choice {
                        prefix,
                        rests,
                        choose,
                    });
                }
                Err(e) => last = e,
            }
        }
        self.fail(last);
        self.put(Node::Nothing)
    }

    fn choose(&mut self, d: &Decision) -> Choose {
        match d {
            Decision::Take(n) => Choose::Take(*n),
            Decision::Test {
                tests,
                default,
                expected,
                ..
            } => {
                let mut then = Vec::new();
                let mut all = Vec::new();
                for (atoms, d) in tests {
                    then.push(self.choose(d));
                    all.extend(atoms.iter().map(|a| (a.clone(), then.len() - 1)));
                }
                Choose::Test {
                    tests: self.tests(all),
                    then,
                    default: *default,
                    expected: expected.clone(),
                }
            }
            Decision::Shared { .. } => {
                self.fail("the alternatives of a choice begin alike");
                Choose::Take(0)
            }
        }
    }
}

pub(super) fn is_word(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

fn said(a: &Atom) -> String {
    match a {
        Atom::Word(w) => format!("{w:?}"),
        Atom::Class(c) => format!("a word of {c}"),
    }
}

impl Reader {
    /// What a word of the class `c` is called in an error.
    pub(super) fn called(&self, c: u16) -> String {
        let c = &self.words[usize::from(c)];
        match &c.kind {
            Kind::Quoted => "a text in double quotes".into(),
            Kind::Doubled | Kind::Step => "a text in single quotes".into(),
            Kind::Enclosed => "a part in brackets".into(),
            Kind::Pattern(_) => format!("a word of {}", c.name),
        }
    }
}
