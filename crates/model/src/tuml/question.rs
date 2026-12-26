//! Questions asked of a model in the language (step 55): read by the parser
//! compiled from `model/grammar/question.print.ebnf`, their conditions
//! resolved against the model's names as the conditions of its rules are.
//! What a question gives is found elsewhere (the crate `qed_ask`).

use super::syntax::{self, Decl, Ident, PreferenceDecl};
use super::{Error, Expected, Pos, lexer, resolve};
use crate::ir::{Model, Preference};
use crate::questions::Question;

pub use super::syntax::asking::{Read, Span, answer as read_answer, question as read};

/// The longest question read, in characters: far beyond any written by
/// hand, and short enough that no nesting of its condition exhausts the
/// parser's stack.
pub const LONGEST: usize = 2000;

/// Words that hold what stands beside them: a condition is as deep as it
/// has of them, at most.
const HOLD: [&str; 7] = ["and", "or", "not", "plus", "minus", "times", "negative"];

/// The most of them, with parentheses and signs: a debug build reads and
/// resolves as many on a thread of 2 MB.
const MOST_PARTS: usize = 100;

/// What a question may go on with after `text`: words, symbols and kinds
/// of names, as for a model (`expected_at`).
pub fn goes_on(text: &str) -> Vec<Expected> {
    match within_limits(text) {
        Ok(()) => syntax::asking::question_goes_on(text),
        Err(_) => Vec::new(),
    }
}

/// Refuses a question too long or too deeply nested to read: it may come
/// from anywhere.
pub fn within_limits(text: &str) -> Result<(), Error> {
    let at = |column: usize| Pos {
        line: 1,
        column: column as u32,
        patch: true,
    };
    if text.chars().count() > LONGEST {
        return Err(Error::at(
            at(LONGEST + 1),
            format!("a question has at most {LONGEST} characters"),
        ));
    }
    if let Some((i, _)) = text.char_indices().find(|(_, c)| *c == '\n') {
        return Err(Error::at(at(i + 1), "a question is written on one line"));
    }
    let words = text
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|w| HOLD.contains(w))
        .count();
    let signs = text.chars().filter(|c| "(|⌊⌈√+−·×⋅/^".contains(*c)).count();
    if words + signs > MOST_PARTS {
        return Err(Error::at(
            at(1),
            format!(
                "a question has at most {MOST_PARTS} parentheses and words such as \"plus\", \"not\" and \"and\""
            ),
        ));
    }
    Ok(())
}

/// The question in its canonical form.
pub fn print(q: &Question) -> Option<String> {
    crate::question_printer::print(q).map(|t| t.trim_end().to_string())
}

/// The condition of a question, resolved on the objects of `class` (a class
/// of the model or of one it uses): what a preference of the model with
/// that condition means, so that the gate's evaluator reads it
/// (`qed-check --evaluate`). `text`: the model's; `at`: where the question
/// names the class.
pub fn condition(
    text: &str,
    used: &[Model],
    class: &str,
    at: Pos,
    read: &Read,
) -> Result<Option<Preference>, Error> {
    let Some(condition) = &read.condition else {
        return Ok(None);
    };
    let mut doc = syntax::parse(&lexer::tokenize(text)?)?;
    doc.decls.push(Decl::Preference(Box::new(PreferenceDecl {
        name: NAME.into(),
        name_pos: at,
        context: Ident {
            text: class.into(),
            pos: at,
        },
        condition: condition.clone(),
        weight: Some((1, at)),
        applies: None,
        conflicts: Vec::new(),
        source: Some("a question".into()),
        fix: Vec::new(),
        description: None,
    })));
    match resolve::resolve_all_with(&doc, used) {
        Ok(m) => Ok(m
            .preferences
            .into_iter()
            .rev()
            .find(|p| p.name == super::names::camel(&words(NAME)))),
        Err(errors) => Err(errors
            .iter()
            .find(|e| e.pos.patch)
            .or(errors.first())
            .cloned()
            .expect("at least one error")),
    }
}

/// The name of the preference a question's condition is.
const NAME: &str = "what is asked";

fn words(text: &str) -> Vec<String> {
    text.split(' ').map(str::to_string).collect()
}

impl Read {
    /// Whether the question has a condition.
    pub fn condition(&self) -> bool {
        self.condition.is_some()
    }
}
