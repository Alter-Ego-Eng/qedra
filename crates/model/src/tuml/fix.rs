//! Fixes for problems found while reading a model or a patch: edits of the
//! text, computed deterministically from the problem. A fix is
//! *machine-applicable* when it is the only plausible one (as rustc's
//! applicability levels): `qed fix` and the change loop apply those without
//! asking; the others are offered to people and LLMs as suggestions.

use super::{Error, Expected, Pos};

/// How sure a fix is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Applicability {
    /// The only plausible fix: applied automatically.
    MachineApplicable,
    /// A plausible fix that needs a decision.
    MaybeIncorrect,
}

/// Replace `len` characters at `pos` (in the model, or in the patch when
/// `pos.patch`) with `text`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fix {
    pub title: String,
    pub pos: Pos,
    pub len: u32,
    pub text: String,
    pub applicability: Applicability,
}

/// Edit distance between two names, ignoring case.
pub fn distance(a: &str, b: &str) -> usize {
    let a: Vec<char> = a.to_lowercase().chars().collect();
    let b: Vec<char> = b.to_lowercase().chars().collect();
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, ca) in a.iter().enumerate() {
        let mut prev = row[0];
        row[0] = i + 1;
        for (j, cb) in b.iter().enumerate() {
            let cur = row[j + 1];
            row[j + 1] = (prev + usize::from(ca != cb)).min(row[j] + 1).min(cur + 1);
            prev = cur;
        }
    }
    row[b.len()]
}

/// The names closest to `name` among `candidates`, nearest first: within
/// two edits, or a quarter of the name's length for long names.
pub fn nearest<'c>(name: &str, candidates: &'c [String]) -> Vec<(usize, &'c str)> {
    let limit = 2.max(name.chars().count() / 4);
    let mut near: Vec<(usize, &str)> = candidates
        .iter()
        .map(|c| (distance(name, c), c.as_str()))
        .filter(|(d, _)| *d > 0 && *d <= limit)
        .collect();
    near.sort();
    near
}

/// The fixes of a problem, most plausible first.
pub fn fixes(e: &Error) -> Vec<Fix> {
    let mut out = Vec::new();
    if let Some(name) = &e.unknown {
        let near = nearest(name, &e.candidates);
        // Sure only when one name is nearest, and closer than the others.
        let sure = match near.as_slice() {
            [(d, _)] => *d <= 2,
            [(d, _), (d2, _), ..] => *d <= 2 && d2 > d,
            [] => false,
        };
        for (i, (_, c)) in near.iter().take(3).enumerate() {
            out.push(Fix {
                title: format!("change \"{name}\" to \"{c}\""),
                pos: e.pos,
                len: name.chars().count() as u32,
                text: (*c).to_string(),
                applicability: if i == 0 && sure {
                    Applicability::MachineApplicable
                } else {
                    Applicability::MaybeIncorrect
                },
            });
        }
    }
    if let [only] = e.expected.as_slice() {
        let text = match only {
            Expected::Word(w) => Some(w.clone()),
            Expected::Symbol(s) => Some((*s).to_string()),
            _ => None,
        };
        if let Some(text) = text {
            out.push(Fix {
                title: format!("insert \"{text}\""),
                pos: e.pos,
                len: 0,
                text,
                applicability: Applicability::MaybeIncorrect,
            });
        }
    }
    out
}

/// How often `name` is written in `text`, on word boundaries.
fn occurrences(text: &str, name: &str) -> usize {
    let b = text.as_bytes();
    text.match_indices(name)
        .filter(|(i, _)| {
            let e = i + name.len();
            (*i == 0 || !b[i - 1].is_ascii_alphanumeric())
                && (e == b.len() || !b[e].is_ascii_alphanumeric())
        })
        .count()
}

/// The 1-based column of `name`, on word boundaries, on line `line` of
/// `text`, if it is written there.
fn column_of(text: &str, line: u32, name: &str) -> Option<u32> {
    let l = text.lines().nth(line.checked_sub(1)? as usize)?;
    let b = l.as_bytes();
    let (i, _) = l.match_indices(name).find(|(i, _)| {
        let e = i + name.len();
        (*i == 0 || !b[i - 1].is_ascii_alphanumeric())
            && (e == b.len() || !b[e].is_ascii_alphanumeric())
    })?;
    Some(l[..i].chars().count() as u32 + 1)
}

