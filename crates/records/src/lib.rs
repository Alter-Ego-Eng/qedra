//! Texts of a format of one's own, read by the printing grammar that writes
//! them (step 50), at run time: qed's own languages have parsers compiled
//! from their grammars (`generated/self/rust/*_parser.rs`), a grammar kept
//! outside qed has this one.
//!
//! The crate is general, and stands on qed's grammars and models alone:
//! neither depends on it. A package for one format is data beside it: a
//! metamodel, a grammar, transformations.
//!
//! - [`compile`]: a grammar and its metamodel made ready, each choice decided
//!   by the next words, or refused with what cannot be told apart;
//! - [`read`]: one pass over a text, in time linear in its length;
//! - [`Document`]: a text read, its records found by their identifiers and
//!   made into instances one at a time, so that a file of tens of megabytes
//!   takes little more memory than its text;
//! - [`edit`]: records changed, copied, added and removed, the rest of the
//!   text left byte for byte as it is.

use std::io::Write;
use std::sync::Arc;

use serde_json::{Map, Value};

use qed_model::ir::Model;

mod classes;
mod compile;
mod edit;
mod follow;
mod places;
mod read;
mod references;

pub use compile::{Reader, check};
pub use edit::{Copy, Edited, Edits, Greatest, Reached};
pub use references::{Dangling, Referrer};

use read::{Run, Slot};
use references::{Ids, Referrers};

/// The most problems of one text that are told.
const PROBLEMS: usize = 20;

/// Why a text is not of its format, and where.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Problem {
    /// From 1.
    pub line: u32,
    /// From 1, in characters.
    pub column: u32,
    pub message: String,
}

/// A record: an element of a list of the text's first rule.
#[derive(Debug, Clone, Copy)]
struct Entry {
    from: u32,
    to: u32,
    /// Where its identifier is; none when `id_size` is 0.
    id: u32,
    id_size: u16,
    /// Its class, and the list it is in.
    class: u16,
    list: u16,
    /// The term that reads it.
    node: u32,
    /// The first of its references.
    references: u32,
}

/// A reference of a record, where it is written.
#[derive(Debug, Clone, Copy)]
struct Reference {
    at: u32,
    size: u16,
    /// The attribute, or [`OPAQUE`] within a part kept as it is written.
    attribute: u16,
}

/// A reference in a part the metamodel does not describe.
const OPAQUE: u16 = u16::MAX;

/// A text read by a grammar. The text is kept, and each record is an
/// instance only when asked for.
#[derive(Clone)]
pub struct Document {
    reader: Arc<Reader>,
    text: Arc<str>,
    /// What the first rule reads itself, without its records.
    root: Map<String, Value>,
    slots: Vec<Slot>,
    /// Where each list of records was read, and is empty when it has none.
    lists: Vec<(u16, u32)>,
    entries: Vec<Entry>,
    references: Vec<Reference>,
    /// Those outside the records.
    own_references: Vec<Reference>,
    ids: Ids,
    /// The records kept as they are written because they do not fit the
    /// rule of their kind, in their order.
    misfits: Vec<u32>,
    referrers: std::sync::OnceLock<Referrers>,
}

impl std::fmt::Debug for Document {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Document")
            .field("bytes", &self.text.len())
            .field("records", &self.entries.len())
            .finish_non_exhaustive()
    }
}

impl Reader {
    /// The grammar in its printing form and the metamodel of its texts, made
    /// ready to read; or every reason why it cannot, each with its rule.
    pub fn new(
        grammar: &qed_model::grammars::PrintingGrammar,
        metamodel: &Model,
    ) -> Result<Arc<Reader>, Vec<(String, String)>> {
        compile::compile(grammar, metamodel).map(Arc::new)
    }

    /// Reads `text`; or its problems, the first of them.
    pub fn read(self: &Arc<Reader>, text: impl Into<Arc<str>>) -> Result<Document, Vec<Problem>> {
        let text: Arc<str> = text.into();
        if u32::try_from(text.len()).is_err() {
            return Err(vec![Problem {
                line: 1,
                column: 1,
                message: "the text has more than 4 GB".into(),
            }]);
        }
        let mut run = Run::new(self, &text);
        let read = run.document();
        let mut failed = std::mem::take(&mut run.failed);
        let made = read.map_err(|e| failed.push(e)).ok();
        if let (Some(made), true) = (made, failed.is_empty()) {
            let (mut entries, mut references) = (run.entries, run.references);
            // They are kept as long as the text is.
            entries.shrink_to_fit();
            references.shrink_to_fit();
            return Ok(Document {
                reader: self.clone(),
                root: made,
                slots: run.slots,
                lists: run.lists,
                ids: Ids::new(&text, &entries),
                misfits: run.misfits,
                entries,
                references,
                own_references: run.own_references,
                referrers: std::sync::OnceLock::new(),
                text,
            });
        }
        failed.sort_by_key(|f| f.at);
        failed.truncate(PROBLEMS);
        Err(failed.iter().map(|f| problem(&text, f)).collect())
    }
}

fn problem(text: &str, f: &read::Failed) -> Problem {
    let (line, column) = place(text, f.at);
    Problem {
        line,
        column,
        message: f.message.clone(),
    }
}

/// The line and the column of a place in a text, from 1.
fn place(text: &str, at: usize) -> (u32, u32) {
    let before = &text[..at];
    let line = before.bytes().filter(|b| *b == b'\n').count() + 1;
    let start = before.rfind('\n').map_or(0, |n| n + 1);
    let count = |n: usize| u32::try_from(n).unwrap_or(u32::MAX);
    (count(line), count(before[start..].chars().count() + 1))
}

