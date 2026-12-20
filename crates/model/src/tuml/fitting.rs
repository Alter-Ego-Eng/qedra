//! Refused phrases fitted to readings (step 37g): for a sentence the grammar
//! refuses, find two objects of one association and the verb between them,
//! and propose the clause the language reads (`the parcel on which the
//! house stands` → `the parcel that the house stands on`). A hint, never a
//! second parser: the phrase stays refused, and the proposal is written in
//! the grammar's own form, so it reads once the author accepts it.
//!
//! The readings come from the model; the word table (step 37), when it is
//! installed, adds verbs of the same VerbNet class and WordNet sense, and
//! verbs to declare as new readings.

use super::resolve::participles::{bases, participles};
use super::syntax::{self, Decl};
use crate::lexicon::Lexicon;
use crate::naming::{plural, snake};

/// One end of an association, by the words that may name it.
struct End {
    /// `space`, `spaces`, `parking space` …: singular and plural forms of
    /// the end's name and of its class's.
    singular: Vec<String>,
    plural: Vec<String>,
}

/// A reading, split: its verb words and its object end.
struct Reading {
    /// As declared: `the spaces lie in the house`.
    text: String,
    verb: Vec<String>,
    object: usize,
}

struct Association {
    name: String,
    ends: Vec<End>,
    readings: Vec<Reading>,
}

fn end_of(e: &syntax::EndDecl) -> End {
    // The class gives the singular (`space`); the end's name is its plural
    // (`spaces`) or another name (`owner`), with its own plural.
    let class = snake(&e.participant.text);
    let name = e.name.words.join("_");
    let mut singular = vec![class.replace('_', " ")];
    let mut plurals = vec![plural(&class).replace('_', " ")];
    if name != class && name != plural(&class) {
        singular.push(name.replace('_', " "));
        plurals.push(plural(&name).replace('_', " "));
    }
    // Other names of the end (step 37a): a plural (`rooms`) gives its
    // singular by spelling.
    for syn in &e.synonyms {
        let n = syn.words.join("_");
        let stem = ["ies", "es", "s"].iter().find_map(|end| {
            let stem = n.strip_suffix(end)?;
            let stem = if *end == "ies" {
                format!("{stem}y")
            } else {
                stem.to_string()
            };
            (plural(&stem) == n).then_some(stem)
        });
        match stem {
            Some(st) => {
                singular.push(st.replace('_', " "));
                plurals.push(n.replace('_', " "));
            }
            None => {
                singular.push(n.replace('_', " "));
                plurals.push(plural(&n).replace('_', " "));
            }
        }
    }
    End {
        singular,
        plural: plurals,
    }
}

fn names(words: &[String], end: &End) -> bool {
    let w = words.join(" ");
    end.singular.contains(&w) || end.plural.contains(&w)
}

/// A declared reading's words (after its first `the`), split into
/// subject end, verb and object end.
fn split(words: &[String], ends: &[End]) -> Option<Reading> {
    for (si, s) in ends.iter().enumerate() {
        for k in 1..words.len() {
            if !names(&words[..k], s) {
                continue;
            }
            for t in (k + 1..words.len()).rev() {
                if words[t] != "the" {
                    continue;
                }
                if let Some(oi) =
                    (0..ends.len()).find(|&o| o != si && names(&words[t + 1..], &ends[o]))
                {
                    return Some(Reading {
                        text: format!("the {}", words.join(" ")),
                        verb: words[k..t].to_vec(),
                        object: oi,
                    });
                }
            }
        }
    }
    None
}

fn associations(model_text: &str) -> Vec<Association> {
    let Ok(tokens) = super::lexer::tokenize(model_text) else {
        return Vec::new();
    };
    let (Some(doc), _) = syntax::parse_recovering(&tokens) else {
        return Vec::new();
    };
    doc.decls
        .iter()
        .filter_map(|d| match d {
            Decl::Association {
                name,
                ends,
                readings,
                ..
            } => {
                let ends: Vec<End> = ends.iter().map(end_of).collect();
                let readings = readings
                    .iter()
                    .filter_map(|r| split(&r.words, &ends))
                    .collect();
                Some(Association {
                    name: name.text.clone(),
                    ends,
                    readings,
                })
            }
            _ => None,
        })
        .collect()
}