/// The word an error found, from its message (`found "word"`).
fn found_word(e: &Error) -> Option<&str> {
    let rest = e.message.split("found \"").nth(1)?;
    let w = rest.split('"').next()?;
    w.chars().all(char::is_alphanumeric).then_some(w)
}

/// The fixes of a problem in `text` (the model, or the patch when
/// `e.pos.patch`). A syntax error is repaired as Burke and Fisher do
/// (TOPLAS 1987): each single-token repair the grammar allows at the error
/// (inserting a word or symbol it expects, or replacing a misspelled word
/// with one it expects) is tried, and kept only if the text then has fewer
/// syntax errors and none left on that line. Exactly one such repair is
/// machine-applicable.
pub fn fixes_in(text: &str, e: &Error) -> Vec<Fix> {
    fixes_with(text, "", e)
}

/// `fixes_in`, where names may also be written in `other` (the model, for a
/// problem in a patch).
pub fn fixes_with(text: &str, other: &str, e: &Error) -> Vec<Fix> {
    let tolerated = tolerances(text, other, e);
    if !tolerated.is_empty() {
        return tolerated;
    }
    if let Some(name) = &e.unknown {
        let mut out = fixes(e);
        // When the name as written is used more often than the name it would
        // become, the declaration is the likely misspelling: suggest only.
        if let Some(first) = out.first_mut()
            && first.applicability == Applicability::MachineApplicable
            && occurrences(text, name) + occurrences(other, name)
                > occurrences(text, &first.text) + occurrences(other, &first.text)
        {
            first.applicability = Applicability::MaybeIncorrect;
            // The rarer spelling written once, on the problem's line (an
            // event's parameter, declared on its transition's line): that
            // declaration is the misspelling, so correct it instead.
            let rare = first.text.clone();
            if occurrences(text, &rare) + occurrences(other, &rare) == 1
                && let Some(column) = column_of(text, e.pos.line, &rare)
            {
                out.insert(
                    0,
                    Fix {
                        title: format!("change \"{rare}\" to \"{name}\" where it is declared"),
                        pos: super::Pos {
                            line: e.pos.line,
                            column,
                            patch: e.pos.patch,
                        },
                        len: rare.chars().count() as u32,
                        text: name.clone(),
                        applicability: Applicability::MachineApplicable,
                    },
                );
            }
        }
        return out;
    }
    if e.expected.is_empty() {
        return fixes(e);
    }
    let patch = e.pos.patch;
    let before = super::syntax_problems(text, patch).len();
    let mut tries: Vec<Fix> = Vec::new();
    for x in &e.expected {
        let t = match x {
            // A pronoun is never the word to insert: `the` is.
            Expected::Word(w) if w == "its" => continue,
            Expected::Word(w) => w.clone(),
            Expected::Symbol(s) => (*s).to_string(),
            _ => continue,
        };
        tries.push(Fix {
            title: format!("insert \"{t}\""),
            pos: e.pos,
            len: 0,
            text: t.clone(),
            applicability: Applicability::MaybeIncorrect,
        });
        if let (Some(found), Expected::Word(w)) = (found_word(e), x)
            && distance(found, w) <= 2
            && found != w
        {
            tries.push(Fix {
                title: format!("change \"{found}\" to \"{w}\""),
                pos: e.pos,
                len: found.chars().count() as u32,
                text: w.clone(),
                applicability: Applicability::MaybeIncorrect,
            });
        }
    }
    // A capitalised name expected, a lowercase word found (`lPaced` for
    // `Placed`): the capitalised names the texts write, within two edits.
    if let Some(found) = found_word(e)
        && found.starts_with(|c: char| c.is_lowercase())
        && e.expected.iter().any(|x| matches!(x, Expected::Upper(_)))
    {
        let mut names: Vec<&str> = text
            .split(|c: char| !c.is_alphanumeric())
            .chain(other.split(|c: char| !c.is_alphanumeric()))
            .filter(|w| w.starts_with(|c: char| c.is_uppercase()))
            .filter(|w| distance(found, w) <= 2)
            .collect();
        names.sort_unstable();
        names.dedup();
        for n in names {
            tries.push(Fix {
                title: format!("change \"{found}\" to \"{n}\""),
                pos: e.pos,
                len: found.chars().count() as u32,
                text: n.to_string(),
                applicability: Applicability::MaybeIncorrect,
            });
        }
    }
    let mut good: Vec<Fix> = tries
        .into_iter()
        .filter(|f| {
            let (t, used) = apply(text, std::slice::from_ref(f), patch);
            if used.is_empty() {
                return false;
            }
            let after = super::syntax_problems(&t, patch);
            after.len() < before && after.iter().all(|a| a.pos.line != e.pos.line)
        })
        .collect();
    if let [only] = good.as_mut_slice() {
        // Sure only if the names on the line then resolve too: inserting a
        // word can make a line read while giving it another meaning (`the
        // level at most contains 90`, where `level at most` names nothing).
        if line_clean(&apply(text, std::slice::from_ref(only), patch).0, other, e) {
            only.applicability = Applicability::MachineApplicable;
        }
    } else if let Some(found) = found_word(e)
        && good.len() > 1
        && good.iter().all(|f| f.len > 0)
    {
        // Several names repair the line: one nearer than all the others,
        // counting two swapped letters as one edit, is the plausible one.
        let d = |f: &Fix| swap_distance(found, &f.text);
        good.sort_by_key(|f| d(f));
        if d(&good[0]) < d(&good[1]) {
            good[0].applicability = Applicability::MachineApplicable;
        }
    }
    // Still several in a model: the only one after which the model reads
    // and its names on that line resolve (`to oNrmal`: "insert the" reads,
    // but no attribute is called `oNrmal`; "Normal" is a value).
    if !patch
        && good.len() > 1
        && good
            .iter()
            .all(|f| f.applicability != Applicability::MachineApplicable)
    {
        let resolves: Vec<bool> = good
            .iter()
            .map(|f| {
                let (t, _) = apply(text, std::slice::from_ref(f), patch);
                super::syntax_problems(&t, false).is_empty()
                    && super::problems(&t).iter().all(|p| p.pos.line != e.pos.line)
            })
            .collect();
        if let [k] = resolves
            .iter()
            .enumerate()
            .filter(|(_, r)| **r)
            .map(|(k, _)| k)
            .collect::<Vec<_>>()[..]
        {
            let mut sure = good.remove(k);
            sure.applicability = Applicability::MachineApplicable;
            good.insert(0, sure);
        }
    }
    good
}

