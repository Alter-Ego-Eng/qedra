//! What an LLM answers when it is asked for a patch (step 63b): free text to
//! think in, then a line of its own, [`DELIMITER`], then the answer, which is
//! one patch or one refusal (`This cannot be done, because:`).
//!
//! The delimiter has one definition, here: [`extract`] looks for it, the
//! prompts name it, and the exported grammars
//! (`grammar::free_text`) let through any free text without a line that
//! [`is_delimiter`]. The first such line ends the free text for all of them.

use serde_json::Value;

use super::Error;
use super::lexer::{self, Tok, Token};
use super::syntax::{self, reading};
use crate::ir::Model;
use crate::patches::Refusal;

/// The line between the free text and the answer.
pub const DELIMITER: &str = "Answer to qed:";

/// The spaces that may stand around the delimiter on its line.
pub const SPACES: [char; 4] = [' ', '\t', '\u{c}', '\r'];

/// Whether `line` (without its line break) is the delimiter.
pub fn is_delimiter(line: &str) -> bool {
    line.trim_matches(SPACES) == DELIMITER
}

/// The answer in a reply. After the first delimiter line, it is all that
/// follows (out of its Markdown fence, if it is in one). Without a delimiter,
/// as an unconstrained model may write: from the header of a patch or of a
/// refusal to the end of its fence, or the answer as JSON. Nothing is ever chosen: when more than
/// one answer is there, all are given, and reading them says so.
pub fn extract(reply: &str) -> String {
    let text = reply.replace("\r\n", "\n");
    if let Some(json) = json_in(&text) {
        return json;
    }
    let lines: Vec<&str> = text.split('\n').collect();
    let answer = match lines.iter().position(|l| is_delimiter(l)) {
        Some(i) => {
            let rest = &lines[i + 1..];
            let first = rest.iter().position(|l| !l.trim().is_empty());
            let rest = &rest[first.unwrap_or(rest.len())..];
            match rest.first() {
                Some(l) if is_fence(l) => out_of_fence(&rest[1..]),
                _ => rest.to_vec(),
            }
        }
        None => {
            let first = lines
                .iter()
                .position(|l| is_head(l))
                .or_else(|| lines.iter().position(|l| begins_patch(l)));
            out_of_fence(&lines[first.unwrap_or(0)..])
        }
    };
    let answer = answer.join("\n");
    format!("{}\n", answer.trim_end())
}

/// The answer as JSON in a reply without a delimiter: from the first line that
/// begins an object, unless an answer in words begins before it, to the end of
/// the object. JSON cut short is given to the end, for whoever reads it to say
/// so; so is what follows it when an answer in words does. An object that is
/// no answer, before one in words, belongs to the free text.
fn json_in(text: &str) -> Option<String> {
    if text.split('\n').any(is_delimiter) {
        return None;
    }
    let mut at = 0;
    for line in text.split_inclusive('\n') {
        if is_head(line) || begins_patch(line) {
            return None;
        }
        if line.trim_start().starts_with('{') {
            let json = &text[at..];
            let mut values = serde_json::Deserializer::from_str(json).into_iter::<Value>();
            let value = values.next().and_then(Result::ok);
            let answers = |v: &Value| {
                let has = |key| v.get(key).is_some();
                has("patch") || has("refusal") || has("operations")
            };
            let end = match &value {
                Some(_) => values.byte_offset(),
                None => json.len(),
            };
            let more = json.split('\n').any(is_head);
            return match value.as_ref().is_some_and(answers) {
                false if more => None,
                true if more => Some(format!("{}\n", json.trim())),
                _ => Some(format!("{}\n", json[..end].trim())),
            };
        }
        at += line.len();
    }
    None
}

/// The lines up to the end of the fence they are in, and from the header of
/// each further answer to the end of its own.
fn out_of_fence<'t>(lines: &[&'t str]) -> Vec<&'t str> {
    let mut inside = true;
    let mut out = Vec::new();
    for l in lines {
        if is_fence(l) {
            inside = false;
        } else if inside || is_head(l) {
            inside = true;
            out.push(*l);
        }
    }
    out
}

fn is_fence(line: &str) -> bool {
    let l = line.trim_start();
    l.starts_with("```") || l.starts_with("~~~")
}

fn begins_patch(line: &str) -> bool {
    line.trim_start().starts_with("Patch for ")
}

/// The first line of an answer, and not a sentence that begins like one.
fn is_head(line: &str) -> bool {
    let l = line.trim();
    (begins_patch(l) && l.contains(", version "))
        || (l.starts_with("This cannot be done") && l.ends_with("because:"))
}

/// The refusal in `text`, when it is one and not a patch; an error when it
/// begins as one and does not follow the grammar, or gives no reason.
pub fn refusal(text: &str) -> Option<Result<Refusal, Vec<Error>>> {
    let tokens = match lexer::tokenize_in(text, true) {
        Ok(t) => t,
        // The first word is enough to know what was meant.
        Err(e) => return text.trim_start().starts_with("This ").then(|| Err(vec![e])),
    };
    begins_refusal(&tokens).then(|| {
        if let Some(e) = another(&tokens) {
            return Err(vec![e]);
        }
        reading::refusal(text, &tokens).map_err(|e| vec![e])
    })
}

