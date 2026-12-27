//! A patch as data (step 63a): the JSON an LLM writes where a service holds
//! it to a JSON Schema ([`crate::grammar::json_schema`]). The data is an
//! instance of the metamodel of patches (`model/self/patches.tuml`): the
//! operations are structured, and their declarations are sentences of the
//! language.
//!
//! There is one way to read it: it is printed by the patch's printing
//! grammar, and from there it is a patch as any other, read by the same
//! parser and judged by the same gate. [`Places`] says where in the JSON a
//! place of that text comes from, so that a problem is told where the
//! answer's author wrote it.

use std::borrow::Cow;
use std::mem::discriminant;

use super::syntax::reading;
use super::{Error, Pos};
use crate::patch_printer::print;
use crate::patches::{Operation, Patch, Refusal, Reply};

/// Whether a patch is written as JSON: no patch in words begins so.
pub fn is_json(patch: &str) -> bool {
    patch.trim_start().starts_with('{')
}

/// A patch written either way, in words.
#[derive(Debug, Clone)]
pub struct Written {
    pub text: String,
    /// Where its parts are in the JSON it was written as.
    pub places: Option<Places>,
}

/// The patch, or the refusal, in words; `Err`, with a place in the JSON, when it
/// is JSON that is neither.
pub fn read(patch: &str) -> Result<Written, Error> {
    if !is_json(patch) {
        return Ok(Written {
            text: patch.to_string(),
            places: None,
        });
    }
    let (mut data, root) = match data(patch)? {
        Data::Patch(patch, root) => (patch, root),
        Data::Refusal(refusal) => {
            let text = super::reply::print(&refusal)
                .filter(|_| !refusal.reason.trim().is_empty())
                .ok_or_else(|| at_start("/refusal/reason: a refusal says why"))?;
            return Ok(Written { text, places: None });
        }
    };
    // What a service makes an LLM write even when there is nothing to say.
    let blank = |d: &Option<String>| d.as_ref().is_some_and(|d| d.trim().is_empty());
    if blank(&data.description) {
        data.description = None;
    }
    for op in &mut data.operations {
        if let Operation::Move { description, .. } = op
            && blank(description)
        {
            *description = None;
        }
        if let Some((_, items)) = listed_mut(op) {
            for i in items {
                i.truncate(i.trim_end().len());
            }
        }
    }
    let text = match print(&data) {
        Some(text) => text,
        None => return Err(unprintable(&data, root)),
    };
    within(&data, root, &text)?;
    let places = Some(Places::of(&data, root));
    Ok(Written { text, places })
}

/// The patch in words, or as it is when it cannot be: whoever reads it then
/// says why.
pub fn text_of(patch: &str) -> Cow<'_, str> {
    match is_json(patch).then(|| read(patch)) {
        Some(Ok(w)) => Cow::Owned(w.text),
        _ => Cow::Borrowed(patch),
    }
}

/// A patch in words as the JSON of an answer that holds it.
pub fn to_json(patch: &str) -> Result<String, Error> {
    let reply = Reply {
        refusal: None,
        patch: Some(reading::read(patch)?.patch),
    };
    let json = serde_json::to_string_pretty(&reply).expect("a reply is JSON");
    Ok(format!("{json}\n"))
}

/// What the JSON holds.
enum Data {
    /// The patch, and the pointer to it: of an answer, or the patch alone.
    Patch(Patch, &'static str),
    Refusal(Refusal),
}

fn data(json: &str) -> Result<Data, Error> {
    let of = |e: serde_json::Error| {
        let said = e.to_string();
        let place = format!(" at line {} column {}", e.line(), e.column());
        let what = said.strip_suffix(&place).unwrap_or(&said);
        let whole = |n: usize| u32::try_from(n.max(1)).unwrap_or(u32::MAX);
        let pos = Pos {
            line: whole(e.line()),
            column: whole(e.column()),
            patch: true,
        };
        Error::at(pos, format!("the JSON is not a patch: {what}"))
    };
    let value: serde_json::Value = serde_json::from_str(json).map_err(of)?;
    if value.get("operations").is_some() {
        return Ok(Data::Patch(serde_json::from_str(json).map_err(of)?, ""));
    }
    match serde_json::from_str(json).map_err(of)? {
        Reply {
            patch: Some(patch),
            refusal: None,
        } => Ok(Data::Patch(patch, "/patch")),
        Reply {
            patch: None,
            refusal: Some(refusal),
        } => Ok(Data::Refusal(refusal)),
        Reply { patch, .. } => Err(at_start(match patch {
            Some(_) => "the answer has both a patch and a refusal: give one of them",
            None => "the answer has neither a patch nor a refusal: give one of them",
        })),
    }
}

fn at_start(message: &str) -> Error {
    let pos = Pos {
        line: 1,
        column: 1,
        patch: true,
    };
    Error::at(pos, message)
}

/// Why the printing grammar cannot write the patch.
fn unprintable(data: &Patch, root: &str) -> Error {
    if data.operations.is_empty() {
        return at_start(&format!("{root}/operations: a patch has an operation"));
    }
    let wrong = data.operations.iter().position(|op| alone(op).is_none());
    let i = wrong.unwrap_or_default();
    let op = &data.operations[i];
    let why = match op {
        Operation::Removal { what, .. } => format!(
            "/what: no patch removes {:?}; it is null, or a word the schema gives",
            what.as_deref().unwrap_or_default()
        ),
        _ => ": a list is empty".to_string(),
    };
    at_start(&format!("{root}/operations/{i}/{}{why}", kind(op)))
}

/// A string holds one part of the patch: a sentence that begins another
/// operation is refused, so that the operations are those the data has.
fn within(data: &Patch, root: &str, text: &str) -> Result<(), Error> {
    // A text that does not read is told by whoever applies it.
    let Ok(read) = reading::read(text) else {
        return Ok(());
    };
    let (given, found) = (&data.operations, &read.patch.operations);
    let differs = given
        .iter()
        .zip(found)
        .position(|(a, b)| discriminant(a) != discriminant(b));
    let same_head = read.patch.model == data.model && read.patch.version == data.version;
    if differs.is_none() && given.len() == found.len() && same_head {
        return Ok(());
    }
    // The first operation that is more than one, read alone.
    let more = given.iter().position(|op| {
        let read = alone(op).and_then(|t| reading::read(&t).ok());
        read.is_none_or(|r| r.patch.operations.len() != 1)
    });
    Err(at_start(&match more {
        Some(i) => format!(
            "{root}/operations/{i}/{}: a text of it holds another operation; write that one as an item of `operations`",
            kind(&given[i])
        ),
        None => format!("{root}/model: this is no name of a model"),
    }))
}

/// A patch of that operation alone, in words.
fn alone(op: &Operation) -> Option<String> {
    print(&Patch {
        model: "M".into(),
        version: 1,
        description: None,
        operations: vec![op.clone()],
    })
}

/// The key of an operation in the JSON.
fn kind(op: &Operation) -> &'static str {
    match op {
        Operation::Addition { .. } => "Addition",
        Operation::Replacement { .. } => "Replacement",
        Operation::Change { .. } => "Change",
        Operation::Removal { .. } => "Removal",
        Operation::RemovalOfItems { .. } => "RemovalOfItems",
        Operation::Use { .. } => "Use",
        Operation::Move { .. } => "Move",
        Operation::Original { .. } => "Original",
    }
}