/// Whether `text` (the model, or the patch against the model `other`) has
/// no problem left on the line of `e`, syntax or names.
fn line_clean(text: &str, other: &str, e: &Error) -> bool {
    // Each edit tried reads the text again, and a line may have very many.
    crate::clock::look();
    let patch = e.pos.patch;
    let line = e.pos.line;
    let left = if patch {
        super::apply_all(other, text).err().unwrap_or_default()
    } else {
        super::problems(text)
    };
    super::syntax_problems(text, patch)
        .iter()
        .chain(left.iter())
        .all(|p| p.pos.patch != patch || p.pos.line != line)
}

/// Phrases people and LLMs write for one of the language's, the canonical
/// phrase, and whether the phrase is accepted (`docs/guide/language.md`,
/// "Tolerant reading"). Longer phrases first. An accepted phrase is read as
/// the canonical one wherever it stands (`lexer::tokenize_in`, step 29c): no
/// text of the grammar contains it. Any other is rewritten by a fix, kept
/// only when the line then reads and its names resolve, so a phrase is never
/// taken for something it is not.
pub const TOLERATED: &[(&str, &str, bool)] = &[
    ("is greater than or equal to", "is at least", true),
    ("is more than or equal to", "is at least", true),
    ("is less than or equal to", "is at most", true),
    ("is not greater than", "is at most", true),
    ("is not more than", "is at most", true),
    ("is not less than", "is at least", true),
    ("is no more than", "is at most", true),
    ("is no less than", "is at least", true),
    ("does not exceed", "is at most", true),
    ("is different from", "is not equal to", true),
    ("is more than", "is greater than", true),
    ("is higher than", "is greater than", true),
    ("is larger than", "is greater than", true),
    ("is above", "is greater than", true),
    ("is lower than", "is less than", true),
    ("is smaller than", "is less than", true),
    ("is fewer than", "is less than", true),
    ("is below", "is less than", true),
    ("exceeds", "is greater than", true),
    ("equals", "is equal to", true),
    ("must not be", "is not", false),
    ("must be", "is", false),
    ("should be", "is", false),
    ("is not", "is not equal to", false),
    ("is", "is equal to", false),
    // A missing "is" before a comparison: `the level at most 90`.
    ("not equal to", "is not equal to", false),
    ("equal to", "is equal to", false),
    ("greater than", "is greater than", false),
    ("less than", "is less than", false),
    ("at least", "is at least", false),
    ("at most", "is at most", false),
];

