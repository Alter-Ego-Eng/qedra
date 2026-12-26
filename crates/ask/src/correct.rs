//! Corrections of a question that is almost right, one at a time, as those
//! of a patch: only what is the one plausible reading. A misspelt name
//! becomes the name of the model nearest to it, a plural the class it is
//! of, and a word of the language that is misspelt, left out or in place of
//! another the one that lets the question be read further.

use qed_model::naming::plural;
use qed_model::tuml::fix::{self, Applicability, Fix};
use qed_model::tuml::{Error, Expected, question};

use crate::subject::Subject;

/// The most corrections of one question: beyond, it is not almost right.
pub(crate) const MOST: usize = 6;

/// The question with its error corrected, and what was done; none when no
/// one correction is the plausible one.
pub(crate) fn correct(subject: &Subject, text: &str, e: &Error) -> Option<(String, String)> {
    let sure = |f: &Fix| f.applicability == Applicability::MachineApplicable;
    if let Some(name) = &e.unknown {
        if let Some(c) = plural_of(name, &e.candidates) {
            return Some(apply(text, replace(e, name, &c)));
        }
        return fix::fixes(e).into_iter().find(sure).map(|f| apply(text, f));
    }
    let found = word_at(text, e);
    // A class written in lowercase letters, or in the plural.
    let name = e.expected.iter().any(|x| matches!(x, Expected::Upper(_)))
        || e.message.contains("starting with a capital letter");
    if !found.is_empty() && name {
        let mut about = e.clone();
        about.unknown = Some(found.clone());
        let m = &subject.all;
        about.candidates = m.classes.iter().map(|c| c.name.clone()).collect();
        about
            .candidates
            .extend(m.instances.iter().map(|i| i.name.clone()));
        about.candidates.sort();
        about.candidates.dedup();
        if let Some(c) = plural_of(&found, &about.candidates) {
            return Some(apply(text, replace(e, &found, &c)));
        }
        if let Some(f) = fix::fixes(&about).into_iter().find(sure) {
            return Some(apply(text, f));
        }
    }
    repair(text, e, &found)
}

fn replace(e: &Error, from: &str, to: &str) -> Fix {
    Fix {
        title: format!("change \"{from}\" to \"{to}\""),
        pos: e.pos,
        len: from.chars().count() as u32,
        text: to.to_string(),
        applicability: Applicability::MachineApplicable,
    }
}

fn insert(e: &Error, word: &str) -> Fix {
    Fix {
        title: format!("insert \"{word}\""),
        len: 0,
        ..replace(e, "", word)
    }
}

/// The candidate `name` is, but for its capital letters or its plural.
fn plural_of(name: &str, candidates: &[String]) -> Option<String> {
    let n = name.to_lowercase();
    let mut same = candidates.iter().filter(|c| {
        let lower = c.to_lowercase();
        *c != name && (lower == n || plural(&lower) == n)
    });
    match (same.next(), same.next()) {
        (Some(c), None) => Some(c.clone()),
        _ => None,
    }
}

/// The word where the error is; empty at a symbol or the end.
fn word_at(text: &str, e: &Error) -> String {
    text.chars()
        .skip(e.pos.column as usize - 1)
        .take_while(char::is_ascii_alphanumeric)
        .collect()
}

/// A word of the language replaced, inserted or left out where the error is,
/// when that one repair lets the question be read further than any other.
fn repair(text: &str, e: &Error, found: &str) -> Option<(String, String)> {
    let mut ways: Vec<Fix> = Vec::new();
    for x in &e.expected {
        let w = match x {
            Expected::Word(w) => w.as_str(),
            _ => continue,
        };
        if w == "?" {
            continue;
        }
        if !found.is_empty() {
            let near = fix::distance(found, w);
            // `break` for `breaks`, `which` for `Which`: the word itself.
            if near <= 1 && w.len() > 2 || near == 0 {
                return Some(apply(text, replace(e, found, w)));
            }
            ways.push(replace(e, found, w));
        }
        ways.push(insert(e, w));
    }
    if !found.is_empty() {
        ways.push(Fix {
            title: format!("leave out \"{found}\""),
            len: found.chars().count() as u32 + 1,
            ..replace(e, "", "")
        });
    }
    // How far the question is read after each.
    let mut best: Option<(u32, usize, (String, String))> = None;
    let mut ties = 0;
    for f in ways {
        let (next, title) = apply(text, f);
        let reach = match question::read(&next) {
            Ok(_) => u32::MAX,
            Err(x) => x.pos.column,
        };
        let short = next.len();
        match &best {
            Some((r, _, (b, _))) if reach == *r => ties += usize::from(*b != next),
            Some((r, ..)) if reach < *r => {}
            _ => {
                best = Some((reach, short, (next, title)));
                ties = 0;
            }
        }
    }
    // Only a repair that makes it a question, and is the only one.
    match best {
        Some((u32::MAX, _, way)) if ties == 0 => Some(way),
        _ => None,
    }
}

fn apply(text: &str, f: Fix) -> (String, String) {
    let (next, _) = fix::apply(text, std::slice::from_ref(&f), true);
    (
        next.split_whitespace().collect::<Vec<_>>().join(" "),
        f.title,
    )
}