/// The words of the part of `line` around `column` (1-based), between
/// commas, colons and full stops, lowercased, with where each is in the
/// line (character offsets, end excluded).
fn segment(line: &str, column: u32) -> Vec<(String, usize, usize)> {
    let chars: Vec<char> = line.chars().collect();
    let at = (column.saturating_sub(1) as usize).min(chars.len());
    let stop = |c: &char| matches!(c, ',' | ':' | '.');
    // At a stop itself, the part before it.
    let at = if chars.get(at).is_some_and(stop) {
        at.saturating_sub(1)
    } else {
        at
    };
    let start = chars[..at].iter().rposition(stop).map_or(0, |i| i + 1);
    let end = chars[at..]
        .iter()
        .position(stop)
        .map_or(chars.len(), |i| at + i);
    let mut out = Vec::new();
    let mut i = start;
    while i < end {
        if chars[i].is_alphanumeric() {
            let j = (i..end)
                .find(|&k| !chars[k].is_alphanumeric())
                .unwrap_or(end);
            out.push((chars[i..j].iter().collect::<String>().to_lowercase(), i, j));
            i = j;
        } else {
            i += 1;
        }
    }
    out
}

/// A mention of an end in the segment: where, how many words, which end,
/// and whether it is written in the plural.
#[derive(Clone, Copy)]
struct Mention {
    at: usize,
    len: usize,
    end: usize,
    plural: bool,
}

fn mentions(words: &[String], a: &Association) -> Vec<Mention> {
    let mut out: Vec<Mention> = Vec::new();
    let mut i = 0;
    while i < words.len() {
        let found = (1..=3.min(words.len() - i)).rev().find_map(|n| {
            let w = words[i..i + n].join(" ");
            a.ends.iter().enumerate().find_map(|(e, end)| {
                if end.plural.contains(&w) && !end.singular.contains(&w) {
                    Some(Mention {
                        at: i,
                        len: n,
                        end: e,
                        plural: true,
                    })
                } else if end.singular.contains(&w) {
                    Some(Mention {
                        at: i,
                        len: n,
                        end: e,
                        plural: false,
                    })
                } else {
                    None
                }
            })
        });
        match found {
            Some(m) => {
                out.push(m);
                i += m.len;
            }
            None => i += 1,
        }
    }
    out
}

/// The base of a declared verb's word (`contain` for `contains`).
fn base(word: &str) -> String {
    bases(word).pop().unwrap_or_else(|| word.to_string())
}

/// Whether a written word is a form of the verb whose base is `b`:
/// itself, its third person, a past participle, or its `-ing` form.
fn form_of(written: &str, b: &str) -> bool {
    written == b
        || written == plural(b)
        || participles(b).iter().any(|p| p == written)
        || written == format!("{}ing", b.strip_suffix('e').unwrap_or(b))
}

/// The verb's word agreeing with a subject in the singular or the plural.
fn agreeing(b: &str, plural_subject: bool) -> String {
    if plural_subject {
        b.to_string()
    } else {
        plural(b)
    }
}

const QUANTIFIERS_EACH: &[&str] = &["each", "every", "all"];
const QUANTIFIERS_SOME: &[&str] = &["some", "there"];