/// The tolerated phrases of `line`, as (start byte, phrase, canonical):
/// word-bounded, not inside a longer one, not already canonical (`is at
/// most` contains `at most`).
fn tolerated_in(line: &str) -> Vec<(usize, &'static str, &'static str)> {
    let b = line.as_bytes();
    let bounded = |i: usize, end: usize| {
        (i == 0 || !b[i - 1].is_ascii_alphanumeric())
            && (end == b.len() || !b[end].is_ascii_alphanumeric())
    };
    // Text in quotes is data, never rewritten.
    let mut taken = vec![false; b.len()];
    let mut quoted = false;
    for (k, c) in b.iter().enumerate() {
        if *c == b'"' {
            quoted = !quoted;
            taken[k] = true;
        } else if quoted {
            taken[k] = true;
        }
    }
    // Longest phrase first, tolerated or canonical (final phrases only:
    // `is not` is itself rewritten), so `is greater than or equal to` is
    // read whole and the `is` of `is at most` is not read on its own.
    let mut phrases: Vec<(&'static str, Option<&'static str>)> = TOLERATED
        .iter()
        .map(|(from, to, _)| (*from, Some(*to)))
        .collect();
    phrases.extend(
        TOLERATED
            .iter()
            .map(|(_, to, _)| *to)
            .filter(|to| TOLERATED.iter().all(|(from, _, _)| from != to))
            .map(|to| (to, None)),
    );
    phrases.sort_by_key(|(p, _)| std::cmp::Reverse(p.len()));
    phrases.dedup();
    let mut out = Vec::new();
    for (phrase, to) in phrases {
        for (i, _) in line.match_indices(phrase) {
            let end = i + phrase.len();
            if !bounded(i, end) || taken[i..end].iter().any(|t| *t) {
                continue;
            }
            taken[i..end].iter_mut().for_each(|t| *t = true);
            if let Some(to) = to {
                out.push((i, phrase, to));
            }
        }
    }
    out.sort();
    out
}

/// How many rewritings of a line are read: every one of a line with eight
/// tolerated phrases, and not the thousands of a line with thirty.
const TRIES: usize = 100;