impl Document {
    pub fn text(&self) -> &Arc<str> {
        &self.text
    }

    /// How many records it has.
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// The record of that identifier; none when two have it.
    pub fn find(&self, id: &str) -> Option<usize> {
        self.ids.find(&self.text, &self.entries, id)
    }

    /// The identifier of a record, if it has one.
    pub fn id(&self, record: usize) -> Option<&str> {
        let e = &self.entries[record];
        (e.id_size > 0).then(|| &self.text[e.id as usize..e.id as usize + usize::from(e.id_size)])
    }

    /// The records that take an identifier another has already: neither is
    /// found by it, and a reference to it leads to neither.
    pub fn doubled(&self) -> &[u32] {
        &self.ids.doubled
    }

    /// Whether two records have that identifier.
    pub fn is_doubled(&self, id: &str) -> bool {
        self.ids.is_doubled(id)
    }

    /// The records of a kind the grammar describes that do not fit their rule:
    /// they are kept as they are written, and nothing in them is changed.
    pub fn misfits(&self) -> &[u32] {
        &self.misfits
    }

    /// Why a record of [`Self::misfits`] does not fit its rule, and where.
    pub fn misfit(&self, record: usize) -> Option<Problem> {
        self.misfits
            .binary_search(&u32::try_from(record).ok()?)
            .ok()?;
        let e = &self.entries[record];
        let nodes = self.reader.elements.iter().filter(|x| x.0 == e.list);
        for (_, node, _) in nodes {
            let mut run = Run::new(&self.reader, &self.text);
            run.at = e.from as usize;
            if let Err(why) = run.element(*node, e.list) {
                return Some(problem(&self.text, &why));
            }
        }
        None
    }

    /// The class of a record.
    pub fn class(&self, record: usize) -> &str {
        self.reader.class_name(self.entries[record].class)
    }

    /// The list a record is in, by the name of its attribute.
    pub fn list(&self, record: usize) -> &str {
        self.reader.attribute_name(self.entries[record].list)
    }

    /// Where a record is written, in bytes.
    pub fn span(&self, record: usize) -> std::ops::Range<usize> {
        let e = &self.entries[record];
        e.from as usize..e.to as usize
    }

    /// The line and the column a record begins at, from 1. It counts the
    /// lines before it: for all the records in turn, use [`Self::places`].
    pub fn place(&self, record: usize) -> (u32, u32) {
        place(&self.text, self.span(record).start)
    }

    /// The line and the column of each record, in one pass.
    pub fn places(&self) -> Vec<(u32, u32)> {
        let (mut line, mut start, mut at) = (1, 0, 0);
        let count = |n: usize| u32::try_from(n).unwrap_or(u32::MAX);
        (0..self.len())
            .map(|r| {
                let from = self.span(r).start;
                for (i, b) in self.text.as_bytes()[at..from].iter().enumerate() {
                    if *b == b'\n' {
                        line += 1;
                        start = at + i + 1;
                    }
                }
                at = from;
                (line, count(self.text[start..from].chars().count() + 1))
            })
            .collect()
    }

    /// A record as an instance of the metamodel, in canonical form.
    pub fn record(&self, record: usize) -> Value {
        let e = &self.entries[record];
        let mut run = Run::new(&self.reader, &self.text);
        run.at = e.from as usize;
        // It was read before, by the same rules.
        run.element(e.node, e.list).unwrap_or(Value::Null)
    }

    /// The text as an instance of the metamodel, in canonical JSON, a record
    /// at a time: it takes the memory of one.
    pub fn write_json(&self, out: &mut dyn Write) -> std::io::Result<()> {
        let nested = |v: &Value, by: &str| -> std::io::Result<String> {
            Ok(serde_json::to_string_pretty(v)?.replace('\n', &format!("\n{by}")))
        };
        let lists: Vec<u16> = self.lists.iter().map(|l| l.0).collect();
        let mut names: Vec<&str> = self.root.keys().map(String::as_str).collect();
        names.extend(lists.iter().map(|l| self.reader.attribute_name(*l)));
        names.sort_unstable();
        names.dedup();
        out.write_all(b"{")?;
        for (i, name) in names.iter().enumerate() {
            let comma = if i == 0 { "" } else { "," };
            write!(out, "{comma}\n  {}: ", serde_json::to_string(name)?)?;
            let list = lists
                .iter()
                .find(|l| self.reader.attribute_name(**l) == *name);
            let Some(list) = list else {
                out.write_all(nested(&self.root[*name], "  ")?.as_bytes())?;
                continue;
            };
            let mut first = true;
            for r in (0..self.len()).filter(|r| self.entries[*r].list == *list) {
                qed_model::clock::look();
                out.write_all(if first { b"[\n    " } else { b",\n    " })?;
                first = false;
                out.write_all(nested(&self.record(r), "    ")?.as_bytes())?;
            }
            out.write_all(if first { b"[]" } else { b"\n  ]" })?;
        }
        out.write_all(if names.is_empty() { b"}\n" } else { b"\n}\n" })
    }

    /// The same whole, as a value.
    pub fn value(&self) -> Value {
        let mut out = self.root.clone();
        for (list, _) in &self.lists {
            out.insert(
                self.reader.attribute_name(*list).to_string(),
                Value::Array(Vec::new()),
            );
        }
        for r in 0..self.len() {
            qed_model::clock::look();
            if let Some(Value::Array(items)) = out.get_mut(self.list(r)) {
                items.push(self.record(r));
            }
        }
        Value::Object(out)
    }
}

#[cfg(test)]
mod tests;