/// The clause the language reads for a head object and a reading: as
/// shown in the hint, and as an edit of the segment's words `from..=to`
/// (none for `there is a …`, whose sentence changes beyond the clause).
fn clause(
    words: &[String],
    a: &Association,
    r: &Reading,
    verb_base: &str,
    head: Mention,
    other: Mention,
    verb_at: usize,
) -> (String, Option<(usize, usize, String)>) {
    let rest = r.verb[1..].join(" ");
    let rest = if rest.is_empty() {
        String::new()
    } else {
        format!(" {rest}")
    };
    let head_singular = a.ends[head.end].singular[0].clone();
    let other_words = words[other.at..other.at + other.len].join(" ");
    let before: Vec<&str> = words[..head.at].iter().map(String::as_str).collect();
    let each = before.iter().rposition(|w| QUANTIFIERS_EACH.contains(w));
    let some = before.iter().any(|w| QUANTIFIERS_SOME.contains(w));
    let head_number_plural = head.plural && each.is_none() && !some;
    let relative = if head.end == r.object {
        format!(
            "that the {other_words} {}{rest}",
            agreeing(verb_base, other.plural)
        )
    } else {
        format!(
            "that {}{rest} the {other_words}",
            agreeing(verb_base, head_number_plural)
        )
    };
    let mut to = (other.at + other.len - 1)
        .max(verb_at)
        .max(head.at + head.len - 1);
    // The reading's preposition written after the verb (`the parcel the
    // house stands on`) belongs to the clause the edit replaces.
    let tail = &r.verb[1..];
    if !tail.is_empty() && words.get(verb_at + 1..verb_at + 1 + tail.len()) == Some(tail) {
        to = to.max(verb_at + tail.len());
    }
    if let Some(q) = each {
        let text = format!("for each {head_singular} {relative}");
        let from = if q > 0 && words[q - 1] == "for" {
            q - 1
        } else {
            q
        };
        (format!("{text}, …"), Some((from, to, text)))
    } else if some {
        let text = format!("there is a {head_singular} {relative}");
        // `there is a … such that`: the clause is replaced up to `such`,
        // which stays; `for some …` changes beyond it, so it has no edit.
        let there = before.iter().rposition(|w| *w == "there");
        let edit = there
            .filter(|_| words.get(to + 1).is_some_and(|w| w == "such"))
            .map(|t| (t, to, text.clone()));
        (format!("{text} such that …"), edit)
    } else {
        let head_words = words[head.at..head.at + head.len].join(" ");
        let text = format!("the {head_words} {relative}");
        let from = if head.at > 0 && words[head.at - 1] == "the" {
            head.at - 1
        } else {
            head.at
        };
        (text.clone(), Some((from, to, text)))
    }
}

/// What a refused phrase may mean: the hint, and the edit of the line that
/// writes it in the language (characters `start..end` replaced by `text`).
pub struct Fit {
    pub hint: String,
    pub edit: Option<(usize, usize, String)>,
}

/// The hint for a refused phrase at `column` of `line`, from the readings
/// of the model's associations and, if given, the word table.
pub fn hint(
    model_text: &str,
    line: &str,
    column: u32,
    lexicon: Option<&Lexicon>,
) -> Option<String> {
    fit(model_text, line, column, lexicon).map(|f| f.hint)
}