/// The line of `e` with its tolerated phrases rewritten to the canonical
/// ones, as one machine-applicable fix: the first sequence of at most three
/// rewrites (in order of the table, then of position) after which the line
/// reads and its names resolve, and the text has fewer problems. Rewrites
/// may chain (`must not be 90`, `is not 90`, `is not equal to 90`). Each try
/// reads the whole text, so there are at most [`TRIES`].
fn tolerances(text: &str, other: &str, e: &Error) -> Vec<Fix> {
    let patch = e.pos.patch;
    let index = e.pos.line.saturating_sub(1) as usize;
    let Some(line) = text.lines().nth(index) else {
        return Vec::new();
    };
    if tolerated_in(line).is_empty() {
        return Vec::new();
    }
    let count = |t: &str| {
        if patch {
            super::apply_all(other, t).err().map_or(0, |v| v.len())
        } else {
            super::problems(t).len()
        }
    };
    let before = count(text);
    let with_line = |l: &str| {
        let mut lines: Vec<&str> = text.split('\n').collect();
        lines[index] = l;
        lines.join("\n")
    };
    // What was tried: the same line comes again by another order.
    let tried = std::cell::RefCell::new(std::collections::BTreeSet::new());
    fn search(
        line: &str,
        depth: usize,
        steps: &mut Vec<(&'static str, &'static str)>,
        ok: &dyn Fn(&str) -> bool,
    ) -> Option<String> {
        if !steps.is_empty() && ok(line) {
            return Some(line.to_string());
        }
        if depth == 0 {
            return None;
        }
        for (i, from, to) in tolerated_in(line) {
            let next = format!("{}{to}{}", &line[..i], &line[i + from.len()..]);
            steps.push((from, to));
            if let Some(done) = search(&next, depth - 1, steps, ok) {
                return Some(done);
            }
            steps.pop();
        }
        None
    }
    let ok = |l: &str| {
        let mut tried = tried.borrow_mut();
        if tried.len() >= TRIES || !tried.insert(l.to_string()) {
            return false;
        }
        let t = with_line(l);
        line_clean(&t, other, e) && count(&t) < before
    };
    // Every tolerated phrase at once (a few rounds, for chains), else the
    // first short sequence of single rewrites.
    let mut steps = Vec::new();
    let mut all = line.to_string();
    for _ in 0..3 {
        let found = tolerated_in(&all);
        if found.is_empty() {
            break;
        }
        for &(i, from, to) in found.iter().rev() {
            all = format!("{}{to}{}", &all[..i], &all[i + from.len()..]);
        }
        steps.extend(found.iter().map(|&(_, f, t)| (f, t)));
    }
    let done = if ok(&all) {
        all
    } else {
        steps.clear();
        let Some(done) = search(line, 3, &mut steps, &ok) else {
            return Vec::new();
        };
        done
    };
    let what: Vec<String> = steps
        .iter()
        .map(|(f, t)| format!("\"{f}\" as \"{t}\""))
        .collect();
    vec![Fix {
        title: format!("write {}", what.join(", then ")),
        pos: super::Pos {
            line: e.pos.line,
            column: 1,
            patch,
        },
        len: line.chars().count() as u32,
        text: done,
        applicability: Applicability::MachineApplicable,
    }]
}

/// Edits between two words, case aside, where two adjacent letters swapped
/// count as one (optimal string alignment).
fn swap_distance(a: &str, b: &str) -> usize {
    let a: Vec<char> = a.to_lowercase().chars().collect();
    let b: Vec<char> = b.to_lowercase().chars().collect();
    let mut d = vec![vec![0usize; b.len() + 1]; a.len() + 1];
    for (i, row) in d.iter_mut().enumerate() {
        row[0] = i;
    }
    for (j, cell) in d[0].iter_mut().enumerate() {
        *cell = j;
    }
    for i in 1..=a.len() {
        for j in 1..=b.len() {
            let cost = usize::from(a[i - 1] != b[j - 1]);
            let mut v = (d[i - 1][j] + 1)
                .min(d[i][j - 1] + 1)
                .min(d[i - 1][j - 1] + cost);
            if i > 1 && j > 1 && a[i - 1] == b[j - 2] && a[i - 2] == b[j - 1] {
                v = v.min(d[i - 2][j - 2] + 1);
            }
            d[i][j] = v;
        }
    }
    d[a.len()][b.len()]
}

