//! One pass over a text: each word is looked at a few times at most, and no
//! decision is undone. A record is only passed over and noted, unless its
//! value is asked for ([`Run::element`]).

use serde_json::{Map, Value};

use super::classes::{Kind, Quotes, quoted, unquoted};
use super::compile::{Choose, Holds, Node, Reader, Returns, Tests, is_word};
use super::{Entry, OPAQUE, Reference};

/// How deep the values of a text may nest.
const DEPTH: usize = 200;

/// What is wrong, and where.
#[derive(Debug, Clone)]
pub(super) struct Failed {
    pub at: usize,
    pub message: String,
}

type Read<T> = Result<T, Failed>;

/// Where a value of the outermost object is written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Slot {
    /// The attributes read there.
    pub fields: Vec<String>,
    pub from: usize,
    pub to: usize,
    /// The alternatives of a choice, rather than one value.
    pub choice: bool,
}

/// An object being read.
struct Frame {
    class: Option<u16>,
    /// The value of an enumeration.
    choice: Option<String>,
    fields: Map<String, Value>,
    /// The fields read.
    set: Vec<u16>,
    from: usize,
}

pub(super) struct Run<'r> {
    reader: &'r Reader,
    text: &'r str,
    pub at: usize,
    /// The spaces last passed: from where, to where.
    passed: (usize, usize),
    depth: usize,
    /// Whether values are made, or the text only passed over.
    build: bool,
    /// How many objects are open, the outermost included.
    objects: usize,
    /// Where the fields of the outermost object are.
    pub slots: Vec<Slot>,
    /// Whether this reads a whole text, whose lists hold the records.
    whole: bool,
    pub lists: Vec<(u16, u32)>,
    pub entries: Vec<Entry>,
    pub references: Vec<Reference>,
    /// The references of the text itself, outside its records.
    pub own_references: Vec<Reference>,
    in_record: bool,
    /// The identifier of the outermost object, or of the record being read.
    pub id: Option<(usize, usize)>,
    pub failed: Vec<Failed>,
    /// The records kept as they are written because they do not fit the rule
    /// of their kind, by position among the records.
    pub misfits: Vec<u32>,
}