/// The fit of a refused phrase at `column` of `line`: the hint, and the
/// edit that writes it in the language.
pub fn fit(model_text: &str, line: &str, column: u32, lexicon: Option<&Lexicon>) -> Option<Fit> {
    let seg = segment(line, column);
    let words: Vec<String> = seg.iter().map(|(w, _, _)| w.clone()).collect();
    let edit = |e: Option<(usize, usize, String)>| e.map(|(f, t, text)| (seg[f].1, seg[t].2, text));
    for a in associations(model_text) {
        let ms = mentions(&words, &a);
        let Some(&head) = ms.first() else { continue };
        let Some(&other) = ms.iter().find(|m| m.end != head.end) else {
            continue;
        };
        let nouns = |i: usize| ms.iter().any(|m| i >= m.at && i < m.at + m.len);
        let candidates: Vec<(usize, &String)> = words
            .iter()
            .enumerate()
            .filter(|(i, _)| !nouns(*i))
            .collect();
        // A declared reading, by a form of its verb.
        for r in &a.readings {
            let b = base(&r.verb[0]);
            if let Some(&(v, _)) = candidates.iter().find(|(_, w)| form_of(w, &b)) {
                let (shown, e) = clause(&words, &a, r, &b, head, other, v);
                return Some(Fit {
                    hint: format!(
                        "this may mean \"{shown}\" (the reading \"{}\" of {})",
                        r.text, a.name
                    ),
                    edit: edit(e),
                });
            }
        }
        // No verb, only a preposition between the two objects (`each space
        // in the house`): the one reading whose verb ends with it.
        if head.at + head.len < other.at {
            let between = &words[head.at + head.len..other.at];
            let between = match between.split_last() {
                Some((the, rest)) if the == "the" => rest,
                _ => between,
            };
            let by_preposition: Vec<&Reading> = a
                .readings
                .iter()
                .filter(|r| {
                    r.object == other.end
                        && r.verb.len() > 1
                        && !between.is_empty()
                        && r.verb[1..] == *between
                })
                .collect();
            if let [r] = by_preposition.as_slice() {
                let at = other.at - 1;
                let (shown, e) = clause(&words, &a, r, &base(&r.verb[0]), head, other, at);
                return Some(Fit {
                    hint: format!(
                        "this may mean \"{shown}\" (the reading \"{}\" of {}, the only one with \"{}\")",
                        r.text,
                        a.name,
                        between.join(" ")
                    ),
                    edit: edit(e),
                });
            }
        }
        let Some(lx) = lexicon else { continue };
        // A verb of the same class and sense as a declared one.
        for r in &a.readings {
            for &(v, w) in &candidates {
                if let Some(k) = lx.kinship(w, &r.verb[0]) {
                    let (shown, e) = clause(&words, &a, r, &base(&r.verb[0]), head, other, v);
                    return Some(Fit {
                        hint: format!(
                            "this may mean \"{shown}\" (the reading \"{}\" of {}; \"{}\" read as \"{}\": {})",
                            r.text,
                            a.name,
                            k.written,
                            k.declared,
                            k.why()
                        ),
                        edit: edit(e),
                    });
                }
            }
        }
        // A verb that takes an object: a reading to declare.
        for &(at, w) in &candidates {
            let Some(lemma) = lx.verb_lemmas(w).into_iter().find(|l| lx.transitive(l)) else {
                continue;
            };
            // The subject is the object named before the verb, or after a
            // participle (`contained in the house`) the other one.
            let participle = w.as_str() != lemma && w.as_str() != plural(&lemma);
            let before = [head, other]
                .into_iter()
                .filter(|m| m.at < at)
                .max_by_key(|m| m.at);
            let (s, o) = match before {
                Some(b) if !participle => (b, if b.end == head.end { other } else { head }),
                _ if participle => (other, head),
                _ => (head, other),
            };
            let declared = format!(
                "the {} {} the {}",
                a.ends[s.end].singular[0],
                plural(&lemma),
                a.ends[o.end].plural[0]
            );
            let r = Reading {
                text: declared.clone(),
                verb: vec![plural(&lemma)],
                object: o.end,
            };
            // No edit: the reading must be declared first.
            return Some(Fit {
                hint: format!(
                    "if \"{declared}\" is meant, declare it with {} (\"- {declared}\") and write \"{}\"",
                    a.name,
                    clause(&words, &a, &r, &lemma, head, other, at).0
                ),
                edit: None,
            });
        }
    }
    None
}

