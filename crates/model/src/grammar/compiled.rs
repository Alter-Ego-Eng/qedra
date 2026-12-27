//! What a printer compiled from a printing grammar calls (step 56a): the
//! self cartridge compiles a printing grammar into Rust functions over a
//! metamodel's own types (`generated/self/rust/printer.rs`), which write
//! the tokens the interpreter of [`super::unparse`] writes for the same
//! object as JSON, laid out by the same [`super::unparse::marked`].

use super::unparse::{Token, word_text};
use crate::grammars::LayoutKind;

/// How deep the rules of a compiled printer call one another on one object:
/// one that no rule can print fails here rather than overflowing the stack.
/// Each object counts from nothing, so that a value may nest.
pub const DEPTH: usize = 200;

fn token(text: String, keyword: bool) -> Token {
    Token {
        text,
        keyword,
        mark: None,
        width: None,
        fitted: None,
        choices: None,
    }
}

/// A word or punctuation of the grammar.
pub fn keyword(out: &mut Vec<Token>, text: &str) -> bool {
    // An object no rule can print is tried in every way there is.
    crate::clock::look();
    out.push(token(text.to_string(), true));
    true
}

/// A value written as a word of `class`; false when the class cannot
/// write it.
pub fn word(out: &mut Vec<Token>, class: &str, text: String) -> bool {
    match word_text(class, text) {
        Some(w) => {
            out.push(token(w, false));
            true
        }
        None => false,
    }
}

/// A word already written.
pub fn written(out: &mut Vec<Token>, text: String) -> bool {
    out.push(token(text, false));
    true
}

/// A layout mark.
pub fn mark(out: &mut Vec<Token>, kind: LayoutKind, width: Option<usize>) -> bool {
    out.push(Token {
        text: String::new(),
        keyword: true,
        mark: Some(kind),
        width,
        fitted: None,
        choices: None,
    });
    true
}

/// The layouts of an alternative that must fit: one is written as it is,
/// several are left for the layout to choose from.
pub fn choices(out: &mut Vec<Token>, mut choices: Vec<Vec<Token>>) {
    if choices.len() == 1 {
        out.extend(choices.pop().unwrap_or_default());
    } else {
        out.push(Token {
            text: String::new(),
            keyword: true,
            mark: None,
            width: None,
            fitted: None,
            choices: Some(choices.into()),
        });
    }
}