/// The texts of an operation that begin a line each, and their key.
fn listed_mut(op: &mut Operation) -> Option<(&'static str, &mut Vec<String>)> {
    match op {
        Operation::Addition { declarations }
        | Operation::Replacement { declarations }
        | Operation::Change { declarations }
        | Operation::Original { declarations } => Some(("declarations", declarations)),
        Operation::RemovalOfItems { items, .. } => Some(("items", items)),
        Operation::Removal { .. } | Operation::Use { .. } | Operation::Move { .. } => None,
    }
}

/// A part of the text: its first line, from 1, what it is in the JSON, and
/// the characters before it on its first line.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Part {
    line: usize,
    pointer: String,
    margin: usize,
}

/// Where the parts of a patch in words are in the JSON it was written as.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Places(Vec<Part>);

/// The lines of a patch of that operation alone, without its head.
fn height(op: &Operation) -> usize {
    alone(op).map_or(0, |t| t.lines().count().saturating_sub(2))
}

impl Places {
    /// The heights of the parts come from the printing grammar, by printing
    /// them: nothing here knows how a patch is laid out, but that the parts
    /// of a list are as far from one another as the first two.
    fn of(data: &Patch, root: &str) -> Places {
        let mut parts = vec![Part {
            line: 1,
            pointer: root.to_string(),
            margin: 0,
        }];
        let Some(first) = data.operations.first() else {
            return Places(parts);
        };
        let begins = |operations: Vec<Operation>| {
            let head = Patch {
                operations,
                ..data.clone()
            };
            print(&head).map_or(0, |t| t.lines().count())
        };
        let mut line = begins(vec![first.clone()]) - height(first) + 1;
        for (i, op) in data.operations.iter().enumerate() {
            let pointer = format!("{root}/operations/{i}/{}", kind(op));
            parts.push(Part {
                line,
                pointer: pointer.clone(),
                margin: 0,
            });
            let mut one = op.clone();
            if let Some((key, items)) = listed_mut(&mut one) {
                let all = std::mem::take(items);
                let tall = |n: usize| {
                    let mut some = op.clone();
                    if let Some((_, items)) = listed_mut(&mut some) {
                        items.truncate(n);
                    }
                    height(&some)
                };
                let lines = |t: &String| t.lines().count().max(1);
                if let Some(first) = all.first() {
                    let before = tall(1) - lines(first);
                    let gap = match all.get(1) {
                        Some(second) => tall(2) - tall(1) - lines(second),
                        None => 0,
                    };
                    let margin = alone(op)
                        .and_then(|t| {
                            let line = t.lines().nth(2 + before)?.to_string();
                            line.find(first.lines().next()?)
                        })
                        .unwrap_or_default();
                    let mut at = line + before;
                    for (j, t) in all.iter().enumerate() {
                        parts.push(Part {
                            line: at,
                            pointer: format!("{pointer}/{key}/{j}"),
                            margin,
                        });
                        at += lines(t) + gap;
                    }
                }
            }
            line += height(op) + 1;
        }
        Places(parts)
    }

    /// The JSON pointer to the part of the answer a line of the text comes
    /// from, and the line and the column there.
    pub fn at(&self, line: u32, column: u32) -> (&str, u32, u32) {
        let n = line as usize;
        let last = self.0.partition_point(|p| p.line <= n).max(1) - 1;
        let part = &self.0[last];
        let whole = |n: usize| u32::try_from(n.max(1)).unwrap_or(u32::MAX);
        (
            &part.pointer,
            whole((n + 1).saturating_sub(part.line)),
            whole((column as usize).saturating_sub(part.margin)),
        )
    }
}