/// The rewrite of a refused phrase on line `line` of a model (step 37c):
/// the fit's edit, offered only if the model then reads with no problem on
/// that line. Never applied without being asked for (`MaybeIncorrect`):
/// a fit can still change what the author meant.
pub fn rewrite(
    model_text: &str,
    line: u32,
    column: u32,
    lexicon: Option<&Lexicon>,
) -> Option<super::fix::Fix> {
    let lines: Vec<&str> = model_text.split('\n').collect();
    let written = *lines.get(line.checked_sub(1)? as usize)?;
    let (start, end, text) = fit(model_text, written, column, lexicon)?.edit?;
    let chars: Vec<char> = written.chars().collect();
    let edited: String = chars[..start].iter().collect::<String>()
        + &text
        + &chars[end..].iter().collect::<String>();
    let mut new_lines: Vec<String> = lines.iter().map(|l| l.to_string()).collect();
    new_lines[line as usize - 1] = edited;
    let problems = super::problems(&new_lines.join("\n"));
    if problems.iter().any(|p| !p.pos.patch && p.pos.line == line) {
        return None;
    }
    let was: String = chars[start..end].iter().collect();
    Some(super::fix::Fix {
        title: format!("rewrite \"{was}\" as \"{text}\""),
        pos: super::Pos {
            line,
            column: start as u32 + 1,
            patch: false,
        },
        len: (end - start) as u32,
        text,
        applicability: super::fix::Applicability::MaybeIncorrect,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const MODEL: &str = "Model Homes, version 1.

A House has:
  - storeys: integer from 1 to 3, initially 1

A Parcel has:
  - area: integer from 0 to 9000, initially 500

A Space has:
  - area: integer from 0 to 200, initially 12

Association Sits:
  - house: House
  - parcel: Parcel
  - the house stands on the parcel

Association Contains:
  - house: House
  - spaces: list of Space
  - the house contains the spaces
";

    fn at(line: &str, word: &str, lx: Option<&Lexicon>) -> Option<String> {
        let column = line.find(word).unwrap() as u32 + 1;
        hint(MODEL, line, column, lx)
    }

    #[test]
    fn refused_phrases_fit_declared_readings() {
        let h = at(
            "  the area of the parcel on which the house stands is at least 100.",
            "on which",
            None,
        )
        .unwrap();
        assert!(h.contains("\"the parcel that the house stands on\""), "{h}");
        let h = at(
            "  for each space contained in the house, the area of the space is at least 4.",
            "contained",
            None,
        )
        .unwrap();
        assert!(
            h.contains("\"for each space that the house contains, …\""),
            "{h}"
        );
        let h = at("  some space in the house has", "in the", None);
        assert!(h.is_none(), "{h:?}");
    }

    #[test]
    fn the_word_table_adds_kin_and_readings_to_declare() {
        let lx = Lexicon::parse(
            "# qed lexicon 1
c\tcontain-1\tcontain,hold
c\tshelter-2\tshelter
f\thold\theld
r\tshelter-2\tNP:Agent V NP:Theme
w\tcontain\tv\t1-v
w\thold\tv\t1-v
w\tshelter\tv\t9-v
",
        )
        .unwrap();
        let h = at(
            "  for each space held in the house, the area of the space is at least 4.",
            "held",
            Some(&lx),
        )
        .unwrap();
        assert!(
            h.contains("\"for each space that the house contains, …\""),
            "{h}"
        );
        assert!(h.contains("contain-1"), "{h}");
        let h = at(
            "  for each space the house shelters, the area of the space is at least 4.",
            "the house",
            Some(&lx),
        )
        .unwrap();
        assert!(
            h.contains("declare it with Contains (\"- the house shelters the spaces\")"),
            "{h}"
        );
        assert!(
            h.contains("\"for each space that the house shelters, …\""),
            "{h}"
        );
    }

    #[test]
    fn rewrites_are_offered_only_when_they_read() {
        let text = MODEL.to_string()
            + "\nRule \"usable\" for a House:\n  for each space contained in the house, the area of the space is at least 4.\n";
        let line = text.lines().count() as u32;
        let f = rewrite(&text, line, 18, None).unwrap();
        assert_eq!(f.text, "for each space that the house contains");
        assert_eq!(
            f.title,
            "rewrite \"for each space contained in the house\" as \"for each space that the house contains\""
        );
        assert_eq!((f.pos.column, f.len), (3, 37));
        // Not a phrase about an association: nothing offered.
        let text =
            MODEL.to_string() + "\nRule \"big\" for a House:\n  the storeys is at most 3 or.\n";
        let line = text.lines().count() as u32;
        assert!(rewrite(&text, line, 7, None).is_none());
    }
}