impl<'r> Run<'r> {
    pub fn new(reader: &'r Reader, text: &'r str) -> Run<'r> {
        Run {
            reader,
            text,
            at: 0,
            passed: (usize::MAX, 0),
            depth: 0,
            build: true,
            objects: 0,
            slots: Vec::new(),
            whole: false,
            lists: Vec::new(),
            entries: Vec::new(),
            references: Vec::new(),
            own_references: Vec::new(),
            in_record: false,
            id: None,
            failed: Vec::new(),
            misfits: Vec::new(),
        }
    }

    /// A whole text: what the first rule reads itself.
    pub fn document(&mut self) -> Read<Map<String, Value>> {
        self.whole = true;
        let v = self.rule(0)?;
        self.finish()?;
        match v {
            Value::Object(o) => Ok(o),
            _ => Ok(Map::new()),
        }
    }

    /// One element of a list, read by `node`: a record made into a value.
    pub fn element(&mut self, node: u32, list: u16) -> Read<Value> {
        self.pass()?;
        self.value(node, Some(list))
    }

    /// Nothing is left but spaces and comments.
    pub fn finish(&mut self) -> Read<()> {
        self.pass()?;
        match self.at < self.text.len() {
            true => Err(self.expected("the end of the text")),
            false => Ok(()),
        }
    }

    fn fail<T>(&self, at: usize, message: impl Into<String>) -> Read<T> {
        Err(Failed {
            at,
            message: message.into(),
        })
    }

    /// `expected WHAT, found …`, at the next word.
    fn expected(&self, what: &str) -> Failed {
        let rest = &self.text[self.at..];
        let word = rest
            .char_indices()
            .find(|(i, c)| *i > 0 && (!is_word(*c) || c.is_whitespace()))
            .map_or(rest.len(), |(i, _)| i);
        let found = match rest.get(..word.min(rest.len())) {
            Some("") | None => "the end of the text".to_string(),
            Some(w) => format!("{:?}", w.chars().take(40).collect::<String>()),
        };
        Failed {
            at: self.at,
            message: format!("expected {what}, found {found}"),
        }
    }

    /// Passes spaces and comments.
    fn pass(&mut self) -> Read<()> {
        let from = self.at;
        if self.passed.0 == from {
            self.at = self.passed.1;
            return Ok(());
        }
        if self.passed.1 == from {
            return Ok(());
        }
        let bytes = self.text.as_bytes();
        'more: loop {
            while bytes.get(self.at).is_some_and(u8::is_ascii_whitespace) {
                self.at += 1;
            }
            // A mark at the very start of a file says how it is encoded.
            if self.at == 0 && self.text.starts_with('\u{feff}') {
                self.at = '\u{feff}'.len_utf8();
                continue;
            }
            for c in &self.reader.comments {
                let rest = &bytes[self.at..];
                if !rest.starts_with(c.start.as_bytes()) {
                    continue;
                }
                let inner = self.at + c.start.len();
                self.at = match &c.end {
                    None => find(&bytes[inner..], b"\n").map_or(bytes.len(), |n| inner + n),
                    Some(end) => match find(&bytes[inner..], end.as_bytes()) {
                        Some(n) => inner + n + end.len(),
                        None => return self.fail(self.at, "a comment is not closed"),
                    },
                };
                continue 'more;
            }
            break;
        }
        self.passed = (from, self.at);
        Ok(())
    }

    /// How far the word `w` of the grammar goes from `at`, when it is there.
    fn is_word(&self, w: &str, at: usize) -> bool {
        let rest = &self.text.as_bytes()[at..];
        rest.starts_with(w.as_bytes())
            && !(w.ends_with(is_word) && rest.get(w.len()).is_some_and(|b| is_word(char::from(*b))))
    }

    /// Where the word of the class `c` that begins at `at` ends.
    fn end_of(&self, c: u16, at: usize) -> Option<usize> {
        let rest = &self.text[at..];
        let class = &self.reader.words[usize::from(c)];
        match &class.kind {
            Kind::Pattern(w) => w.longest(rest),
            Kind::Quoted => rest
                .starts_with('"')
                .then(|| quoted(rest, Quotes::Backslash))
                .flatten(),
            Kind::Doubled => rest
                .starts_with('\'')
                .then(|| quoted(rest, Quotes::Doubled))
                .flatten(),
            Kind::Step => rest
                .starts_with('\'')
                .then(|| quoted(rest, Quotes::Step))
                .flatten(),
            Kind::Enclosed => rest
                .starts_with(['(', '[', '{'])
                .then(|| self.enclosed(rest, &mut |_, _| {}))
                .flatten(),
        }
        .map(|n| at + n)
    }

    /// How the texts in quotes that `b` begins are written, when the format
    /// has them.
    fn quotes(&self, b: u8) -> Option<Quotes> {
        match b {
            b'"' => self.reader.double_quotes.then_some(Quotes::Backslash),
            b'\'' => self.reader.single_quotes,
            _ => None,
        }
    }

    /// How long the part in brackets that `text` begins with is; `each` is
    /// given every word of the class of identifiers in it, by where it is.
    fn enclosed(&self, text: &str, each: &mut dyn FnMut(usize, usize)) -> Option<usize> {
        let bytes = text.as_bytes();
        let identifiers =
            self.reader
                .identifiers
                .and_then(|c| match &self.reader.words[usize::from(c)].kind {
                    Kind::Pattern(w) => Some(w),
                    _ => None,
                });
        let mut open = Vec::new();
        let (mut i, mut inside_word) = (0, false);
        'next: while i < bytes.len() {
            let b = bytes[i];
            for c in &self.reader.comments {
                if bytes[i..].starts_with(c.start.as_bytes()) {
                    let inner = i + c.start.len();
                    i = match &c.end {
                        None => find(&bytes[inner..], b"\n").map_or(bytes.len(), |n| inner + n),
                        Some(end) => inner + find(&bytes[inner..], end.as_bytes())? + end.len(),
                    };
                    inside_word = false;
                    continue 'next;
                }
            }
            match b {
                b'(' => open.push(b')'),
                b'[' => open.push(b']'),
                b'{' => open.push(b'}'),
                b')' | b']' | b'}' => {
                    if open.pop() != Some(b) {
                        return None;
                    }
                    if open.is_empty() {
                        return Some(i + 1);
                    }
                }
                b'"' | b'\'' if self.quotes(b).is_some() => {
                    i += quoted(&text[i..], self.quotes(b)?)?;
                    inside_word = false;
                    continue;
                }
                _ => {
                    let c = match b {
                        b if b < 128 => char::from(b),
                        _ => text[i..].chars().next()?,
                    };
                    if !inside_word
                        && let Some(n) = identifiers
                            .filter(|w| w.begins(c))
                            .and_then(|w| w.longest(&text[i..]))
                    {
                        each(i, n);
                        i += n;
                        inside_word = true;
                        continue;
                    }
                    inside_word = is_word(c);
                    i += c.len_utf8();
                    continue;
                }
            }
            inside_word = false;
            i += 1;
        }
        None
    }

    /// Which test the next word meets, and where that word ends: the longest
    /// that is there, a word of the grammar before one of a class.
    fn meets(&self, tests: &Tests, at: usize) -> Option<(usize, usize)> {
        let mut found: Option<(usize, usize)> = None;
        if !tests.words.is_empty() {
            let bytes = &self.text.as_bytes()[at..];
            let n = bytes
                .iter()
                .position(|b| !is_word(char::from(*b)))
                .unwrap_or(bytes.len());
            if let Some(to) = tests.words.get(&self.text[at..at + n]) {
                found = Some((*to, at + n));
            }
        }
        if found.is_none() {
            found = tests
                .symbols
                .iter()
                .find(|(w, _)| self.is_word(w, at))
                .map(|(w, to)| (*to, at + w.len()));
        }
        for (c, to) in &tests.classes {
            if let Some(end) = self.end_of(*c, at)
                && found.is_none_or(|f| end > f.1)
            {
                found = Some((*to, end));
            }
        }
        found
    }

    /// The alternative the next words choose.
    fn choose(&mut self, c: &Choose) -> Read<usize> {
        let at = self.at;
        let chosen = self.chosen(c);
        self.at = at;
        chosen
    }

    fn chosen(&mut self, c: &Choose) -> Read<usize> {
        match c {
            Choose::Take(n) => Ok(*n),
            Choose::Test {
                tests,
                then,
                default,
                expected,
            } => {
                self.pass()?;
                match (self.meets(tests, self.at), default) {
                    (Some((to, end)), _) => {
                        self.at = end;
                        self.chosen(&then[to])
                    }
                    (None, Some(n)) => Ok(*n),
                    (None, None) => Err(self.expected(expected)),
                }
            }
        }
    }

    /// Whether an optional part, or a repetition, goes on here.
    fn goes_on(&mut self, first: &Tests) -> Read<bool> {
        let at = self.at;
        self.pass()?;
        let on = matches!(self.meets(first, self.at), Some((0, _)));
        // What is not read keeps the spaces before it.
        self.at = at;
        Ok(on)
    }

    fn all(&mut self, nodes: &'r [u32], frame: &mut Frame) -> Read<()> {
        nodes.iter().try_for_each(|n| self.step(*n, frame))
    }

    /// Reads one term, into the object `frame`.
    fn step(&mut self, node: u32, frame: &mut Frame) -> Read<()> {
        let reader = self.reader;
        match &reader.nodes[node as usize] {
            Node::Nothing => Ok(()),
            Node::Word(w) => {
                self.pass()?;
                match self.is_word(w, self.at) {
                    true => {
                        self.at += w.len();
                        Ok(())
                    }
                    false => Err(self.expected(&format!("{w:?}"))),
                }
            }
            Node::Class(c) => self.word(*c).map(drop),
            Node::Rule(r) => {
                let rule = &reader.rules[usize::from(*r)];
                if let Returns::Class(c) = rule.returns
                    && !reader.classes[usize::from(c)].is_abstract
                {
                    frame.class = Some(c);
                }
                self.deeper(|run| run.step(rule.body, frame))
            }
            Node::Sequence(items) => self.all(items, frame),
            Node::Choice {
                prefix,
                rests,
                choose,
            } => {
                self.pass()?;
                let (from, slot) = (self.at, self.slots.len());
                self.all(prefix, frame)?;
                let n = self.choose(choose)?;
                self.all(&rests[n], frame)?;
                if self.objects == 1 {
                    let mut fields: Vec<String> = Vec::new();
                    for s in &self.slots[slot..] {
                        for f in &s.fields {
                            if !fields.contains(f) {
                                fields.push(f.clone());
                            }
                        }
                    }
                    if !fields.is_empty() {
                        self.slots.push(Slot {
                            fields,
                            from,
                            to: self.at,
                            choice: true,
                        });
                    }
                }
                Ok(())
            }
            Node::Optional { first, node } => match self.goes_on(first)? {
                true => self.step(*node, frame),
                false => Ok(()),
            },
            Node::Repetition { first, node, lists } => {
                if self.whole && self.objects == 1 {
                    for list in lists {
                        if !self.lists.iter().any(|l| l.0 == *list) {
                            self.lists.push((*list, self.at as u32));
                        }
                    }
                }
                while self.goes_on(first)? {
                    qed_model::clock::look();
                    self.step(*node, frame)?;
                }
                Ok(())
            }
            Node::Kind(k) => {
                match reader.class(k) {
                    Some(c) => frame.class = Some(c),
                    None => frame.choice = Some(k.clone()),
                }
                Ok(())
            }
            Node::Absent { field } => {
                if self.objects == 1 {
                    self.slots.push(Slot {
                        fields: vec![field.clone()],
                        from: self.at,
                        to: self.at,
                        choice: true,
                    });
                }
                Ok(())
            }
            Node::Flag { field, node } => {
                self.pass()?;
                let from = self.at;
                self.step(*node, frame)?;
                let f = self.field(frame, field, from)?;
                frame.set.push(f);
                self.slot(field, from);
                if self.build {
                    frame.fields.insert(field.clone(), Value::Bool(true));
                }
                Ok(())
            }
            Node::Set { field, node } => {
                self.pass()?;
                let from = self.at;
                let f = self.field(frame, field, from)?;
                let v = self.value(*node, Some(f))?;
                frame.set.push(f);
                self.slot(field, from);
                if self.build {
                    frame.fields.insert(field.clone(), v);
                }
                Ok(())
            }
            Node::Add { field, node } => {
                self.pass()?;
                let from = self.at;
                let f = self.field(frame, field, from)?;
                if self.whole && self.objects == 1 {
                    return self.record(*node, f);
                }
                let v = self.value(*node, Some(f))?;
                frame.set.push(f);
                self.slot(field, from);
                if self.build
                    && let Value::Array(items) = frame
                        .fields
                        .entry(field.clone())
                        .or_insert_with(|| Value::Array(Vec::new()))
                {
                    items.push(v);
                }
                Ok(())
            }
        }
    }

    fn slot(&mut self, field: &str, from: usize) {
        if self.objects == 1 {
            self.slots.push(Slot {
                fields: vec![field.to_string()],
                from,
                to: self.at,
                choice: false,
            });
        }
    }

    /// The field an attribute of the grammar is of the object being read.
    fn field(&self, frame: &Frame, name: &str, at: usize) -> Read<u16> {
        let class = frame.class.and_then(|c| self.reader.field(c, name));
        match class {
            Some(f) => Ok(f),
            None => self.fail(at, format!("no kind is chosen yet that has {name}")),
        }
    }

    /// A record: passed over, and noted. One that its rule does not read is
    /// kept as it is written, where the grammar has an alternative for that; one
    /// that is no record at all is left at the word that ends it, and the
    /// next is read.
    fn record(&mut self, node: u32, list: u16) -> Read<()> {
        let from = self.at;
        let mark = self.references.len();
        let (build, slots, depth) = (self.build, self.slots.len(), self.depth);
        if !self.lists.iter().any(|l| l.0 == list) {
            self.lists.push((list, from as u32));
        }
        self.build = false;
        self.in_record = true;
        self.id = None;
        let mut node = node;
        let mut read = self.value(node, Some(list));
        if read.is_err()
            && let Some(kept) = self.reader.keeps.get(&node)
        {
            self.references.truncate(mark);
            self.slots.truncate(slots);
            (self.objects, self.depth) = (1, depth);
            (self.at, self.id) = (from, None);
            if let Ok(v) = self.value(*kept, Some(list)) {
                self.misfits.push(self.entries.len() as u32);
                (node, read) = (*kept, Ok(v));
            }
        }
        self.in_record = false;
        self.build = build;
        self.slots.truncate(slots);
        (self.objects, self.depth) = (1, depth);
        match read {
            Ok(v) => {
                let class = v.as_u64().unwrap_or_default() as u16;
                let (id, size) = self.id.unwrap_or_default();
                if size > usize::from(u16::MAX) {
                    return self.fail(id, "the identifier is too long");
                }
                self.entries.push(Entry {
                    from: from as u32,
                    to: self.at as u32,
                    id: id as u32,
                    id_size: size as u16,
                    class,
                    list,
                    node,
                    references: mark as u32,
                });
                Ok(())
            }
            Err(e) => {
                self.references.truncate(mark);
                let next = self
                    .reader
                    .ends
                    .get(&node)
                    .and_then(|end| self.after(from, end));
                match next {
                    Some(next) if self.failed.len() + 1 < super::PROBLEMS && next > from => {
                        self.failed.push(e);
                        self.at = next;
                        Ok(())
                    }
                    _ => Err(e),
                }
            }
        }
    }

    /// The end of the first word `end` from `from` on, outside texts in
    /// quotes and comments.
    fn after(&self, from: usize, end: &str) -> Option<usize> {
        let bytes = self.text.as_bytes();
        let mut i = from;
        'next: while i < bytes.len() {
            for c in &self.reader.comments {
                if bytes[i..].starts_with(c.start.as_bytes()) {
                    let close = c.end.as_deref().unwrap_or("\n");
                    let inner = i + c.start.len();
                    i = inner + find(&bytes[inner..], close.as_bytes())? + close.len();
                    continue 'next;
                }
            }
            if bytes[i..].starts_with(end.as_bytes()) {
                return Some(i + end.len());
            }
            i += match self.quotes(bytes[i]) {
                // A text that is not closed is one character long here.
                Some(q) => quoted(&self.text[i..], q).unwrap_or(1),
                None => 1,
            };
            while !self.text.is_char_boundary(i) {
                i += 1;
            }
        }
        None
    }

    fn deeper<T>(&mut self, work: impl FnOnce(&mut Self) -> Read<T>) -> Read<T> {
        self.depth += 1;
        if self.depth > DEPTH {
            return self.fail(self.at, format!("values nest more than {DEPTH} deep"));
        }
        let done = work(self);
        self.depth -= 1;
        done
    }

    /// The text of a word of the class `c`, by where it is.
    fn word(&mut self, c: u16) -> Read<(usize, usize)> {
        self.pass()?;
        let from = self.at;
        match self.end_of(c, from) {
            Some(end) => {
                self.at = end;
                Ok((from, end))
            }
            None => {
                let class = &self.reader.words[usize::from(c)];
                let begins = self.text[from..]
                    .chars()
                    .next()
                    .is_some_and(|x| class.begins(x));
                match class.kind {
                    Kind::Quoted | Kind::Doubled | Kind::Step if begins => {
                        self.fail(from, "a text in quotes is not closed")
                    }
                    Kind::Enclosed if begins => {
                        self.fail(from, "a bracket is not closed, or closed by another")
                    }
                    _ => Err(self.expected(&self.reader.called(c))),
                }
            }
        }
    }

    /// The value of the field `f` read by `node`. Not building, an object
    /// gives the number of its class.
    fn value(&mut self, node: u32, f: Option<u16>) -> Read<Value> {
        let reader = self.reader;
        let holds = f.map(|f| reader.fields[usize::from(f)].holds);
        match &reader.nodes[node as usize] {
            Node::Class(c) => {
                let (from, to) = self.word(*c)?;
                let text = &self.text[from..to];
                if Some(*c) == reader.identifiers {
                    match holds {
                        Some(Holds::Identifier) if self.id.is_none() => {
                            self.id = Some((from, to - from));
                        }
                        Some(Holds::Reference(_)) => {
                            self.refer(from, to - from, f.unwrap_or(OPAQUE));
                        }
                        _ => {}
                    }
                }
                let kind = &reader.words[usize::from(*c)].kind;
                if matches!(kind, Kind::Enclosed) && reader.identifiers.is_some() {
                    let mut found = Vec::new();
                    self.enclosed(text, &mut |at, size| found.push((at, size)));
                    for (at, size) in found {
                        self.refer(from + at, size, OPAQUE);
                    }
                }
                if holds == Some(Holds::Whole) && text.parse::<i64>().is_err() {
                    return self.fail(from, format!("{text} is no whole number of 64 bits"));
                }
                if !self.build {
                    return Ok(Value::Null);
                }
                Ok(match (kind, holds) {
                    (Kind::Quoted, _) => unquoted(text, Quotes::Backslash).into(),
                    (Kind::Doubled, _) => unquoted(text, Quotes::Doubled).into(),
                    (Kind::Step, _) => unquoted(text, Quotes::Step).into(),
                    (_, Some(Holds::Whole)) => text.parse::<i64>().unwrap_or_default().into(),
                    (_, Some(Holds::Truth)) => (text == "true").into(),
                    _ => text.into(),
                })
            }
            Node::Word(w) => {
                let mut nothing = self.frame();
                self.step(node, &mut nothing)?;
                Ok(match self.build {
                    true => w.clone().into(),
                    false => Value::Null,
                })
            }
            // A choice between words, or between classes.
            Node::Choice {
                prefix,
                rests,
                choose,
            } if !matches!(holds, Some(Holds::Object(_) | Holds::Choice)) => {
                self.pass()?;
                let n = self.choose(choose)?;
                let parts: Vec<u32> = prefix.iter().chain(&rests[n]).copied().collect();
                match parts.as_slice() {
                    [one] => self.value(*one, f),
                    _ => self.fail(
                        self.at,
                        "a choice between words has one in each alternative",
                    ),
                }
            }
            _ => self.object(node, holds),
        }
    }

    fn refer(&mut self, at: usize, size: usize, attribute: u16) {
        let reference = Reference {
            at: at as u32,
            size: u16::try_from(size).unwrap_or(u16::MAX),
            attribute,
        };
        match self.whole && !self.in_record {
            true => self.own_references.push(reference),
            false => self.references.push(reference),
        }
    }

    fn frame(&self) -> Frame {
        Frame {
            class: None,
            choice: None,
            fields: Map::new(),
            set: Vec::new(),
            from: self.at,
        }
    }

    /// The first rule's object.
    fn rule(&mut self, rule: u16) -> Read<Value> {
        let rule = &self.reader.rules[usize::from(rule)];
        let mut frame = self.frame();
        if let Returns::Class(c) = rule.returns {
            frame.class = Some(c);
        }
        self.objects += 1;
        self.step(rule.body, &mut frame)?;
        self.objects -= 1;
        self.finished(frame, None)
    }

    /// An object, or a value of an enumeration, that `node` reads.
    fn object(&mut self, node: u32, holds: Option<Holds>) -> Read<Value> {
        let mut frame = self.frame();
        let declared = match holds {
            Some(Holds::Object(c)) => Some(c),
            _ => None,
        };
        frame.class = declared;
        self.objects += 1;
        self.deeper(|run| run.step(node, &mut frame))?;
        self.objects -= 1;
        self.finished(frame, declared)
    }

    /// The object read, with what was not written: nothing, an empty list,
    /// a truth that is not so.
    fn finished(&mut self, frame: Frame, declared: Option<u16>) -> Read<Value> {
        let reader = self.reader;
        if let Some(choice) = frame.choice {
            return Ok(Value::String(choice));
        }
        let Some(class) = frame.class else {
            return self.fail(frame.from, "nothing says what this is");
        };
        let info = &reader.classes[usize::from(class)];
        if info.is_abstract {
            return self.fail(
                frame.from,
                format!("the grammar chooses no kind of {}", info.name),
            );
        }
        for f in &info.fields {
            let field = &reader.fields[usize::from(*f)];
            let list_of_records = self.whole && self.objects == 0 && field.many;
            if field.required
                && field.holds != Holds::Truth
                && !list_of_records
                && !frame.set.contains(f)
            {
                return self.fail(
                    frame.from,
                    format!("this {} is written without its {}", info.name, field.name),
                );
            }
        }
        if !self.build {
            return Ok(Value::from(class));
        }
        let mut fields = frame.fields;
        for f in &info.fields {
            let field = &reader.fields[usize::from(*f)];
            if !fields.contains_key(&field.name) {
                let nothing = match field.holds {
                    _ if field.many => Value::Array(Vec::new()),
                    Holds::Truth => Value::Bool(false),
                    _ => Value::Null,
                };
                fields.insert(field.name.clone(), nothing);
            }
        }
        let tagged = declared.is_some_and(|d| reader.classes[usize::from(d)].is_abstract);
        Ok(match (tagged, fields.is_empty()) {
            (false, _) => Value::Object(fields),
            (true, true) => Value::String(info.name.clone()),
            (true, false) => {
                Value::Object(Map::from_iter([(info.name.clone(), Value::Object(fields))]))
            }
        })
    }
}

/// Where `what` begins in `text`.
fn find(text: &[u8], what: &[u8]) -> Option<usize> {
    let first = *what.first()?;
    let mut at = 0;
    while let Some(n) = text[at..].iter().position(|b| *b == first) {
        if text[at + n..].starts_with(what) {
            return Some(at + n);
        }
        at += n + 1;
    }
    None
}