/// Apply fixes to a text (those whose `pos.patch` is `patch`). Overlapping
/// fixes after the first are left out. Returns the new text and the fixes
/// applied.
pub fn apply(text: &str, fixes: &[Fix], patch: bool) -> (String, Vec<Fix>) {
    let mut chosen: Vec<&Fix> = fixes.iter().filter(|f| f.pos.patch == patch).collect();
    chosen.sort_by_key(|f| (f.pos.line, f.pos.column));
    let mut kept: Vec<&Fix> = Vec::new();
    for f in chosen {
        let overlaps = kept.last().is_some_and(|k| {
            k.pos.line == f.pos.line && k.pos.column + k.len > f.pos.column
                || k.pos.line == f.pos.line && k.pos.column == f.pos.column
        });
        if !overlaps {
            kept.push(f);
        }
    }
    let mut lines: Vec<String> = text.split('\n').map(str::to_string).collect();
    // From the end, so earlier positions stay valid.
    for f in kept.iter().rev() {
        let Some(line) = lines.get_mut(f.pos.line.saturating_sub(1) as usize) else {
            continue;
        };
        let chars: Vec<char> = line.chars().collect();
        let mut start = (f.pos.column.saturating_sub(1) as usize).min(chars.len());
        let mut text = f.text.clone();
        // An inserted symbol goes right after the previous word.
        if f.len == 0 && !text.chars().all(char::is_alphanumeric) {
            while start > 0 && chars[start - 1] == ' ' {
                start -= 1;
            }
        }
        let end = (start + f.len as usize).min(chars.len());
        // An inserted word is separated from its neighbours by spaces.
        if f.len == 0 && text.chars().all(char::is_alphanumeric) {
            if start > 0 && !chars[start - 1].is_whitespace() {
                text.insert(0, ' ');
            }
            if chars.get(start).is_some_and(|c| c.is_alphanumeric()) {
                text.push(' ');
            }
        }
        *line = chars[..start].iter().collect::<String>()
            + &text
            + &chars[end..].iter().collect::<String>();
    }
    (lines.join("\n"), kept.into_iter().cloned().collect())
}

/// The machine-applicable fixes of a model text, applied until none is
/// left (at most a few rounds: a fix can reveal the next problem). Returns
/// the new text and the fixes applied, in order.
pub fn auto_model(text: &str) -> (String, Vec<Fix>) {
    auto(
        text,
        "",
        |t| super::parse_all(t).err().unwrap_or_default(),
        false,
    )
}

/// The machine-applicable fixes of a patch, against a model, applied to the
/// patch text until none is left.
pub fn auto_patch(model_text: &str, patch_text: &str) -> (String, Vec<Fix>) {
    auto(
        patch_text,
        model_text,
        |p| super::apply_all(model_text, p).err().unwrap_or_default(),
        true,
    )
}

fn auto(
    text: &str,
    other: &str,
    problems: impl Fn(&str) -> Vec<Error>,
    patch: bool,
) -> (String, Vec<Fix>) {
    let mut text = text.to_string();
    let mut applied = Vec::new();
    for _ in 0..4 {
        let sure: Vec<Fix> = problems(&text)
            .iter()
            .filter(|e| e.pos.patch == patch)
            .filter_map(|e| fixes_with(&text, other, e).into_iter().next())
            .filter(|f| f.applicability == Applicability::MachineApplicable && f.pos.patch == patch)
            .collect();
        if sure.is_empty() {
            break;
        }
        let (next, used) = apply(&text, &sure, patch);
        if used.is_empty() || next == text {
            break;
        }
        text = next;
        applied.extend(used);
    }
    (text, applied)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn err(name: &str, candidates: &[&str]) -> Error {
        Error::at(
            Pos {
                line: 1,
                column: 5,
                patch: false,
            },
            "unknown",
        )
        .about(name, candidates.iter().map(|c| (*c).to_string()))
    }

    #[test]
    fn one_nearest_name_is_machine_applicable() {
        let f = fixes(&err("delivred", &["delivered", "remaining", "rate"]));
        assert_eq!(f[0].text, "delivered");
        assert_eq!(f[0].applicability, Applicability::MachineApplicable);
    }

    #[test]
    fn ties_are_only_suggested() {
        let f = fixes(&err("rat", &["rate", "rats"]));
        assert_eq!(f.len(), 2);
        assert!(
            f.iter()
                .all(|f| f.applicability == Applicability::MaybeIncorrect)
        );
    }

    #[test]
    fn far_names_are_not_suggested() {
        assert!(fixes(&err("volume", &["rate", "alarm"])).is_empty());
    }

    #[test]
    fn applies_from_the_end() {
        let text = "the delivred plus the remaning";
        let mk = |col, len, t: &str| Fix {
            title: String::new(),
            pos: Pos {
                line: 1,
                column: col,
                patch: false,
            },
            len,
            text: t.into(),
            applicability: Applicability::MachineApplicable,
        };
        let (out, used) = apply(
            text,
            &[mk(23, 8, "remaining"), mk(5, 8, "delivered")],
            false,
        );
        assert_eq!(out, "the delivered plus the remaining");
        assert_eq!(used.len(), 2);
    }
}