/// [`refusal`], its elements looked for in the model it is about: what it
/// names must be there, as what a patch removes.
pub fn refusal_of(
    text: &str,
    model: &Model,
    used: &[Model],
) -> Option<Result<Refusal, Vec<Error>>> {
    let read = refusal(text)?;
    Some(read.and_then(|r| {
        let names: Vec<String> = std::iter::once(model)
            .chain(used)
            .flat_map(elements)
            .map(|n| super::names::last_segment(n).to_string())
            .collect();
        let tokens = lexer::tokenize_in(text, true).map_err(|e| vec![e])?;
        let errors: Vec<Error> = r
            .elements
            .iter()
            .filter(|e| !names.contains(e))
            .map(|e| {
                let is_it = |t: &&Token| matches!(&t.tok, Tok::Word(w) if w == e);
                let pos = tokens.iter().find(is_it).map_or(tokens[0].pos, |t| t.pos);
                Error::at(
                    pos,
                    format!(
                        "{} has no {e}: name only what the model has, or nothing (`This cannot be done, because:`)",
                        model.name
                    ),
                )
                .about(e.clone(), names.iter().cloned())
            })
            .collect();
        if errors.is_empty() { Ok(r) } else { Err(errors) }
    }))
}

/// The names of what a patch may remove by its name alone.
fn elements(m: &Model) -> impl Iterator<Item = &str> {
    let types = m.classes.iter().map(|c| c.name.as_str());
    types
        .chain(m.enums.iter().map(|e| e.name.as_str()))
        .chain(m.associations.iter().map(|a| a.name.as_str()))
        .chain(m.instances.iter().map(|i| i.name.as_str()))
}

/// Whether these are the tokens of a refusal: no patch begins so.
pub(super) fn begins_refusal(tokens: &[Token]) -> bool {
    matches!(tokens.first().map(|t| &t.tok), Some(Tok::Word(w)) if w == "This")
}

/// What reading a refusal as a patch says: what it is.
pub(super) fn not_a_patch(tokens: &[Token]) -> Vec<Error> {
    if let Some(e) = another(tokens) {
        return vec![e];
    }
    vec![match reading::refusal("", tokens) {
        Ok(mut r) => {
            // Without the text, a name is known from its token only.
            let names = tokens.iter().map_while(|t| match &t.tok {
                Tok::Word(w) => Some(w),
                _ => None,
            });
            let names = names.skip(1).filter(|w| syntax::is_upper(w));
            r.elements = names.cloned().collect();
            Error::at(tokens[0].pos, says_no(&r))
        }
        Err(e) => e,
    }]
}

/// What a refusal is, in a sentence, for who expected a patch.
pub fn says_no(r: &Refusal) -> String {
    let to = match r.elements.as_slice() {
        [] => String::new(),
        names => format!(" to {}", names.join(" and ")),
    };
    format!(
        "this is not a patch but an answer that says no: it cannot be done{to}, because: {}",
        r.reason.replace('\n', " ")
    )
}

/// The place of a second answer in the tokens of one: the header of a patch
/// or of a refusal at the start of a line. No answer that reads has one.
pub(super) fn second(tokens: &[Token]) -> Option<usize> {
    let word =
        |i: usize, w: &str| matches!(tokens.get(i).map(|t| &t.tok), Some(Tok::Word(x)) if x == w);
    (1..tokens.len()).find(|&i| {
        tokens[i - 1].pos.line < tokens[i].pos.line
            && ((word(i, "Patch")
                && word(i + 1, "for")
                && tokens.get(i + 3).is_some_and(|t| t.tok == Tok::Comma)
                && word(i + 4, "version"))
                || ["This", "cannot", "be", "done"]
                    .iter()
                    .enumerate()
                    .all(|(k, w)| word(i + k, w)))
    })
}

fn another(tokens: &[Token]) -> Option<Error> {
    second(tokens).map(|i| Error::at(tokens[i].pos, SECOND))
}

const SECOND: &str = "a second answer begins here: an answer is one patch, or one refusal (`This cannot be done, because:`), never two";

/// The first of two answers read alone, where a patch text does not read:
/// its errors, then where the second begins. `None` when there is one only.
pub(super) fn first_of_two(tokens: &[Token]) -> Option<(Option<syntax::Patch>, Vec<Error>)> {
    let i = second(tokens)?;
    let mut first = tokens[..i].to_vec();
    first.push(Token {
        tok: Tok::Eof,
        ..tokens[i].clone()
    });
    let (patch, mut errors) = reading::parse_recovering(&first);
    errors.push(Error::at(tokens[i].pos, SECOND));
    Some((patch, errors))
}

/// The refusal in its canonical form.
pub fn print(r: &Refusal) -> Option<String> {
    crate::refusal_printer::print(r)
}
